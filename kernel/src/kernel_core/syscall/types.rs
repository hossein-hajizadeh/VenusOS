#[derive(Clone, Copy, Debug)]
pub struct SyscallArgs {
    pub number: u64,
    pub arg0: u64,
    pub arg1: u64,
    pub arg2: u64,
    pub arg3: u64,
    #[allow(dead_code)] // kept for debugging
    pub arg4: u64,
    #[allow(dead_code)] // kept for debugging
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
    ConsoleWrite = 1,
    ConsoleWriteLine = 2,
    ConsoleClear = 3,
    ConsoleReadLine = 4,
    FsWrite = 10,
    FsRead = 11,
    FsDelete = 12,
    FsList = 13,
    // Process syscalls
    ProcessExit = 20,
    ProcessGetPid = 21,
    ProcessSpawn = 22,
    ProcessWait = 23,
}

impl SyscallNumber {
    pub fn from_raw(raw: u64) -> Option<Self> {
        match raw {
            x if x == Self::ConsoleWrite as u64 => Some(Self::ConsoleWrite),
            x if x == Self::ConsoleWriteLine as u64 => Some(Self::ConsoleWriteLine),
            x if x == Self::ConsoleClear as u64 => Some(Self::ConsoleClear),
            x if x == Self::ConsoleReadLine as u64 => Some(Self::ConsoleReadLine),
            x if x == Self::FsWrite as u64 => Some(Self::FsWrite),
            x if x == Self::FsRead as u64 => Some(Self::FsRead),
            x if x == Self::FsDelete as u64 => Some(Self::FsDelete),
            x if x == Self::FsList as u64 => Some(Self::FsList),
            x if x == Self::ProcessExit as u64 => Some(Self::ProcessExit),
            x if x == Self::ProcessGetPid as u64 => Some(Self::ProcessGetPid),
            x if x == Self::ProcessSpawn as u64 => Some(Self::ProcessSpawn),
            x if x == Self::ProcessWait as u64 => Some(Self::ProcessWait),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum SyscallReturn {
    Value(u64),
    Error(SyscallError),
}

impl SyscallReturn {
    pub fn value(value: u64) -> Self {
        SyscallReturn::Value(value)
    }

    pub fn error(err: SyscallError) -> Self {
        SyscallReturn::Error(err)
    }

    pub fn encode(self) -> u64 {
        match self {
            SyscallReturn::Value(value) => value,
            SyscallReturn::Error(err) => err.to_raw(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum SyscallError {
    #[allow(dead_code)] // error variant kept for completeness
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
    FsReadOnly,
    FsDiskFull,
    FsAlreadyExists,
    // Process errors
    ProcessNotFound,
    #[allow(dead_code)] // error variant kept for completeness
    ProcessAlreadyExited,
    ProcessNotProgram,
    ProcessNoChild,
    OutOfMemory,
}

impl SyscallError {
    pub fn to_raw(self) -> u64 {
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
            SyscallError::FsReadOnly => -30,
            SyscallError::FsDiskFull => -27,
            SyscallError::FsAlreadyExists => -17,
            SyscallError::ProcessNotFound => -3,
            SyscallError::ProcessAlreadyExited => -1,
            SyscallError::ProcessNotProgram => -8,
            SyscallError::ProcessNoChild => -10,
            SyscallError::OutOfMemory => -12,
        };
        code as u64
    }
}
