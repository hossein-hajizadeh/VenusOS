//! User mode entry and exit operations
//!
//! Provides unified interface for entering and managing user space.

use crate::kernel_core::process::{AddressSpace, ProcessHandle, DEFAULT_USER_STACK_TOP};
use crate::trace_error;
use crate::trace_info;
use x86_64::VirtAddr;

extern "C" {
    fn user_entry_stub();
}

/// Enter user mode with the specified entry point and stack
pub fn enter_user_mode(entry_point: VirtAddr, stack_top: VirtAddr) -> ! {
    trace_info!(
        "[USER] Entering user mode at {:#x} with stack {:#x}",
        entry_point.as_u64(),
        stack_top.as_u64()
    );

    unsafe {
        let user_stack = stack_top.as_u64();
        let entry = entry_point.as_u64();

        core::arch::asm!(
            "mov rdi, {}",
            "mov rsi, {}",
            "call user_entry_stub",
            in(reg) user_stack,
            in(reg) entry,
            options(noreturn)
        );
    }
}

/// Switch to user mode for a specific process
pub fn switch_to_user_process(process: ProcessHandle) -> ! {
    let address_space = process.address_space();
    trace_info!(
        "[USER] Switching to user process with address space {:#x}",
        address_space.cr3_frame().start_address().as_u64()
    );

    if let Err(err) = crate::kernel_core::execution::mapping::map_user_program_space(&address_space)
    {
        trace_error!("[USER] Failed to map user program space: {:?}", err);
        loop {
            unsafe {
                core::arch::asm!("hlt");
            }
        }
    }

    let user_entry = VirtAddr::new(0x1000);
    let user_stack = VirtAddr::new(DEFAULT_USER_STACK_TOP);

    trace_info!("[USER] Starting user program at {:#x}", user_entry.as_u64());
    enter_user_mode(user_entry, user_stack);
}

/// Check if current mode is user mode
pub fn is_user_mode() -> bool {
    unsafe {
        let cs: u64;
        core::arch::asm!("mov {}, cs", out(reg) cs);
        (cs & 0x3) == 3
    }
}

/// Get current privilege level
pub fn current_privilege_level() -> u64 {
    unsafe {
        let cs: u64;
        core::arch::asm!("mov {}, cs", out(reg) cs);
        cs & 0x3
    }
}
