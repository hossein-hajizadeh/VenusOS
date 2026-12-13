//! Drawing on the screen, the way Linux programs do it without a window system:
//!
//! 1. `open("/dev/fb0")`, and `ioctl` asks it for the size of the screen and the form of a pixel;
//! 2. `mmap` puts the screen's memory into the program, which then writes pixels like an array;
//! 3. `ioctl(terminal, KDSETMODE, KD_GRAPHICS)` keeps the console from drawing its text over
//!    the picture, until `KD_TEXT` or the end of the program, whatever way it ends.

use core::sync::atomic::{AtomicU16, Ordering};

use x86_64::structures::paging::PageTableFlags;

use crate::{
    drivers::display::framebuffer::{self, Screen},
    process,
    services::console,
};

use super::{files, memory, user, user::SysResult, EBUSY, EINVAL, ENODEV, ENOTTY};

pub const DEVICE: &str = "/dev/fb0";

// From the Linux <linux/kd.h> and <linux/fb.h>.
pub const KDSETMODE: u64 = 0x4B3A;
pub const KDGETMODE: u64 = 0x4B3B;
const KD_TEXT: u64 = 0;
const KD_GRAPHICS: u64 = 1;
const FBIOGET_VSCREENINFO: u64 = 0x4600;
const FBIOGET_FSCREENINFO: u64 = 0x4602;
const VAR_INFO_SIZE: usize = 160;
const FIX_INFO_SIZE: usize = 80;
const VISUAL_TRUECOLOR: u32 = 2;

/// The process that has the screen in graphics mode, or 0.
static OWNER: AtomicU16 = AtomicU16::new(0);

/// `KDSETMODE` on the terminal.
pub fn set_mode(mode: u64) -> SysResult<()> {
    let pid = process::get_current_pid().unwrap_or(0);
    match mode {
        KD_GRAPHICS => {
            let owner = OWNER
                .compare_exchange(0, pid, Ordering::AcqRel, Ordering::Acquire)
                .unwrap_or_else(|owner| owner);
            if owner != 0 && owner != pid {
                return Err(EBUSY);
            }
            console::set_graphics(true);
        }
        KD_TEXT => release_process(pid),
        _ => return Err(EINVAL),
    }
    Ok(())
}

/// `KDGETMODE` on the terminal.
pub fn mode() -> u32 {
    (OWNER.load(Ordering::Acquire) != 0) as u32
}

/// Bring the text back if process `pid` had the screen.
pub fn release_process(pid: u16) {
    if pid != 0
        && OWNER
            .compare_exchange(pid, 0, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    {
        console::set_graphics(false);
    }
}

/// `ioctl` on an fd that is not the terminal.
pub fn ioctl(fd: u64, request: u64, arg: u64) -> SysResult<i64> {
    let screen = screen_of(fd)?.ok_or(ENOTTY)?;
    match request {
        FBIOGET_VSCREENINFO => {
            let mut words = [0u32; VAR_INFO_SIZE / 4];
            let (width, height) = (screen.width as u32, screen.height as u32);
            // The size, the size of the memory behind it, the position in that.
            words[..6].copy_from_slice(&[width, height, width, height, 0, 0]);
            words[6] = screen.bytes_per_pixel as u32 * 8;
            // Red, green and blue: the first bit and how many.
            words[8..10].copy_from_slice(&[16, 8]);
            words[11..13].copy_from_slice(&[8, 8]);
            words[14..16].copy_from_slice(&[0, 8]);
            let out = user::bytes_mut(arg, VAR_INFO_SIZE as u64)?;
            for (bytes, word) in out.chunks_exact_mut(4).zip(words) {
                bytes.copy_from_slice(&word.to_le_bytes());
            }
        }
        FBIOGET_FSCREENINFO => {
            let mut info = [0u8; FIX_INFO_SIZE];
            info[..7].copy_from_slice(b"VenusOS");
            info[16..24].copy_from_slice(&screen.addr.to_le_bytes());
            info[24..28].copy_from_slice(&(screen.size() as u32).to_le_bytes());
            info[36..40].copy_from_slice(&VISUAL_TRUECOLOR.to_le_bytes());
            info[48..52].copy_from_slice(&(screen.pitch as u32).to_le_bytes());
            user::bytes_mut(arg, FIX_INFO_SIZE as u64)?.copy_from_slice(&info);
        }
        _ => return Err(ENOTTY),
    }
    Ok(0)
}

/// `mmap` of an fd: only the screen can be mapped. Returns the address in the program.
pub fn mmap(fd: u64, offset: u64, length: u64, flags: PageTableFlags) -> SysResult<i64> {
    let screen = screen_of(fd)?.ok_or(ENODEV)?;
    let size = memory::align_up(screen.size());
    let end = offset.checked_add(length).ok_or(EINVAL)?;
    if length == 0 || offset != memory::align_up(offset) || memory::align_up(end) > size {
        return Err(EINVAL);
    }
    memory::map_device(screen.addr + offset, length, flags)
}

/// The screen, if `fd` is `/dev/fb0`.
fn screen_of(fd: u64) -> SysResult<Option<Screen>> {
    let is_screen = files::path_of(fd)?.is_some_and(|path| path == DEVICE);
    Ok(framebuffer::screen().filter(|_| is_screen))
}
