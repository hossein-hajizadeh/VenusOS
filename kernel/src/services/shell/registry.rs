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
    /// in the search path, or a path). Variables (`$NAME`) are put in first, then the line is
    /// split into words (quotes, wildcards) and commands joined by `|` (see `line.rs`).
    pub fn execute(&self, command_line: &str, console: &ConsoleClient) -> bool {
        let command_line = super::env::expand(command_line);
        let (stages, background) = match super::line::parse(&command_line) {
            Ok(parsed) => parsed,
            Err(err) => {
                console.write_line(&format!("Error: {}", err));
                return true;
            }
        };
        match stages.as_slice() {
            [] => {}
            [stage] if stage.input.is_none() && stage.output.is_none() && !background => {
                self.run_words(&stage.words, console)
            }
            _ => super::pipeline::run(self, &stages, background, console),
        }
        true
    }

    /// Run one command given as its words: a shell command, or else a program.
    pub fn run_words(&self, words: &[String], console: &ConsoleClient) {
        let Some((name, rest)) = words.split_first() else {
            return;
        };
        let args: Vec<&str> = rest.iter().map(String::as_str).collect();
        if let Some(handler) = self.handlers.get(name.as_str()) {
            if let Err(err) = handler.execute(&args, console) {
                console.write_line(&format!("Error: {}", err));
            }
            return;
        }
        if !super::commands::run_program(name, &args, console) {
            console.write_line(&format!("Unknown command: {}", name));
            console.write_line("Type 'system help' for available commands.");
        }
    }

    /// True if `name` is one of the shell's own commands.
    pub fn has_command(&self, name: &str) -> bool {
        self.handlers.contains_key(name)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&'static str, HandlerPtr)> + '_ {
        self.handlers
            .iter()
            .map(|(&name, handler)| (name, *handler))
    }
}
