use super::{
    helpers,
    types::{SyscallArgs, SyscallError, SyscallReturn},
};

pub fn write(args: &SyscallArgs, newline: bool) -> SyscallReturn {
    let len = args.arg1 as usize;
    if len == 0 {
        return SyscallReturn::value(0);
    }
    let text = match unsafe { helpers::str_from_raw(args.arg0, len) } {
        Ok(text) => text,
        Err(err) => return SyscallReturn::error(err),
    };

    let console = match helpers::console_client() {
        Ok(client) => client,
        Err(err) => return SyscallReturn::error(err),
    };

    if newline {
        console.write_line(text);
    } else {
        console.write(text);
    }
    SyscallReturn::value(len as u64)
}

pub fn clear() -> SyscallReturn {
    match helpers::console_client() {
        Ok(console) => {
            console.clear();
            SyscallReturn::value(0)
        }
        Err(err) => SyscallReturn::error(err),
    }
}

/// Read one line from the keyboard into the buffer (arg0 = pointer, arg1 = length). Blocks
/// until Enter. Returns the number of bytes, without the newline.
pub fn read_line(args: &SyscallArgs) -> SyscallReturn {
    let buffer = match unsafe { helpers::bytes_from_raw_mut(args.arg0, args.arg1 as usize) } {
        Ok(bytes) => bytes,
        Err(err) => return SyscallReturn::error(err),
    };
    if buffer.is_empty() {
        return SyscallReturn::error(SyscallError::BufferTooSmall);
    }
    let len = crate::services::console::read_line_plain(buffer);
    SyscallReturn::value(len as u64)
}
