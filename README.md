<div align="center">

<img src="docs/logo.png" alt="VenusOS logo" width="160">

# VenusOS

**A 64-bit operating system kernel in Rust that runs C, C++, Rust, C#, JavaScript and WebAssembly
programs, and compiles C on itself.**

[![build](https://github.com/hossein-hajizadeh/VenusOS/actions/workflows/build.yml/badge.svg)](https://github.com/hossein-hajizadeh/VenusOS/actions/workflows/build.yml)
[![license: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

</div>

![VenusOS in VMware: pipes, writing and compiling a C program, surviving a crash, two programs under top, JavaScript, WebAssembly, C#, a game and graphics](docs/demo.gif)

## Highlights

- 🔥 **Boots on a real laptop.** VenusOS began as a way to learn, but it is not confined to an
  emulator: I started it on my own old laptop, a Lenovo Z510, and it ran there on the bare
  hardware.
- ⚡ **Real multitasking.** A preemptive scheduler shares the CPU between programs, 100 times a
  second, and no program can keep it for itself. `&` starts one in the background, `top` shows
  them all live, `kill` ends one.
- 🧠 **Virtual memory.** Every program lives in its own address space, with 4-level paging, pages
  that cannot be executed, and a stack that grows when it is needed.
- 🛡️ **User mode and kernel mode.** Programs run in user mode (ring 3), away from the hardware, and
  ask the kernel for everything through system calls. A crash stays in its program; the system
  goes on.
- 🐧 **Runs Linux programs unchanged.** Static C and C++ binaries work as they are, through about
  100 Linux system calls.
- 🛠️ **Compiles C on itself.** Write a program in the `kibi` editor, build it with TCC and run it,
  without leaving VenusOS.
- 🌐 **Four more ways to write a program.** Rust with its standard library, WebAssembly (WASI),
  JavaScript (QuickJS) and C# (.NET 8).
- 🎨 **Graphics.** A program can draw on the whole screen, pixel by pixel, through `/dev/fb0`.
- 💾 **Its own file system**, VenusFS, next to CDs, files in memory, `/dev` and `/proc` in one tree.
- 💻 **A real shell**: pipes, redirection, history, tab completion, variables and scripts.
- 🦀 **Its own kernel, not a Linux distribution.** About 20,000 lines of Rust and assembly, with
  two small crates as its only dependencies; the drivers for disk, CD, keyboard and screen are its
  own too. GRUB loads it; the rest is VenusOS.

<div align="center">

<img src="docs/laptop.jpg" alt="VenusOS starting on a laptop: its boot messages, then the shell" width="640">

*An early version starting on my Lenovo Z510, with nothing underneath but the hardware.*

</div>

For everyday use there are QEMU and VMware, as in the demo above.

## One line, two languages

JavaScript writes an expression, a kernel pipe carries it, and a C# program works it out:

```
venus:/> js -e "console.log('6 * 7')" | cscalc
C# calculator on VenusOS. An empty line ends it.
calc> 42
```

## Try it

On Debian or Ubuntu, with [Rust](https://rustup.rs/) and the
[packages listed here](docs/building.md) (.NET only for the C# program):

```sh
make iso apps-iso    # the boot CD and the CD with more programs
make run-apps-cd     # boots them in QEMU
```

Then type `system help`, `app list`, or the name of a program: `c_snake`.

## Learn more

| | |
|---|---|
| [Building and running](docs/building.md) | packages, QEMU, VMware, adding your own program |
| [The shell](docs/shell.md) | files, pipes, variables, scripts, the editor |
| [C and C++ programs](docs/c-programs.md) | the Linux calls that work, and TCC |
| [Rust, WebAssembly, C# and JavaScript](docs/runtimes.md) | how each of them runs |
| [System calls](docs/system-calls.md) | VenusOS's own `int 0x80` calls |
| [Inside VenusOS](docs/internals.md) | everything the kernel does, and the source tree |
| [Examples](examples) | small programs, a folder for each language |

## Why

I wrote VenusOS out of curiosity, to learn how an operating system really works below the
abstractions we use every day: how a CPU gets from the bootloader into 64-bit long mode, how
interrupts reach a handler, how memory is mapped, and how a program ends up running in ring 3.
It is an educational project, not a production system: it uses one CPU core and has no network
and no threads for programs.

<div align="center">

## Dedication

To my beloved wife, **Venus**.

*I built this little world from nothing,*<br>
*and gave it the name of the one who means everything to me.*

With all my love.

</div>

## License

MIT, see [LICENSE](LICENSE).

The framebuffer console uses the [Spleen](https://github.com/fcambus/spleen) 8x16 font by
Frederic Cambus (BSD 2-Clause); its license text is kept in
`kernel/src/drivers/display/font.rs`.

The boot CD also carries TCC (LGPL 2.1, fetched and built from its own source) and musl's
`libc.a` and headers (MIT). The apps CD carries .NET's runtime for WebAssembly and some of its
libraries (MIT), copied from the .NET SDK, and programs built on kibi (MIT or Apache 2.0), wasmi
(MIT or Apache 2.0) and QuickJS through rquickjs (MIT), which cargo fetches. The syntax colours
in `userland/utilities/kibi/syntax.d` were written for VenusOS.
