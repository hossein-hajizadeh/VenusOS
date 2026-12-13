//! The file descriptors of each process.
//!
//! A program refers to an open file by a small number, the file descriptor. Each process has a
//! table of them, emptied when it ends. 0, 1 and 2 start as the terminal (keyboard in, screen
//! out). A file the program opens gets the lowest free number. `dup` makes a second number for
//! the same open file, which is how a program sends its output to a file: `dup2(fd, 1)` and
//! `printf` then writes into the file.
//!
//! A descriptor can also be one end of a pipe (`ipc::pipe`), made by `pipe` or given by the
//! shell. The shell starts a program with a file or a pipe as its fd 0, 1 or 2 instead of the
//! terminal (`>`, `<`, `|`, see [`prepare_stdio`]); the program does not notice, it reads and
//! writes as always.
//!
//! The table also keeps the process's current folder.
//!
//! What reading and writing a descriptor means to a program is up to the system calls (see
//! `syscall::linux::files`).

use alloc::{string::String, vec, vec::Vec};

use super::{details, get_current_pid};
use crate::{
    fs,
    ipc::pipe::{self, PipeId},
    sync::IrqMutex,
};

// How to open a file: the flags of `open`, with the numbers of the Linux <fcntl.h>.
pub const O_ACCMODE: u64 = 0o3;
pub const O_RDONLY: u64 = 0o0;
pub const O_WRONLY: u64 = 0o1;
pub const O_RDWR: u64 = 0o2;
pub const O_CREAT: u64 = 0o100;
pub const O_EXCL: u64 = 0o200;
pub const O_TRUNC: u64 = 0o1000;
pub const O_APPEND: u64 = 0o2000;
pub const O_DIRECTORY: u64 = 0o200000;

/// How many files one process may have open at once.
const MAX_FILES: usize = 16;
/// How many file descriptors one process has (`RLIMIT_NOFILE`): room for the terminal's three
/// and one for each open file.
pub const MAX_FDS: u64 = 3 + MAX_FILES as u64;

#[derive(Debug)]
pub enum FileError {
    /// The fd is not open, or not for this.
    BadFd,
    /// No free fd, or too many open files.
    TooManyOpen,
    Fs(fs::Error),
}

impl From<fs::Error> for FileError {
    fn from(err: fs::Error) -> Self {
        FileError::Fs(err)
    }
}

type Result<T> = core::result::Result<T, FileError>;

/// What a file descriptor stands for.
#[derive(Clone, Copy)]
pub enum Target {
    Terminal,
    /// An open file, by its slot in `ProcessFiles::files`.
    File(usize),
    /// The end of a pipe that is read, or the end that is written.
    PipeRead(PipeId),
    PipeWrite(PipeId),
}

/// What a new program gets as its fd 0, 1 or 2 ([`prepare_stdio`]).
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

pub struct OpenFile {
    pub path: String,
    /// The file to read and write; `None` for a folder.
    pub file: Option<fs::File>,
    /// The next byte to read or write; for a folder, the next name.
    pub pos: usize,
    /// The `open` flags (access mode and O_APPEND), for `fcntl(F_GETFL)`.
    pub flags: u64,
    /// What it is (file, folder or device) and if it may be changed, for `fstat`.
    pub kind: fs::Kind,
    pub read_only: bool,
    /// A folder: its names, each with true for a sub-folder.
    pub names: Option<Vec<(String, bool)>>,
}

impl OpenFile {
    pub fn readable(&self) -> bool {
        self.flags & O_ACCMODE != O_WRONLY
    }

    pub fn writable(&self) -> bool {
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

impl ProcessFiles {
    fn new(pid: u16, cwd: String) -> Self {
        Self {
            pid,
            fds: [None; MAX_FDS as usize],
            files: [const { None }; MAX_FILES],
            users: [0; MAX_FILES],
            cwd,
        }
    }

    fn target(&self, fd: u64) -> Result<Target> {
        self.fds
            .get(fd as usize)
            .copied()
            .flatten()
            .ok_or(FileError::BadFd)
    }

    /// The lowest free fd from `lowest` up.
    fn free_fd(&self, lowest: usize) -> Result<usize> {
        (lowest..self.fds.len())
            .find(|&fd| self.fds[fd].is_none())
            .ok_or(FileError::TooManyOpen)
    }

    /// Put `file` in a free slot. An fd has to point at it next.
    fn add_file(&mut self, file: OpenFile) -> Result<Target> {
        // A file taken out to be worked on leaves its slot empty, but still has users.
        let slot = (0..MAX_FILES)
            .find(|&slot| self.files[slot].is_none() && self.users[slot] == 0)
            .ok_or(FileError::TooManyOpen)?;
        self.files[slot] = Some(file);
        Ok(Target::File(slot))
    }

    fn point_at(&mut self, fd: usize, target: Target) {
        match target {
            Target::Terminal => {}
            Target::File(slot) => self.users[slot] += 1,
            Target::PipeRead(id) => pipe::open(id, false),
            Target::PipeWrite(id) => pipe::open(id, true),
        }
        self.fds[fd] = Some(target);
    }

    fn close(&mut self, fd: u64) -> Result<()> {
        let target = self.target(fd)?;
        self.fds[fd as usize] = None;
        match target {
            Target::Terminal => {}
            Target::PipeRead(id) => pipe::close(id, false),
            Target::PipeWrite(id) => pipe::close(id, true),
            Target::File(slot) => {
                self.users[slot] -= 1;
                if self.users[slot] == 0 {
                    self.files[slot] = None;
                }
            }
        }
        Ok(())
    }

    fn close_all(&mut self) {
        for fd in 0..MAX_FDS {
            let _ = self.close(fd);
        }
    }
}

static TABLES: IrqMutex<Vec<ProcessFiles>> = IrqMutex::new(Vec::new());

/// Run `f` on the current process's table, making one if needed. Never call the file system
/// or wait for the keyboard inside `f`: the lock keeps interrupts off.
fn with_table<R>(f: impl FnOnce(&mut ProcessFiles) -> R) -> R {
    let pid = get_current_pid().unwrap_or(0);
    if !TABLES.lock().iter().any(|table| table.pid == pid) {
        // The first call of this process: it starts in the folder it was started from.
        let cwd = details(pid)
            .map(|(_, cwd)| cwd)
            .unwrap_or_else(|| String::from("/"));
        let mut table = ProcessFiles::new(pid, cwd);
        table.fds[..3].fill(Some(Target::Terminal));
        TABLES.lock().push(table);
    }
    let mut tables = TABLES.lock();
    let index = tables
        .iter()
        .position(|table| table.pid == pid)
        .expect("table just made");
    f(&mut tables[index])
}

// START AND END OF A PROCESS

/// Give process `pid`, before it starts, its fd 0, 1 and 2 and its current folder `cwd`.
/// Without this a program starts with the terminal as all three.
pub(super) fn prepare_stdio(pid: u16, cwd: &str, stdio: [Stdio; 3]) -> Result<()> {
    let mut table = ProcessFiles::new(pid, String::from(cwd));
    for (fd, what) in stdio.into_iter().enumerate() {
        let target = match what {
            Stdio::Terminal => Target::Terminal,
            Stdio::Closed => continue,
            Stdio::PipeRead(id) => Target::PipeRead(id),
            Stdio::PipeWrite(id) => Target::PipeWrite(id),
            Stdio::File(path, flags) => {
                match open_file(path, flags).and_then(|file| table.add_file(file)) {
                    Ok(target) => target,
                    Err(err) => {
                        table.close_all();
                        return Err(err);
                    }
                }
            }
        };
        table.point_at(fd, target);
    }
    let mut tables = TABLES.lock();
    tables.retain(|old| old.pid != pid);
    tables.push(table);
    Ok(())
}

/// What a program the current process starts gets as its fd 0, 1 and 2: `fds[i]` is the
/// caller's fd that becomes the program's fd i, or `None` for none (it starts closed). The
/// program gets the same terminal and pipes. A file is opened again by its path, so it does
/// not share the caller's position in it (with O_APPEND both add to the end anyway).
/// `[Some(0), Some(1), Some(2)]` passes on the caller's own.
pub fn stdio_of(fds: [Option<u64>; 3]) -> Result<[Stdio; 3]> {
    with_table(|table| {
        let mut out = [Stdio::Closed, Stdio::Closed, Stdio::Closed];
        for (stdio, fd) in out.iter_mut().zip(fds) {
            let Some(fd) = fd else {
                continue;
            };
            *stdio = match table.target(fd) {
                // The caller's own fd 0, 1 or 2, closed: it stays closed.
                Err(_) if fd < 3 => Stdio::Closed,
                Err(err) => return Err(err),
                Ok(Target::Terminal) => Stdio::Terminal,
                Ok(Target::PipeRead(id)) => Stdio::PipeRead(id),
                Ok(Target::PipeWrite(id)) => Stdio::PipeWrite(id),
                Ok(Target::File(slot)) => {
                    let file = table.files[slot].as_ref().ok_or(FileError::BadFd)?;
                    Stdio::File(file.path.clone(), file.flags)
                }
            };
        }
        Ok(out)
    })
}

/// Forget the open files of a process that ended. The data is already on the disk; the pipes
/// it used have one reader or writer fewer.
pub(super) fn release_process(pid: u16) {
    let mut tables = TABLES.lock();
    if let Some(index) = tables.iter().position(|table| table.pid == pid) {
        tables.remove(index).close_all();
    }
}

// USING THE CURRENT PROCESS'S DESCRIPTORS

/// What `fd` stands for.
pub fn target(fd: u64) -> Result<Target> {
    with_table(|table| table.target(fd))
}

/// Run `f` on the open file behind `fd`, or return `otherwise` if `fd` is the terminal or a
/// pipe.
///
/// The file is taken out of the table while `f` runs and put back after, so the lock is not
/// held while the disk is read or written (that can take a while). A process has one thread,
/// so nothing else uses the slot meanwhile.
pub fn with_file<R, E: From<FileError>>(
    fd: u64,
    otherwise: core::result::Result<R, E>,
    f: impl FnOnce(&mut OpenFile) -> core::result::Result<R, E>,
) -> core::result::Result<R, E> {
    let Target::File(slot) = target(fd)? else {
        return otherwise;
    };
    let mut file = with_table(|table| table.files[slot].take()).ok_or(FileError::BadFd)?;
    let result = f(&mut file);
    with_table(|table| table.files[slot] = Some(file));
    result
}

/// Open the file or folder at absolute `path` with the `open` flags; returns its fd.
pub fn open(path: String, flags: u64) -> Result<u64> {
    let file = open_file(path, flags)?;
    with_table(|table| {
        let fd = table.free_fd(0)?;
        let target = table.add_file(file)?;
        table.point_at(fd, target);
        Ok(fd as u64)
    })
}

/// A new fd for the terminal (`/dev/tty`).
pub fn open_terminal() -> Result<u64> {
    with_table(|table| {
        let fd = table.free_fd(0)?;
        table.point_at(fd, Target::Terminal);
        Ok(fd as u64)
    })
}

/// A new pipe; returns the fd to read it from and the fd to write to it.
pub fn open_pipe() -> Result<(u64, u64)> {
    with_table(|table| {
        let read_fd = table.free_fd(0)?;
        let write_fd = table.free_fd(read_fd + 1)?;
        let id = pipe::create(pipe::PIPE_CAPACITY);
        table.point_at(read_fd, Target::PipeRead(id));
        table.point_at(write_fd, Target::PipeWrite(id));
        Ok((read_fd as u64, write_fd as u64))
    })
}

pub fn close(fd: u64) -> Result<()> {
    with_table(|table| table.close(fd))
}

/// A second fd for what `fd` stands for, the lowest free one from `lowest` up. Both share the
/// position in the file.
pub fn dup(fd: u64, lowest: u64) -> Result<u64> {
    with_table(|table| {
        let target = table.target(fd)?;
        let free = table.free_fd(lowest as usize)?;
        table.point_at(free, target);
        Ok(free as u64)
    })
}

/// Make `new` stand for what `old` does, closing what `new` stood for before.
pub fn dup_to(old: u64, new: u64) -> Result<()> {
    with_table(|table| {
        let target = table.target(old)?;
        if new >= MAX_FDS {
            return Err(FileError::BadFd);
        }
        if old != new {
            let _ = table.close(new);
            table.point_at(new as usize, target);
        }
        Ok(())
    })
}

/// The current folder of the calling process.
pub fn cwd() -> String {
    with_table(|table| table.cwd.clone())
}

/// Change it, to the absolute path of a folder.
pub fn set_cwd(path: String) {
    with_table(|table| table.cwd = path);
}

fn open_file(path: String, flags: u64) -> Result<OpenFile> {
    let writable = flags & O_ACCMODE != O_RDONLY;
    let mut names = None;
    let mut found = None;
    let mut kind = fs::Kind::Dir;
    let mut read_only = true;
    if fs::is_dir(&path) {
        if writable || flags & O_CREAT != 0 {
            return Err(fs::Error::IsADirectory.into());
        }
        names = Some(folder_names(&path)?);
    } else {
        if flags & O_DIRECTORY != 0 {
            return Err(not_a_folder(&path).into());
        }
        let file = match fs::open(&path) {
            Ok(file) if !file.writable() && (writable || flags & O_TRUNC != 0) => {
                return Err(fs::Error::ReadOnly.into())
            }
            Ok(_) if flags & O_CREAT != 0 && flags & O_EXCL != 0 => {
                return Err(fs::Error::AlreadyExists.into())
            }
            Ok(file) => file,
            Err(fs::Error::NotFound) if flags & O_CREAT != 0 => {
                fs::write_file(&path, &[])?;
                fs::open(&path)?
            }
            Err(err) => return Err(err.into()),
        };
        if writable && flags & O_TRUNC != 0 {
            file.set_length(0)?;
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

/// Why `path`, which is not a folder, cannot be used as one.
pub fn not_a_folder(path: &str) -> fs::Error {
    if fs::open(path).is_ok() {
        fs::Error::NotADirectory
    } else {
        fs::Error::NotFound
    }
}

/// The names in a folder, `.` and `..` first as on Linux.
fn folder_names(path: &str) -> Result<Vec<(String, bool)>> {
    let mut names = vec![(String::from("."), true), (String::from(".."), true)];
    let entries = fs::list_dir(path)?;
    names.extend(entries.into_iter().map(|e| (e.name, e.is_dir)));
    Ok(names)
}
