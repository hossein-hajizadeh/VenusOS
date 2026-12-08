use crate::services::console;
use crate::{
    arch, kernel_core::scheduler, services::console::ConsoleClient, trace_debug, trace_info,
};
use alloc::string::String;
use core::str;
use spin::Once;

mod commands;
mod completion;
pub mod cwd;
mod env;
mod glob;
mod line;
mod pipeline;
mod registry;
mod script;

use commands::init_commands;
pub use registry::CommandRegistry;

/// The commands. It does not change after it is made, so it needs no lock, and a command
/// (a script) can run other commands.
static SHELL_REGISTRY: Once<CommandRegistry> = Once::new();

fn registry() -> &'static CommandRegistry {
    SHELL_REGISTRY.call_once(|| {
        let mut registry = CommandRegistry::new();
        init_commands(&mut registry);
        registry
    })
}

/// Ensure a shared registry exists before commands start running.
pub fn init_runtime() {
    let _ = registry();
}

/// Execute a command from a string using a temporary console client.
pub fn execute_command(command: &str) {
    let command = command.trim();
    if command.is_empty() {
        return;
    }

    let console = match ConsoleClient::connect() {
        Ok(client) => client,
        Err(_) => return,
    };

    registry().execute(command, &console);
    trace_info!("[SHELL] Executed command: {}", command);
    scheduler::maybe_yield();
}

/// Process any serial input waiting in the buffer.
pub fn process_serial_input() {
    use crate::drivers::serial;

    let mut command_buffer = String::new();

    while let Some(byte) = serial::try_read_byte() {
        match byte {
            b'\n' | b'\r' => {
                if !command_buffer.trim().is_empty() {
                    execute_command(&command_buffer);
                }
                command_buffer.clear();
            }
            b'\x08' | 0x7F => {
                command_buffer.pop();
            }
            byte if byte.is_ascii() && !byte.is_ascii_control() => {
                command_buffer.push(byte as char);
            }
            _ => {}
        }
    }
}

/// Handle a command while reusing the existing console client.
pub fn handle_command(command: &str, console: &ConsoleClient) {
    registry().execute(command, console);
}

/// Start the interactive shell loop.
pub fn start() {
    init_runtime();
    console::register_completion(complete_command_line);
    let console = ConsoleClient::connect().expect("console service not initialized");

    console.write_line("VenusOS Shell v0.1.0");
    console.write_line("Type 'system help' for available commands, or a program's name to run it.");
    console.write_line("");
    script::run_profile(&console);

    let mut buffer = [0u8; 256];

    loop {
        let prompt = alloc::format!("venus:{}> ", cwd::current());
        let len = console.read_line(&prompt, &mut buffer);

        if len == 0 {
            continue;
        }

        let input = str::from_utf8(&buffer[..len]).unwrap_or("");
        let command = input.trim();

        if len == 1 && buffer[0] == 0x03 {
            console.write_line("^C");
            console.write_line("Shutting down...");
            trace_info!("[SHELL] Ctrl+C shutdown requested");
            arch::shutdown();
        }

        if command.is_empty() {
            continue;
        }
        let command = match history_command(command) {
            Ok(Some(earlier)) => {
                console.write_line(&earlier);
                earlier
            }
            Ok(None) => String::from(command),
            Err(()) => {
                console.write_line(&alloc::format!(
                    "{}: no such command in the history",
                    command
                ));
                continue;
            }
        };
        let command = command.as_str();
        trace_debug!("[SHELL] command: {} Start", command);

        console::push_history(command);
        handle_command(command, &console);

        trace_debug!("[SHELL] command: {} End", command);
        scheduler::maybe_yield();
    }
}

/// `!!` is the last command, `!n` number n of `history`, `!text` the last one that starts
/// with `text`. `Ok(None)` if `line` is not one of these.
fn history_command(line: &str) -> Result<Option<String>, ()> {
    let Some(what) = line.strip_prefix('!') else {
        return Ok(None);
    };
    if what.is_empty() || what.contains(char::is_whitespace) {
        return Ok(None);
    }
    let entries = console::history_entries();
    let found = if what == "!" {
        entries.last()
    } else if let Ok(number) = what.parse::<usize>() {
        number.checked_sub(1).and_then(|index| entries.get(index))
    } else {
        entries.iter().rev().find(|entry| entry.starts_with(what))
    };
    found.cloned().map(Some).ok_or(())
}

fn complete_command_line(line: &str) -> Option<String> {
    completion::complete_registry_line(registry(), line)
}
