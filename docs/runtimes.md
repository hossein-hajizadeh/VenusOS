[Documentation](README.md)

# Rust, WebAssembly, C# and JavaScript

## Rust programs with the standard library

The Rust programs in `examples/rust-no-std/` are `no_std`: they talk to the kernel through its own
`int 0x80` calls and have no heap. The ones in `userland/` and `examples/rust/` are ordinary Rust
programs with the whole standard library (`Vec`, `HashMap`, `String`, `println!`, `std::fs`,
`std::env`), built for `x86_64-unknown-linux-musl`: static and position-independent like the C
programs, and running on the same Linux system calls. `rs_hello` shows them.

```sh
make apps-iso
```

## WebAssembly

`wasm` (`userland/runtimes/wasm`) runs WebAssembly programs with
[wasmi](https://github.com/wasmi-labs/wasmi), an interpreter written in Rust, and
[WASI](https://wasi.dev/) preview 1 from `wasmi_wasi`. The interpreter is an ordinary user
program, so the kernel only had to answer the Linux calls it makes. A WASI program gets its
arguments, the environment, the terminal and the whole file tree (`/`):

```
wasm_hello one two                    # a .wasm file in the search path runs by its name
wasm /media/cdrom1/apps/wasm_hello.wasm one two
wasm_files                            # writes, reads, appends to and deletes a file
wasm /media/cdrom/apps/add.wat add 2 3          # a module in text form: call one function
wasm /media/cdrom/apps/add.wat factorial 20
```

The programs in `examples/rust-wasm/` are Rust built for `wasm32-wasip1`; C built with wasi-sdk works the same way. Being an
interpreter, it is slower than a native program, and there are no threads or sockets.

## C#

C# runs on VenusOS through WebAssembly: .NET 8 can build a program for WASI, and its runtime
(Mono) is itself a WebAssembly file, `dotnet.wasm`, so the `wasm` program above runs it. The
apps CD has `cscalc`, a calculator (`examples/csharp/cscalc`); a `.dll` in the search path runs by its
name, like a `.wasm` file:

```
cscalc "2 + 3 * 4"           # 14
cscalc                       # one expression a line: 1/3, sqrt(2)^2, 2^3^2, ans + 1 ...
echo 6*7 | cscalc            # it reads from a pipe too
```

`make apps-iso` builds the programs in `examples/csharp/` with `dotnet build` and puts each in `/apps`
as `<name>.dll`, and .NET's runtime in `/dotnet`: `dotnet.wasm`, and in `/dotnet/managed` the
few libraries the programs use (about 15 MB in all) with a copy of each program, because the
runtime loads programs only from there. Given a `.dll`, `wasm` finds that runtime folder, makes
it the current folder and runs `dotnet.wasm <name> args`. A runtime interpreted by an
interpreter is slow to start: about 40 seconds in QEMU, about 3 in VMware; after that, a small program answers at once.

Only .NET 8 works: from .NET 9 on, the output for WASI is a WebAssembly *component* (preview 2),
which wasmi does not run. And wasmi is built with its `portable-dispatch` feature: its usual way
of going from one instruction to the next is a tail call, which the compiler does not always
turn into a jump, and then a long-running program like .NET's runtime takes a little more
stack with every instruction until it runs out.

## JavaScript

`js` (`userland/runtimes/js`) runs JavaScript with [QuickJS](https://bellard.org/quickjs/),
through the [rquickjs](https://github.com/DelSkayn/rquickjs) crate. QuickJS is written in C;
cargo builds it with musl-gcc into the same static program. A `.js` file in the search path
runs by its name, like a `.wasm` file:

```
js_demo one two              # /media/cdrom/apps/js_demo.js: classes, JSON, files, promises
js -e Math.pow(2,10)         # run some code and print the result
js                           # type JavaScript line by line; an empty line ends
```

Besides the language (classes, closures, `JSON`, `Math`, promises and `async`), a
script has `console.log`, `console.error`, `print`, `readFile(path)`, `writeFile(path, text)`,
`exit(code)` and `scriptArgs`.
