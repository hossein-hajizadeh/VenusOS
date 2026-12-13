# Rust examples for WebAssembly

Rust programs built for WebAssembly with WASI (preview 1). VenusOS runs them with its `wasm`
program; the same files run on Linux in wasmtime or wasmer.

| Program | What it shows |
|---|---|
| `wasm_hello` | printing, the arguments, the environment and some arithmetic |
| `wasm_files` | writing, reading, listing and deleting files |

## Build

In this folder; the `.wasm` files end up in `target/wasm32-wasip1/release/`:

```sh
cargo build --release
```

Or `make wasm-examples` from the top folder of the repository. `make apps-iso` puts them on the
apps CD. A new program: add `src/bin/<name>.rs` here and its name to `WASM_APPS` in the
`Makefile`.
