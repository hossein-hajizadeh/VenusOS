# Rust examples without the standard library

These programs talk to the kernel directly, through VenusOS's own system calls (`int 0x80`). The
wrappers for the calls are in `src/syscall/`. There is no heap and no `println!`.

| Program | What it does | Where it is |
|---|---|---|
| `welcome` | prints a greeting | built into the kernel |
| `hello` | prints a few lines | loaded by GRUB with the kernel |
| `fib` | the first 20 Fibonacci numbers | boot CD |
| `notes` | asks for a line, saves it on the disk and reads it back | boot CD |
| `launch` | starts other programs and waits for them | boot CD |
| `primes` | the prime numbers below 100 | apps CD |
| `calc` | a calculator for the four basic operations | apps CD |

## Build

In this folder; they end up in `target/x86_64-unknown-none/release/`:

```sh
cargo build --release
```

`make iso` and `make apps-iso` in the top folder of the repository build them too and put them on
the CDs. A new program: copy `src/bin/fib.rs` to `src/bin/<name>.rs` and add its name to
`CDROM_APPS` (boot CD) or `APPS_CD_APPS` (apps CD) in the `Makefile`.
