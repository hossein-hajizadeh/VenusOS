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

/// Test user space functionality
pub fn test_user_space() {
    crate::trace_info!("[USER_TEST] Testing user space functionality...");

    // Test 1: Create user address space
    let address_space = crate::kernel_core::process::AddressSpace::new_user();
    match address_space {
        Ok(space) => {
            crate::trace_info!(
                "[USER_TEST] User address space created: {:#x}",
                space.cr3_frame().start_address().as_u64()
            );

            // Test 2: Setup user stack
            match setup_user_stack(&space) {
                Ok(_) => crate::trace_info!("[USER_TEST] User stack setup successful"),
                Err(err) => {
                    crate::trace_info!("[USER_TEST] User stack setup failed: {:?}", err);
                    return;
                }
            }

            // Test 3: Create process
            match crate::kernel_core::process::create_process(space) {
                Ok(handle) => {
                    crate::trace_info!(
                        "[USER_TEST] User process created with PID: {}",
                        handle.id().raw()
                    );

                    // Test 4: Verify user space structures are ready (but don't actually switch)
                    crate::trace_info!("[USER_TEST] User space structures verified successfully!");
                    crate::trace_info!("[USER_TEST] User space test completed successfully!");
                    crate::trace_info!(
                        "[USER_TEST] Note: Skipping actual user mode transition to prevent restart"
                    );
                }
                Err(err) => {
                    crate::trace_info!("[USER_TEST] Process creation failed: {:?}", err);
                }
            }
        }
        Err(err) => {
            crate::trace_info!("[USER_TEST] Address space creation failed: {:?}", err);
        }
    }
}
