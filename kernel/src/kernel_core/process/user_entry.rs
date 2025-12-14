//! User space entry functions and initialization

use crate::kernel_core::process::{AddressSpace, ProcessError, ProcessHandle};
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
    let stack_base = 0x7FFF_FFFF_F000; // Top of user stack
    let _stack_size = 0x1000; // 4KB stack

    let stack_flags =
        PageTableFlags::PRESENT | PageTableFlags::USER_ACCESSIBLE | PageTableFlags::WRITABLE;

    // Map user stack
    if let Err(_) = address_space.map_zeroed_user(stack_base, stack_flags) {
        return Err(ProcessError::FrameExhausted);
    }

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
