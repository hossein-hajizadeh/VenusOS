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
        console.writeline(text);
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
