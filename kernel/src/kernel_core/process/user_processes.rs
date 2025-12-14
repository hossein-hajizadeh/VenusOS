use crate::kernel_core::syscall::{SyscallArgs, SyscallNumber};
use crate::trace_info;

/// A simple user process that prints "Hello World"
pub fn hello_world_process() {
    trace_info!("[USER_PROCESS] Hello World process started!");

    // Simple text output (we can't use syscalls easily from user space yet)
    // So we'll just trace for now
    trace_info!("[USER_PROCESS] Hello from user process!");

    // Get process ID
    let pid = crate::kernel_core::process::get_current_pid().unwrap_or(0);
    trace_info!("[USER_PROCESS] My PID is: {}", pid);

    trace_info!("[USER_PROCESS] Hello World process finishing");

    // Exit the process with code 0
    crate::kernel_core::process::process_exit(0);
}
