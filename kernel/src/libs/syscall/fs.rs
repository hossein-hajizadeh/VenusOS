use super::raw;

pub type Result<T> = core::result::Result<T, Error>;

const SYSCALL_FS_WRITE: u64 = 10;
const SYSCALL_FS_READ: u64 = 11;
const SYSCALL_FS_DELETE: u64 = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Unknown,
    InvalidNumber,
    ServiceUnavailable,
    InvalidPointer,
    InvalidString,
    BufferTooSmall,
    Io,
    NotFound,
    DirectoryFull,
    NameTooLong,
    NotInitialized,
}

pub fn write(name: &str, data: &[u8]) -> Result<usize> {
    translate(raw::invoke(
        SYSCALL_FS_WRITE,
        name.as_ptr() as u64,
        name.len() as u64,
        data.as_ptr() as u64,
        data.len() as u64,
        0,
        0,
    ))
    .map(|value| value as usize)
}

pub fn read(name: &str, buffer: &mut [u8]) -> Result<usize> {
    translate(raw::invoke(
        SYSCALL_FS_READ,
        name.as_ptr() as u64,
        name.len() as u64,
        buffer.as_mut_ptr() as u64,
        buffer.len() as u64,
        0,
        0,
    ))
    .map(|value| value as usize)
}

pub fn delete(name: &str) -> Result<()> {
    translate(raw::invoke(
        SYSCALL_FS_DELETE,
        name.as_ptr() as u64,
        name.len() as u64,
        0,
        0,
        0,
        0,
    ))
    .map(|_| ())
}

fn translate(raw_ret: i64) -> Result<u64> {
    if raw_ret < 0 {
        Err(Error::from_code(raw_ret))
    } else {
        Ok(raw_ret as u64)
    }
}

impl Error {
    fn from_code(code: i64) -> Self {
        match code {
            -38 => Self::InvalidNumber,
            -5 => Self::Io,
            -14 => Self::InvalidPointer,
            -22 => Self::InvalidString,
            -75 => Self::BufferTooSmall,
            -2 => Self::NotFound,
            -28 => Self::DirectoryFull,
            -36 => Self::NameTooLong,
            -6 => Self::NotInitialized,
            _ => Self::Unknown,
        }
    }
}
