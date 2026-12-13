# C examples

C programs built with [musl](https://musl.libc.org/), each in one file. They are ordinary static
Linux programs: VenusOS answers the Linux system calls they make. `make apps-iso` puts them on
the apps CD, and they run by their name.

| Program | What it shows |
|---|---|
| `c_hello` | `printf` and the arguments |
| `c_files` | keyboard input, writing and reading a file, `errno` |
| `c_names` | adding lines to a file on the disk |
| `c_bigfile` | reading and writing parts of a file: `lseek`, `O_APPEND`, `ftruncate` |
| `c_dirs` | folders, the current folder, sending output to a file with `dup2` |
| `c_memory` | `malloc`, `realloc` and `free` |
| `c_float` | floating point |
| `c_clock` | the date, and sleeping |
| `c_keys` | what each key sends in raw mode |
| `c_menu` | a menu that starts other programs with `posix_spawnp` |
| `c_mandelbrot` | drawing pixels on the whole screen: `/dev/fb0` and `mmap` |
| `c_snake` | the game Snake: raw mode and escape sequences |

## Build

All of them, from the top folder of the repository (needs `musl-tools`); they end up in
`target/examples/c/`:

```sh
make c-examples
```

One by hand, in this folder:

```sh
musl-gcc -static-pie -O2 -s -o c_hello c_hello.c ../../userland/libc/posix_spawn.c
```

`posix_spawn.c` is only needed by a program that starts others.

A new program: add `<name>.c` here and its name to `C_APPS` in the `Makefile`.
