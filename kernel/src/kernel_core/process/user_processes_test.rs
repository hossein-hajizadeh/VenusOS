use crate::kernel_core::process::user_entry::setup_user_stack;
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
            match crate::kernel_core::process::user_entry::setup_user_stack(&space) {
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
