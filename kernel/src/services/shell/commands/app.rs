use alloc::{format, string::String, vec::Vec};

use crate::{
    fs,
    kernel_core::process::{self, apps},
    services::{
        console::ConsoleClient,
        shell::{
            completion::complete_phrases,
            cwd,
            registry::{CommandHandler, CommandResult},
        },
    },
};

/// `app list` / `app run <name>`: the programs the shell knows, and starting them.
pub struct AppCommand;

impl CommandHandler for AppCommand {
    fn name(&self) -> &'static str {
        "app"
    }

    fn description(&self) -> &'static str {
        "Programs: app list, app run <name> [args], app install, app remove"
    }

    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        match args {
            ["list"] | ["ls"] => list(console),
            ["run", name, rest @ ..] => {
                if !run_program(name, rest, console) {
                    print_app_error(console, name, apps::AppError::UnknownName);
                }
            }
            ["install", what] => match apps::install(what, &cwd::current()) {
                Ok(path) => {
                    let name = fs::file_name(&path).trim_end_matches(".elf");
                    console.write_line(&format!("Installed to {} (run it with: {})", path, name));
                }
                Err(err) => print_app_error(console, what, err),
            },
            ["remove", name] => match apps::remove(name) {
                Ok(path) => console.write_line(&format!("Removed {}", path)),
                Err(err) => print_app_error(console, name, err),
            },
            _ => {
                console.write_line("Usage (a program also runs by its name alone: fib 10):");
                console
                    .write_line("  app list                - show the programs and where they are");
                console.write_line("  app run <name> [args]   - start a program by name");
                console.write_line("  app run <path> [args]   - run an ELF file, e.g. ./hello.elf");
                console
                    .write_line("  app install <path|name> - copy a program to /apps on the disk");
                console.write_line("  app remove <name>       - delete an installed program");
                console
                    .write_line("  path                    - show where programs are looked for");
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

/// `path`: show or set the folders where a program's name is looked for (`PATH` on Linux).
pub struct PathCommand;

impl CommandHandler for PathCommand {
    fn name(&self) -> &'static str {
        "path"
    }

    fn description(&self) -> &'static str {
        "Show or set where programs are looked for: path [dir:dir:...]"
    }

    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        match args {
            [] => {}
            ["default"] => apps::set_search_path(apps::DEFAULT_PATH),
            [dirs] => {
                let dirs: Vec<String> = dirs.split(':').map(cwd::absolute).collect();
                apps::set_search_path(&dirs.join(":"));
            }
            _ => console.write_line("Usage: path [dir:dir:...] | path default"),
        }
        console.write_line(&format!("PATH={}", apps::search_path()));
        Ok(())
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
        run_program("welcome", &[], console);
        Ok(())
    }
}

fn list(console: &ConsoleClient) {
    console.write_line("NAME             SIZE          FROM");
    for app in apps::list() {
        console.write_line(&format!(
            "{:<16} {:<13} {}",
            app.name,
            format!("{} bytes", app.size),
            app.source.label()
        ));
    }
}

/// Start program `name` (a name in the search path, or a path) with `args` after it in its
/// `argv`, in the shell's current folder, and wait for it to end. False if there is no program
/// with that name.
pub fn run_program(name: &str, args: &[&str], console: &ConsoleClient) -> bool {
    let cwd = cwd::current();
    let image = match apps::load(name, &cwd) {
        Ok(image) => image,
        Err(apps::AppError::UnknownName) => return false,
        Err(err) => {
            print_app_error(console, name, err);
            return true;
        }
    };
    let mut argv: Vec<&str> = Vec::with_capacity(args.len() + 1);
    argv.push(name);
    argv.extend_from_slice(args);
    // The program runs in the foreground: the shell waits until it exits, so the keyboard
    // belongs to the program meanwhile and its output is not mixed with the prompt.
    match process::spawn_user_process_from_elf(&image, &argv, &cwd) {
        Ok((handle, _task)) => {
            drop(image);
            let code = process::wait(handle.id()).unwrap_or(0);
            if code != 0 {
                console.write_line(&format!("[APP] {} exited with code {}", name, code));
            }
        }
        Err(err) => console.write_line(&format!("[APP] failed to start {}: {:?}", name, err)),
    }
    true
}

fn print_app_error(console: &ConsoleClient, name: &str, err: apps::AppError) {
    match err {
        apps::AppError::UnknownName => console.write_line(&format!(
            "'{}' is not a program in the path (see: path, app list); give a path, e.g. ./{}.elf",
            name, name
        )),
        apps::AppError::File(err) => super::fs::print_error(console, name, err),
    }
}
