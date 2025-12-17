use crate::{arch, kernel_core::scheduler, services::console::ConsoleClient, trace_info};
use alloc::string::String;
use core::str;

mod commands;
mod registry;

use commands::init_commands;
pub use registry::CommandRegistry;

/// Execute a shell command from a string
/// This function mimics the behavior of a user typing a command and pressing Enter
pub fn execute_command(command: &str) {
    let console = match ConsoleClient::connect() {
        Ok(client) => client,
        Err(_) => return, // If console is not available, just return
    };

    let command = command.trim();
    if command.is_empty() {
        return;
    }

    // Initialize command registry
    let mut registry = CommandRegistry::new();
    init_commands(&mut registry);

    let _ = registry.execute(command, &console);

    trace_info!("[SHELL] Executed command: {}", command);
    scheduler::maybe_yield();
}

/// Process serial input and execute commands when Enter is pressed
/// This function should be called from the serial interrupt handler or main loop
pub fn process_serial_input() {
    use crate::drivers::serial;

    let mut command_buffer = String::new();

    // Check if there's serial input available
    while let Some(byte) = serial::try_read_byte() {
        match byte {
            b'\n' | b'\r' => {
                // Execute the command when Enter is pressed
                if !command_buffer.trim().is_empty() {
                    execute_command(&command_buffer);
                }
                command_buffer.clear();
            }
            b'\x08' | 0x7F => {
                // Backspace
                command_buffer.pop();
            }
            byte if byte.is_ascii() && !byte.is_ascii_control() => {
                command_buffer.push(byte as char);
            }
            _ => {}
        }
    }
}

/// Initialize and start the VenusOS shell
pub fn start() {
    let console = ConsoleClient::connect().expect("console service not initialized");

    // Initialize command registry
    let mut registry = CommandRegistry::new();
    init_commands(&mut registry);

    console.write_line("VenusOS Shell v0.1.0");
    console.write_line("Type 'system help' for available commands.");
    console.write_line("");

    loop {
        console.write("venus> ");
        let mut buffer = [0u8; 80];
        let len = console.read_line("", &mut buffer);

        if len == 0 {
            continue;
        }

        let input = str::from_utf8(&buffer[..len]).unwrap_or("");
        let command = input.trim();

        // Check for Ctrl+C (ETX character)
        if len == 1 && buffer[0] == 0x03 {
            console.write_line("^C");
            console.write_line("Shutting down...");
            trace_info!("[SHELL] Ctrl+C shutdown requested");
            arch::shutdown();
        }

        // Handle empty command
        if command.is_empty() {
            continue;
        }

        registry.execute(command, &console);

        trace_info!("[SHELL] command: {}", command);
        scheduler::maybe_yield();
    }
}
