//! `/dev`: devices that look like files. Nothing is stored; reading or writing one does
//! something instead, as on Linux:
//!
//! | file          | reading gives                 | writing                        |
//! |---------------|-------------------------------|--------------------------------|
//! | `/dev/null`   | nothing (the end, at once)    | throws the data away           |
//! | `/dev/zero`   | as many zero bytes as asked   | throws the data away           |
//! | `/dev/random` | random bytes                  | throws the data away           |
//! | `/dev/tty`    | a line from the keyboard      | shows it on the screen         |
//! | `/dev/fb0`    | the pixels of the screen      | changes them                   |
//!
//! `/dev/null` is the usual place to send output nobody wants (`program > /dev/null`).
//! The C programs reach `/dev/tty` through their terminal (`syscall::linux`), so
//! the terminal settings apply; reading it here is the plain line reader. They also map
//! `/dev/fb0` into their memory (`syscall::linux::screen`). It is missing in VGA text mode.

use alloc::{string::String, vec::Vec};

use crate::{
    drivers::display::framebuffer,
    fs::{vfs::FileSystem, Entry, Error, Kind, Stat},
    services::console,
};

pub struct DevFs;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Device {
    Null,
    Zero,
    Random,
    Tty,
    Screen,
}

const DEVICES: [(&str, Device); 5] = [
    ("null", Device::Null),
    ("zero", Device::Zero),
    ("random", Device::Random),
    ("tty", Device::Tty),
    ("fb0", Device::Screen),
];

/// The devices this machine has.
fn devices() -> impl Iterator<Item = &'static (&'static str, Device)> {
    DEVICES
        .iter()
        .filter(|(_, device)| *device != Device::Screen || framebuffer::screen().is_some())
}

/// The part of the screen's memory from `offset` on, at most `length` bytes.
fn screen_bytes(offset: u64, length: usize) -> (*mut u8, usize) {
    let Some(screen) = framebuffer::screen() else {
        return (core::ptr::null_mut(), 0);
    };
    let start = offset.min(screen.size());
    let length = (length as u64).min(screen.size() - start);
    ((screen.addr + start) as *mut u8, length as usize)
}

fn device(path: &str) -> Result<Device, Error> {
    let name = path.trim_start_matches('/');
    devices()
        .find(|(n, _)| *n == name)
        .map(|(_, device)| *device)
        .ok_or(Error::NotFound)
}

/// Bytes from the CPU's time-stamp counter, mixed (xorshift). They differ from run to run but
/// are not secret: fine for games and hash tables, not for keys.
pub fn random_bytes(out: &mut [u8]) {
    let mut state = unsafe { core::arch::x86_64::_rdtsc() } | 1;
    for byte in out.iter_mut() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        *byte = (state >> 32) as u8;
    }
}

impl FileSystem for DevFs {
    fn kind(&self) -> &'static str {
        "devfs"
    }

    fn stat(&self, path: &str) -> Result<Stat, Error> {
        if path == "/" {
            return Ok(Stat::dir(false));
        }
        device(path)?;
        Ok(Stat {
            kind: Kind::Device,
            size: 0,
            writable: true,
        })
    }

    fn list(&self, path: &str) -> Result<Vec<Entry>, Error> {
        if path != "/" {
            return Err(Error::NotADirectory);
        }
        Ok(devices()
            .map(|(name, _)| Entry {
                name: String::from(*name),
                is_dir: false,
                size: 0,
            })
            .collect())
    }

    fn read_at(&self, path: &str, offset: u64, out: &mut [u8]) -> Result<usize, Error> {
        match device(path)? {
            Device::Null => Ok(0),
            Device::Zero => {
                out.fill(0);
                Ok(out.len())
            }
            Device::Random => {
                random_bytes(out);
                Ok(out.len())
            }
            Device::Screen => {
                let (pixels, n) = screen_bytes(offset, out.len());
                unsafe { core::ptr::copy_nonoverlapping(pixels, out.as_mut_ptr(), n) };
                Ok(n)
            }
            Device::Tty => {
                let mut line = [0u8; 256];
                let len = console::read_line_plain(&mut line);
                if len == 1 && line[0] == console::LINE_END_OF_INPUT {
                    return Ok(0);
                }
                let mut text: Vec<u8> = line[..len].to_vec();
                text.push(b'\n');
                let n = text.len().min(out.len());
                out[..n].copy_from_slice(&text[..n]);
                Ok(n)
            }
        }
    }

    fn write_at(&self, path: &str, offset: u64, data: &[u8]) -> Result<(), Error> {
        match device(path)? {
            Device::Tty => {
                for chunk in data.utf8_chunks() {
                    console::write(chunk.valid());
                }
            }
            Device::Screen => {
                let (pixels, n) = screen_bytes(offset, data.len());
                if n < data.len() {
                    return Err(Error::NoSpace);
                }
                unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), pixels, n) };
            }
            _ => {}
        }
        Ok(())
    }

    /// Writing a whole "file" to a device is just writing to it (`> /dev/null`).
    fn write_file(&self, path: &str, data: &[u8]) -> Result<(), Error> {
        self.write_at(path, 0, data)
    }

    fn set_length(&self, path: &str, _length: u64) -> Result<(), Error> {
        device(path).map(|_| ())
    }
}
