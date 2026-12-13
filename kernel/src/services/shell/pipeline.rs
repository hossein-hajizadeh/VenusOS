//! Running a command line with `|`, `<`, `>`, `>>` or `&` (see `line.rs`).
//!
//! The programs of a line all start before the shell waits for any of them, joined by pipes
//! (`ipc::pipe`): each one's fd 1 is the next one's fd 0, so they run side by side and
//! a long output flows through a small buffer. `< file` is the first program's fd 0, `> file`
//! the last one's fd 1.
//!
//! The shell's own commands (`fs ls`, `echo`) and scripts run inside the shell, not as
//! programs. Their output is caught (`console::capture`) into a pipe that has no size limit,
//! because the next program only starts after them. They do not read input, so they may only
//! come first.

use alloc::{format, string::String, vec::Vec};

use super::{
    commands::{self, Launch},
    line::Stage,
    registry::CommandRegistry,
};
use crate::{
    fs,
    ipc::pipe::{self, PipeId, PIPE_CAPACITY, UNBOUNDED},
    process::files::Stdio,
    services::console::{capture, ConsoleClient},
};

/// Run the commands of one line. In the background the shell does not wait for them, and they
/// get no input unless the line gives it: the keyboard stays the shell's.
pub fn run(
    registry: &CommandRegistry,
    stages: &[Stage],
    background: bool,
    console: &ConsoleClient,
) {
    if let Err(err) = check(registry, stages, background) {
        console.write_line(&format!("Error: {}", err));
        return;
    }
    let last = stages.len() - 1;
    if let Some((path, false)) = &stages[last].output {
        if fs::write_file(path, &[]).is_err() {
            console.write_line(&format!("Error: cannot write {}", path));
            return;
        }
    }

    let mut input = match &stages[0].input {
        Some(path) => Stdio::read_file(path),
        None if background => Stdio::read_file("/dev/null"),
        None => Stdio::Terminal,
    };
    // The pipe ends the shell holds until every program has started, so that no program sees
    // a pipe without a reader or writer while the next one is still being started.
    let mut held: Vec<(PipeId, bool)> = Vec::new();
    let mut started = Vec::new();
    for (i, stage) in stages.iter().enumerate() {
        let name = stage.words[0].as_str();
        let args: Vec<&str> = stage.words[1..].iter().map(String::as_str).collect();
        let in_shell = runs_in_shell(registry, name);

        if in_shell {
            // Caught into a pipe the shell reads; it is all there once the command returns.
            let caught = pipe::create(UNBOUNDED);
            pipe::open(caught, false);
            pipe::open(caught, true);
            capture::begin(caught);
            registry.run_words(&stage.words, console);
            capture::end();
            pipe::close(caught, true);
            match &stage.output {
                Some((path, _)) => {
                    let text = read_all(caught);
                    pipe::close(caught, false);
                    if append(path, &text).is_err() {
                        console.write_line(&format!("Error: cannot write {}", path));
                    }
                }
                None if i == last => {
                    // Only `<` was given, which `check` refuses; nothing to do.
                    pipe::close(caught, false);
                }
                None => {
                    held.push((caught, false));
                    input = Stdio::PipeRead(caught);
                }
            }
            continue;
        }

        let (output, next) = match &stage.output {
            Some((path, _)) => (Stdio::append_file(path), None),
            None if i == last => (commands::default_stdio()[1].clone(), None),
            None => {
                let joint = pipe::create(PIPE_CAPACITY);
                pipe::open(joint, false);
                pipe::open(joint, true);
                held.push((joint, false));
                held.push((joint, true));
                (Stdio::PipeWrite(joint), Some(joint))
            }
        };
        let stdio = [input.clone(), output, Stdio::Terminal];
        match commands::start_program(name, &args, stdio, console) {
            Launch::Started(handle) => started.push((name, handle)),
            Launch::Done => {}
            Launch::NotFound => {
                console.write_line(&format!("Unknown command: {}", name));
                break;
            }
        }
        if let Some(joint) = next {
            input = Stdio::PipeRead(joint);
        }
    }

    for (id, writer) in held {
        pipe::close(id, writer);
    }
    for (name, handle) in started {
        if background {
            console.write_line(&format!("[{}] {}", handle.id().raw(), name));
        } else {
            commands::finish(name, handle, console);
        }
    }
}

/// Refuse what cannot work, before anything runs.
fn check(registry: &CommandRegistry, stages: &[Stage], background: bool) -> Result<(), String> {
    let last = stages.len() - 1;
    for (i, stage) in stages.iter().enumerate() {
        let name = stage.words[0].as_str();
        if i > 0 && stage.input.is_some() {
            return Err(String::from(
                "only the first command can read a file with `<`",
            ));
        }
        if i < last && stage.output.is_some() {
            return Err(String::from(
                "only the last command can write to a file with `>` or `>>`",
            ));
        }
        if background && runs_in_shell(registry, name) {
            return Err(format!(
                "{} runs inside the shell, so it cannot run in the background",
                name
            ));
        }
        if runs_in_shell(registry, name) && (i > 0 || stage.input.is_some()) {
            return Err(format!(
                "{} does not read input, so it cannot come after `|` or take `<`",
                name
            ));
        }
    }
    Ok(())
}

/// A shell command or a script: it runs inside the shell instead of as a program.
fn runs_in_shell(registry: &CommandRegistry, name: &str) -> bool {
    registry.has_command(name) || commands::is_script(name)
}

/// Everything in a pipe that has no writer left.
fn read_all(id: PipeId) -> Vec<u8> {
    let mut data = Vec::new();
    let mut chunk = [0u8; 512];
    loop {
        let n = pipe::read(id, &mut chunk);
        if n == 0 {
            return data;
        }
        data.extend_from_slice(&chunk[..n]);
    }
}

/// Add `data` at the end of the file at `path`, making it if needed.
fn append(path: &str, data: &[u8]) -> Result<(), fs::Error> {
    match fs::open(path) {
        Ok(file) => file.write_at(file.size()?, data).map(|_| ()),
        Err(_) => fs::write_file(path, data),
    }
}
