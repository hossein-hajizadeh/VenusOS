use crate::{libs::syscall::console, trace_info};

/// Test application that demonstrates process_exit functionality
pub fn test_exit_demo() {
    trace_info!("[TEST_EXIT] Process exit demo starting");

    // Clear console and show welcome message
    let _ = console::clear();
    let _ = console::write_line("[TEST_EXIT] === Process Exit Demo ===");
    let _ = console::write_line("");

    // Test various exit codes
    test_exit_with_code(0);
    test_exit_with_code(1);
    test_exit_with_code(42);
    test_exit_with_code(-1);

    // This should never be reached
    let _ = console::write_line("[TEST_EXIT] All tests completed!");
}

fn test_exit_with_code(exit_code: i32) {
    let code_msg = match exit_code {
        0 => "SUCCESS",
        1 => "GENERAL_ERROR",
        42 => "CUSTOM_CODE",
        -1 => "NEGATIVE_CODE",
        _ => "OTHER_CODE",
    };

    let message = format!(
        "[TEST_EXIT] Process will exit with code {} ({})",
        exit_code, code_msg
    );
    let _ = console::write_line(&message);
    trace_info!("[TEST_EXIT] About to exit with code {}", exit_code);

    // This will terminate the current process using a syscall
    unsafe {
        // Use int 0x80 syscall to call process_exit
        core::arch::asm!(
            "mov eax, {}",
            "int 0x80",
            in(reg) exit_code,
            options(nomem, nostack)
        );
    }

    // If we get here, the exit failed
    let _ = console::write_line("[TEST_EXIT] Warning: process_exit syscall failed!");
    let _ = console::write_line("");
}

/// Simple test that just exits immediately
pub fn simple_exit_test() {
    trace_info!("[TEST_EXIT] Simple exit test starting");

    let _ = console::clear();
    let _ = console::write_line("[TEST_EXIT] Simple exit test - calling process_exit(99)");

    // Call process_exit directly
    unsafe {
        core::arch::asm!("mov eax, 99", "int 0x80", options(nomem, nostack));
    }

    // Should never reach here
    let _ = console::write_line("[TEST_EXIT] Error: Still running after exit!");
}
