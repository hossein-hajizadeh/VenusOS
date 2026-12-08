//! File system calls. Paths are the same as in the shell: one tree, with the disk at `/`, the
//! CDs at `/media/cdromN` (`/media/cdrom` is the first), and `/tmp`, `/dev`, `/proc`.

use super::raw;

const SYSCALL_FS_WRITE: u64 = 10;
const SYSCALL_FS_READ: u64 = 11;
const SYSCALL_FS_DELETE: u64 = 12;
const SYSCALL_FS_LIST: u64 = 13;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    NotFound,
    ReadOnly,
    BufferTooSmall,
    NotFormatted,
    DiskFull,
    Other(i64),
}

pub type Result<T> = core::result::Result<T, Error>;

/// Create or replace a file.
pub fn write(path: &str, data: &[u8]) -> Result<usize> {
    call(
        SYSCALL_FS_WRITE,
        path,
        data.as_ptr() as u64,
        data.len() as u64,
    )
}

/// Read a whole file into `buffer`; returns its length.
pub fn read(path: &str, buffer: &mut [u8]) -> Result<usize> {
    call(
        SYSCALL_FS_READ,
        path,
        buffer.as_mut_ptr() as u64,
        buffer.len() as u64,
    )
}

pub fn delete(path: &str) -> Result<()> {
    call(SYSCALL_FS_DELETE, path, 0, 0).map(|_| ())
}

/// List a folder into `buffer`: one line per entry, folders end with `/`.
pub fn list<'a>(path: &str, buffer: &'a mut [u8]) -> Result<&'a str> {
    let len = call(
        SYSCALL_FS_LIST,
        path,
        buffer.as_mut_ptr() as u64,
        buffer.len() as u64,
    )?;
    Ok(core::str::from_utf8(&buffer[..len]).unwrap_or(""))
}

fn call(number: u64, path: &str, ptr: u64, len: u64) -> Result<usize> {
    let ret = raw::invoke(
        number,
        path.as_ptr() as u64,
        path.len() as u64,
        ptr,
        len,
        0,
        0,
    );
    if ret >= 0 {
        return Ok(ret as usize);
    }
    Err(match ret {
        -2 => Error::NotFound,
        -30 => Error::ReadOnly,
        -75 => Error::BufferTooSmall,
        -6 => Error::NotFormatted,
        -27 => Error::DiskFull,
        other => Error::Other(other),
    })
}
