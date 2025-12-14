use crate::kernel_core::process;
use crate::kernel_core::syscall::types::{SyscallArgs, SyscallError, SyscallReturn};
use crate::trace_info;
use crate::trace_warn;

/// Handle ProcessExit syscall
/// arg0: exit_code
pub fn exit(args: &SyscallArgs) -> SyscallReturn {
    let exit_code = args.arg0 as i32;

    trace_info!("[SYSCALL] ProcessExit called with exit code: {}", exit_code);

    // Call the process exit function
    process::process_exit(exit_code);

    // This function never returns, but we need to provide a return value
    // for the compiler. The process_exit function will halt the current process.
    SyscallReturn::Value(0)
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
