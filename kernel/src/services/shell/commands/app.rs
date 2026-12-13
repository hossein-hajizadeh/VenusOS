use alloc::{format, string::String, vec::Vec};

use crate::{
    fs,
    process::{self, apps, files::Stdio},
    services::{
        console::{capture, ConsoleClient},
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

/// `kill <pid>`: end a program, such as one started with `&`.
pub struct KillCommand;

impl CommandHandler for KillCommand {
    fn name(&self) -> &'static str {
        "kill"
    }

    fn description(&self) -> &'static str {
        "End a running program: kill <pid...> (top shows the ids)"
    }

    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        if args.is_empty() {
            console.write_line("Usage: kill <pid...>");
        }
        for arg in args {
            // 143: 128 + SIGTERM, what a program ended by `kill` gives on Linux.
            let found = arg.parse().is_ok_and(|pid| process::request_kill(pid, 143));
            if !found {
                console.write_line(&format!("kill: {}: no such program", arg));
            }
        }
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

/// What starting a command did.
pub enum Launch {
    /// A program started and runs now; `finish` waits for it.
    Started(process::ProcessHandle),
    /// It is over already: a script ran, or the program could not start (and the reason was
    /// shown).
    Done,
    /// There is no program with that name.
    NotFound,
}

/// What a program gets as its fd 0, 1 and 2 when the command line does not say: the terminal,
/// except that its output goes where the shell's own output goes while that is caught (a
/// script run with `> file` or `|`; see `console::capture`).
pub fn default_stdio() -> [Stdio; 3] {
    let output = match capture::current() {
        Some(id) => Stdio::PipeWrite(id),
        None => Stdio::Terminal,
    };
    [Stdio::Terminal, output, Stdio::Terminal]
}

/// Start program `name` (a name in the search path, or a path) with `args` after it in its
/// `argv`, in the shell's current folder and with the shell's environment, and wait for it to
/// end. A WebAssembly file runs with the `wasm` program, a `.js` file with the `js` program,
/// and any other file that is not an ELF program runs as a script. False if there is no
/// program with that name.
pub fn run_program(name: &str, args: &[&str], console: &ConsoleClient) -> bool {
    // The program runs in the foreground: the shell waits until it exits, so the keyboard
    // belongs to the program meanwhile and its output is not mixed with the prompt.
    match start_program(name, args, default_stdio(), console) {
        Launch::Started(handle) => {
            finish(name, handle, console);
            true
        }
        Launch::Done => true,
        Launch::NotFound => false,
    }
}

/// Start program `name` like `run_program`, with `stdio` as its fd 0, 1 and 2, without waiting
/// for it. A script runs to its end here.
pub fn start_program(
    name: &str,
    args: &[&str],
    stdio: [Stdio; 3],
    console: &ConsoleClient,
) -> Launch {
    let cwd = cwd::current();
    let image = match apps::load(name, &cwd, &env::path()) {
        Ok(image) => image,
        Err(apps::AppError::UnknownName) => return Launch::NotFound,
        Err(err) => {
            print_app_error(console, name, err);
            return Launch::Done;
        }
    };
    if !image.starts_with(ELF_MAGIC) {
        let path = apps::path_of(name, &cwd, &env::path());
        return match (runner_for(&image, path.as_deref()), path) {
            (Some((runner, kind)), Some(path)) => {
                drop(image);
                start_with(runner, kind, name, &path, args, stdio, console)
            }
            _ => {
                script::run(&image, name, args, console);
                Launch::Done
            }
        };
    }
    let mut argv: Vec<&str> = Vec::with_capacity(args.len() + 1);
    argv.push(name);
    argv.extend_from_slice(args);
    let env = env::for_program();
    let env: Vec<&str> = env.iter().map(String::as_str).collect();
    match process::spawn_user_process_with_stdio(&image, &argv, &env, &cwd, Some(stdio)) {
        Ok((handle, _task)) => Launch::Started(handle),
        Err(process::ProcessError::StdioUnavailable) => {
            console.write_line(&format!(
                "{}: cannot open the file after `<`, `>` or `>>`",
                name
            ));
            Launch::Done
        }
        Err(err) => {
            console.write_line(&format!("[APP] failed to start {}: {:?}", name, err));
            Launch::Done
        }
    }
}

/// Wait until a started program ends; say so if it failed.
pub fn finish(name: &str, handle: process::ProcessHandle, console: &ConsoleClient) {
    let code = process::wait(handle.id()).unwrap_or(0);
    // 141: it stopped because the program after `|` stopped reading (linux::files::write).
    if code != 0 && code != 141 {
        console.write_line(&format!("[APP] {} exited with code {}", name, code));
    }
}

/// True if `name` is a script: the shell runs it itself, line by line, so it cannot read what
/// a `|` or `<` gives it.
pub fn is_script(name: &str) -> bool {
    let Some(path) = apps::path_of(name, &cwd::current(), &env::path()) else {
        return false;
    };
    let mut head = [0u8; 4];
    let n = fs::open(&path)
        .and_then(|file| file.read_at(0, &mut head))
        .unwrap_or(0);
    !head[..n].starts_with(ELF_MAGIC) && runner_for(&head[..n], Some(&path)).is_none()
}

/// The program that runs a file that is not an ELF program (`wasm`, `js`), and what the file
/// is, from its first bytes and its path.
fn runner_for(image: &[u8], path: Option<&str>) -> Option<(&'static str, &'static str)> {
    if image.starts_with(WASM_MAGIC) {
        Some((WASM_RUNNER, "a WebAssembly program"))
    } else if path.is_some_and(|path| path.ends_with(JS_SUFFIX)) {
        Some((JS_RUNNER, "a JavaScript program"))
    } else if path.is_some_and(|path| path.ends_with(DOTNET_SUFFIX)) {
        Some((WASM_RUNNER, "a .NET program"))
    } else {
        None
    }
}

/// Start file `path` with the program `runner` that understands it, as
/// `runner path args...`.
fn start_with(
    runner: &str,
    kind: &str,
    name: &str,
    path: &str,
    args: &[&str],
    stdio: [Stdio; 3],
    console: &ConsoleClient,
) -> Launch {
    let mut runner_args: Vec<&str> = Vec::with_capacity(args.len() + 1);
    runner_args.push(path);
    runner_args.extend_from_slice(args);
    match start_program(runner, &runner_args, stdio, console) {
        Launch::NotFound => {
            console.write_line(&format!(
                "{}: {}, but there is no `{}` program to run it",
                name, kind, runner
            ));
            Launch::Done
        }
        launch => launch,
    }
}

/// The first four bytes of every ELF file.
const ELF_MAGIC: &[u8] = &[0x7F, b'E', b'L', b'F'];
/// The first four bytes of every WebAssembly file.
const WASM_MAGIC: &[u8] = &[0, b'a', b's', b'm'];
/// The program that runs WebAssembly files (userland/runtimes/wasm, on the apps CD).
const WASM_RUNNER: &str = "wasm";
/// JavaScript files end with this, and run with the `js` program (userland/runtimes/js).
const JS_SUFFIX: &str = ".js";
const JS_RUNNER: &str = "js";
/// .NET programs (C#, from examples/csharp) end with this; `wasm` runs them with .NET's runtime for
/// WebAssembly.
const DOTNET_SUFFIX: &str = ".dll";

fn print_app_error(console: &ConsoleClient, name: &str, err: apps::AppError) {
    match err {
        apps::AppError::UnknownName => console.write_line(&format!(
            "'{}' is not a program in the path (see: path, app list); give a path, e.g. ./{}.elf",
            name, name
        )),
        apps::AppError::File(err) => super::fs::print_error(console, name, err),
    }
}
