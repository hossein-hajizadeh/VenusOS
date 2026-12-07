//! User mode entry facade.

#![allow(dead_code)] // driver/helper API: not every function has a caller yet

use x86_64::VirtAddr;

use crate::{
    kernel_core::process::{ProcessHandle, DEFAULT_USER_STACK_TOP},
    trace_info,
};

/// Enter user mode with the specified entry point and stack.
pub fn enter_user_mode(entry_point: VirtAddr, stack_top: VirtAddr) -> ! {
    crate::kernel_core::execution::arch::x86_64::enter_user_mode(entry_point, stack_top)
}

/// Switch to user mode for a specific process. The caller is responsible for preparing
/// the user address space (code, data, stack).
pub fn switch_to_user_process(process: ProcessHandle) -> ! {
    let address_space = process.address_space();
    let entry = VirtAddr::new(0x1000);
    let stack = VirtAddr::new(DEFAULT_USER_STACK_TOP);

    trace_info!(
        "[USER] switching to process {} (cr3={:#x}, entry={:#x}, stack={:#x})",
        process.id().raw(),
        address_space.cr3_frame().start_address().as_u64(),
        entry.as_u64(),
        stack.as_u64()
    );

    enter_user_mode(entry, stack);
}

/// Check if current mode is user mode.
pub fn is_user_mode() -> bool {
    crate::kernel_core::execution::arch::x86_64::is_user_mode()
}

/// Get current privilege level.
pub fn current_privilege_level() -> u64 {
    crate::kernel_core::execution::arch::x86_64::current_privilege_level()
}
