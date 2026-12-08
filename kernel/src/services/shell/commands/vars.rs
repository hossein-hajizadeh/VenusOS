use alloc::{format, string::String};

use crate::services::{
    console::{self, ConsoleClient},
    shell::{
        env,
        registry::{CommandHandler, CommandResult},
    },
};

/// `set` / `export`: show or change the environment variables.
pub struct SetCommand {
    name: &'static str,
}

impl SetCommand {
    pub const fn new(name: &'static str) -> Self {
        Self { name }
    }
}

impl CommandHandler for SetCommand {
    fn name(&self) -> &'static str {
        self.name
    }

    fn description(&self) -> &'static str {
        "Environment variables: set (show all), set NAME=value, set NAME= (remove)"
    }

    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        if args.is_empty() {
            for (name, value) in env::all() {
                console.write_line(&format!("{}={}", name, value));
            }
            return Ok(());
        }
        // The value may have spaces: `set GREETING=hello there`.
        let text: String = args.join(" ");
        match text.split_once('=') {
            Some((name, value)) if env::valid_name(name) && name != "PWD" => env::set(name, value),
            Some((name, _)) => console.write_line(&format!("{}: not a name that can be set", name)),
            None => match env::get(&text) {
                Some(value) => console.write_line(&format!("{}={}", text, value)),
                None => console.write_line(&format!("{} is not set", text)),
            },
        }
        Ok(())
    }
}

/// `unset NAME...`: remove environment variables.
pub struct UnsetCommand;

impl CommandHandler for UnsetCommand {
    fn name(&self) -> &'static str {
        "unset"
    }

    fn description(&self) -> &'static str {
        "Remove environment variables: unset NAME..."
    }

    fn execute(&self, args: &[&str], _console: &ConsoleClient) -> CommandResult {
        for name in args {
            env::set(name, "");
        }
        Ok(())
    }
}

/// `echo text`: print a line (variables and wildcards are already expanded).
/// `history`: the earlier commands, numbered for `!n`; `history -c` forgets them.
pub struct HistoryCommand;

impl CommandHandler for HistoryCommand {
    fn name(&self) -> &'static str {
        "history"
    }

    fn description(&self) -> &'static str {
        "Earlier commands: history, !n runs number n, !! the last, history -c clears"
    }

    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        match args {
            [] => {
                for (number, command) in console::history_entries().iter().enumerate() {
                    console.write_line(&format!("{:4}  {}", number + 1, command));
                }
            }
            ["-c"] => console::clear_history(),
            _ => console.write_line("Usage: history, or history -c to clear it"),
        }
        Ok(())
    }
}

pub struct EchoCommand;

impl CommandHandler for EchoCommand {
    fn name(&self) -> &'static str {
        "echo"
    }

    fn description(&self) -> &'static str {
        "Print a line: echo text (echo $PATH shows a variable)"
    }

    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        console.write_line(&args.join(" "));
        Ok(())
    }
}
