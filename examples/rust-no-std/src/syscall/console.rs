use super::raw;

pub type Result<T> = core::result::Result<T, Error>;

const SYSCALL_WRITE: u64 = 1;
const SYSCALL_WRITE_LINE: u64 = 2;
const SYSCALL_CLEAR: u64 = 3;
const SYSCALL_READ_LINE: u64 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Unknown,
    InvalidNumber,
    ServiceUnavailable,
    InvalidPointer,
    InvalidString,
}

pub fn write(text: &str) -> Result<usize> {
    call_with_str(SYSCALL_WRITE, text)
}

pub fn write_line(text: &str) -> Result<usize> {
    call_with_str(SYSCALL_WRITE_LINE, text)
}

pub fn clear() -> Result<()> {
    translate(raw::invoke(SYSCALL_CLEAR, 0, 0, 0, 0, 0, 0)).map(|_| ())
}

/// Wait for the user to type a line and press Enter. Returns the text, without the newline.
pub fn read_line(buffer: &mut [u8]) -> Result<&str> {
    let len = translate(raw::invoke(
        SYSCALL_READ_LINE,
        buffer.as_mut_ptr() as u64,
        buffer.len() as u64,
        0,
        0,
        0,
        0,
    ))? as usize;
    core::str::from_utf8(&buffer[..len]).map_err(|_| Error::InvalidString)
}

fn call_with_str(number: u64, text: &str) -> Result<usize> {
    translate(raw::invoke(
        number,
        text.as_ptr() as u64,
        text.len() as u64,
        0,
        0,
        0,
        0,
    ))
    .map(|value| value as usize)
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
            -5 => Self::ServiceUnavailable,
            -14 => Self::InvalidPointer,
            -22 => Self::InvalidString,
            _ => Self::Unknown,
        }
    }
}
