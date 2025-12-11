use core::{slice, str};

use crate::services::console::{self, ConsoleClient};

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
}

impl SyscallNumber {
    fn from_raw(raw: u64) -> Option<Self> {
        match raw {
            x if x == Self::ConsoleWrite as u64 => Some(Self::ConsoleWrite),
            x if x == Self::ConsoleWriteLine as u64 => Some(Self::ConsoleWriteLine),
            x if x == Self::ConsoleClear as u64 => Some(Self::ConsoleClear),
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
