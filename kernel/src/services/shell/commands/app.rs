use alloc::{format, string::String, vec::Vec};

use crate::{
    fs,
    kernel_core::process::{self, apps},
    services::{
        console::ConsoleClient,
        shell::{
            completion::complete_phrases,
            cwd, env,
            registry::{CommandHandler, CommandResult},
            script,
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
            ["install", what] => match apps::install(what, &cwd::current(), &env::path()) {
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
        for app in apps::list(&env::path()) {
            phrases.push(format!("app run {}", app.name));
        }
        let refs: Vec<&str> = phrases.iter().map(|s| s.as_str()).collect();
        complete_phrases(line, &refs)
    }
}

/// `path`: show or set the folders where a program's name is looked for: the `PATH` variable.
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
            ["default"] => env::set("PATH", apps::DEFAULT_PATH),
            [dirs] => {
                let dirs: Vec<String> = dirs.split(':').map(cwd::absolute).collect();
                env::set("PATH", &dirs.join(":"));
            }
            _ => console.write_line("Usage: path [dir:dir:...] | path default"),
        }
        console.write_line(&format!("PATH={}", env::path()));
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
    for app in apps::list(&env::path()) {
        console.write_line(&format!(
            "{:<16} {:<13} {}",
            app.name,
            format!("{} bytes", app.size),
            app.source.label()
        ));
    }
}

/// Start program `name` (a name in the search path, or a path) with `args` after it in its
/// `argv`, in the shell's current folder and with the shell's environment, and wait for it to
/// end. A WebAssembly file runs with the `wasm` program, a `.js` file with the `js` program,
/// and any other file that is not an ELF program runs as a script. False if there is no
/// program with that name.
pub fn run_program(name: &str, args: &[&str], console: &ConsoleClient) -> bool {
    let cwd = cwd::current();
    let image = match apps::load(name, &cwd, &env::path()) {
        Ok(image) => image,
        Err(apps::AppError::UnknownName) => return false,
        Err(err) => {
            print_app_error(console, name, err);
            return true;
        }
    };
    if !image.starts_with(ELF_MAGIC) {
        let path = apps::path_of(name, &cwd, &env::path());
        let runner = if image.starts_with(WASM_MAGIC) {
            Some((WASM_RUNNER, "a WebAssembly program"))
        } else if path
            .as_deref()
            .is_some_and(|path| path.ends_with(JS_SUFFIX))
        {
            Some((JS_RUNNER, "a JavaScript program"))
        } else {
            None
        };
        match (runner, path) {
            (Some((runner, kind)), Some(path)) => {
                drop(image);
                run_with(runner, kind, name, &path, args, console);
            }
            _ => script::run(&image, name, args, console),
        }
        return true;
    }
    let mut argv: Vec<&str> = Vec::with_capacity(args.len() + 1);
    argv.push(name);
    argv.extend_from_slice(args);
    let env = env::for_program();
    let env: Vec<&str> = env.iter().map(String::as_str).collect();
    // The program runs in the foreground: the shell waits until it exits, so the keyboard
    // belongs to the program meanwhile and its output is not mixed with the prompt.
    match process::spawn_user_process_from_elf(&image, &argv, &env, &cwd) {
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

/// Run file `path` with the program `runner` that understands it (`wasm`, `js`), as
/// `runner path args...`.
fn run_with(
    runner: &str,
    kind: &str,
    name: &str,
    path: &str,
    args: &[&str],
    console: &ConsoleClient,
) {
    let mut runner_args: Vec<&str> = Vec::with_capacity(args.len() + 1);
    runner_args.push(path);
    runner_args.extend_from_slice(args);
    if !run_program(runner, &runner_args, console) {
        console.write_line(&format!(
            "{}: {}, but there is no `{}` program to run it",
            name, kind, runner
        ));
    }
}

/// The first four bytes of every ELF file.
const ELF_MAGIC: &[u8] = &[0x7F, b'E', b'L', b'F'];
/// The first four bytes of every WebAssembly file.
const WASM_MAGIC: &[u8] = &[0, b'a', b's', b'm'];
/// The program that runs WebAssembly files (rust_apps/src/bin/wasm.rs, on the apps CD).
const WASM_RUNNER: &str = "wasm";
/// JavaScript files end with this, and run with the `js` program (rust_apps/src/bin/js.rs).
const JS_SUFFIX: &str = ".js";
const JS_RUNNER: &str = "js";

fn print_app_error(console: &ConsoleClient, name: &str, err: apps::AppError) {
    match err {
        apps::AppError::UnknownName => console.write_line(&format!(
            "'{}' is not a program in the path (see: path, app list); give a path, e.g. ./{}.elf",
            name, name
        )),
        apps::AppError::File(err) => super::fs::print_error(console, name, err),
    }
}
