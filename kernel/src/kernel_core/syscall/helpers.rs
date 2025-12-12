use core::{slice, str};

use crate::services::console::{self, ConsoleClient};

use super::types::SyscallError;

pub fn console_client() -> Result<ConsoleClient, SyscallError> {
    console::client().ok_or(SyscallError::ServiceUnavailable)
}

pub unsafe fn str_from_raw<'a>(ptr: u64, len: usize) -> Result<&'a str, SyscallError> {
    if ptr == 0 || len == 0 {
        return Err(SyscallError::InvalidPointer);
    }
    let bytes = slice::from_raw_parts(ptr as *const u8, len);
    str::from_utf8(bytes).map_err(|_| SyscallError::InvalidString)
}

pub unsafe fn bytes_from_raw<'a>(ptr: u64, len: usize) -> Result<&'a [u8], SyscallError> {
    if ptr == 0 && len > 0 {
        return Err(SyscallError::InvalidPointer);
    }
    Ok(slice::from_raw_parts(ptr as *const u8, len))
}

pub unsafe fn bytes_from_raw_mut<'a>(ptr: u64, len: usize) -> Result<&'a mut [u8], SyscallError> {
    if ptr == 0 && len > 0 {
        return Err(SyscallError::InvalidPointer);
    }
    Ok(slice::from_raw_parts_mut(ptr as *mut u8, len))
}
