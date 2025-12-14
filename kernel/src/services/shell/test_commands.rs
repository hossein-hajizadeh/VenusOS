use crate::{
    kernel_core::{process::user_processes, scheduler},
    services::console::ConsoleClient,
    trace_debug, trace_info, trace_warn,
};
use alloc::format;

/// Test function for process_exit functionality
pub fn test_process_exit(console: &ConsoleClient) {
    console.write_line("[TEST_EXIT] === Process Exit Test ===");
    console.write_line("[TEST_EXIT] This will call process_exit(42)");
    console.write_line("[TEST_EXIT] Process should terminate and return to shell");
    console.write_line("");

    trace_info!("[SHELL] Starting process exit test");

    // Use the public process_exit API
    unsafe {
        // Call process_exit via syscall
        core::arch::asm!(
            "mov eax, 42", // exit code 42
            "int 0x80",    // syscall interrupt
            options(nomem, nostack)
        );
    }

    // This should never be reached if process_exit works
    console.write_line("[TEST_EXIT] Error: Still running after exit syscall!");
}

/// Create and start a hello world user process
pub fn create_hello_process(console: &ConsoleClient) {
    console.write_line("[HELLO] Creating user process...");

    // Create a simple kernel thread for hello world
    match scheduler::spawn(user_processes::hello_world_process) {
        Ok(task_id) => {
            console.write_line(&format!(
                "[HELLO] User process started with task ID: {}",
                task_id.0
            ));
        }
        Err(err) => {
            console.write_line(&format!("[HELLO] Failed to start process: {:?}", err));
        }
    }
}

/// Test user space functionality
pub fn test_user_space_functionality(console: &ConsoleClient) {
    console.write_line("[USER_TEST] Starting user space functionality test...");
    console.write_line(
        "[USER_TEST] This will test user address space creation and process management",
    );
    console.write_line("");

    // Call the user space test function
    crate::kernel_core::process::user_entry::test_user_space();

    console.write_line("");
    console.write_line("[USER_TEST] Test completed! Check console output for details.");
}
