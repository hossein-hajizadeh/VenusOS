use crate::{
    kernel_core::{self, scheduler},
    services::console::ConsoleClient,
    services::shell::{
        completion::complete_phrases,
        registry::{CommandError, CommandHandler, CommandResult},
    },
    trace_info,
};
use alloc::format;
use alloc::{string::String, vec::Vec};

/// Test command handler for various system tests
pub struct TestCommand;

impl CommandHandler for TestCommand {
    fn name(&self) -> &'static str {
        "test"
    }

    fn description(&self) -> &'static str {
        "Test commands: hello, user-space, exit, user-elf"
    }

    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        if args.is_empty() {
            console.write_line("Test commands:");
            console.write_line("  test hello         - Create hello world process");
            console.write_line("  test user-space    - Test user space functionality");
            console.write_line("  test exit          - Test process exit functionality");
            console.write_line("  test user-elf      - Build and run demo user ELF");
            return Ok(());
        }

        match args[0] {
            "hello" => self.handle_hello_command(args, console),
            "user-space" | "us" => self.handle_user_space_command(args, console),
            "exit" => self.handle_exit_command(args, console),
            "user-elf" | "elf" => self.handle_user_elf_command(console),
            _ => {
                console.write_line(&format!("Unknown test command: {}", args[0]));
                Ok(())
            }
        }
    }

    fn complete(&self, line: &str) -> Option<String> {
        const COMMAND_VARIANTS: &[&str] = &[
            "test ",
            "test hello",
            "test user-space",
            "test user-elf",
            "test exit",
        ];
        complete_phrases(line, COMMAND_VARIANTS)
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

    fn handle_user_elf_command(&self, console: &ConsoleClient) -> CommandResult {
        const MESSAGE: &str = "[USER ELF] Hello from user mode!\n";
        console.write_line("[USER_ELF] Building demo ELF image...");
        let image = kernel_core::process::elf::build_console_demo_elf(MESSAGE);
        trace_info!("[USER_ELF] built ELF ({} bytes)", image.len());
        match kernel_core::process::spawn_user_process_from_elf(&image) {
            Ok((handle, task_id)) => {
                console.write_line(&format!(
                    "[USER_ELF] Spawned PID {} (task {})",
                    handle.id().raw(),
                    task_id.0
                ));
                trace_info!(
                    "[USER_ELF] PID {} task {} launched",
                    handle.id().raw(),
                    task_id.0
                );
            }
            Err(err) => {
                console.write_line(&format!("[USER_ELF] Failed to spawn: {:?}", err));
                trace_info!("[USER_ELF] spawn failed: {:?}", err);
            }
        }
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
