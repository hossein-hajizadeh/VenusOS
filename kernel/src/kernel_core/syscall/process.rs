use alloc::{format, string::String, vec::Vec};

use crate::fs;
use crate::kernel_core::process::{self, apps};
use crate::kernel_core::syscall::types::{SyscallArgs, SyscallError, SyscallReturn};
use crate::trace_info;
use crate::trace_warn;

use super::{fs::map_fs_error, helpers};

/// Handle ProcessSpawn: start a program, as the shell would, and return its process id.
/// arg0/arg1: the program, a name looked up like in the shell (`fib`, `c_hello`) or a path;
/// arg2/arg3: its arguments, separated by spaces (length 0 for none).
///
/// The program starts in the caller's folder and runs at the same time as the caller; its
/// environment is the default `PATH` and `HOME` (the shell's variables live in the shell).
pub fn spawn(args: &SyscallArgs) -> SyscallReturn {
    let name = match unsafe { helpers::str_from_raw(args.arg0, args.arg1 as usize) } {
        Ok(text) => text,
        Err(err) => return SyscallReturn::error(err),
    };
    let arguments = match unsafe { helpers::bytes_from_raw(args.arg2, args.arg3 as usize) } {
        Ok(bytes) => match core::str::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) => return SyscallReturn::error(SyscallError::InvalidString),
        },
        Err(err) => return SyscallReturn::error(err),
    };
    let cwd = process::get_current_pid()
        .and_then(process::details)
        .map(|(_, cwd)| cwd)
        .unwrap_or_else(|| String::from("/"));

    let image = match apps::load(name, &cwd, apps::DEFAULT_PATH) {
        Ok(image) => image,
        Err(apps::AppError::UnknownName) => return SyscallReturn::error(SyscallError::FsNotFound),
        Err(apps::AppError::File(err)) => return SyscallReturn::error(map_fs_error(err)),
    };
    let mut argv: Vec<&str> = Vec::new();
    argv.push(fs::file_name(name));
    argv.extend(arguments.split_whitespace());
    let path = format!("PATH={}", apps::DEFAULT_PATH);
    let env = [path.as_str(), "HOME=/"];

    match process::spawn_user_process_from_elf(&image, &argv, &env, &cwd) {
        Ok((handle, _task)) => {
            trace_info!(
                "[SYSCALL] ProcessSpawn {} as pid {}",
                name,
                handle.id().raw()
            );
            SyscallReturn::value(handle.id().raw() as u64)
        }
        Err(process::ProcessError::InvalidImage) => {
            SyscallReturn::error(SyscallError::ProcessNotProgram)
        }
        Err(process::ProcessError::FrameExhausted) => {
            SyscallReturn::error(SyscallError::OutOfMemory)
        }
        Err(_) => SyscallReturn::error(SyscallError::ServiceUnavailable),
    }
}

/// Handle ProcessWait: wait until child `arg0` ends and return its exit code (0 to 255, as on
/// Linux). ProcessNoChild if `arg0` is not a child of the caller.
pub fn wait(args: &SyscallArgs) -> SyscallReturn {
    let Ok(pid) = u16::try_from(args.arg0) else {
        return SyscallReturn::error(SyscallError::ProcessNoChild);
    };
    let me = process::get_current_pid().unwrap_or(0);
    match process::wait_child(me, Some(pid), true) {
        Ok(Some((_, code))) => SyscallReturn::value((code as u32 & 0xFF) as u64),
        Ok(None) | Err(process::WaitError::NoChild) => {
            SyscallReturn::error(SyscallError::ProcessNoChild)
        }
    }
}

/// Handle ProcessExit syscall
/// arg0: exit_code
pub fn exit(args: &SyscallArgs) -> SyscallReturn {
    let exit_code = args.arg0 as i32;

    trace_info!("[SYSCALL] ProcessExit called with exit code: {}", exit_code);

    process::process_exit(exit_code)
}

/// Handle ProcessGetPid syscall
pub fn get_pid(_args: &SyscallArgs) -> SyscallReturn {
    let current_pid = process::get_current_pid();

    match current_pid {
        Some(pid) => {
            trace_info!("[SYSCALL] ProcessGetPid returned: {}", pid);
            SyscallReturn::Value(pid as u64)
        }
        None => {
            trace_warn!("[SYSCALL] ProcessGetPid called but no current process");
            SyscallReturn::Error(SyscallError::ProcessNotFound)
        }
    }
}
