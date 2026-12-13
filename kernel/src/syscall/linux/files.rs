//! Files for C programs: the Linux calls on file descriptors, files, folders and the current
//! folder. The table of descriptors itself is `process::files`.
//!
//! `read` and `write` go straight to the disk or the CD and touch only the sectors involved;
//! nothing is kept in memory, so a write is on the disk when the call returns. An open folder
//! is a list of names, which `getdents64` hands out (`readdir` in C).
//!
//! Paths are the one tree of `fs` (the disk at `/`, the CDs at `/media/cdromN`, `/dev`,
//! `/proc`, `/tmp`). A path without a leading `/` starts at the process's current folder, which
//! at first is the folder the shell was in when it started the program. Opening `/dev/tty` gives
//! the terminal, the same as fd 0, 1 and 2.

use alloc::{format, string::String, vec, vec::Vec};

use crate::{
    fs,
    ipc::pipe,
    process::{
        self,
        files::{self as table, target, with_file, FileError, Target, O_APPEND, O_RDWR},
    },
    trace_info,
};

use super::{
    terminal,
    user::{self, SysResult},
    EBADF, EEXIST, EINVAL, EIO, EISDIR, EMFILE, ENAMETOOLONG, ENODEV, ENOENT, ENOSPC, ENOTDIR,
    ENOTEMPTY, ERANGE, EROFS, ESPIPE, EXDEV,
};

const SEEK_SET: u64 = 0;
const SEEK_CUR: u64 = 1;
const SEEK_END: u64 = 2;

/// `openat` and friends: a path relative to the current folder.
pub const AT_FDCWD: u64 = -100i64 as u64;
/// `fstatat`: with an empty path, describe the file `dirfd` itself.
pub const AT_EMPTY_PATH: u64 = 0x1000;
/// `unlinkat`: remove a folder, not a file.
const AT_REMOVEDIR: u64 = 0x200;

/// `access` modes. F_OK (0) only asks whether the file exists.
const W_OK: u64 = 2;

// OPEN, CLOSE AND DUP

/// `open(path, flags)` and `openat(dirfd, path, flags)`.
pub fn open_at(dirfd: u64, path: u64, flags: u64) -> SysResult<i64> {
    let path = path_at(dirfd, user::path(path)?)?;
    if path == "/dev/tty" {
        return Ok(table::open_terminal()? as i64);
    }
    let fd = table::open(path.clone(), flags)?;
    trace_info!("[LINUX] open {} as fd {}", path, fd);
    Ok(fd as i64)
}

pub fn close(fd: u64) -> SysResult<i64> {
    table::close(fd)?;
    Ok(0)
}

/// True if `fd` is the terminal (`ioctl` only works there).
pub fn is_terminal(fd: u64) -> SysResult<bool> {
    Ok(matches!(target(fd)?, Target::Terminal))
}

/// The path `fd` was opened with; None for the terminal or a pipe.
pub(super) fn path_of(fd: u64) -> SysResult<Option<String>> {
    with_file(fd, Ok(None), |file| Ok(Some(file.path.clone())))
}

/// `dup(fd)` and `fcntl(fd, F_DUPFD, lowest)`: a second descriptor for the same open file, the
/// lowest free one from `lowest` up. Both share the position in the file.
pub fn dup(fd: u64, lowest: u64) -> SysResult<i64> {
    Ok(table::dup(fd, lowest)? as i64)
}

/// `dup2(old, new)` and `dup3(old, new, flags)`: make `new` stand for what `old` does, closing
/// what `new` stood for before. `dup2(file, 1)` sends the program's output to the file.
/// With the same fd twice `dup2` does nothing, and `dup3` is an error.
pub fn dup2(old: u64, new: u64, is_dup3: bool) -> SysResult<i64> {
    if is_dup3 && old == new {
        target(old)?;
        return Err(EINVAL);
    }
    table::dup_to(old, new)?;
    Ok(new as i64)
}

// PIPES

/// `pipe(fds)` and `pipe2(fds, flags)`: a new pipe, read through `fds[0]` and written through
/// `fds[1]` (the two lowest free fds). A program uses one to talk to a program it starts
/// (`posix_spawn` with a `dup2` file action), or to itself.
///
/// Of the flags only O_CLOEXEC is taken, and it changes nothing: there is no `exec`, and a
/// program started here gets no fds but 0, 1 and 2. O_NONBLOCK is not supported (EINVAL): a
/// program can ask `poll` or `select` first whether a read or write would wait.
pub fn pipe(fds: u64, flags: u64) -> SysResult<i64> {
    const O_CLOEXEC: u64 = 0o2000000;
    if flags & !O_CLOEXEC != 0 {
        return Err(EINVAL);
    }
    // Checked first, so a bad address does not leave two fds open.
    let out = user::bytes_mut(fds, 8)?;
    let (read_fd, write_fd) = table::open_pipe()?;
    out[..4].copy_from_slice(&(read_fd as i32).to_le_bytes());
    out[4..].copy_from_slice(&(write_fd as i32).to_le_bytes());
    Ok(0)
}

/// What an fd can do now without waiting (`poll`, `select`).
#[derive(Default)]
pub struct Readiness {
    /// A `read` would not wait: there is data, or the end.
    pub read: bool,
    /// A `write` would not wait: there is room, or it would fail at once.
    pub write: bool,
    /// The pipe's writers are all gone: what is left is the last there will be.
    pub hung_up: bool,
    /// The pipe's readers are all gone: a write fails.
    pub broken: bool,
}

/// How `fd` stands now: see `ready.rs` for what counts as ready.
pub fn readiness(fd: u64) -> SysResult<Readiness> {
    let now = match target(fd)? {
        Target::Terminal => Readiness {
            read: terminal::has_input(),
            write: true,
            ..Readiness::default()
        },
        Target::File(_) => Readiness {
            read: true,
            write: true,
            ..Readiness::default()
        },
        Target::PipeRead(id) => {
            let (data, writer) =
                pipe::readiness(id).map_or((false, false), |pipe| (pipe.has_data, pipe.has_writer));
            Readiness {
                read: data || !writer,
                hung_up: !writer,
                ..Readiness::default()
            }
        }
        Target::PipeWrite(id) => {
            let (room, reader) =
                pipe::readiness(id).map_or((false, false), |pipe| (pipe.has_room, pipe.has_reader));
            Readiness {
                write: room || !reader,
                broken: !reader,
                ..Readiness::default()
            }
        }
    };
    Ok(now)
}

// READ AND WRITE

/// Read into `out`; returns how many bytes. 0 means the end of the file.
pub fn read(fd: u64, out: &mut [u8]) -> SysResult<usize> {
    match target(fd)? {
        Target::Terminal => return Ok(terminal::read(out)),
        Target::PipeRead(id) => return Ok(pipe::read(id, out)),
        Target::PipeWrite(_) => return Err(EBADF),
        Target::File(_) => {}
    }
    with_file(fd, Err(EBADF), |file| {
        if file.names.is_some() {
            return Err(EISDIR);
        }
        if !file.readable() {
            return Err(EBADF);
        }
        let contents = file.file.as_ref().ok_or(EISDIR)?;
        let n = contents.read_at(file.pos as u64, out).map_err(errno)?;
        file.pos += n;
        Ok(n)
    })
}

/// Write `data`; returns how many bytes.
///
/// Writing to a pipe that nobody reads any more ends the program, as Linux's SIGPIPE does
/// (exit code 141 = 128 + 13): in `program | head`, the first program stops once `head` has
/// its lines.
pub fn write(fd: u64, data: &[u8]) -> SysResult<usize> {
    match target(fd)? {
        Target::Terminal => {
            terminal::write(data);
            return Ok(data.len());
        }
        Target::PipeWrite(id) => {
            if pipe::write(id, data).is_err() {
                trace_info!("[LINUX] write to a pipe nobody reads: ending the program");
                process::process_exit(141);
            }
            return Ok(data.len());
        }
        Target::PipeRead(_) => return Err(EBADF),
        Target::File(_) => {}
    }
    with_file(fd, Err(EBADF), |file| {
        if file.names.is_some() {
            return Err(EISDIR);
        }
        if !file.writable() {
            return Err(EBADF);
        }
        let contents = file.file.as_ref().ok_or(EISDIR)?;
        // A device has no end to go to; the shell opens every `>` for appending.
        if file.flags & O_APPEND != 0 && file.kind != fs::Kind::Device {
            file.pos = contents.size().map_err(errno)? as usize;
        }
        // A gap after an lseek past the end reads as zeros.
        contents.write_at(file.pos as u64, data).map_err(errno)?;
        file.pos += data.len();
        Ok(data.len())
    })
}

/// Read at `offset` without moving the file's position (`pread`). Only a file has positions:
/// a pipe or the terminal gives ESPIPE, as on Linux.
pub fn read_at(fd: u64, offset: u64, out: &mut [u8]) -> SysResult<usize> {
    match target(fd)? {
        Target::File(_) => {}
        _ => return Err(ESPIPE),
    }
    with_file(fd, Err(EBADF), |file| {
        if file.names.is_some() {
            return Err(EISDIR);
        }
        if !file.readable() {
            return Err(EBADF);
        }
        let contents = file.file.as_ref().ok_or(EISDIR)?;
        contents.read_at(offset, out).map_err(errno)
    })
}

/// Write at `offset` without moving the file's position (`pwrite`).
pub fn write_at(fd: u64, offset: u64, data: &[u8]) -> SysResult<usize> {
    match target(fd)? {
        Target::File(_) => {}
        _ => return Err(ESPIPE),
    }
    with_file(fd, Err(EBADF), |file| {
        if file.names.is_some() {
            return Err(EISDIR);
        }
        if !file.writable() {
            return Err(EBADF);
        }
        let contents = file.file.as_ref().ok_or(EISDIR)?;
        contents.write_at(offset, data).map_err(errno)?;
        Ok(data.len())
    })
}

// POSITION AND FLAGS

pub fn lseek(fd: u64, offset: i64, whence: u64) -> SysResult<i64> {
    // A terminal has no position.
    with_file(fd, Err(ESPIPE), |file| {
        let end = match (&file.names, &file.file) {
            (Some(names), _) => names.len() as u64,
            (None, Some(contents)) => contents.size().map_err(errno)?,
            (None, None) => 0,
        };
        let base = match whence {
            SEEK_SET => 0,
            SEEK_CUR => file.pos as i64,
            SEEK_END => end as i64,
            _ => return Err(EINVAL),
        };
        let pos = base
            .checked_add(offset)
            .filter(|pos| *pos >= 0)
            .ok_or(EINVAL)?;
        file.pos = pos as usize;
        Ok(pos)
    })
}

/// `fcntl`: duplicating (F_DUPFD), the file status flags (F_GETFL/F_SETFL, for O_APPEND) and
/// the close-on-exec flag, which means nothing here (there is no exec).
pub fn fcntl(fd: u64, command: u64, arg: u64) -> SysResult<i64> {
    const F_DUPFD: u64 = 0;
    const F_GETFD: u64 = 1;
    const F_SETFD: u64 = 2;
    const F_GETFL: u64 = 3;
    const F_SETFL: u64 = 4;
    const F_DUPFD_CLOEXEC: u64 = 1030;
    if command == F_DUPFD || command == F_DUPFD_CLOEXEC {
        return dup(fd, arg);
    }
    let on_terminal = match command {
        F_GETFL => Ok(O_RDWR as i64),
        F_GETFD | F_SETFD | F_SETFL => Ok(0),
        _ => Err(EINVAL),
    };
    with_file(fd, on_terminal, |file| match command {
        F_GETFD | F_SETFD => Ok(0),
        F_GETFL => Ok(file.flags as i64),
        F_SETFL => {
            file.flags = (file.flags & !O_APPEND) | (arg & O_APPEND);
            Ok(0)
        }
        _ => Err(EINVAL),
    })
}

// FILE INFORMATION

const S_IFIFO: u32 = 0o010000;
const S_IFCHR: u32 = 0o020000;
const S_IFDIR: u32 = 0o040000;
const S_IFREG: u32 = 0o100000;

pub fn fstat(fd: u64, stat: u64) -> SysResult<i64> {
    let (mode, size) = fd_mode_and_size(fd)?;
    write_stat(stat, mode, size)
}

/// The `st_mode` and size of what `fd` is open on.
fn fd_mode_and_size(fd: u64) -> SysResult<(u32, u64)> {
    if matches!(target(fd)?, Target::PipeRead(_) | Target::PipeWrite(_)) {
        return Ok((S_IFIFO | 0o600, 0));
    }
    with_file(fd, Ok((S_IFCHR | 0o620, 0)), |file| {
        let size = match &file.file {
            Some(contents) => contents.size().map_err(errno)?,
            None => 0,
        };
        Ok((stat_mode(file.kind, file.read_only), size))
    })
}

/// The `st_mode` and size of `path` (from `dirfd`), or of `dirfd` itself for an empty path
/// with AT_EMPTY_PATH.
fn mode_and_size_at(dirfd: u64, path: u64, flags: u64) -> SysResult<(u32, u64)> {
    let raw = user::path(path)?;
    if raw.is_empty() && flags & AT_EMPTY_PATH != 0 {
        return fd_mode_and_size(dirfd);
    }
    let info = fs::stat(&path_at(dirfd, raw)?).map_err(errno)?;
    Ok((stat_mode(info.kind, !info.writable), info.size))
}

/// The Linux `st_mode`: the kind of file and who may read and write it.
fn stat_mode(kind: fs::Kind, read_only: bool) -> u32 {
    match kind {
        fs::Kind::Dir => S_IFDIR | 0o755,
        fs::Kind::Device => S_IFCHR | 0o666,
        fs::Kind::File if read_only => S_IFREG | 0o444,
        fs::Kind::File => S_IFREG | 0o644,
    }
}

/// `stat`, `lstat` and `newfstatat` (there are no links, so they are the same).
pub fn stat_at(dirfd: u64, path: u64, stat: u64, flags: u64) -> SysResult<i64> {
    let (mode, size) = mode_and_size_at(dirfd, path, flags)?;
    write_stat(stat, mode, size)
}

/// `statx(dirfd, path, flags, mask, buffer)`: the newer `stat`, which Rust's standard library
/// tries first. Fills a `struct statx` (256 bytes) with what `stat` gives; `stx_mask` says
/// which fields those are, so a program asking for the times learns there are none.
pub fn statx(dirfd: u64, path: u64, flags: u64, buffer: u64) -> SysResult<i64> {
    const STATX_BASIC: u32 = 0x71f; // type, mode, nlink, uid, gid, ino, size, blocks
    let (mode, size) = mode_and_size_at(dirfd, path, flags)?;
    let mut st = [0u8; 256];
    st[0..4].copy_from_slice(&STATX_BASIC.to_le_bytes()); // stx_mask
    st[4..8].copy_from_slice(&512u32.to_le_bytes()); // stx_blksize
    st[16..20].copy_from_slice(&1u32.to_le_bytes()); // stx_nlink
    st[28..30].copy_from_slice(&(mode as u16).to_le_bytes()); // stx_mode
    st[32..40].copy_from_slice(&1u64.to_le_bytes()); // stx_ino
    st[40..48].copy_from_slice(&size.to_le_bytes()); // stx_size
    st[48..56].copy_from_slice(&size.div_ceil(512).to_le_bytes()); // stx_blocks
    user::bytes_mut(buffer, 256)?.copy_from_slice(&st);
    Ok(0)
}

/// `statfs(path, buffer)`: the file system `path` is on, as `df` shows it.
pub fn statfs(path: u64, buffer: u64) -> SysResult<i64> {
    let path = path_at(AT_FDCWD, user::path(path)?)?;
    fs::stat(&path).map_err(errno)?;
    write_statfs(&path, buffer)
}

/// `fstatfs(fd, buffer)`: the same for an open file. The terminal and pipes are on no disk.
pub fn fstatfs(fd: u64, buffer: u64) -> SysResult<i64> {
    let path = with_file::<_, i64>(fd, Ok(String::from("/dev")), |file| Ok(file.path.clone()))?;
    write_statfs(&path, buffer)
}

/// Fill a Linux x86_64 `struct statfs` (120 bytes) for the file system that holds `path`.
/// `f_type` is the number Linux uses for that kind; VenusFS has its own ("VENU").
fn write_statfs(path: &str, addr: u64) -> SysResult<i64> {
    const ST_RDONLY: u64 = 1;
    let kind = crate::fs::vfs::kind_of(path).unwrap_or("");
    // (type, block size, blocks, free blocks, read-only)
    let (magic, block, total, free, read_only): (u64, u64, u64, u64, bool) = match kind {
        "venusfs" => {
            let (total, free) = crate::fs::venusfs::space().unwrap_or((0, 0));
            (0x5645_4e55, 512, total, free, false)
        }
        // Files in /tmp live in memory: its size is the free memory.
        "tmpfs" => {
            let free = crate::memory::frames::remaining_frames();
            let total = crate::memory::frames::total_frames();
            (0x0102_1994, 4096, total, free, false)
        }
        "iso9660" => (0x9660, 2048, 0, 0, true),
        "procfs" => (0x9fa0, 4096, 0, 0, true),
        _ => (0x1373, 4096, 0, 0, false), // devfs
    };
    let mut st = [0u8; 120];
    st[0..8].copy_from_slice(&magic.to_le_bytes()); // f_type
    st[8..16].copy_from_slice(&block.to_le_bytes()); // f_bsize
    st[16..24].copy_from_slice(&total.to_le_bytes()); // f_blocks
    st[24..32].copy_from_slice(&free.to_le_bytes()); // f_bfree
    st[32..40].copy_from_slice(&free.to_le_bytes()); // f_bavail
    st[64..72].copy_from_slice(&255u64.to_le_bytes()); // f_namelen
    st[72..80].copy_from_slice(&block.to_le_bytes()); // f_frsize
    let flags = if read_only { ST_RDONLY } else { 0 };
    st[80..88].copy_from_slice(&flags.to_le_bytes()); // f_flags
    user::bytes_mut(addr, 120)?.copy_from_slice(&st);
    Ok(0)
}

/// `chmod`, `chown`, `utimensat` and their kin on a path: VenusOS keeps no owners,
/// permissions or times, so there is nothing to change; the file only has to exist. Programs
/// that copy or unpack files call these after writing and stop if they fail.
pub fn keep_nothing_at(dirfd: u64, path: u64) -> SysResult<i64> {
    let raw = user::path(path)?;
    fs::stat(&path_at(dirfd, raw)?).map_err(errno)?;
    Ok(0)
}

/// The same for an open fd (`fchmod`, `fchown`): it only has to be open.
pub fn keep_nothing_fd(fd: u64) -> SysResult<i64> {
    target(fd)?;
    Ok(0)
}

/// `utimensat(dirfd, path, times, flags)`: with no path it is `futimens` on `dirfd`.
pub fn utimensat(dirfd: u64, path: u64) -> SysResult<i64> {
    if path == 0 {
        keep_nothing_fd(dirfd)
    } else {
        keep_nothing_at(dirfd, path)
    }
}

/// Fill a Linux x86_64 `struct stat` (144 bytes). Only the fields that mean something here
/// are set; the times are 0.
fn write_stat(addr: u64, mode: u32, size: u64) -> SysResult<i64> {
    let mut st = [0u8; 144];
    st[8..16].copy_from_slice(&1u64.to_le_bytes()); // st_ino
    st[16..24].copy_from_slice(&1u64.to_le_bytes()); // st_nlink
    st[24..28].copy_from_slice(&mode.to_le_bytes()); // st_mode
    st[48..56].copy_from_slice(&size.to_le_bytes()); // st_size
    st[56..64].copy_from_slice(&512u64.to_le_bytes()); // st_blksize
    st[64..72].copy_from_slice(&size.div_ceil(512).to_le_bytes()); // st_blocks
    user::bytes_mut(addr, 144)?.copy_from_slice(&st);
    Ok(0)
}

/// `access(path, mode)` and `faccessat(dirfd, path, mode)`: does the file exist, and may it
/// be written? There are no users or permissions, so only read-only places (a CD, `/proc`) are
/// ever refused.
pub fn access_at(dirfd: u64, path: u64, mode: u64) -> SysResult<i64> {
    let path = path_at(dirfd, user::path(path)?)?;
    let info = fs::stat(&path).map_err(errno)?;
    if mode & W_OK != 0 && !info.writable {
        return Err(EROFS);
    }
    Ok(0)
}

/// `ftruncate(fd, length)`: cut an open file to `length` bytes, or add zeros up to it.
pub fn ftruncate(fd: u64, length: u64) -> SysResult<i64> {
    with_file(fd, Err(EINVAL), |file| {
        if !file.writable() {
            return Err(EINVAL);
        }
        let contents = file.file.as_ref().ok_or(EISDIR)?;
        contents.set_length(length).map_err(errno)?;
        Ok(0)
    })
}

/// `truncate(path, length)`: the same for a file by name.
pub fn truncate(path: u64, length: u64) -> SysResult<i64> {
    let path = path_at(AT_FDCWD, user::path(path)?)?;
    if fs::is_dir(&path) {
        return Err(EISDIR);
    }
    fs::open(&path)
        .and_then(|file| file.set_length(length))
        .map_err(errno)?;
    Ok(0)
}

// FOLDERS

/// `getdents64(fd, buffer, size)`: the next names of an open folder, as `struct linux_dirent64`
/// records, as many as fit; 0 at the end. `readdir` calls it and hands out one name at a time.
///
/// One record: inode number (8 bytes), position of the next record (8), length of this record
/// (2), type (1: 4 folder, 8 file), then the name ending in a 0 byte, padded to a multiple of 8.
pub fn getdents64(fd: u64, buffer: u64, size: u64) -> SysResult<i64> {
    const DT_DIR: u8 = 4;
    const DT_REG: u8 = 8;
    const HEADER: usize = 19;
    let mut out: Vec<u8> = Vec::new();
    with_file(fd, Err(ENOTDIR), |file| {
        let names = file.names.as_ref().ok_or(ENOTDIR)?;
        while let Some((name, is_dir)) = names.get(file.pos) {
            let record_len = (HEADER + name.len() + 1).next_multiple_of(8);
            if out.len() + record_len > size as usize {
                break;
            }
            let number = file.pos as u64 + 1;
            let mut record = vec![0u8; record_len];
            record[0..8].copy_from_slice(&number.to_le_bytes());
            record[8..16].copy_from_slice(&(number as i64).to_le_bytes());
            record[16..18].copy_from_slice(&(record_len as u16).to_le_bytes());
            record[18] = if *is_dir { DT_DIR } else { DT_REG };
            record[HEADER..HEADER + name.len()].copy_from_slice(name.as_bytes());
            out.extend_from_slice(&record);
            file.pos += 1;
        }
        if out.is_empty() && file.pos < names.len() {
            return Err(EINVAL); // the buffer cannot hold even one name
        }
        Ok(())
    })?;
    user::bytes_mut(buffer, out.len() as u64)?.copy_from_slice(&out);
    Ok(out.len() as i64)
}

/// `mkdir(path, mode)` and `mkdirat(dirfd, path, mode)`.
pub fn mkdir_at(dirfd: u64, path: u64) -> SysResult<i64> {
    let path = path_at(dirfd, user::path(path)?)?;
    fs::make_dir(&path).map_err(errno)?;
    Ok(0)
}

/// `rmdir(path)`: remove an empty folder.
pub fn rmdir(path: u64) -> SysResult<i64> {
    let path = path_at(AT_FDCWD, user::path(path)?)?;
    fs::remove_dir(&path).map_err(errno)?;
    Ok(0)
}

/// `chdir(path)`: change the current folder.
pub fn chdir(path: u64) -> SysResult<i64> {
    let path = path_at(AT_FDCWD, user::path(path)?)?;
    if !fs::is_dir(&path) {
        return Err(errno(table::not_a_folder(&path)));
    }
    table::set_cwd(path);
    Ok(0)
}

/// `fchdir(fd)`: change the current folder to an open folder.
pub fn fchdir(fd: u64) -> SysResult<i64> {
    let path = with_file(fd, Err(ENOTDIR), |file| match file.names {
        Some(_) => Ok(file.path.clone()),
        None => Err(ENOTDIR),
    })?;
    table::set_cwd(path);
    Ok(0)
}

/// `getcwd(buffer, size)`: the current folder, ending in a 0 byte. The system call returns its
/// length with the 0 (the C function returns the buffer).
pub fn getcwd(buffer: u64, size: u64) -> SysResult<i64> {
    let cwd = table::cwd();
    let len = cwd.len() as u64 + 1;
    if size < len {
        return Err(ERANGE);
    }
    let out = user::bytes_mut(buffer, len)?;
    out[..cwd.len()].copy_from_slice(cwd.as_bytes());
    out[cwd.len()] = 0;
    Ok(len as i64)
}

// NAMES

/// `unlink(path)` and `unlinkat(dirfd, path, flags)`; with AT_REMOVEDIR, `unlinkat` removes a
/// folder instead.
pub fn unlink_at(dirfd: u64, path: u64, flags: u64) -> SysResult<i64> {
    let path = path_at(dirfd, user::path(path)?)?;
    if flags & AT_REMOVEDIR != 0 {
        fs::remove_dir(&path).map_err(errno)?;
    } else if fs::is_dir(&path) {
        return Err(EISDIR);
    } else {
        fs::delete_file(&path).map_err(errno)?;
    }
    Ok(0)
}

pub fn rename(from: u64, to: u64) -> SysResult<i64> {
    let from = path_at(AT_FDCWD, user::path(from)?)?;
    let to = path_at(AT_FDCWD, user::path(to)?)?;
    fs::rename(&from, &to).map_err(errno)?;
    Ok(0)
}

/// The full path for a path given to a system call. A relative path starts at the current
/// folder (`AT_FDCWD`) or, for the `...at` calls, at the open folder `dirfd`.
pub fn path_at(dirfd: u64, path: String) -> SysResult<String> {
    if path.is_empty() {
        return Err(ENOENT);
    }
    let base = if path.starts_with('/') {
        String::new()
    } else if dirfd == AT_FDCWD {
        table::cwd()
    } else {
        with_file(dirfd, Err(ENOTDIR), |file| match file.names {
            Some(_) => Ok(file.path.clone()),
            None => Err(ENOTDIR),
        })?
    };
    Ok(fs::normalize(&format!("{}/{}", base, path)))
}

/// A file system error as a Linux error number.
pub(super) fn errno(err: fs::Error) -> i64 {
    use fs::Error;
    match err {
        Error::NotFound => ENOENT,
        Error::NotADirectory => ENOTDIR,
        Error::IsADirectory => EISDIR,
        Error::AlreadyExists => EEXIST,
        Error::NotEmpty => ENOTEMPTY,
        Error::ReadOnly => EROFS,
        Error::NoSpace | Error::TooManyFiles => ENOSPC,
        Error::NameTooLong => ENAMETOOLONG,
        Error::NoDevice => ENODEV,
        Error::CrossDevice => EXDEV,
        Error::NotFormatted | Error::Io => EIO,
    }
}

impl From<FileError> for i64 {
    fn from(err: FileError) -> Self {
        match err {
            FileError::BadFd => EBADF,
            FileError::TooManyOpen => EMFILE,
            FileError::Fs(err) => errno(err),
        }
    }
}
