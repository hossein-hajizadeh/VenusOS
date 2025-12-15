use crate::services::console::ConsoleClient;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub type CommandResult = Result<(), CommandError>;

#[derive(Debug, Clone)]
pub enum CommandError {
    InvalidCommand,
    MissingArgument,
    InvalidArgument,
    ExecutionFailed,
}

impl core::fmt::Display for CommandError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            CommandError::InvalidCommand => write!(f, "Invalid command"),
            CommandError::MissingArgument => write!(f, "Missing required argument"),
            CommandError::InvalidArgument => write!(f, "Invalid argument"),
            CommandError::ExecutionFailed => write!(f, "Command execution failed"),
        }
    }
}

/// Trait for command handlers
pub trait CommandHandler {
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult;
}

/// Command registry for managing all available commands
pub struct CommandRegistry {
    handlers: Vec<&'static dyn CommandHandler>,
}

impl CommandRegistry {
    pub fn new() -> Self {
        Self {
            handlers: Vec::new(),
        }
    }

    pub fn register<H: CommandHandler + 'static>(&mut self, handler: H) {
        let handler_ref: &'static dyn CommandHandler = Box::leak(Box::new(handler));
        self.handlers.push(handler_ref);
    }

    pub fn execute(&self, command_line: &str, console: &ConsoleClient) -> bool {
        let parts: Vec<&str> = command_line.split_whitespace().collect();
        if parts.is_empty() {
            return true;
        }

        let cmd_name = parts[0];
        let args = &parts[1..];

        // Find and execute command
        for handler in &self.handlers {
            if handler.name() == cmd_name {
                match handler.execute(args, console) {
                    Ok(()) => return true,
                    Err(err) => {
                        console.write_line(&format!("Error: {}", err));
                        return true;
                    }
                }
            }
        }

        // Command not found
        console.write_line(&format!("Unknown command: {}", cmd_name));
        console.write_line("Type 'system help' for available commands.");
        true
    }
}

/// Helper function to parse hex or decimal number
pub fn parse_number(s: &str) -> Result<u64, CommandError> {
    let s = s.trim();
    if s.starts_with("0x") || s.starts_with("0X") {
        u64::from_str_radix(&s[2..], 16).map_err(|_| CommandError::InvalidArgument)
    } else {
        s.parse::<u64>().map_err(|_| CommandError::InvalidArgument)
    }
}

/// Helper function to parse signed number
pub fn parse_signed_number(s: &str) -> Result<i64, CommandError> {
    s.trim()
        .parse::<i64>()
        .map_err(|_| CommandError::InvalidArgument)
}
