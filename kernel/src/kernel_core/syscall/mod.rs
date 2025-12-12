use alloc::vec::Vec;
use core::{slice, str};

use crate::{
    fs,
    services::console::{self, ConsoleClient},
};

/// Register snapshot for یک فراخوانی `int 0x80`.
/// قرارداد: `rax` شمارهٔ فراخوانی، `rbx` تا `r8` شش آرگومان متوالی.
#[derive(Clone, Copy, Debug)]
pub struct SyscallArgs {
    pub number: u64,
    pub arg0: u64,
    pub arg1: u64,
    pub arg2: u64,
    pub arg3: u64,
    pub arg4: u64,
    pub arg5: u64,
}

impl SyscallArgs {
    pub const fn new(
        number: u64,
        arg0: u64,
        arg1: u64,
        arg2: u64,
        arg3: u64,
        arg4: u64,
        arg5: u64,
    ) -> Self {
        Self {
            number,
            arg0,
            arg1,
            arg2,
            arg3,
            arg4,
            arg5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u64)]
pub enum SyscallNumber {
    /// `rbx` = اشاره‌گر، `rcx` = طول
    ConsoleWrite = 1,
    /// `rbx` = اشاره‌گر، `rcx` = طول
    ConsoleWriteLine = 2,
    ConsoleClear = 3,
    /// `rbx`=name ptr `rcx`=name len `rdx`=data ptr `rsi`=data len
    FsWrite = 10,
    /// `rbx`=name ptr `rcx`=name len `rdx`=buffer ptr `rsi`=buffer len
    FsRead = 11,
    /// `rbx`=name ptr `rcx`=name len
    FsDelete = 12,
}

impl SyscallNumber {
    fn from_raw(raw: u64) -> Option<Self> {
        match raw {
            x if x == Self::ConsoleWrite as u64 => Some(Self::ConsoleWrite),
            x if x == Self::ConsoleWriteLine as u64 => Some(Self::ConsoleWriteLine),
            x if x == Self::ConsoleClear as u64 => Some(Self::ConsoleClear),
            x if x == Self::FsWrite as u64 => Some(Self::FsWrite),
            x if x == Self::FsRead as u64 => Some(Self::FsRead),
            x if x == Self::FsDelete as u64 => Some(Self::FsDelete),
            _ => None,
        }
    }
}

/// نتیجهٔ سطح پایین که handler در نهایت در `rax` ذخیره می‌کند.
#[derive(Debug, Clone, Copy)]
pub enum SyscallReturn {
    Value(u64),
    Error(SyscallError),
}

impl SyscallReturn {
    pub fn encode(self) -> u64 {
        match self {
            SyscallReturn::Value(value) => value,
            SyscallReturn::Error(err) => err.to_raw(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum SyscallError {
    Unknown,
    InvalidNumber,
    ServiceUnavailable,
    InvalidPointer,
    InvalidString,
    BufferTooSmall,
    Io,
    FsNotFound,
    FsDirectoryFull,
    FsNameTooLong,
    FsNotInitialized,
}

impl SyscallError {
    fn to_raw(self) -> u64 {
        // کدها منفی هستند تا مدل -errno لینوکسی را تقلید کنیم.
        let code: i64 = match self {
            SyscallError::Unknown => -1,
            SyscallError::InvalidNumber => -38,
            SyscallError::ServiceUnavailable => -5,
            SyscallError::InvalidPointer => -14,
            SyscallError::InvalidString => -22,
            SyscallError::BufferTooSmall => -75,
            SyscallError::Io => -5,
            SyscallError::FsNotFound => -2,
            SyscallError::FsDirectoryFull => -28,
            SyscallError::FsNameTooLong => -36,
            SyscallError::FsNotInitialized => -6,
        };
        code as u64
    }
}

pub fn handle(args: &SyscallArgs) -> SyscallReturn {
    let Some(number) = SyscallNumber::from_raw(args.number) else {
        return SyscallReturn::Error(SyscallError::InvalidNumber);
    };

    match number {
        SyscallNumber::ConsoleWrite => handle_console_write(args, false),
        SyscallNumber::ConsoleWriteLine => handle_console_write(args, true),
        SyscallNumber::ConsoleClear => handle_console_clear(),
        SyscallNumber::FsWrite => handle_fs_write(args),
        SyscallNumber::FsRead => handle_fs_read(args),
        SyscallNumber::FsDelete => handle_fs_delete(args),
    }
}

fn handle_console_write(args: &SyscallArgs, newline: bool) -> SyscallReturn {
    let ptr = args.arg0;
    let len = args.arg1 as usize;
    if len == 0 {
        return SyscallReturn::Value(0);
    }

    let text = match unsafe { str_from_raw(ptr, len) } {
        Ok(text) => text,
        Err(err) => return SyscallReturn::Error(err),
    };

    let console = match console_client() {
        Ok(client) => client,
        Err(err) => return SyscallReturn::Error(err),
    };

    if newline {
        console.writeline(text);
    } else {
        console.write(text);
    }
    SyscallReturn::Value(len as u64)
}

fn handle_console_clear() -> SyscallReturn {
    let console = match console_client() {
        Ok(client) => client,
        Err(err) => return SyscallReturn::Error(err),
    };
    console.clear();
    SyscallReturn::Value(0)
}

fn handle_fs_write(args: &SyscallArgs) -> SyscallReturn {
    let name = match unsafe { str_from_raw(args.arg0, args.arg1 as usize) } {
        Ok(text) => text,
        Err(err) => return SyscallReturn::Error(err),
    };
    let data = match unsafe { bytes_from_raw(args.arg2, args.arg3 as usize) } {
        Ok(bytes) => bytes,
        Err(err) => return SyscallReturn::Error(err),
    };

    match fs::simple::write_file(name, data) {
        Ok(()) => SyscallReturn::Value(data.len() as u64),
        Err(err) => SyscallReturn::Error(map_fs_error(err)),
    }
}

fn handle_fs_read(args: &SyscallArgs) -> SyscallReturn {
    let name = match unsafe { str_from_raw(args.arg0, args.arg1 as usize) } {
        Ok(text) => text,
        Err(err) => return SyscallReturn::Error(err),
    };
    let buffer = match unsafe { bytes_from_raw_mut(args.arg2, args.arg3 as usize) } {
        Ok(bytes) => bytes,
        Err(err) => return SyscallReturn::Error(err),
    };
    if buffer.is_empty() {
        return SyscallReturn::Error(SyscallError::BufferTooSmall);
    }

    let mut data = Vec::new();
    match fs::simple::read_file(name, &mut data) {
        Ok(()) => {
            if data.len() > buffer.len() {
                return SyscallReturn::Error(SyscallError::BufferTooSmall);
            }
            buffer[..data.len()].copy_from_slice(&data);
            SyscallReturn::Value(data.len() as u64)
        }
        Err(err) => SyscallReturn::Error(map_fs_error(err)),
    }
}

fn handle_fs_delete(args: &SyscallArgs) -> SyscallReturn {
    let name = match unsafe { str_from_raw(args.arg0, args.arg1 as usize) } {
        Ok(text) => text,
        Err(err) => return SyscallReturn::Error(err),
    };
    match fs::simple::delete_file(name) {
        Ok(()) => SyscallReturn::Value(0),
        Err(err) => SyscallReturn::Error(map_fs_error(err)),
    }
}

fn console_client() -> Result<ConsoleClient, SyscallError> {
    console::client().ok_or(SyscallError::ServiceUnavailable)
}

unsafe fn str_from_raw<'a>(ptr: u64, len: usize) -> Result<&'a str, SyscallError> {
    if ptr == 0 || len == 0 {
        return Err(SyscallError::InvalidPointer);
    }
    let bytes = slice::from_raw_parts(ptr as *const u8, len);
    str::from_utf8(bytes).map_err(|_| SyscallError::InvalidString)
}

unsafe fn bytes_from_raw<'a>(ptr: u64, len: usize) -> Result<&'a [u8], SyscallError> {
    if ptr == 0 && len > 0 {
        return Err(SyscallError::InvalidPointer);
    }
    Ok(slice::from_raw_parts(ptr as *const u8, len))
}

unsafe fn bytes_from_raw_mut<'a>(ptr: u64, len: usize) -> Result<&'a mut [u8], SyscallError> {
    if ptr == 0 && len > 0 {
        return Err(SyscallError::InvalidPointer);
    }
    Ok(slice::from_raw_parts_mut(ptr as *mut u8, len))
}

fn map_fs_error(err: fs::simple::FsError) -> SyscallError {
    use fs::simple::FsError::*;
    match err {
        Disk(_) => SyscallError::Io,
        NameTooLong => SyscallError::FsNameTooLong,
        NotFound => SyscallError::FsNotFound,
        DirectoryFull => SyscallError::FsDirectoryFull,
        NotInitialized => SyscallError::FsNotInitialized,
    }
}
