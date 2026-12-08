//! Runs WebAssembly programs on VenusOS with the wasmi interpreter.
//!
//! ```text
//! wasm hello.wasm one two      a WASI program (C or Rust built for wasm32-wasip1): runs _start
//! wasm add.wat add 2 3         any module, .wasm or .wat text: calls the function `add`
//! ```
//!
//! A WASI program gets its arguments, the environment, the terminal as fd 0, 1 and 2, and the
//! whole file tree from `/`. A module that imports nothing from WASI gets nothing.
use std::{env, fs, process};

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
    match run(&args[1], &args[2..]) {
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
