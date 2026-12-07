//! Files for C programs: `open`, `read`, `write`, `lseek`, `close`, `stat` and friends.
//!
//! A program refers to an open file by a small number, the file descriptor. 0, 1 and 2 are
//! the terminal (keyboard in, screen out). Files the program opens get 3, 4, ... from a table
//! kept per process, emptied when the process ends.
//!
//! VenusOS's file systems read and write whole files, not parts of them, so an open file is a
//! copy in memory: `open` reads the whole file, `read` and `lseek` work on the copy, and every
//! `write` changes the copy and saves the whole file at once. Nothing is lost if the program
//! crashes; the price is rewriting the file on each write, which is fine for small files (and
//! musl's stdio collects output and writes it in pieces of about 1 KiB).
//!
//! Paths work as in the shell: `/cdrom/...` is a CD (read-only), everything else the disk. A
//! path without a leading `/` is taken from `/`: there is no current directory yet.

use alloc::{format, string::String, vec::Vec};

use crate::{
    fs,
    kernel_core::process,
    libs::utils::IrqMutex,
    services::console,
    trace_info,
};

use super::{
    user::{self, SysResult},
    EBADF, EEXIST, EINVAL, EIO, EISDIR, EMFILE, ENAMETOOLONG, ENOENT, ENOSPC, EROFS, ESPIPE,
};

// open() flags (from the Linux <fcntl.h>).
const O_ACCMODE: u64 = 0o3;
const O_RDONLY: u64 = 0o0;
const O_WRONLY: u64 = 0o1;
const O_RDWR: u64 = 0o2;
const O_CREAT: u64 = 0o100;
const O_EXCL: u64 = 0o200;
const O_TRUNC: u64 = 0o1000;
const O_APPEND: u64 = 0o2000;

const SEEK_SET: u64 = 0;
const SEEK_CUR: u64 = 1;
const SEEK_END: u64 = 2;

/// `openat` and friends: a path relative to the current directory.
pub const AT_FDCWD: u64 = -100i64 as u64;
/// `fstatat`: with an empty path, describe the file `dirfd` itself.
pub const AT_EMPTY_PATH: u64 = 0x1000;

/// The terminal: 0 is the keyboard, 1 and 2 the screen.
const TERMINAL_FDS: u64 = 3;
/// How many files one process may have open at once.
const MAX_FILES: usize = 16;
/// The number of file descriptors, the terminal included (`RLIMIT_NOFILE`).
pub const MAX_FDS: u64 = TERMINAL_FDS + MAX_FILES as u64;

/// The longest line one `read` from the keyboard takes.
const LINE_MAX: usize = 256;

struct OpenFile {
    path: String,
    data: Vec<u8>,
    pos: usize,
    /// The `open` flags (access mode and O_APPEND), for `fcntl(F_GETFL)`.
    flags: u64,
    on_cd: bool,
}

impl OpenFile {
    fn readable(&self) -> bool {
        self.flags & O_ACCMODE != O_WRONLY
    }

    fn writable(&self) -> bool {
        self.flags & O_ACCMODE != O_RDONLY
    }
}

/// The open files of one process. Slot `i` is file descriptor `i + 3`.
struct ProcessFiles {
    pid: u16,
    files: [Option<OpenFile>; MAX_FILES],
    /// The rest of a keyboard line a `read` did not take yet.
    stdin: Vec<u8>,
}

static TABLES: IrqMutex<Vec<ProcessFiles>> = IrqMutex::new(Vec::new());

/// Forget the open files of a process that ended. The data is already on the disk.
pub fn release_process(pid: u16) {
    TABLES.lock().retain(|table| table.pid != pid);
}

/// Run `f` on the current process's table, making one if needed. Never call the file system
/// or wait for the keyboard inside `f`: the lock keeps interrupts off.
fn with_table<R>(f: impl FnOnce(&mut ProcessFiles) -> R) -> R {
    let pid = process::get_current_pid().unwrap_or(0);
    let mut tables = TABLES.lock();
    let index = match tables.iter().position(|table| table.pid == pid) {
        Some(index) => index,
        None => {
            tables.push(ProcessFiles {
                pid,
                files: [const { None }; MAX_FILES],
                stdin: Vec::new(),
            });
            tables.len() - 1
        }
    };
    f(&mut tables[index])
}

fn slot(fd: u64) -> SysResult<usize> {
    if fd < TERMINAL_FDS || fd >= TERMINAL_FDS + MAX_FILES as u64 {
        return Err(EBADF);
    }
    Ok((fd - TERMINAL_FDS) as usize)
}

/// Take an open file out of the table to work on it without holding the lock (reading the
/// disk can take a while); [`put_back`] returns it. A process has one thread, so nothing else
/// uses the slot meanwhile.
fn take(fd: u64) -> SysResult<OpenFile> {
    let index = slot(fd)?;
    with_table(|table| table.files[index].take()).ok_or(EBADF)
}

fn put_back(fd: u64, file: OpenFile) {
    if let Ok(index) = slot(fd) {
        with_table(|table| table.files[index] = Some(file));
    }
}

/// Run `f` on open file `fd`.
fn with_file<R>(fd: u64, f: impl FnOnce(&mut OpenFile) -> SysResult<R>) -> SysResult<R> {
    let mut file = take(fd)?;
    let result = f(&mut file);
    put_back(fd, file);
    result
}

// OPEN AND CLOSE

pub fn open(path: u64, flags: u64) -> SysResult<i64> {
    let path = absolute(user::path(path)?);
    let on_cd = fs::cdrom_path(&path).is_some();
    let writable = flags & O_ACCMODE != O_RDONLY;
    if on_cd && (writable || flags & (O_CREAT | O_TRUNC) != 0) {
        return Err(EROFS);
    }

    let mut data = match fs::read_file(&path) {
        Ok(_) if flags & O_CREAT != 0 && flags & O_EXCL != 0 => return Err(EEXIST),
        Ok(data) => data,
        Err(err) if is_not_found(&err) && flags & O_CREAT != 0 => {
            fs::write_file(&path, &[]).map_err(errno)?;
            Vec::new()
        }
        Err(err) if is_not_found(&err) && fs::is_dir(&path) => return Err(EISDIR),
        Err(err) => return Err(errno(err)),
    };
    if writable && flags & O_TRUNC != 0 && !data.is_empty() {
        data.clear();
        fs::write_file(&path, &data).map_err(errno)?;
    }

    let file = OpenFile {
        path,
        data,
        pos: 0,
        flags: flags & (O_ACCMODE | O_APPEND),
        on_cd,
    };
    let index = with_table(|table| {
        let index = table.files.iter().position(Option::is_none)?;
        trace_info!("[LINUX] open {} as fd {}", file.path, index as u64 + TERMINAL_FDS);
        table.files[index] = Some(file);
        Some(index)
    })
    .ok_or(EMFILE)?;
    Ok(index as i64 + TERMINAL_FDS as i64)
}

pub fn close(fd: u64) -> SysResult<i64> {
    if fd < TERMINAL_FDS {
        return Ok(0); // the terminal stays
    }
    take(fd)?;
    Ok(0)
}

// READ AND WRITE

/// Read into `out`; returns how many bytes. 0 means the end of the file.
pub fn read(fd: u64, out: &mut [u8]) -> SysResult<usize> {
    match fd {
        0 => Ok(read_keyboard(out)),
        1 | 2 => Err(EBADF),
        _ => with_file(fd, |file| {
            if !file.readable() {
                return Err(EBADF);
            }
            let start = file.pos.min(file.data.len());
            let n = out.len().min(file.data.len() - start);
            out[..n].copy_from_slice(&file.data[start..start + n]);
            file.pos = start + n;
            Ok(n)
        }),
    }
}

/// Write `data`; returns how many bytes.
pub fn write(fd: u64, data: &[u8]) -> SysResult<usize> {
    match fd {
        0..=2 => {
            write_screen(data);
            Ok(data.len())
        }
        _ => with_file(fd, |file| {
            if !file.writable() {
                return Err(EBADF);
            }
            if file.flags & O_APPEND != 0 {
                file.pos = file.data.len();
            }
            let end = file.pos + data.len();
            if end > file.data.len() {
                file.data.resize(end, 0); // a gap after an lseek past the end reads as zeros
            }
            file.data[file.pos..end].copy_from_slice(data);
            file.pos = end;
            fs::write_file(&file.path, &file.data).map_err(errno)?;
            Ok(data.len())
        }),
    }
}

/// One line from the keyboard, with its `\n`, as a terminal gives it. If `out` is shorter than
/// the line, the rest comes with the next read. Ctrl+C ends the program, as on Linux (exit
/// code 130 = 128 + SIGINT).
fn read_keyboard(out: &mut [u8]) -> usize {
    let mut pending = with_table(|table| core::mem::take(&mut table.stdin));
    if pending.is_empty() {
        let mut line = [0u8; LINE_MAX];
        let len = console::read_line_plain(&mut line);
        if len == 1 && line[0] == 0x03 {
            trace_info!("[LINUX] Ctrl+C: ending the program");
            process::process_exit(130);
        }
        pending.extend_from_slice(&line[..len]);
        pending.push(b'\n');
    }
    let n = out.len().min(pending.len());
    out[..n].copy_from_slice(&pending[..n]);
    pending.drain(..n);
    with_table(|table| table.stdin = pending);
    n
}

/// Write bytes to the screen. Text that is not valid UTF-8 is shown as U+FFFD.
fn write_screen(bytes: &[u8]) {
    for chunk in bytes.utf8_chunks() {
        console::write(chunk.valid());
        if !chunk.invalid().is_empty() {
            console::write("\u{FFFD}");
        }
    }
}

// POSITION AND FLAGS

pub fn lseek(fd: u64, offset: i64, whence: u64) -> SysResult<i64> {
    if fd < TERMINAL_FDS {
        return Err(ESPIPE); // a terminal has no position
    }
    with_file(fd, |file| {
        let base = match whence {
            SEEK_SET => 0,
            SEEK_CUR => file.pos as i64,
            SEEK_END => file.data.len() as i64,
            _ => return Err(EINVAL),
        };
        let pos = base.checked_add(offset).filter(|pos| *pos >= 0).ok_or(EINVAL)?;
        file.pos = pos as usize;
        Ok(pos)
    })
}

/// `fcntl`: only the file status flags (F_GETFL/F_SETFL, for O_APPEND) and the close-on-exec
/// flag, which means nothing here (there is no exec).
pub fn fcntl(fd: u64, command: u64, arg: u64) -> SysResult<i64> {
    const F_GETFD: u64 = 1;
    const F_SETFD: u64 = 2;
    const F_GETFL: u64 = 3;
    const F_SETFL: u64 = 4;
    if fd < TERMINAL_FDS {
        return match command {
            F_GETFL => Ok(O_RDWR as i64),
            F_GETFD | F_SETFD | F_SETFL => Ok(0),
            _ => Err(EINVAL),
        };
    }
    with_file(fd, |file| match command {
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

const S_IFCHR: u32 = 0o020000;
const S_IFDIR: u32 = 0o040000;
const S_IFREG: u32 = 0o100000;

pub fn fstat(fd: u64, stat: u64) -> SysResult<i64> {
    let (mode, size) = if fd < TERMINAL_FDS {
        (S_IFCHR | 0o620, 0)
    } else {
        with_file(fd, |file| {
            let mode = if file.on_cd { 0o444 } else { 0o644 };
            Ok((S_IFREG | mode, file.data.len() as u64))
        })?
    };
    write_stat(stat, mode, size)
}

/// `stat`, `lstat` and `newfstatat` (there are no links, so they are the same).
pub fn stat_at(dirfd: u64, path: u64, stat: u64, flags: u64) -> SysResult<i64> {
    let raw = user::path(path)?;
    if raw.is_empty() && flags & AT_EMPTY_PATH != 0 {
        return fstat(dirfd, stat);
    }
    let path = path_at(dirfd, raw)?;
    match fs::read_file(&path) {
        Ok(data) => {
            let mode = if fs::cdrom_path(&path).is_some() { 0o444 } else { 0o644 };
            write_stat(stat, S_IFREG | mode, data.len() as u64)
        }
        Err(err) if is_not_found(&err) && fs::is_dir(&path) => {
            write_stat(stat, S_IFDIR | 0o755, 0)
        }
        Err(err) => Err(errno(err)),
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

// NAMES

pub fn unlink_at(dirfd: u64, path: u64) -> SysResult<i64> {
    let path = path_at(dirfd, user::path(path)?)?;
    fs::delete_file(&path).map_err(errno)?;
    Ok(0)
}

pub fn rename(from: u64, to: u64) -> SysResult<i64> {
    let from = absolute(user::path(from)?);
    let to = absolute(user::path(to)?);
    fs::rename(&from, &to).map_err(errno)?;
    Ok(0)
}

/// A path for one of the `...at` calls. Only `AT_FDCWD` (or an absolute path) is understood:
/// there are no open folders to be relative to.
pub fn path_at(dirfd: u64, path: String) -> SysResult<String> {
    if dirfd != AT_FDCWD && !path.starts_with('/') {
        return Err(EBADF);
    }
    Ok(absolute(path))
}

/// `notes.txt` and `./notes.txt` -> `/notes.txt`.
fn absolute(path: String) -> String {
    if path.starts_with('/') {
        return path;
    }
    format!("/{}", path.trim_start_matches("./"))
}

fn is_not_found(err: &fs::Error) -> bool {
    use fs::{iso9660::IsoError, venusfs::FsError};
    matches!(
        err,
        fs::Error::Disk(FsError::NotFound | FsError::InvalidPath)
            | fs::Error::Cdrom(IsoError::NotFound)
    )
}

/// A file system error as a Linux error number.
fn errno(err: fs::Error) -> i64 {
    use fs::venusfs::FsError;
    if is_not_found(&err) {
        return ENOENT;
    }
    match err {
        fs::Error::ReadOnly => EROFS,
        fs::Error::Disk(FsError::NameTooLong) => ENAMETOOLONG,
        fs::Error::Disk(FsError::DirectoryFull | FsError::DiskFull) => ENOSPC,
        fs::Error::Disk(FsError::AlreadyExists) => EEXIST,
        _ => EIO,
    }
}
