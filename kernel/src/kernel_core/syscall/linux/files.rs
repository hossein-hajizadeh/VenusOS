//! Files for C programs: file descriptors, files, folders and the current folder.
//!
//! A program refers to an open file by a small number, the file descriptor. Each process has a
//! table of them, emptied when it ends. 0, 1 and 2 start as the terminal (keyboard in, screen
//! out; see `terminal.rs`). A file the program opens gets the lowest free number. `dup` makes a
//! second number for the same open file, which is how a program sends its output to a file:
//! `dup2(fd, 1)` and `printf` then writes into the file.
//!
//! An open file keeps where it is (an `fs::File`) and the position of the next byte. `read`
//! and `write` go straight to the disk or the CD and touch only the sectors involved; nothing is
//! kept in memory, so a write is on the disk when the call returns.
//!
//! An open folder is a list of names, which `getdents64` hands out (`readdir` in C).
//!
//! A descriptor can also be one end of a pipe (`kernel_core::pipe`), made by `pipe` or given
//! by the shell. The shell starts a program with a file or a pipe as its fd 0, 1 or 2 instead
//! of the terminal (`>`, `<`, `|`, see `prepare_stdio`); the program does not notice, it reads
//! and writes as always.
//!
//! Paths are the one tree of `fs` (the disk at `/`, the CDs at `/media/cdromN`, `/dev`,
//! `/proc`, `/tmp`). A path without a leading `/` starts at the process's current folder, which
//! at first is the folder the shell was in when it started the program. Opening `/dev/tty` gives
//! the terminal, the same as fd 0, 1 and 2.

use alloc::{format, string::String, vec, vec::Vec};

use crate::{
    fs,
    kernel_core::{
        pipe::{self, PipeId},
        process,
    },
    libs::utils::IrqMutex,
    trace_info,
};

use super::{
    terminal,
    user::{self, SysResult},
    EBADF, EEXIST, EINVAL, EIO, EISDIR, EMFILE, ENAMETOOLONG, ENODEV, ENOENT, ENOSPC, ENOTDIR,
    ENOTEMPTY, ERANGE, EROFS, ESPIPE, EXDEV,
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
const O_DIRECTORY: u64 = 0o200000;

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

/// How many files one process may have open at once.
const MAX_FILES: usize = 16;
/// How many file descriptors one process has (`RLIMIT_NOFILE`): room for the terminal's three
/// and one for each open file.
pub const MAX_FDS: u64 = 3 + MAX_FILES as u64;

/// What a file descriptor stands for.
#[derive(Clone, Copy)]
enum Target {
    Terminal,
    /// An open file, by its slot in `ProcessFiles::files`.
    File(usize),
    /// The end of a pipe that is read, or the end that is written.
    PipeRead(PipeId),
    PipeWrite(PipeId),
}

/// What a new program gets as its fd 0, 1 or 2 (`prepare_stdio`).
#[derive(Clone)]
pub enum Stdio {
    Terminal,
    /// Not open: the program starts without this fd.
    Closed,
    /// A file, opened with these `open` flags (`Stdio::read_file`, `Stdio::append_file`).
    File(String, u64),
    PipeRead(PipeId),
    PipeWrite(PipeId),
}

impl Stdio {
    /// A file to read from (`program < file`).
    pub fn read_file(path: &str) -> Self {
        Stdio::File(String::from(path), O_RDONLY)
    }

    /// A file to write at the end of, made if needed (`program >> file`; for `>` the shell
    /// empties it first). Appending means a program and the programs it starts all add to the
    /// end, in the order they write.
    pub fn append_file(path: &str) -> Self {
        Stdio::File(String::from(path), O_WRONLY | O_CREAT | O_APPEND)
    }
}

struct OpenFile {
    path: String,
    /// The file to read and write; `None` for a folder.
    file: Option<fs::File>,
    /// The next byte to read or write; for a folder, the next name.
    pos: usize,
    /// The `open` flags (access mode and O_APPEND), for `fcntl(F_GETFL)`.
    flags: u64,
    /// What it is (file, folder or device) and if it may be changed, for `fstat`.
    kind: fs::Kind,
    read_only: bool,
    /// A folder: its names, each with true for a sub-folder.
    names: Option<Vec<(String, bool)>>,
}

impl OpenFile {
    fn readable(&self) -> bool {
        self.flags & O_ACCMODE != O_WRONLY
    }

    fn writable(&self) -> bool {
        self.flags & O_ACCMODE != O_RDONLY
    }
}

/// The file descriptors and open files of one process.
struct ProcessFiles {
    pid: u16,
    fds: [Option<Target>; MAX_FDS as usize],
    files: [Option<OpenFile>; MAX_FILES],
    /// How many file descriptors point at each open file (`dup` makes more than one). The
    /// count stays here while the file itself is taken out to be worked on.
    users: [u8; MAX_FILES],
    /// The current folder, always absolute.
    cwd: String,
}

static TABLES: IrqMutex<Vec<ProcessFiles>> = IrqMutex::new(Vec::new());

/// Forget the open files of a process that ended. The data is already on the disk; the pipes
/// it used have one reader or writer fewer.
pub fn release_process(pid: u16) {
    let mut tables = TABLES.lock();
    if let Some(index) = tables.iter().position(|table| table.pid == pid) {
        let mut table = tables.remove(index);
        for fd in 0..table.fds.len() {
            let _ = close_in(&mut table, fd as u64);
        }
    }
}

/// Give process `pid`, before it starts, its fd 0, 1 and 2 and its current folder `cwd`.
/// Without this a program starts with the terminal as all three.
pub fn prepare_stdio(pid: u16, cwd: &str, stdio: [Stdio; 3]) -> SysResult<()> {
    let mut table = ProcessFiles {
        pid,
        fds: [None; MAX_FDS as usize],
        files: [const { None }; MAX_FILES],
        users: [0; MAX_FILES],
        cwd: String::from(cwd),
    };
    for (fd, what) in stdio.into_iter().enumerate() {
        let target = match what {
            Stdio::Terminal => Target::Terminal,
            Stdio::Closed => continue,
            Stdio::PipeRead(id) => Target::PipeRead(id),
            Stdio::PipeWrite(id) => Target::PipeWrite(id),
            Stdio::File(path, flags) => {
                let file = match open_file(path, flags) {
                    Ok(file) => file,
                    Err(err) => {
                        release_table(table);
                        return Err(err);
                    }
                };
                let slot = table.files.iter().position(Option::is_none).ok_or(EMFILE)?;
                table.files[slot] = Some(file);
                Target::File(slot)
            }
        };
        point_at(&mut table, fd, target);
    }
    let mut tables = TABLES.lock();
    tables.retain(|old| old.pid != pid);
    tables.push(table);
    Ok(())
}

fn release_table(mut table: ProcessFiles) {
    for fd in 0..table.fds.len() {
        let _ = close_in(&mut table, fd as u64);
    }
}

/// What a program the current process starts gets as its fd 0, 1 and 2: `fds[i]` is the
/// caller's fd that becomes the program's fd i, or `None` for none (it starts closed). The
/// program gets the same terminal and pipes. A file is opened again by its path, so it does
/// not share the caller's position in it (with O_APPEND both add to the end anyway).
/// `[Some(0), Some(1), Some(2)]` passes on the caller's own.
pub fn stdio_of(fds: [Option<u64>; 3]) -> SysResult<[Stdio; 3]> {
    with_table(|table| {
        let mut out = [Stdio::Closed, Stdio::Closed, Stdio::Closed];
        for (stdio, fd) in out.iter_mut().zip(fds) {
            let Some(fd) = fd else {
                continue;
            };
            *stdio = match table.fds.get(fd as usize).copied().flatten() {
                // The caller's own fd 0, 1 or 2, closed: it stays closed.
                None if fd < 3 => Stdio::Closed,
                None => return Err(EBADF),
                Some(Target::Terminal) => Stdio::Terminal,
                Some(Target::PipeRead(id)) => Stdio::PipeRead(id),
                Some(Target::PipeWrite(id)) => Stdio::PipeWrite(id),
                Some(Target::File(slot)) => {
                    let file = table.files[slot].as_ref().ok_or(EBADF)?;
                    Stdio::File(file.path.clone(), file.flags)
                }
            };
        }
        Ok(out)
    })
}

/// Run `f` on the current process's table, making one if needed. Never call the file system
/// or wait for the keyboard inside `f`: the lock keeps interrupts off.
fn with_table<R>(f: impl FnOnce(&mut ProcessFiles) -> R) -> R {
    let pid = process::get_current_pid().unwrap_or(0);
    if !TABLES.lock().iter().any(|table| table.pid == pid) {
        // The first call of this process: it starts in the folder it was started from.
        let cwd = process::details(pid)
            .map(|(_, cwd)| cwd)
            .unwrap_or_else(|| String::from("/"));
        let mut fds = [None; MAX_FDS as usize];
        fds[..3].fill(Some(Target::Terminal));
        TABLES.lock().push(ProcessFiles {
            pid,
            fds,
            files: [const { None }; MAX_FILES],
            users: [0; MAX_FILES],
            cwd,
        });
    }
    let mut tables = TABLES.lock();
    let index = tables
        .iter()
        .position(|table| table.pid == pid)
        .expect("table just made");
    f(&mut tables[index])
}

fn target(fd: u64) -> SysResult<Target> {
    with_table(|table| table.fds.get(fd as usize).copied().flatten()).ok_or(EBADF)
}

/// True if `fd` is the terminal (`ioctl` only works there).
pub fn is_terminal(fd: u64) -> SysResult<bool> {
    Ok(matches!(target(fd)?, Target::Terminal))
}

/// Run `f` on the open file behind `fd`, or return `on_terminal` if `fd` is the terminal.
///
/// The file is taken out of the table while `f` runs and put back after, so the lock is not
/// held while the disk is read or written (that can take a while). A process has one thread,
/// so nothing else uses the slot meanwhile.
fn with_file<R>(
    fd: u64,
    on_terminal: SysResult<R>,
    f: impl FnOnce(&mut OpenFile) -> SysResult<R>,
) -> SysResult<R> {
    let Target::File(slot) = target(fd)? else {
        return on_terminal;
    };
    let mut file = with_table(|table| table.files[slot].take()).ok_or(EBADF)?;
    let result = f(&mut file);
    with_table(|table| table.files[slot] = Some(file));
    result
}

// OPEN, CLOSE AND DUP

/// `open(path, flags)` and `openat(dirfd, path, flags)`.
pub fn open_at(dirfd: u64, path: u64, flags: u64) -> SysResult<i64> {
    let path = path_at(dirfd, user::path(path)?)?;
    if path == "/dev/tty" {
        return with_table(|table| {
            let fd = table.fds.iter().position(Option::is_none).ok_or(EMFILE)?;
            table.fds[fd] = Some(Target::Terminal);
            Ok(fd as i64)
        });
    }

    let file = open_file(path, flags)?;
    with_table(|table| {
        let fd = table.fds.iter().position(Option::is_none).ok_or(EMFILE)?;
        let slot = table
            .files
            .iter()
            .zip(table.users.iter())
            .position(|(file, users)| file.is_none() && *users == 0);
        let slot = slot.ok_or(EMFILE)?;
        trace_info!("[LINUX] open {} as fd {}", file.path, fd);
        table.files[slot] = Some(file);
        table.users[slot] = 1;
        table.fds[fd] = Some(Target::File(slot));
        Ok(fd as i64)
    })
}

/// Open the file or folder at absolute `path` with the `open` flags.
fn open_file(path: String, flags: u64) -> SysResult<OpenFile> {
    let writable = flags & O_ACCMODE != O_RDONLY;
    let mut names = None;
    let mut found = None;
    let mut kind = fs::Kind::Dir;
    let mut read_only = true;
    if fs::is_dir(&path) {
        if writable || flags & O_CREAT != 0 {
            return Err(EISDIR);
        }
        names = Some(folder_names(&path)?);
    } else {
        if flags & O_DIRECTORY != 0 {
            return Err(if fs::open(&path).is_ok() {
                ENOTDIR
            } else {
                ENOENT
            });
        }
        let file = match fs::open(&path) {
            Ok(file) if !file.writable() && (writable || flags & O_TRUNC != 0) => {
                return Err(EROFS)
            }
            Ok(_) if flags & O_CREAT != 0 && flags & O_EXCL != 0 => return Err(EEXIST),
            Ok(file) => file,
            Err(err) if is_not_found(&err) && flags & O_CREAT != 0 => {
                fs::write_file(&path, &[]).map_err(errno)?;
                fs::open(&path).map_err(errno)?
            }
            Err(err) => return Err(errno(err)),
        };
        if writable && flags & O_TRUNC != 0 {
            file.set_length(0).map_err(errno)?;
        }
        kind = file.kind();
        read_only = !file.writable();
        found = Some(file);
    }

    Ok(OpenFile {
        path,
        file: found,
        pos: 0,
        flags: flags & (O_ACCMODE | O_APPEND),
        kind,
        read_only,
        names,
    })
}

pub fn close(fd: u64) -> SysResult<i64> {
    with_table(|table| close_in(table, fd))
}

fn close_in(table: &mut ProcessFiles, fd: u64) -> SysResult<i64> {
    let entry = table.fds.get_mut(fd as usize).ok_or(EBADF)?;
    match entry.take().ok_or(EBADF)? {
        Target::Terminal => {}
        Target::PipeRead(id) => pipe::close(id, false),
        Target::PipeWrite(id) => pipe::close(id, true),
        Target::File(slot) => {
            table.users[slot] -= 1;
            if table.users[slot] == 0 {
                table.files[slot] = None;
            }
        }
    }
    Ok(0)
}

/// `dup(fd)` and `fcntl(fd, F_DUPFD, lowest)`: a second descriptor for the same open file, the
/// lowest free one from `lowest` up. Both share the position in the file.
pub fn dup(fd: u64, lowest: u64) -> SysResult<i64> {
    with_table(|table| {
        let target = table.fds.get(fd as usize).copied().flatten().ok_or(EBADF)?;
        let free = (lowest as usize..table.fds.len())
            .find(|&new| table.fds[new].is_none())
            .ok_or(EMFILE)?;
        point_at(table, free, target);
        Ok(free as i64)
    })
}

/// `dup2(old, new)` and `dup3(old, new, flags)`: make `new` stand for what `old` does, closing
/// what `new` stood for before. `dup2(file, 1)` sends the program's output to the file.
pub fn dup2(old: u64, new: u64, is_dup3: bool) -> SysResult<i64> {
    with_table(|table| {
        let target = table
            .fds
            .get(old as usize)
            .copied()
            .flatten()
            .ok_or(EBADF)?;
        if new >= MAX_FDS {
            return Err(EBADF);
        }
        if old == new {
            return if is_dup3 { Err(EINVAL) } else { Ok(new as i64) };
        }
        let _ = close_in(table, new);
        point_at(table, new as usize, target);
        Ok(new as i64)
    })
}

fn point_at(table: &mut ProcessFiles, fd: usize, target: Target) {
    match target {
        Target::Terminal => {}
        Target::File(slot) => table.users[slot] += 1,
        Target::PipeRead(id) => pipe::open(id, false),
        Target::PipeWrite(id) => pipe::open(id, true),
    }
    table.fds[fd] = Some(target);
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
    let (read_fd, write_fd) = with_table(|table| {
        let free: Vec<usize> = (0..table.fds.len())
            .filter(|&fd| table.fds[fd].is_none())
            .take(2)
            .collect();
        let [read_fd, write_fd] = free[..] else {
            return Err(EMFILE);
        };
        let id = pipe::create(pipe::PIPE_CAPACITY);
        point_at(table, read_fd, Target::PipeRead(id));
        point_at(table, write_fd, Target::PipeWrite(id));
        Ok((read_fd as i32, write_fd as i32))
    })?;
    out[..4].copy_from_slice(&read_fd.to_le_bytes());
    out[4..].copy_from_slice(&write_fd.to_le_bytes());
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
        if file.flags & O_APPEND != 0 {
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
    let path = with_file(fd, Ok(String::from("/dev")), |file| Ok(file.path.clone()))?;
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
            let free = crate::kernel_core::memory::frames::remaining_frames();
            let total = crate::kernel_core::memory::frames::total_frames();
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

/// The names in a folder, `.` and `..` first as on Linux.
fn folder_names(path: &str) -> SysResult<Vec<(String, bool)>> {
    let mut names = vec![(String::from("."), true), (String::from(".."), true)];
    let entries = fs::list_dir(path).map_err(errno)?;
    names.extend(entries.into_iter().map(|e| (e.name, e.is_dir)));
    Ok(names)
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
        return Err(if fs::open(&path).is_ok() {
            ENOTDIR
        } else {
            ENOENT
        });
    }
    with_table(|table| table.cwd = path);
    Ok(0)
}

/// `fchdir(fd)`: change the current folder to an open folder.
pub fn fchdir(fd: u64) -> SysResult<i64> {
    let path = with_file(fd, Err(ENOTDIR), |file| match file.names {
        Some(_) => Ok(file.path.clone()),
        None => Err(ENOTDIR),
    })?;
    with_table(|table| table.cwd = path);
    Ok(0)
}

/// The current folder of the calling process.
pub(super) fn cwd() -> String {
    with_table(|table| table.cwd.clone())
}

/// `getcwd(buffer, size)`: the current folder, ending in a 0 byte. The system call returns its
/// length with the 0 (the C function returns the buffer).
pub fn getcwd(buffer: u64, size: u64) -> SysResult<i64> {
    let cwd = with_table(|table| table.cwd.clone());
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
        with_table(|table| table.cwd.clone())
    } else {
        with_file(dirfd, Err(ENOTDIR), |file| match file.names {
            Some(_) => Ok(file.path.clone()),
            None => Err(ENOTDIR),
        })?
    };
    Ok(fs::normalize(&format!("{}/{}", base, path)))
}

fn is_not_found(err: &fs::Error) -> bool {
    *err == fs::Error::NotFound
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
