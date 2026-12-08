//! Runs JavaScript on VenusOS with QuickJS, Fabrice Bellard's small JavaScript engine (through
//! the rquickjs crate, MIT). The engine is C; it is built with musl like the C programs.
//!
//! ```text
//! js hello.js one two        run a script; it sees ["one", "two"] as scriptArgs
//! js -e "1 + 2"              run the text after -e and print the result
//! js                         type JavaScript line by line; an empty line ends
//! ```
//!
//! Besides the language itself (objects, classes, closures, JSON, Math, promises, ...), a
//! script has `console.log` and `console.error`, `print`, `readFile(path)`, `writeFile(path,
//! text)`, `exit(code)` and `scriptArgs`.
use std::io::{self, BufRead, Write};
use std::{env, fs, process};

use rquickjs::{prelude::Rest, CatchResultExt, Coerced, Context, Ctx, Function, Runtime, Value};

/// The parts of the global object written in JavaScript: `console`, and how values are shown.
const PRELUDE: &str = r#"
globalThis.show = (value) => {
    if (typeof value === "string") return value;
    if (typeof value === "function") return "[function " + (value.name || "anonymous") + "]";
    if (value instanceof Error) return value.name + ": " + value.message;
    if (typeof value === "object" && value !== null) {
        try { return JSON.stringify(value); } catch (e) { return String(value); }
    }
    return String(value);
};
globalThis.console = {
    log: (...values) => __write(1, values.map(show).join(" ")),
    error: (...values) => __write(2, values.map(show).join(" ")),
};
globalThis.print = console.log;
"#;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("-e") => match args.get(1) {
            Some(text) => run(text, "<-e>", &args[2..], true),
            None => usage(),
        },
        Some(option) if option.starts_with('-') => usage(),
        Some(path) => match fs::read_to_string(path) {
            Ok(text) => run(&text, path, &args[1..], false),
            Err(err) => {
                eprintln!("js: {}: {}", path, err);
                1
            }
        },
        None => repl(),
    };
    process::exit(code);
}

fn usage() -> i32 {
    eprintln!("usage: js <file.js> [arguments]");
    eprintln!("       js -e <code>          run code and print its result");
    eprintln!("       js                    type JavaScript line by line");
    2
}

/// Run one script; print its result if `show_result`. Returns the exit code.
fn run(source: &str, name: &str, script_args: &[String], show_result: bool) -> i32 {
    let (_runtime, context) = match engine(script_args) {
        Ok(engine) => engine,
        Err(err) => {
            eprintln!("js: {}", err);
            return 1;
        }
    };
    let ok = context.with(|ctx| evaluate(&ctx, source, name, show_result));
    if ok {
        0
    } else {
        1
    }
}

/// Read lines and run each, showing its result, in one engine so names stay defined.
fn repl() -> i32 {
    let (_runtime, context) = match engine(&[]) {
        Ok(engine) => engine,
        Err(err) => {
            eprintln!("js: {}", err);
            return 1;
        }
    };
    println!("QuickJS on VenusOS. Type JavaScript; an empty line ends.");
    let stdin = io::stdin();
    loop {
        print!("js> ");
        let _ = io::stdout().flush();
        let mut line = String::new();
        match stdin.lock().read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) if line.trim().is_empty() => break,
            Ok(_) => {}
        }
        context.with(|ctx| evaluate(&ctx, &line, "<input>", true));
    }
    0
}

/// A new engine with the VenusOS globals.
fn engine(script_args: &[String]) -> rquickjs::Result<(Runtime, Context)> {
    let runtime = Runtime::new()?;
    let context = Context::full(&runtime)?;
    context.with(|ctx| -> rquickjs::Result<()> {
        let globals = ctx.globals();
        globals.set("__write", Function::new(ctx.clone(), write)?)?;
        globals.set("readFile", Function::new(ctx.clone(), read_file)?)?;
        globals.set("writeFile", Function::new(ctx.clone(), write_file)?)?;
        globals.set("exit", Function::new(ctx.clone(), exit)?)?;
        globals.set("scriptArgs", script_args.to_vec())?;
        ctx.eval::<(), _>(PRELUDE)?;
        Ok(())
    })?;
    Ok((runtime, context))
}

/// Run `source`, then what its promises left to do (`.then` callbacks, async functions). On an
/// exception print it with where it happened, and return false.
fn evaluate(ctx: &Ctx, source: &str, name: &str, show_result: bool) -> bool {
    let result = ctx.eval::<Value, _>(source).catch(ctx);
    if let Err(err) = ctx.drain_jobs() {
        eprintln!("{}: in a promise: {:?}", name, err);
        return false;
    }
    match result {
        Ok(value) => {
            if show_result && !value.is_undefined() {
                let show: rquickjs::Result<Function> = ctx.globals().get("show");
                if let Ok(text) = show.and_then(|show| show.call::<_, String>((value,))) {
                    println!("{}", text);
                }
            }
            true
        }
        Err(err) => {
            eprintln!("{}: {}", name, err);
            false
        }
    }
}

/// `exit(code)`: end the program now.
fn exit(code: i32) {
    process::exit(code);
}

/// `__write(fd, text)`: a line to the screen, fd 1 normal output, 2 errors.
fn write(fd: i32, text: Coerced<String>) {
    if fd == 2 {
        eprintln!("{}", text.0);
    } else {
        println!("{}", text.0);
    }
}

/// `readFile(path)`: the whole file as text; throws if it cannot be read.
fn read_file(ctx: Ctx, path: String) -> rquickjs::Result<String> {
    fs::read_to_string(&path).map_err(|err| throw(&ctx, &path, err))
}

/// `writeFile(path, ...parts)`: make or replace the file with the parts joined.
fn write_file(ctx: Ctx, path: String, parts: Rest<Coerced<String>>) -> rquickjs::Result<()> {
    let text: String = parts.0.into_iter().map(|part| part.0).collect();
    fs::write(&path, text).map_err(|err| throw(&ctx, &path, err))
}

fn throw(ctx: &Ctx, path: &str, err: io::Error) -> rquickjs::Error {
    rquickjs::Exception::throw_message(ctx, &format!("{}: {}", path, err))
}
