//! Runs WebAssembly programs on VenusOS with the wasmi interpreter.
//!
//! ```text
//! wasm hello.wasm one two      a WASI program (C or Rust built for wasm32-wasip1): runs _start
//! wasm add.wat add 2 3         any module, .wasm or .wat text: calls the function `add`
//! wasm calc.dll 2+3            a C# program, with .NET's runtime for WASI (see `dotnet`)
//! ```
//!
//! A WASI program gets its arguments, the environment, the terminal as fd 0, 1 and 2, and the
//! whole file tree from `/`. A module that imports nothing from WASI gets nothing.
use std::{
    env, fs,
    path::{Path, PathBuf},
    process,
};

use wasmi::{Engine, Extern, Func, Linker, Module, Store, Val, ValType};
use wasmi_wasi::{ambient_authority, Dir, WasiCtx, WasiCtxBuilder};

const WASI_MODULE: &str = "wasi_snapshot_preview1";

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: wasm <file.wasm|file.wat> [arguments]");
        eprintln!("       wasm <module> <function> [numbers]   call one function");
        process::exit(2);
    }
    let result = if args[1].ends_with(".dll") {
        dotnet(&args[1], &args[2..])
    } else {
        run(&args[1], &args[2..])
    };
    match result {
        Ok(code) => process::exit(code),
        Err(err) => {
            eprintln!("wasm: {}: {}", args[1], err);
            process::exit(1);
        }
    }
}

fn run(path: &str, rest: &[String]) -> Result<i32, String> {
    let bytes = fs::read(path).map_err(|err| err.to_string())?;
    let engine = Engine::default();
    let module = Module::new(&engine, &bytes).map_err(|err| err.to_string())?;
    let uses_wasi = module
        .imports()
        .any(|import| import.module() == WASI_MODULE);

    let mut linker = Linker::<Option<WasiCtx>>::new(&engine);
    let mut store = Store::new(&engine, None);
    if uses_wasi {
        let mut program_args = vec![String::from(path)];
        program_args.extend(rest.iter().cloned());
        store.data_mut().replace(wasi_context(&program_args)?);
        wasmi_wasi::add_to_linker(&mut linker, |ctx: &mut Option<WasiCtx>| {
            ctx.as_mut().expect("WASI context")
        })
        .map_err(|err| err.to_string())?;
    }
    let instance = linker
        .instantiate_and_start(&mut store, &module)
        .map_err(|err| err.to_string())?;

    if let Some(start) = instance.get_func(&store, "_start") {
        return match start.call(&mut store, &[], &mut []) {
            Ok(()) => Ok(0),
            Err(err) => match err.i32_exit_status() {
                Some(code) => Ok(code),
                None => Err(err.to_string()),
            },
        };
    }
    let Some((name, numbers)) = rest.split_first() else {
        let exports: Vec<&str> = module.exports().map(|export| export.name()).collect();
        return Err(format!("no _start; name a function to call: {:?}", exports));
    };
    let func = match instance.get_export(&store, name) {
        Some(Extern::Func(func)) => func,
        _ => return Err(format!("no function named {}", name)),
    };
    call(&mut store, func, numbers)?;
    Ok(0)
}

/// Run a .NET program (a C# one, from examples/csharp). .NET's runtime for WASI is `dotnet.wasm`, and
/// it loads the program and the libraries from the folder `managed` next to it, relative to the
/// current folder. So this finds that runtime folder, makes it the current folder, and runs
/// `dotnet.wasm <name> args`. The runtime is next to the program, one folder up from a program
/// in `managed`, or in `../dotnet`: the apps CD has it in `/dotnet` and the programs in `/apps`,
/// with a copy in `/dotnet/managed`, which is the one that runs.
fn dotnet(dll: &str, rest: &[String]) -> Result<i32, String> {
    let dll = env::current_dir().map_err(|err| err.to_string())?.join(dll);
    let name = dll
        .file_stem()
        .and_then(|stem| stem.to_str())
        .ok_or("not a program name")?
        .to_string();
    let dir = dll.parent().unwrap_or(Path::new("/"));
    let runtime = runtime_folder(dir).ok_or(
        "the .NET runtime is not here: dotnet.wasm and its folder managed must be next to the \
         program, one folder up, or in ../dotnet",
    )?;
    if !runtime
        .join("managed")
        .join(format!("{}.dll", name))
        .is_file()
    {
        return Err(format!(
            "{} has no {}.dll in managed, where the runtime loads programs from",
            runtime.display(),
            name
        ));
    }
    env::set_current_dir(&runtime).map_err(|err| err.to_string())?;
    // The runtime here has no ICU, the library for each language's rules: use the invariant
    // ones (dates and numbers as in English).
    if env::var_os("DOTNET_SYSTEM_GLOBALIZATION_INVARIANT").is_none() {
        env::set_var("DOTNET_SYSTEM_GLOBALIZATION_INVARIANT", "1");
    }
    let mut runtime_args = vec![name];
    runtime_args.extend(rest.iter().cloned());
    run("dotnet.wasm", &runtime_args)
}

/// The folder with `dotnet.wasm` for a program in `dir` (see `dotnet`).
fn runtime_folder(dir: &Path) -> Option<PathBuf> {
    let parent = dir.parent().unwrap_or(dir);
    [
        dir.to_path_buf(),
        parent.to_path_buf(),
        parent.join("dotnet"),
    ]
    .into_iter()
    .find(|candidate| candidate.join("dotnet.wasm").is_file())
}

/// Call `func` with `numbers` as its arguments and print what it returns.
fn call(store: &mut Store<Option<WasiCtx>>, func: Func, numbers: &[String]) -> Result<(), String> {
    let ty = func.ty(&*store);
    if ty.params().len() != numbers.len() {
        return Err(format!("the function takes {} numbers", ty.params().len()));
    }
    let params = ty
        .params()
        .iter()
        .zip(numbers)
        .map(|(ty, text)| parse(ty, text))
        .collect::<Result<Vec<Val>, String>>()?;
    let mut results: Vec<Val> = ty
        .results()
        .iter()
        .map(|ty| Val::default_for_ty(*ty))
        .collect();
    func.call(&mut *store, &params, &mut results)
        .map_err(|err| err.to_string())?;
    for result in results {
        match result {
            Val::I32(n) => println!("{}", n),
            Val::I64(n) => println!("{}", n),
            Val::F32(n) => println!("{}", f32::from(n)),
            Val::F64(n) => println!("{}", f64::from(n)),
            other => println!("{:?}", other),
        }
    }
    Ok(())
}

fn parse(ty: &ValType, text: &str) -> Result<Val, String> {
    let bad = || format!("{} is not a number", text);
    Ok(match ty {
        ValType::I32 => Val::I32(text.parse().map_err(|_| bad())?),
        ValType::I64 => Val::I64(text.parse().map_err(|_| bad())?),
        ValType::F32 => Val::F32(text.parse::<f32>().map_err(|_| bad())?.into()),
        ValType::F64 => Val::F64(text.parse::<f64>().map_err(|_| bad())?.into()),
        other => return Err(format!("cannot pass a {:?} from the command line", other)),
    })
}

/// The WASI side: arguments, environment, terminal, and the folders it may use: `/`, and the
/// current folder as `.`, so that relative paths start there (as with `wasmtime --dir .`).
fn wasi_context(args: &[String]) -> Result<WasiCtx, String> {
    let root = Dir::open_ambient_dir("/", ambient_authority()).map_err(|err| err.to_string())?;
    let mut builder = WasiCtxBuilder::new();
    builder
        .inherit_stdio()
        .args(args)
        .map_err(|err| err.to_string())?
        .inherit_env()
        .map_err(|err| err.to_string())?
        .preopened_dir(root, "/")
        .map_err(|err| err.to_string())?;
    if let Ok(cwd) = std::env::current_dir() {
        if cwd != std::path::Path::new("/") {
            let here =
                Dir::open_ambient_dir(&cwd, ambient_authority()).map_err(|err| err.to_string())?;
            builder
                .preopened_dir(here, ".")
                .map_err(|err| err.to_string())?;
        }
    }
    Ok(builder.build())
}
