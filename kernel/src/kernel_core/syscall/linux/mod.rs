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
//! - `files.rs`: file descriptors, files, folders and the current folder
//! - `terminal.rs`: the keyboard and the screen, canonical and raw mode (termios)
//! - `memory.rs`: memory for malloc (brk, mmap, munmap) and page protection (mprotect)
//! - `spawn.rs`: starting another program and waiting for it
//! - `time.rs`: the clocks and sleeping
//! - `system.rs`: the system's name, random bytes, limits, thread locks (futex) and signals
//! - `user.rs`: checking and reading the program's memory

mod files;
mod memory;
mod spawn;
mod system;
mod terminal;
mod time;
mod user;

use alloc::vec;

use crate::{
    kernel_core::{process, process::USER_VIRT_END, scheduler},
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
const SYS_POLL: u64 = 7;
const SYS_LSEEK: u64 = 8;
const SYS_MMAP: u64 = 9;
const SYS_MPROTECT: u64 = 10;
const SYS_MUNMAP: u64 = 11;
const SYS_BRK: u64 = 12;
const SYS_RT_SIGACTION: u64 = 13;
const SYS_RT_SIGPROCMASK: u64 = 14;
const SYS_SIGALTSTACK: u64 = 131;
const SYS_IOCTL: u64 = 16;
const SYS_READV: u64 = 19;
const SYS_WRITEV: u64 = 20;
const SYS_PREAD64: u64 = 17;
const SYS_PWRITE64: u64 = 18;
const SYS_PREADV: u64 = 295;
const SYS_PWRITEV: u64 = 296;
const SYS_ACCESS: u64 = 21;
const SYS_SCHED_YIELD: u64 = 24;
const SYS_MREMAP: u64 = 25;
const SYS_MADVISE: u64 = 28;
const SYS_DUP: u64 = 32;
const SYS_DUP2: u64 = 33;
const SYS_NANOSLEEP: u64 = 35;
const SYS_GETPID: u64 = 39;
const SYS_EXIT: u64 = 60;
const SYS_WAIT4: u64 = 61;
const SYS_KILL: u64 = 62;
const SYS_UNAME: u64 = 63;
const SYS_FCNTL: u64 = 72;
const SYS_TRUNCATE: u64 = 76;
const SYS_FSYNC: u64 = 74;
const SYS_FDATASYNC: u64 = 75;
const SYS_FTRUNCATE: u64 = 77;
const SYS_GETCWD: u64 = 79;
const SYS_CHDIR: u64 = 80;
const SYS_FCHDIR: u64 = 81;
const SYS_RENAME: u64 = 82;
const SYS_MKDIR: u64 = 83;
const SYS_RMDIR: u64 = 84;
const SYS_UNLINK: u64 = 87;
const SYS_READLINK: u64 = 89;
const SYS_GETTIMEOFDAY: u64 = 96;
const SYS_GETUID: u64 = 102;
const SYS_GETGID: u64 = 104;
const SYS_GETEUID: u64 = 107;
const SYS_GETEGID: u64 = 108;
const SYS_ARCH_PRCTL: u64 = 158;
const SYS_GETTID: u64 = 186;
const SYS_TKILL: u64 = 200;
const SYS_TIME: u64 = 201;
const SYS_FUTEX: u64 = 202;
const SYS_GETDENTS64: u64 = 217;
const SYS_SET_TID_ADDRESS: u64 = 218;
const SYS_CLOCK_GETTIME: u64 = 228;
const SYS_CLOCK_GETRES: u64 = 229;
const SYS_CLOCK_NANOSLEEP: u64 = 230;
const SYS_EXIT_GROUP: u64 = 231;
const SYS_TGKILL: u64 = 234;
const SYS_OPENAT: u64 = 257;
const SYS_MKDIRAT: u64 = 258;
const SYS_NEWFSTATAT: u64 = 262;
const SYS_UNLINKAT: u64 = 263;
const SYS_READLINKAT: u64 = 267;
const SYS_FACCESSAT: u64 = 269;
const SYS_SET_ROBUST_LIST: u64 = 273;
const SYS_DUP3: u64 = 292;
const SYS_PRLIMIT64: u64 = 302;
const SYS_GETRANDOM: u64 = 318;
const SYS_RSEQ: u64 = 334;
const SYS_SENDFILE: u64 = 40;
const SYS_SPLICE: u64 = 275;
const SYS_COPY_FILE_RANGE: u64 = 326;
const SYS_FACCESSAT2: u64 = 439;
const SYS_UTIME: u64 = 132;
const SYS_CHMOD: u64 = 90;
const SYS_FCHMOD: u64 = 91;
const SYS_CHOWN: u64 = 92;
const SYS_FCHOWN: u64 = 93;
const SYS_LCHOWN: u64 = 94;
const SYS_UMASK: u64 = 95;
const SYS_SYSINFO: u64 = 99;
const SYS_GETPPID: u64 = 110;
const SYS_SYNC: u64 = 162;
const SYS_SCHED_GETAFFINITY: u64 = 204;
const SYS_UTIMES: u64 = 235;
const SYS_FCHOWNAT: u64 = 260;
const SYS_FCHMODAT: u64 = 268;
const SYS_UTIMENSAT: u64 = 280;
const SYS_SYNCFS: u64 = 306;
const SYS_STATX: u64 = 332;
const SYS_OPENAT2: u64 = 437;
const SYS_GETRUSAGE: u64 = 98;
const SYS_TIMES: u64 = 100;
const SYS_STATFS: u64 = 137;
const SYS_FSTATFS: u64 = 138;

// Error numbers (from the Linux <errno.h>).
const EPERM: i64 = 1;
const ENOENT: i64 = 2;
const ESRCH: i64 = 3;
const EIO: i64 = 5;
const ENOEXEC: i64 = 8;
const EBADF: i64 = 9;
const ECHILD: i64 = 10;
const EAGAIN: i64 = 11;
const ENOMEM: i64 = 12;
const EFAULT: i64 = 14;
const EEXIST: i64 = 17;
const EXDEV: i64 = 18;
const ENODEV: i64 = 19;
const ENOTDIR: i64 = 20;
const EISDIR: i64 = 21;
const EINVAL: i64 = 22;
const EMFILE: i64 = 24;
const ENOTTY: i64 = 25;
const ENOSPC: i64 = 28;
const ESPIPE: i64 = 29;
const EROFS: i64 = 30;
const ERANGE: i64 = 34;
const ENAMETOOLONG: i64 = 36;
const ENOSYS: i64 = 38;
const ENOTEMPTY: i64 = 39;

/// The most one `read` or `readv` takes at once.
const READ_MAX: u64 = 1 << 20;

/// Run Linux system call `number` with `args` (rdi, rsi, rdx, r10, r8, r9).
pub fn handle(number: u64, args: &[u64; 6]) -> i64 {
    let [a0, a1, a2, a3, a4, _] = *args;
    // The numbers are listed by subject, not by number.
    let result = match number {
        SYS_READ => read(a0, a1, a2),
        SYS_READV => readv(a0, a1, a2),
        SYS_WRITE => write(a0, a1, a2),
        SYS_WRITEV => writev(a0, a1, a2),
        SYS_PREAD64 => pread(a0, a1, a2, a3),
        SYS_PWRITE64 => pwrite(a0, a1, a2, a3),
        SYS_PREADV => preadv(a0, a1, a2, a3),
        SYS_PWRITEV => pwritev(a0, a1, a2, a3),
        SYS_OPEN => files::open_at(AT_FDCWD, a0, a1),
        SYS_OPENAT => files::open_at(a0, a1, a2),
        SYS_CLOSE => files::close(a0),
        SYS_DUP => files::dup(a0, 0),
        SYS_DUP2 => files::dup2(a0, a1, false),
        SYS_DUP3 => files::dup2(a0, a1, true),
        SYS_LSEEK => files::lseek(a0, a1 as i64, a2),
        SYS_POLL => poll(a0, a1),
        SYS_FCNTL => files::fcntl(a0, a1, a2),
        SYS_FSTAT => files::fstat(a0, a1),
        SYS_STAT | SYS_LSTAT => files::stat_at(AT_FDCWD, a0, a1, 0),
        SYS_NEWFSTATAT => files::stat_at(a0, a1, a2, a3),
        SYS_ACCESS => files::access_at(AT_FDCWD, a0, a1),
        SYS_FACCESSAT | SYS_FACCESSAT2 => files::access_at(a0, a1, a2),
        SYS_UNLINK => files::unlink_at(AT_FDCWD, a0, 0),
        SYS_UNLINKAT => files::unlink_at(a0, a1, a2),
        SYS_RENAME => files::rename(a0, a1),
        SYS_GETDENTS64 => files::getdents64(a0, a1, a2),
        SYS_TRUNCATE => files::truncate(a0, a1),
        SYS_FTRUNCATE => files::ftruncate(a0, a1),
        SYS_FSYNC | SYS_FDATASYNC => fsync(a0),
        SYS_MKDIR => files::mkdir_at(AT_FDCWD, a0),
        SYS_MKDIRAT => files::mkdir_at(a0, a1),
        SYS_RMDIR => files::rmdir(a0),
        SYS_CHDIR => files::chdir(a0),
        SYS_FCHDIR => files::fchdir(a0),
        SYS_GETCWD => files::getcwd(a0, a1),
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
        spawn::SYS_VENUS_SPAWN => spawn::spawn(a0, a1, a2),
        SYS_WAIT4 => spawn::wait4(a0, a1, a2),
        SYS_CLOCK_GETTIME => time::clock_gettime(a0, a1),
        SYS_CLOCK_GETRES => time::clock_getres(a1),
        SYS_GETTIMEOFDAY => time::gettimeofday(a0, a1),
        SYS_TIME => time::time(a0),
        SYS_NANOSLEEP => time::nanosleep(a0),
        SYS_CLOCK_NANOSLEEP => time::clock_nanosleep(a0, a1, a2),
        SYS_SCHED_YIELD => {
            scheduler::yield_now();
            Ok(0)
        }
        SYS_UNAME => system::uname(a0),
        SYS_GETRANDOM => system::getrandom(a0, a1),
        SYS_PRLIMIT64 => system::prlimit64(a1, a2, a3),
        SYS_FUTEX => system::futex(a0, a1, a2),
        SYS_RT_SIGACTION => system::rt_sigaction(a2),
        SYS_RT_SIGPROCMASK => system::rt_sigprocmask(a2),
        SYS_SIGALTSTACK => system::sigaltstack(a1),
        SYS_KILL | SYS_TKILL => system::kill(a0, a1),
        SYS_TGKILL => system::kill(a1, a2),
        SYS_READLINK => system::readlink(a0),
        SYS_READLINKAT => system::readlink(a1),
        // A list of locks to release if a thread dies: one thread, nothing to keep.
        SYS_SET_ROBUST_LIST => Ok(0),
        // Restartable sequences, a speed-up for threads; glibc works on without it.
        SYS_RSEQ => Err(ENOSYS),
        SYS_STATX => files::statx(a0, a1, a2, a4),
        // openat with more options; programs fall back to openat, which is here.
        SYS_OPENAT2 => Err(ENOSYS),
        SYS_CHMOD | SYS_CHOWN | SYS_LCHOWN | SYS_UTIME | SYS_UTIMES => {
            files::keep_nothing_at(AT_FDCWD, a0)
        }
        SYS_FCHMODAT | SYS_FCHOWNAT => files::keep_nothing_at(a0, a1),
        SYS_FCHMOD | SYS_FCHOWN => files::keep_nothing_fd(a0),
        SYS_UTIMENSAT => files::utimensat(a0, a1),
        // The mask for new files' permissions, which VenusOS does not have: the usual 022.
        SYS_UMASK => Ok(0o022),
        // What is written is already on the disk when write returns.
        SYS_SYNC | SYS_SYNCFS => Ok(0),
        SYS_GETPPID => system::getppid(),
        SYS_SCHED_GETAFFINITY => system::sched_getaffinity(a1, a2),
        SYS_SYSINFO => system::sysinfo(a0),
        SYS_STATFS => files::statfs(a0, a1),
        SYS_FSTATFS => files::fstatfs(a0, a1),
        SYS_TIMES => time::times(a0),
        SYS_GETRUSAGE => time::getrusage(a1),
        // Copying without going through the program; Rust's io::copy tries these first and
        // reads and writes itself when they fail, so they fail without a warning.
        SYS_SENDFILE | SYS_SPLICE | SYS_COPY_FILE_RANGE => Err(ENOSYS),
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
    terminal::release_process(pid);
    memory::release_process(pid);
}

pub use files::{prepare_stdio, Stdio};

/// Write to the current process's fd 1: the terminal, or a file or pipe the shell gave it.
/// The console calls of `int 0x80` (the Rust programs without std) go through here, so `>` and
/// `|` work for those programs too.
pub fn write_stdout(bytes: &[u8]) {
    let _ = files::write(1, bytes);
}

/// `read(fd, buf, count)`.
fn read(fd: u64, buf: u64, count: u64) -> SysResult<i64> {
    let out = user::bytes_mut(buf, count.min(READ_MAX))?;
    Ok(files::read(fd, out)? as i64)
}

/// `readv(fd, iov, iovcnt)`: read into several buffers in turn. musl's stdio reads this way
/// (the caller's buffer, then its own).
fn readv(fd: u64, iov: u64, iovcnt: u64) -> SysResult<i64> {
    read_scattered(iov, iovcnt, |data| files::read(fd, data))
}

/// `pread64(fd, buf, count, offset)`: read at `offset`; the file's position stays.
fn pread(fd: u64, buf: u64, count: u64, offset: u64) -> SysResult<i64> {
    let out = user::bytes_mut(buf, count.min(READ_MAX))?;
    Ok(files::read_at(fd, offset, out)? as i64)
}

/// `preadv(fd, iov, iovcnt, offset)`: `readv` at `offset`. The WebAssembly runner's WASI
/// files read this way.
fn preadv(fd: u64, iov: u64, iovcnt: u64, offset: u64) -> SysResult<i64> {
    read_scattered(iov, iovcnt, |data| files::read_at(fd, offset, data))
}

/// Read with `read` into one buffer as big as the `iovec`s together, then hand it out to them.
fn read_scattered(
    iov: u64,
    iovcnt: u64,
    read: impl FnOnce(&mut [u8]) -> SysResult<usize>,
) -> SysResult<i64> {
    let buffers = user::iovecs(iov, iovcnt)?;
    let total: u64 = buffers
        .iter()
        .map(|(_, len)| *len)
        .sum::<u64>()
        .min(READ_MAX);
    let mut data = vec![0u8; total as usize];
    let n = read(&mut data)?;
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
    Ok(files::write(fd, &gathered(iov, iovcnt)?)? as i64)
}

/// `pwrite64(fd, buf, count, offset)`: write at `offset`; the file's position stays.
fn pwrite(fd: u64, buf: u64, count: u64, offset: u64) -> SysResult<i64> {
    Ok(files::write_at(fd, offset, user::bytes(buf, count)?)? as i64)
}

/// `pwritev(fd, iov, iovcnt, offset)`: `writev` at `offset`.
fn pwritev(fd: u64, iov: u64, iovcnt: u64, offset: u64) -> SysResult<i64> {
    Ok(files::write_at(fd, offset, &gathered(iov, iovcnt)?)? as i64)
}

/// The buffers of an `iovec` array, joined.
fn gathered(iov: u64, iovcnt: u64) -> SysResult<alloc::vec::Vec<u8>> {
    let mut data = vec![];
    for (base, len) in user::iovecs(iov, iovcnt)? {
        data.extend_from_slice(user::bytes(base, len)?);
    }
    Ok(data)
}

/// `ioctl(fd, request, arg)`: only for the terminal (see `terminal.rs`); a file is not one.
/// `fsync(fd)` and `fdatasync(fd)`: make sure what was written is on the disk. It already is:
/// a write goes to the disk before the call returns (see `files`), so there is nothing to wait
/// for. Editors call this after saving.
fn fsync(fd: u64) -> SysResult<i64> {
    files::is_terminal(fd)?;
    Ok(0)
}

/// `poll(fds, count, timeout)`: which of these fds can be read or written now. Nothing here
/// waits: an open fd is ready for whatever it asks (a read from the terminal then waits for a
/// line), and one that is not open gets POLLNVAL. Rust's standard library calls this at
/// start-up to check that fd 0, 1 and 2 are open.
fn poll(fds: u64, count: u64) -> SysResult<i64> {
    const POLLIN: u16 = 0x1;
    const POLLOUT: u16 = 0x4;
    const POLLNVAL: u16 = 0x20;
    if count > 1024 {
        return Err(EINVAL);
    }
    let mut ready = 0;
    for index in 0..count {
        // struct pollfd { int fd; short events; short revents; }
        let entry = user::bytes_mut(fds + index * 8, 8)?;
        let fd = i32::from_le_bytes([entry[0], entry[1], entry[2], entry[3]]);
        let events = u16::from_le_bytes([entry[4], entry[5]]);
        let revents = if fd < 0 {
            0
        } else if files::is_terminal(fd as u64).is_ok() {
            events & (POLLIN | POLLOUT)
        } else {
            POLLNVAL
        };
        entry[6..8].copy_from_slice(&revents.to_le_bytes());
        if revents != 0 {
            ready += 1;
        }
    }
    Ok(ready)
}

fn ioctl(fd: u64, request: u64, arg: u64) -> SysResult<i64> {
    if !files::is_terminal(fd)? {
        return Err(ENOTTY);
    }
    terminal::ioctl(request, arg)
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
    process::get_current_pid()
        .map(|pid| pid as i64)
        .unwrap_or(0)
}
