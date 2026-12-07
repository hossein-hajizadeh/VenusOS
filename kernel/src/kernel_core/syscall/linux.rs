//! Linux system calls, for C programs built with musl libc. They arrive through the `syscall`
//! instruction (see `arch::x86_64::syscall_entry`); the Rust programs keep using `int 0x80`
//! with VenusOS's own numbers (see `super::handle`).
//!
//! Only what a small C program needs is here. Anything else returns `-ENOSYS` ("not
//! implemented"), which libc turns into `errno`, and is noted in the log so it is easy to see
//! what a program is missing.
//!
//! Results follow the Linux rule: a value of 0 or more is success, `-errno` is an error.

use core::slice;

use crate::{
    kernel_core::{
        memory::mem,
        process::{self, USER_VIRT_BASE, USER_VIRT_END},
        scheduler,
    },
    services::console,
    trace_info, trace_warn,
};
use x86_64::{registers::control::Cr3, structures::paging::PageTableFlags};

// Call numbers (from the Linux <asm/unistd_64.h>).
const SYS_WRITE: u64 = 1;
const SYS_IOCTL: u64 = 16;
const SYS_WRITEV: u64 = 20;
const SYS_GETPID: u64 = 39;
const SYS_EXIT: u64 = 60;
const SYS_ARCH_PRCTL: u64 = 158;
const SYS_SET_TID_ADDRESS: u64 = 218;
const SYS_EXIT_GROUP: u64 = 231;

// Error numbers (from the Linux <errno.h>).
const EBADF: i64 = 9;
const EFAULT: i64 = 14;
const EINVAL: i64 = 22;
const ENOTTY: i64 = 25;
const ENOSYS: i64 = 38;

const STDOUT: u64 = 1;
const STDERR: u64 = 2;

type Result = core::result::Result<i64, i64>;

/// Run Linux system call `number` with `args` (rdi, rsi, rdx, r10, r8, r9).
pub fn handle(number: u64, args: &[u64; 6]) -> i64 {
    let result = match number {
        SYS_WRITE => write(args[0], args[1], args[2]),
        SYS_WRITEV => writev(args[0], args[1], args[2]),
        SYS_IOCTL => ioctl(args[0], args[1], args[2]),
        SYS_GETPID | SYS_SET_TID_ADDRESS => Ok(current_pid()),
        SYS_ARCH_PRCTL => arch_prctl(args[0], args[1]),
        SYS_EXIT | SYS_EXIT_GROUP => exit(args[0]),
        _ => {
            trace_warn!(
                "[LINUX] system call {} is not supported yet; returning -ENOSYS",
                number
            );
            Err(ENOSYS)
        }
    };
    match result {
        Ok(value) => value,
        Err(errno) => -errno,
    }
}

/// `write(fd, buf, count)`: only the screen for now, as standard output and standard error.
fn write(fd: u64, buf: u64, count: u64) -> Result {
    if fd != STDOUT && fd != STDERR {
        return Err(EBADF);
    }
    let bytes = user_bytes(buf, count)?;
    write_to_console(bytes);
    Ok(count as i64)
}

/// `writev(fd, iov, iovcnt)`: write several buffers in one call. musl's printf uses it.
fn writev(fd: u64, iov: u64, iovcnt: u64) -> Result {
    if fd != STDOUT && fd != STDERR {
        return Err(EBADF);
    }
    if iovcnt > 1024 {
        return Err(EINVAL);
    }
    // struct iovec { void *iov_base; size_t iov_len; }
    let table = user_bytes(iov, iovcnt * 16)?;
    let mut total = 0i64;
    for entry in table.chunks_exact(16) {
        let base = u64::from_le_bytes(entry[..8].try_into().unwrap_or_default());
        let len = u64::from_le_bytes(entry[8..].try_into().unwrap_or_default());
        write_to_console(user_bytes(base, len)?);
        total += len as i64;
    }
    Ok(total)
}

/// `ioctl(fd, request, arg)`: only `TIOCGWINSZ`, the terminal size. musl asks for it to learn
/// whether standard output is a terminal; if so, it sends output line by line.
fn ioctl(fd: u64, request: u64, arg: u64) -> Result {
    const TIOCGWINSZ: u64 = 0x5413;
    if fd > STDERR {
        return Err(EBADF);
    }
    if request != TIOCGWINSZ {
        return Err(ENOTTY);
    }
    // struct winsize { unsigned short ws_row, ws_col, ws_xpixel, ws_ypixel; }
    let (cols, rows) = console::size();
    let mut size = [0u8; 8];
    size[..2].copy_from_slice(&(rows as u16).to_le_bytes());
    size[2..4].copy_from_slice(&(cols as u16).to_le_bytes());
    user_bytes_mut(arg, 8)?.copy_from_slice(&size);
    Ok(0)
}

/// `arch_prctl(code, addr)`: set or read the FS base. musl points FS at its thread data at
/// startup; `%fs:0` then reads it.
fn arch_prctl(code: u64, addr: u64) -> Result {
    const ARCH_SET_FS: u64 = 0x1002;
    const ARCH_GET_FS: u64 = 0x1003;
    match code {
        ARCH_SET_FS => {
            if addr >= USER_VIRT_END {
                return Err(EINVAL);
            }
            scheduler::set_current_fs_base(addr);
            Ok(0)
        }
        ARCH_GET_FS => {
            let value = scheduler::current_fs_base();
            user_bytes_mut(addr, 8)?.copy_from_slice(&value.to_le_bytes());
            Ok(0)
        }
        _ => Err(EINVAL),
    }
}

/// `exit(status)` and `exit_group(status)`: the same here, a process has one thread. Like Linux,
/// only the low 8 bits of the status are kept.
fn exit(status: u64) -> Result {
    let code = (status & 0xFF) as i32;
    trace_info!("[LINUX] exit with code {}", code);
    process::process_exit(code)
}

fn current_pid() -> i64 {
    process::get_current_pid().map(|pid| pid as i64).unwrap_or(0)
}

/// Write bytes to the screen. Text that is not valid UTF-8 is shown as U+FFFD.
fn write_to_console(bytes: &[u8]) {
    for chunk in bytes.utf8_chunks() {
        console::write(chunk.valid());
        if !chunk.invalid().is_empty() {
            console::write("\u{FFFD}");
        }
    }
}

// USER MEMORY
//
// A pointer from a program is checked before the kernel touches it: it must lie in user space
// and every page must be mapped for the user. A bad pointer gives -EFAULT instead of a page
// fault inside the kernel.

fn user_bytes<'a>(addr: u64, len: u64) -> core::result::Result<&'a [u8], i64> {
    check_user_range(addr, len, false)?;
    Ok(unsafe { slice::from_raw_parts(addr as *const u8, len as usize) })
}

fn user_bytes_mut<'a>(addr: u64, len: u64) -> core::result::Result<&'a mut [u8], i64> {
    check_user_range(addr, len, true)?;
    Ok(unsafe { slice::from_raw_parts_mut(addr as *mut u8, len as usize) })
}

fn check_user_range(addr: u64, len: u64, write: bool) -> core::result::Result<(), i64> {
    if len == 0 {
        return Ok(());
    }
    let end = addr.checked_add(len).ok_or(EFAULT)?;
    if addr < USER_VIRT_BASE || end > USER_VIRT_END {
        return Err(EFAULT);
    }
    let (root, _) = Cr3::read();
    let mut needed = PageTableFlags::USER_ACCESSIBLE;
    if write {
        needed |= PageTableFlags::WRITABLE;
    }
    let mut page = addr & !0xFFF;
    while page < end {
        match mem::translate_in_space(root, page) {
            Some((_, flags)) if flags.contains(needed) => {}
            _ => return Err(EFAULT),
        }
        page += 0x1000;
    }
    Ok(())
}
