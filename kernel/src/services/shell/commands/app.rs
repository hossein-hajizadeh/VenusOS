use alloc::{format, string::String, vec::Vec};

use crate::{
    fs,
    kernel_core::process::{self, apps},
    services::{
        console::ConsoleClient,
        shell::{
            completion::complete_phrases,
            registry::{CommandHandler, CommandResult},
        },
    },
};

/// `app list` / `app run <name>`: start user programs by name.
pub struct AppCommand;

impl CommandHandler for AppCommand {
    fn name(&self) -> &'static str {
        "app"
    }

    fn description(&self) -> &'static str {
        "List and run user programs: app list, app run <name>"
    }

    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        match args {
            ["list"] | ["ls"] => list(console),
            ["run", name] => run(name, console),
            ["install", what] => match apps::install(what) {
                Ok(path) => {
                    let name = fs::file_name(&path).trim_end_matches(".elf");
                    console.write_line(&format!(
                        "Installed to {} (run it with: app run {})",
                        path, name
                    ));
                }
                Err(err) => print_app_error(console, what, err),
            },
            ["remove", name] => match apps::remove(name) {
                Ok(path) => console.write_line(&format!("Removed {}", path)),
                Err(err) => print_app_error(console, name, err),
            },
            _ => {
                console.write_line("Usage:");
                console.write_line("  app list         - show available programs");
                console.write_line("  app run <name>   - start a program shown by app list");
                console.write_line(
                    "  app run <path>   - run an ELF file: /cdromN/... is a CD, else the disk",
                );
                console
                    .write_line("  app install <path|name> - copy a program to /apps on the disk");
                console.write_line("  app remove <name>       - delete an installed program");
            }
        }
        Ok(())
    }

    fn complete(&self, line: &str) -> Option<String> {
        let mut phrases: Vec<String> = Vec::new();
        phrases.push(String::from("app list"));
        for app in apps::list() {
            phrases.push(format!("app run {}", app.name));
        }
        let refs: Vec<&str> = phrases.iter().map(|s| s.as_str()).collect();
        complete_phrases(line, &refs)
    }
}

/// Shortcut for `app run welcome`.
pub struct WelcomeAppCommand;

impl CommandHandler for WelcomeAppCommand {
    fn name(&self) -> &'static str {
        "welcome"
    }

    fn description(&self) -> &'static str {
        "Run the welcome app (same as: app run welcome)"
    }

    fn execute(&self, _args: &[&str], console: &ConsoleClient) -> CommandResult {
        run("welcome", console);
        Ok(())
    }
}

fn list(console: &ConsoleClient) {
    console.write_line("NAME             SOURCE      SIZE");
    for app in apps::list() {
        console.write_line(&format!(
            "{:<16} {:<11} {} bytes",
            app.name,
            app.source.label(),
            app.size
        ));
    }
}

fn run(name: &str, console: &ConsoleClient) {
    let image = match apps::load(name) {
        Ok(image) => image,
        Err(err) => {
            print_app_error(console, name, err);
            return;
        }
    };
    // The program runs in the foreground: the shell waits until it exits, so the keyboard
    // belongs to the program meanwhile and its output is not mixed with the prompt.
    match process::spawn_user_process_from_elf(&image, name) {
        Ok((handle, _task)) => {
            drop(image);
            let code = process::wait(handle.id()).unwrap_or(0);
            if code != 0 {
                console.write_line(&format!("[APP] {} exited with code {}", name, code));
            }
        }
        Err(err) => console.write_line(&format!("[APP] failed to start {}: {:?}", name, err)),
    }
}

fn print_app_error(console: &ConsoleClient, name: &str, err: apps::AppError) {
    match err {
        apps::AppError::UnknownName => console.write_line(&format!(
            "'{}' is not in app list; give a path, e.g. /cdrom/apps/fib.elf",
            name
        )),
        apps::AppError::File(err) => super::fs::print_error(console, name, err),
    }
}
