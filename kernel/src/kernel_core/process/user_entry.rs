//! User space entry functions and initialization

use crate::kernel_core::process::{
    AddressSpace, ProcessError, ProcessHandle, DEFAULT_USER_STACK_SIZE, DEFAULT_USER_STACK_TOP,
};
use crate::kernel_core::scheduler;
use x86_64::structures::paging::PageTableFlags;
use x86_64::VirtAddr;

/// Entry point for user programs
#[no_mangle]
pub extern "C" fn user_main() -> ! {
    crate::trace_info!("[USER] User program starting");

    // Simple user program - infinite loop
    loop {
        // This would be replaced with actual user program logic
        unsafe {
            core::arch::asm!("hlt");
        }
    }
}

/// Setup user stack and entry point

pub fn setup_user_stack(address_space: &AddressSpace) -> Result<(), ProcessError> {
    // Use standard user stack top address
    let stack_top = DEFAULT_USER_STACK_TOP;
    let stack_size = DEFAULT_USER_STACK_SIZE;

    let stack_flags =
        PageTableFlags::PRESENT | PageTableFlags::USER_ACCESSIBLE | PageTableFlags::WRITABLE;

    // Map user stack with proper alignment
    if let Err(_) = address_space.map_user_stack(stack_size, stack_top) {
        return Err(ProcessError::FrameExhausted);
    }

    crate::trace_info!(
        "[USER_ENTRY] User stack setup complete at {:#x} with size {:#x}",
        stack_top,
        stack_size
    );
    Ok(())
}

/// User mode entry wrapper
pub fn enter_user_mode(entry_point: VirtAddr, stack_top: VirtAddr) -> ! {
    crate::trace_info!(
        "[USER] Entering user mode at {:#x} with stack {:#x}",
        entry_point,
        stack_top
    );

    unsafe {
        // Call assembly entry stub with arguments
        let stack = stack_top.as_u64();
        let entry = entry_point.as_u64();

        core::arch::asm!(
            "mov {stack}, %rdi",     // First argument: stack_top
            "mov {entry}, %rsi",     // Second argument: entry_point
            "call user_entry_stub",  // Call user entry stub
            stack = in(reg) stack,
            entry = in(reg) entry,
            options(noreturn)
        );
    }
}
