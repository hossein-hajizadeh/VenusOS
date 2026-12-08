use crate::services::console::ConsoleClient;
use alloc::{boxed::Box, collections::BTreeMap, format, string::String, vec::Vec};

pub type CommandResult = Result<(), CommandError>;

#[derive(Debug, Clone)]
pub enum CommandError {
    #[allow(dead_code)] // error variant kept for completeness
    InvalidCommand,
    MissingArgument,
    InvalidArgument,
    #[allow(dead_code)] // error variant kept for completeness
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
pub trait CommandHandler: Send + Sync {
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult;
    fn complete(&self, _line: &str) -> Option<String> {
        None
    }
}

type HandlerPtr = &'static (dyn CommandHandler + Send + Sync);

/// Command registry for managing all available commands
pub struct CommandRegistry {
    handlers: BTreeMap<&'static str, HandlerPtr>,
}

impl CommandRegistry {
    pub fn new() -> Self {
        Self {
            handlers: BTreeMap::new(),
        }
    }

    pub fn register<H: CommandHandler + 'static>(&mut self, handler: H) {
        let handler_ref: HandlerPtr = Box::leak(Box::new(handler));
        self.handlers.insert(handler_ref.name(), handler_ref);
    }

    /// Run one command line: the first word is a command, or else a program (a name looked up
    /// in the search path, or a path). Variables (`$NAME`) are put in first, then wildcards in
    /// the other words are expanded.
    pub fn execute(&self, command_line: &str, console: &ConsoleClient) -> bool {
        let command_line = super::env::expand(command_line);
        let parts: Vec<&str> = command_line.split_whitespace().collect();
        if parts.is_empty() {
            return true;
        }

        let cmd_name = parts[0];
        let words = super::glob::expand_all(&parts[1..]);
        let args: Vec<&str> = words.iter().map(String::as_str).collect();
        let args = args.as_slice();

        if let Some(handler) = self.handlers.get(cmd_name) {
            match handler.execute(args, console) {
                Ok(()) => return true,
                Err(err) => {
                    console.write_line(&format!("Error: {}", err));
                    return true;
                }
            }
        }

        if super::commands::run_program(cmd_name, args, console) {
            return true;
        }
        console.write_line(&format!("Unknown command: {}", cmd_name));
        console.write_line("Type 'system help' for available commands.");
        true
    }

    pub fn iter(&self) -> impl Iterator<Item = (&'static str, HandlerPtr)> + '_ {
        self.handlers
            .iter()
            .map(|(&name, handler)| (name, *handler))
    }
}
