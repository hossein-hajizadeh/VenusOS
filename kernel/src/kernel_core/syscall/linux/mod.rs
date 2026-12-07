//! Linux system calls, for C programs built with musl libc. They arrive through the `syscall`
//! instruction (see `arch::x86_64::syscall_entry`); the Rust programs keep using `int 0x80`
//! with VenusOS's own numbers (see `super::handle`).
//!
//! Only what a small C program needs is here. Anything else returns `-ENOSYS` ("not
//! implemented"), which libc turns into `errno`, and is noted in the log so it is easy to see
//! what a program is missing.
//!
//! Results follow the Linux rule: a value of 0 or more is success, `-errno` is an error.
//!
//! - `files.rs`: file descriptors, the terminal and files (open, read, write, ...)
//! - `memory.rs`: memory for malloc (brk, mmap, munmap) and page protection (mprotect)
//! - `system.rs`: time, random bytes, limits, thread locks (futex) and signals
//! - `user.rs`: checking and reading the program's memory

mod files;
mod memory;
mod system;
mod user;

use alloc::vec;

use crate::{
    kernel_core::{process, process::USER_VIRT_END, scheduler},
    services::console,
    trace_info, trace_warn,
};

use files::AT_FDCWD;
use user::SysResult;


// Call numbers (from the Linux <asm/unistd_64.h>).
const SYS_READ: u64 = 0;
const SYS_WRITE: u64 = 1;
const SYS_OPEN: u64 = 2;
const SYS_CLOSE: u64 = 3;
const SYS_STAT: u64 = 4;
const SYS_FSTAT: u64 = 5;
const SYS_LSTAT: u64 = 6;
const SYS_RT_SIGACTION: u64 = 13;
const SYS_RT_SIGPROCMASK: u64 = 14;
const SYS_LSEEK: u64 = 8;
const SYS_MMAP: u64 = 9;
const SYS_MPROTECT: u64 = 10;
const SYS_MUNMAP: u64 = 11;
const SYS_BRK: u64 = 12;
const SYS_IOCTL: u64 = 16;
const SYS_READV: u64 = 19;
const SYS_WRITEV: u64 = 20;
const SYS_MREMAP: u64 = 25;
const SYS_MADVISE: u64 = 28;
const SYS_GETPID: u64 = 39;
const SYS_EXIT: u64 = 60;
const SYS_KILL: u64 = 62;
const SYS_FCNTL: u64 = 72;
const SYS_RENAME: u64 = 82;
const SYS_UNLINK: u64 = 87;
const SYS_READLINK: u64 = 89;
const SYS_GETUID: u64 = 102;
const SYS_GETGID: u64 = 104;
const SYS_GETEUID: u64 = 107;
const SYS_GETEGID: u64 = 108;
const SYS_ARCH_PRCTL: u64 = 158;
const SYS_GETTID: u64 = 186;
const SYS_TKILL: u64 = 200;
const SYS_FUTEX: u64 = 202;
const SYS_SET_TID_ADDRESS: u64 = 218;
const SYS_CLOCK_GETTIME: u64 = 228;
const SYS_EXIT_GROUP: u64 = 231;
const SYS_TGKILL: u64 = 234;
const SYS_OPENAT: u64 = 257;
const SYS_NEWFSTATAT: u64 = 262;
const SYS_UNLINKAT: u64 = 263;
const SYS_READLINKAT: u64 = 267;
const SYS_SET_ROBUST_LIST: u64 = 273;
const SYS_PRLIMIT64: u64 = 302;
const SYS_GETRANDOM: u64 = 318;
const SYS_RSEQ: u64 = 334;

// Error numbers (from the Linux <errno.h>).
const EPERM: i64 = 1;
const ENOENT: i64 = 2;
const ESRCH: i64 = 3;
const EIO: i64 = 5;
const EBADF: i64 = 9;
const EAGAIN: i64 = 11;
const ENOMEM: i64 = 12;
const EFAULT: i64 = 14;
const EEXIST: i64 = 17;
const ENODEV: i64 = 19;
const EISDIR: i64 = 21;
const EINVAL: i64 = 22;
const EMFILE: i64 = 24;
const ENOTTY: i64 = 25;
const ENOSPC: i64 = 28;
const ESPIPE: i64 = 29;
const EROFS: i64 = 30;
const ENAMETOOLONG: i64 = 36;
const ENOSYS: i64 = 38;

/// The most one `read` or `readv` takes at once.
const READ_MAX: u64 = 1 << 20;

/// Run Linux system call `number` with `args` (rdi, rsi, rdx, r10, r8, r9).
pub fn handle(number: u64, args: &[u64; 6]) -> i64 {
    let [a0, a1, a2, a3, _, _] = *args;
    let result = match number {
        SYS_READ => read(a0, a1, a2),
        SYS_READV => readv(a0, a1, a2),
        SYS_WRITE => write(a0, a1, a2),
        SYS_WRITEV => writev(a0, a1, a2),
        SYS_OPEN => files::open(a0, a1),
        SYS_OPENAT => openat(a0, a1, a2),
        SYS_CLOSE => files::close(a0),
        SYS_LSEEK => files::lseek(a0, a1 as i64, a2),
        SYS_FCNTL => files::fcntl(a0, a1, a2),
        SYS_FSTAT => files::fstat(a0, a1),
        SYS_STAT | SYS_LSTAT => files::stat_at(AT_FDCWD, a0, a1, 0),
        SYS_NEWFSTATAT => files::stat_at(a0, a1, a2, a3),
        SYS_UNLINK => files::unlink_at(AT_FDCWD, a0),
        SYS_UNLINKAT => files::unlink_at(a0, a1),
        SYS_RENAME => files::rename(a0, a1),
        SYS_BRK => memory::brk(a0),
        SYS_MMAP => memory::mmap(a1, a2, a3),
        SYS_MUNMAP => memory::munmap(a0, a1),
        SYS_MPROTECT => memory::mprotect(a0, a1, a2),
        // Moving a block is not supported; malloc then copies it, as it must anyway when
        // Linux cannot grow it in place.
        SYS_MREMAP => Err(ENOMEM),
        // Only advice ("these pages are not needed now"); ignoring it is allowed.
        SYS_MADVISE => Ok(0),
        SYS_IOCTL => ioctl(a0, a1, a2),
        SYS_GETPID | SYS_GETTID | SYS_SET_TID_ADDRESS => Ok(current_pid()),
        // VenusOS has no users: every program is user and group 0.
        SYS_GETUID | SYS_GETGID | SYS_GETEUID | SYS_GETEGID => Ok(0),
        SYS_ARCH_PRCTL => arch_prctl(a0, a1),
        SYS_EXIT | SYS_EXIT_GROUP => exit(a0),
        SYS_CLOCK_GETTIME => system::clock_gettime(a0, a1),
        SYS_GETRANDOM => system::getrandom(a0, a1),
        SYS_PRLIMIT64 => system::prlimit64(a1, a2, a3),
        SYS_FUTEX => system::futex(a0, a1, a2),
        SYS_RT_SIGACTION => system::rt_sigaction(a2),
        SYS_RT_SIGPROCMASK => system::rt_sigprocmask(a2),
        SYS_KILL | SYS_TKILL => system::kill(a0, a1),
        SYS_TGKILL => system::kill(a1, a2),
        SYS_READLINK => system::readlink(a0),
        SYS_READLINKAT => system::readlink(a1),
        // A list of locks to release if a thread dies: one thread, nothing to keep.
        SYS_SET_ROBUST_LIST => Ok(0),
        // Restartable sequences, a speed-up for threads; glibc works on without it.
        SYS_RSEQ => Err(ENOSYS),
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

/// Forget what a process that ended had open or allocated. Called when it exits.
pub fn release_process(pid: u16) {
    files::release_process(pid);
    memory::release_process(pid);
}

/// `read(fd, buf, count)`.
fn read(fd: u64, buf: u64, count: u64) -> SysResult<i64> {
    let out = user::bytes_mut(buf, count.min(READ_MAX))?;
    Ok(files::read(fd, out)? as i64)
}

/// `readv(fd, iov, iovcnt)`: read into several buffers in turn. musl's stdio reads this way
/// (the caller's buffer, then its own).
fn readv(fd: u64, iov: u64, iovcnt: u64) -> SysResult<i64> {
    let buffers = user::iovecs(iov, iovcnt)?;
    let total: u64 = buffers.iter().map(|(_, len)| *len).sum::<u64>().min(READ_MAX);
    let mut data = vec![0u8; total as usize];
    let n = files::read(fd, &mut data)?;
    let mut done = 0usize;
    for (base, len) in buffers {
        if done == n {
            break;
        }
        let take = (len as usize).min(n - done);
        user::bytes_mut(base, take as u64)?.copy_from_slice(&data[done..done + take]);
        done += take;
    }
    Ok(n as i64)
}

/// `write(fd, buf, count)`.
fn write(fd: u64, buf: u64, count: u64) -> SysResult<i64> {
    Ok(files::write(fd, user::bytes(buf, count)?)? as i64)
}

/// `writev(fd, iov, iovcnt)`: write several buffers in one call. musl's printf uses it. The
/// pieces are joined first, so a file is saved once.
fn writev(fd: u64, iov: u64, iovcnt: u64) -> SysResult<i64> {
    let mut data = vec![];
    for (base, len) in user::iovecs(iov, iovcnt)? {
        data.extend_from_slice(user::bytes(base, len)?);
    }
    Ok(files::write(fd, &data)? as i64)
}

/// `openat(dirfd, path, flags, mode)`: `open` with `AT_FDCWD` or an absolute path.
fn openat(dirfd: u64, path: u64, flags: u64) -> SysResult<i64> {
    files::path_at(dirfd, user::path(path)?)?;
    files::open(path, flags)
}

/// `ioctl(fd, request, arg)`: only the two questions a C library asks to learn whether a file
/// is a terminal (if so, it sends output line by line): the terminal size (`TIOCGWINSZ`,
/// musl) and the terminal settings (`TCGETS`, glibc's `isatty`).
fn ioctl(fd: u64, request: u64, arg: u64) -> SysResult<i64> {
    const TCGETS: u64 = 0x5401;
    const TIOCGWINSZ: u64 = 0x5413;
    if fd > 2 {
        return Err(ENOTTY); // a file is not a terminal
    }
    if request == TCGETS {
        // struct termios, 60 bytes. Zeros say little, but the call succeeding is what counts.
        user::bytes_mut(arg, 60)?.fill(0);
        return Ok(0);
    }
    if request != TIOCGWINSZ {
        return Err(ENOTTY);
    }
    // struct winsize { unsigned short ws_row, ws_col, ws_xpixel, ws_ypixel; }
    let (cols, rows) = console::size();
    let mut size = [0u8; 8];
    size[..2].copy_from_slice(&(rows as u16).to_le_bytes());
    size[2..4].copy_from_slice(&(cols as u16).to_le_bytes());
    user::bytes_mut(arg, 8)?.copy_from_slice(&size);
    Ok(0)
}

/// `arch_prctl(code, addr)`: set or read the FS base. musl points FS at its thread data at
/// startup; `%fs:0` then reads it.
fn arch_prctl(code: u64, addr: u64) -> SysResult<i64> {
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
            user::bytes_mut(addr, 8)?.copy_from_slice(&value.to_le_bytes());
            Ok(0)
        }
        _ => Err(EINVAL),
    }
}

/// `exit(status)` and `exit_group(status)`: the same here, a process has one thread. Like Linux,
/// only the low 8 bits of the status are kept.
fn exit(status: u64) -> SysResult<i64> {
    let code = (status & 0xFF) as i32;
    trace_info!("[LINUX] exit with code {}", code);
    process::process_exit(code)
}

fn current_pid() -> i64 {
    process::get_current_pid().map(|pid| pid as i64).unwrap_or(0)
}
