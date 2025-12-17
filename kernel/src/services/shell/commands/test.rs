use crate::{
    kernel_core::{self, scheduler},
    services::console::ConsoleClient,
    services::shell::registry::{CommandError, CommandHandler, CommandResult},
    trace_info,
};
use alloc::format;

/// Test command handler for various system tests
pub struct TestCommand;

impl CommandHandler for TestCommand {
    fn name(&self) -> &'static str {
        "test"
    }

    fn description(&self) -> &'static str {
        "Test commands: hello, user-space, exit"
    }

    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        if args.is_empty() {
            console.write_line("Test commands:");
            console.write_line("  test hello         - Create hello world process");
            console.write_line("  test user-space    - Test user space functionality");
            console.write_line("  test exit          - Test process exit functionality");
            return Ok(());
        }

        match args[0] {
            "hello" => self.handle_hello_command(args, console),
            "user-space" | "us" => self.handle_user_space_command(args, console),
            "exit" => self.handle_exit_command(args, console),
            _ => {
                console.write_line(&format!("Unknown test command: {}", args[0]));
                Ok(())
            }
        }
    }
}

impl TestCommand {
    fn handle_hello_command(&self, _args: &[&str], console: &ConsoleClient) -> CommandResult {
        create_hello_process(console);
        Ok(())
    }

    fn handle_user_space_command(&self, _args: &[&str], console: &ConsoleClient) -> CommandResult {
        test_user_space_functionality(console);
        Ok(())
    }

    fn handle_exit_command(&self, _args: &[&str], console: &ConsoleClient) -> CommandResult {
        test_process_exit(console);
        Ok(())
    }
}

/// Test function for process_exit functionality
fn test_process_exit(console: &ConsoleClient) {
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
fn create_hello_process(console: &ConsoleClient) {
    console.write_line("[HELLO] Creating user process...");

    // Create a simple kernel thread for hello world
    match scheduler::spawn(kernel_core::process::user_processes_test::hello_world_process) {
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
fn test_user_space_functionality(console: &ConsoleClient) {
    console.write_line("[USER_TEST] Starting user space functionality test...");
    console.write_line(
        "[USER_TEST] This will test user address space creation and process management",
    );
    console.write_line("");

    // Call the user space test function
    kernel_core::process::user_processes_test::test_user_space();

    console.write_line("");
    console.write_line("[USER_TEST] Test completed! Check console output for details.");
}
