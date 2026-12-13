# Rust example

`rs_hello` is an ordinary Rust program with the whole standard library: `println!`, `Vec`,
`HashMap`, files and the environment. It is built for Linux with musl, and VenusOS answers the
Linux system calls it makes.

## Build

In this folder; it ends up in `target/x86_64-unknown-linux-musl/release/`:

```sh
cargo build --release
```

Or `make rust-examples` from the top folder of the repository. `make apps-iso` puts it on the
apps CD. A new program: add `src/bin/<name>.rs` here and its name to `RUST_EXAMPLES` in the
`Makefile`.
