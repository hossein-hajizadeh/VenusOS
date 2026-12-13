# VenusOS

[![build](https://github.com/hossein-hajizadeh/VenusOS/actions/workflows/build.yml/badge.svg)](https://github.com/hossein-hajizadeh/VenusOS/actions/workflows/build.yml)

A small hobby operating system kernel for x86_64, written in Rust (`no_std`) with a bit of assembly.

I wrote VenusOS out of curiosity, to learn how an operating system really works below the
abstractions we use every day: how a CPU gets from the bootloader into 64-bit long mode, how
interrupts reach a handler, how memory is mapped, and how a program ends up running in ring 3.
It is an educational project, not a production system.

The name is a tribute to my wife, Venus.

![The VenusOS shell: compiling a C program with TCC, pipes, JavaScript and WebAssembly](docs/shell.png)

| The kibi text editor | Pipes and `posix_spawn` from a C program |
|---|---|
| ![kibi editing a JavaScript file](docs/editor.png) | ![Output of the pipes example](docs/pipes.png) |

## What it does

- Boots through GRUB (Multiboot2), switches from 32-bit protected mode into long mode
- GDT, TSS and IDT setup, CPU exception handlers with page-fault diagnostics
- Local APIC / IO APIC, legacy PIC handling; the APIC timer is measured against the PIT at
  boot and gives a 10 ms tick
- Physical memory: bitmap frame allocator built from the Multiboot2 memory map
- Virtual memory: 4-level paging, per-process address spaces
- Kernel heap: bump allocator during boot, then a free-list allocator
- DMA buffers
- Preemptive round-robin scheduler with kernel threads
- User mode (ring 3) processes, `int 0x80` system calls
- C and C++ programs: static Linux binaries (musl or glibc) run unchanged, through the `syscall`
  instruction and a small set of Linux system calls (terminal, files, memory, time); see
  [C and C++ programs](#c-and-c-programs)
- A fault in a user program (bad memory access, invalid instruction) ends only that program
- ELF64 loader and user programs started from the shell with `app list` / `app run <name>`:
  `welcome` is embedded in the kernel, `hello` is loaded by GRUB as a Multiboot2 module and
  `fib` is read from the CD when it is started. The shell waits until the program exits, and
  the keyboard belongs to the program meanwhile
- PCI enumeration, ATA PIO disk driver, ATAPI CD-ROM driver
- VenusFS: a small custom filesystem on the disk: 512 files, 48-character names, folders as name
  prefixes, each file one run of sectors, free space reused. Programs read and write parts of a
  file sector by sector; a file that outgrows its run takes the free sectors after it or moves,
  and gets twice the room it needs. `fs copy`, `fs move`, `fs rename`, `fs delete`, `fs mkdir`,
  `fs rmdir`
- Read-only ISO9660 (with Rock Ridge names) for CDs
- One tree of folders over several file systems, as on Linux (a virtual file system with a mount
  table; a new kind of file system implements one trait and is mounted):

  | Where | What |
  |---|---|
  | `/` | VenusFS on the disk |
  | `/media/cdrom0`, `/media/cdrom1` | the CD drives (`/media/cdrom` is the first one) |
  | `/tmp` | files in memory, gone at the next boot (up to 4 MiB) |
  | `/dev` | devices: `null`, `zero`, `random`, `tty` |
  | `/proc` | system facts as text, made when read: `uptime`, `version`, `meminfo`, `cpuinfo`, `mounts`, `<pid>/status` |
- VGA text console and a linear framebuffer console with a bitmap font; it understands the
  ANSI escape sequences that move the cursor, clear the screen and set colours (16 colours,
  bold, inverse; 256-colour and RGB requests get the nearest of the 16), and shows a UTF-8
  character as one cell (line-drawing characters as `|`, `-`, `+`, others as `?`)
- Real-time clock (CMOS), read at boot for the date and time
- PS/2 keyboard: Shift, Caps Lock and Num Lock (with their lights), Ctrl+letter, Esc, F1-F12,
  the arrow and editing block and the keypad; a program in raw mode gets them as a Linux terminal
  sends them (Ctrl+S is 19, F1 is `ESC O P`, Alt+x is Esc then x). Shift+PgUp/PgDn scroll the
  screen back, Ctrl+Alt+Del restarts
- PS/2 mouse (with a cursor on the framebuffer; switched off for now, `MOUSE_ENABLED` in
  `drivers/mouse/mod.rs`), serial port (COM1)
- An interactive shell with history, tab completion and line editing (Left/Right, Home/End or
  Ctrl+A/E, Backspace and Delete anywhere in the line, Ctrl+W a word, Ctrl+K to the end, Ctrl+U
  or Esc the whole line, Ctrl+L clears the screen; programs get the same editing when they read
  a line, and Ctrl+D on an empty line is the end of their input), a
  current folder (`cd`, `pwd`, shown in the prompt), wildcards (`fs delete *.txt`) and programs
  started by their name alone, looked up in a search path (`path`), with arguments (`fib 20`);
  environment variables (`set`, `$NAME`) that programs get as their environment, quotes,
  redirection and pipes (`>`, `>>`, `<`, `|`), and scripts (text files of commands, with
  `$1`...), with `/etc/profile` run at start-up like AUTOEXEC.BAT
- User programs in Rust (with or without the standard library), C, C++, WebAssembly (WASI),
  C# (.NET 8 on WebAssembly) and JavaScript (QuickJS); a text editor, kibi, and a C compiler,
  TCC, that runs on VenusOS itself
- A runtime test framework that runs test suites inside the kernel (`utest`)
- A trace/log system with levels and filters, printed to serial; only warnings and errors
  also go on the screen (`debug trace console info` shows the rest there too)

## Source layout

```
boot/                 GRUB configuration
kernel/
  linker.ld           kernel link script (loaded at 1 MiB)
  build.rs            assembles the interrupt/GDT stubs
  src/
    boot/             Multiboot2 header, 32-bit -> 64-bit entry (long_mode.S)
    arch/x86_64/      GDT, TSS, IDT, APIC, PIC, user-mode transition
    bootinfo/         Multiboot2 tag parsing (memory map, framebuffer, command line)
    memory/           frames, paging, heap, DMA
    scheduler/        tasks, run queue, context switch, timer tick
    process/          processes, address spaces, file descriptors, loading ELF programs
    syscall/          system call dispatch; linux/ has the Linux calls for C programs
    ipc/              pipes, and the registry of the kernel's own services
    sync/             a lock that keeps interrupts off while it is held
    diagnostics/      the trace log
    input.rs          the queue of typed keys, between the drivers and the console
    drivers/          serial, keyboard, mouse, timer, real-time clock, PCI, ATA disk, display
    fs/               the file tree (vfs.rs), VenusFS, ISO9660, /dev, /proc, /tmp
    services/         console service, shell and its commands, status bar
    runtime_testing/  in-kernel test suites
welcome_app/          user-space programs: `welcome` (embedded in the kernel), `src/bin/hello.rs`
                      (a GRUB module) and `src/bin/fib.rs` (a file in /apps on the CD)
c_apps/               C programs (musl libc) and C++ programs (g++, glibc), on the apps CD
rust_apps/            Rust programs with the standard library (Linux/musl), on the apps CD:
                      `wasm` (WebAssembly), `js` (JavaScript), `kibi` (the editor) and
                      `grep`, `wc`, `sort`, `head`, `more` for pipes
wasm_apps/            Rust programs built for WebAssembly (wasm32-wasip1), on the apps CD
cs_apps/              C# programs, built with .NET 8 for WebAssembly, on the apps CD
docs/                 the screenshots above
tools/                scripts for `make release`
cd_files/             files copied onto the CD as they are (/etc/profile, sample scripts,
                      kibi's syntax colours)
```

## Building

The kernel was developed on Linux. You need:

- Rust through [rustup](https://rustup.rs/); `rust-toolchain.toml` names the nightly, its
  components (`rust-src`, because the build uses `-Z build-std`) and the targets
- a C compiler for the assembly files (`cc`/`gcc` or `clang`), GNU `ld`, `llvm-objcopy`
- `grub-mkrescue`, `grub-mkstandalone` (for BIOS and UEFI), `mtools` and `xorriso` to create the ISO
- QEMU to run it
- `musl-gcc` (Debian/Ubuntu: `musl-tools`) for the C programs on the apps CD and for TCC
- `git`, to fetch TCC's source the first time
- for the C# programs (optional): the .NET SDK with the `wasi-experimental-net8` workload
  (`dotnet workload install wasi-experimental-net8`); without it the apps CD has none

On Debian or Ubuntu, all but Rust and .NET:

```sh
sudo apt install build-essential git llvm musl-tools grub-common grub2-common grub-pc-bin \
    grub-efi-amd64-bin mtools xorriso qemu-system-x86 qemu-utils
```

```sh
rustup toolchain install    # what rust-toolchain.toml asks for (rustup 1.28 or newer)
make iso          # builds welcome_app, the kernel and VenusOS.iso
make run          # boots it in QEMU with an IDE disk image
```

The toolchain is pinned in `rust-toolchain.toml`, because newer nightlies no longer build the
`x86_64` crate version used here.

`make release` (on Ubuntu) collects the files of a release in `target/release-files`: both CDs,
the licences of the third-party software on them (also on the CDs), and the source of GRUB (GPL)
and TCC (LGPL) in the versions used, which has to be offered with them. Its apps CD leaves out
`cpp_hello`, the only program with glibc (LGPL) inside.

### Adding a user program without rebuilding the kernel

The simplest way is to put it on the CD:

1. Add `welcome_app/src/bin/<name>.rs` (copy `fib.rs`).
2. Add the name to `CDROM_APPS` in the `Makefile`; it is copied to `/apps/<name>.elf` on the ISO,
   which the kernel sees as `/media/cdrom/apps/<name>.elf`.
3. `make iso`, boot, then type `<name>`.

A name typed in the shell that is not a shell command is a program. It is looked for in this
order: the programs built into the kernel, the boot modules, then the folders of the search path,
`/apps:/media/cdrom0/apps:/media/cdrom1/apps` (the `PATH` variable; `path` shows or changes it),
as `<name>`, `<name>.elf` and then `<name>.sh`. The file is read only when the program starts. A word with a `/` is a path to any
ELF file: `./hello.elf`, `/media/cdrom/apps/fib.elf`. The words after the name are the program's
arguments (`argv`), and it starts in the shell's current folder. `app list` shows every program
found and where; `app run <name>` does the same as the name alone.

### Variables and scripts

```
set                          # every variable: HOME, PATH, PWD (the current folder) ...
set GREETING=hello there     # also: export; set GREETING= or unset GREETING removes it
echo $GREETING from $PWD     # $NAME and ${NAME} are put in before the command runs; \$ is a $
greet Venus                  # runs the script /media/cdrom/apps/greet.sh
```

Every program gets the variables as its environment (`getenv("PATH")` in C). A file found by name
that is not an ELF program is a script: one command per line, `#` for comments, `$1` to `$9` for
its arguments, `$0` for its name and `$*` for all of them. When the shell starts it runs
`/etc/profile` from the disk, or else the one on the CD (`cd_files/etc/profile`). There is no
`if`, `goto` or loop; for anything more than a list of commands, write the script in JavaScript
(see [JavaScript](#javascript)).

### Redirection and pipes

```
echo hello > /tmp/a.txt                   # output to a file (emptied first); >> adds at the end
wc < /tmp/a.txt                           # input from a file
fs ls /apps | grep elf | wc -l            # one command's output is the next one's input
fs ls /media/cdrom1/apps | sort -r | more # a screen at a time: space, Enter, q
echo "a | b > c"                          # in quotes, | < > and spaces are plain text
```

The programs of a line start together, joined by kernel pipes (`ipc/pipe.rs`): each
program's fd 1 is the next one's fd 0, a 64 KiB buffer in between. The programs do not know; they
read and write fd 0 and 1 as always, and a program they start (`posix_spawn`) gets the same.
When `head` has its lines and ends, the program writing to it ends too, as with Linux's SIGPIPE.
The shell's own commands (`fs`, `echo`, ...) and scripts run inside the shell: their output is
caught (`services/console/capture.rs`) and goes to the file or the next program, so they can
come first in a line but not after a `|`. `cat`, `grep`, `wc`, `sort`, `head` and `more` are
small Rust programs in `rust_apps/`.

A program can also be loaded by GRUB as a Multiboot2 module (`MODULE_APPS` in the `Makefile` and a
`module2 /boot/apps/<name>.elf <name>` line in `boot/grub.cfg`). GRUB puts it in memory next to the
kernel; the kernel finds it in the boot information and copies it into its heap.

### Files and installing programs

```
fs format                                # once, on a new disk
fs mkdir docs
cd /media/cdrom                          # the prompt shows the current folder
fs copy readme.txt /docs/                # CD -> disk; a path ending in / is a folder
cd /docs
fs rename readme.txt notes.txt           # stays in /docs
fs copy /media/cdrom/apps/*.elf /tmp     # wildcards: the shell expands them
fs delete /tmp/*.elf
fs cat /proc/mounts                      # what is mounted where
app install /media/cdrom1/apps/primes.elf  # copies to /apps/primes.elf on the disk
app install fib                          # by name, if it is on a CD
primes                                   # the copy on the disk is used first
app remove primes
```

The usual short names work too: `ls`, `cp`, `mv`, `rm`, `mkdir` and `rmdir` are `fs ls`,
`fs copy`, `fs move`, `fs delete`, `fs mkdir` and `fs rmdir`, so
`ls /media/cdrom1/apps | grep c_` works as on Unix. `cat` is a program on the boot CD
(`rust_apps/src/bin/cat.rs`), because it also reads its input: `echo hi | cat`, or
`cat > notes.txt` to type a file, ending with Ctrl+D.

`history` lists the commands typed so far, numbered; `!n` runs number n again, `!!` the last
one and `!text` the last one that starts with `text`; `history -c` forgets them.

### A second CD with programs

`make apps-iso` builds `apps.iso` with the programs from `APPS_CD_APPS` (`primes`, and `calc`, a
calculator for the four basic operations) in `/apps`.
`make run-apps-cd` boots VenusOS with it in a second drive, at `/media/cdrom1` (`fs ls /media`).
Its `apps` folder is in the search path, so its programs run by name. Any CD works, as long as
the programs are in a top-level `apps` folder.

In VMware the CD drives have to be on the IDE controller (not SATA), because only the legacy IDE
ports are supported. Drives are numbered in this order: IDE 1:0, IDE 1:1, IDE 0:1.

### System calls for user programs

A program calls the kernel with `int 0x80`: the number in `rax`, arguments in `rbx`, `rcx`, `rdx`,
`rsi`. The result comes back in `rax`; a negative value is an error. The Rust wrappers are in
`welcome_app/src/syscall/`, and `notes.rs` uses most of them.

| Nr | Call | Arguments | Returns |
|----|------|-----------|---------|
| 1 | write | text, length | bytes written |
| 2 | write line | text, length | bytes written |
| 3 | clear screen | | |
| 4 | read line | buffer, length | bytes read; waits for Enter |
| 10 | write file | path, length, data, length | bytes written |
| 11 | read file | path, length, buffer, length | file length |
| 12 | delete file | path, length | |
| 13 | list folder | path, length, buffer, length | bytes; one name per line, folders end with `/` |
| 20 | exit | exit code | does not return |
| 21 | process id | | the id |
| 22 | start a program | name or path, length, arguments, length | its process id; it runs alongside |
| 23 | wait | process id | its exit code (0-255), once it has ended |

File paths are the same as in the shell, so a program can read from `/media/cdrom/...`; CDs and
`/proc` are read-only (error -30).

A program started with 22 is found like in the shell (`fib`, `c_hello` or a path) and gets the
default `PATH`; `launch.rs` starts three programs one after the other and waits for each.

## C and C++ programs

A C or C++ program is built on Linux and runs on VenusOS unchanged:

```sh
musl-gcc -static-pie -O2 -o hello hello.c        # C with musl: what the Makefile does for c_apps/*.c
g++ -static-pie -O2 -o hello hello.cpp           # C++ with the system's g++ and glibc (c_apps/*.cpp)
```

It has to be static (VenusOS has no dynamic linker) and position-independent (`-static-pie`): the
kernel places it at 0x8000400000, because the lower addresses belong to the kernel. C++ uses
glibc because the C++ library that comes with `g++` is built for it; glibc asks the kernel for a
few more things at start-up (time, random bytes, limits, `futex`, `mprotect`), which it answers.

The program does not know it is not on Linux. musl's `printf`, `fopen` or `malloc` end in the
`syscall` instruction with Linux call numbers, and the kernel answers the ones a small program
needs. So VenusOS has two doors into the kernel, on purpose:

| | `int 0x80` | `syscall` |
|---|---|---|
| used by | the Rust programs in `welcome_app` | C programs (musl) |
| call numbers | VenusOS's own (table above) | Linux's (`write` = 1, `open` = 2, ...) |
| arguments | `rbx`, `rcx`, `rdx`, `rsi` | `rdi`, `rsi`, `rdx`, `r10`, `r8`, `r9` |
| how the CPU enters | like an interrupt: kernel stack from the TSS, return frame pushed | jumps to the address in the LSTAR register; the entry stub switches stacks and builds the frame |

`int 0x80` is the simpler one to follow, which is why it stays. The Linux side is in
`kernel/src/syscall/linux/` and `kernel/src/arch/x86_64/syscall_entry.rs`.

What a C program gets:

- **Terminal**: `write`/`writev` to the screen, `read`/`readv` from the keyboard. Normally a
  line at a time, as a terminal gives it (Ctrl+C ends the program with code 130). In raw mode
  (`tcsetattr` with `cfmakeraw`) every key comes at once, unseen, the arrows as `ESC [ A` ...
  `D`, and `VMIN`/`VTIME` say whether `read` waits: enough for a game or an editor. The screen
  understands the escape sequences that move the cursor and clear (`ESC[row;colH`, `ESC[2J`,
  `ESC[K`, ...); `ioctl` gives the window size.
- **Files**: `open`, `openat`, `read`, `write`, `lseek`, `close`, `fstat`, `stat`, `statx`,
  `fcntl`, `access`, `unlink`, `rename`, `truncate`/`ftruncate`, `pread`/`pwrite` and
  `preadv`/`pwritev` (at an offset, leaving the position), with the same paths as the shell. `read`
  and `write` go straight to the disk or the CD and touch only the sectors involved, so a write
  is on the disk when the call returns and a big file is never held in memory. `dup`/`dup2`
  give a second number for an open file, so `dup2(file, 1)` sends `printf` into the file.
  `/dev/null`, `/dev/zero` and `/dev/random` work as on Linux, and opening `/dev/tty` gives the
  terminal. VenusOS keeps no owners, permissions or file times, so `chmod`, `chown`,
  `utimensat`, `umask` and their kin succeed without changing anything (programs that copy or
  unpack files stop if they fail); `sync` has nothing to wait for. `statfs` gives a disk's
  size and free space.
- **Pipes and waiting**: `pipe`/`pipe2` make a pipe (64 KiB, as on Linux) for a program to talk
  to one it starts, or to itself. `poll`, `ppoll`, `select` and `pselect6` wait until an fd can
  be read or written, or until the time is up: the terminal once a key is typed, a pipe once it
  has data or room (or its other end is gone: POLLHUP, POLLERR), a file at once. `select` with
  no fds sleeps for less than a second, an old way to pause. `O_NONBLOCK` is not supported.
- **Folders**: `opendir`/`readdir` (`getdents64`), `mkdir`, `rmdir`, and a current folder per
  process (`chdir`, `getcwd`) that relative paths start from; it starts as the shell's current
  folder. VenusFS has no folder entries (a
  folder is the shared beginning of file names), so an empty folder is kept by a hidden empty
  file named `.` in it; the shell has `fs mkdir` and `fs rmdir` too.
- **Time**: `time`, `gettimeofday` and `clock_gettime` give the date from the CMOS real-time
  clock (read at boot, taken as UTC); the other clocks count from boot. `sleep`, `usleep` and
  `nanosleep` block the program in the scheduler, in steps of the 10 ms timer tick.
  `sched_yield` gives the CPU to the next task.
- **System**: `uname` says VenusOS; `sysinfo` gives the memory and the uptime, `getppid` the
  process that started this one, and `sched_getaffinity` one CPU (runtimes size their thread
  pools by it). `times` counts clock ticks since boot; the CPU time of each process is not
  counted, so it and `getrusage` say 0.
- **Memory**: `brk` for the heap and anonymous `mmap`/`munmap`, which is what `malloc` uses.
  The stack grows as it is used, up to 8 MiB as on Linux.
- **Memory protection**: `mprotect` (glibc makes part of its data read-only after start-up).
- **Start and end**: the Linux start-up stack (`argc`, `argv`, the environment, the auxiliary vector), every
  register zero at entry, `arch_prctl` for the thread pointer, `exit`/`exit_group`.
- **The rest glibc asks for**: `getrandom`, `prlimit64`, `futex` (one thread, so nothing ever waits),
  `rt_sigaction`/`rt_sigprocmask` (accepted, but no signal ever comes), `kill`/`tgkill` to itself
  (ends the program with 128 + the signal, so `abort()` gives 134), `gettid`, `getuid` and friends
  (always 0).

Any other call returns `-ENOSYS` (libc reports "Function not implemented") and is written to the
log, so it is easy to see what a program is missing. There is no `fork`/`exec`, no threads, no
signals and no dynamic linking: the program has to be static.

**Starting other programs.** Instead of `fork` and `execve`, VenusOS has one call that starts a
program (`syscall(1000, path, argv, envp, fds)`, `syscall/linux/spawn.rs`), and
`c_apps/venus/spawn.c` builds the standard `posix_spawn` and `posix_spawnp` (which searches
`PATH`) on it. It is linked into every C program, and is in tcc's `libc.a` in place of musl's.
`waitpid`/`wait` are the Linux `wait4` and work as usual (`WIFEXITED`, `WEXITSTATUS`). The
child starts in the caller's current folder with the caller's fd 0, 1 and 2, or with what the
file actions make of them: `dup2`, `close` and `open` (so a child can read from or write to a
pipe or a file), and `chdir`. No other fd is passed on, and the attributes (signals, process
groups) are ignored. `c_menu` uses it: a menu of the programs in `PATH` that starts the one
picked and waits for it.

The SSE and x87 registers that C code uses for `double` and friends are saved and restored for
each user task on a task switch (`fxsave`/`fxrstor`, `arch/x86_64/fpu.rs`); the kernel itself is
built without them.

The C programs on the apps CD: `c_hello` (printf and argv), `c_files` (keyboard input and files),
`c_memory` (malloc, realloc and a 4 MiB block), `c_float` (double and long double) and
`c_names` (asks for a name and appends it to `/names.txt`), `c_dirs` (folders, the current
folder, `dup2` and `uname`), `c_clock` (the date, `sleep` and `usleep`), `c_bigfile` (many small writes, `lseek`, `O_APPEND`,
`ftruncate` and a file that has to move on the disk), `c_snake` (a snake
game: raw keyboard and cursor movement) and `c_keys` (shows what each key sends, then counts
lines until Ctrl+D), `c_menu` (starts the other programs and waits for them); and in C++, `cpp_hello`
(`std::cout`, `std::string`, `std::vector`, a class and `std::getline`).

### Compiling C on VenusOS itself

The boot CD has [TCC](https://bellard.org/tcc/), the Tiny C Compiler, so C can be written,
compiled and run without leaving VenusOS, as Turbo C did for DOS:

```
venus:/> tcc /media/cdrom/examples/hello.c -o /tmp/hello
venus:/> /tmp/hello Venus
venus:/> tcc /media/cdrom/examples/sysinfo.c -o /tmp/sysinfo
venus:/> /tmp/sysinfo                 # memory, disks, CPUs, as a C program sees them
venus:/> tcc /media/cdrom/examples/pipes.c -o /tmp/pipes
venus:/> /tmp/pipes                   # pipes, select, and a child with its input and output redirected
```

With `kibi` for editing, that is a whole C workflow on VenusOS. TCC is itself a static musl
program, built like the other C programs; `make tcc` fetches its source at a fixed commit into
`target/tinycc`. It is configured so that every path it uses is relative to its folder on the
CD, `/media/cdrom/tcc`, which holds its own headers and `libtcc1.a` and musl's headers,
`libc.a` and start-up files; and so that what it makes is static and linked at 0x8000400000,
where VenusOS loads fixed-address programs.

`tcc -run` (compile in memory and run at once) is not supported. A static TCC links the
program with a second copy of `libc.a` inside its own process, and that copy is never set up,
because musl's start-up code does not run for it; it would need TCC to hand the program its
own C library instead.

## Rust programs with the standard library

The Rust programs in `welcome_app/` are `no_std`: they talk to the kernel through its own
`int 0x80` calls and have no heap. The ones in `rust_apps/` are ordinary Rust programs with the
whole standard library (`Vec`, `HashMap`, `String`, `println!`, `std::fs`, `std::env`), built
for `x86_64-unknown-linux-musl`: static and position-independent like the C programs, and
running on the same Linux system calls. `rs_hello` shows them.

```sh
make apps-iso
```

## WebAssembly

`wasm` (`rust_apps/src/bin/wasm.rs`) runs WebAssembly programs with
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

The programs in `wasm_apps/` are Rust built for `wasm32-wasip1`; C built with wasi-sdk works the same way. Being an
interpreter, it is slower than a native program, and there are no threads or sockets.

## C#

C# runs on VenusOS through WebAssembly: .NET 8 can build a program for WASI, and its runtime
(Mono) is itself a WebAssembly file, `dotnet.wasm`, so the `wasm` program above runs it. The
apps CD has `cscalc`, a calculator (`cs_apps/cscalc`); a `.dll` in the search path runs by its
name, like a `.wasm` file:

```
cscalc "2 + 3 * 4"           # 14
cscalc                       # one expression a line: 1/3, sqrt(2)^2, 2^3^2, ans + 1 ...
echo 6*7 | cscalc            # it reads from a pipe too
```

`make apps-iso` builds the programs in `cs_apps/` with `dotnet build` and puts each in `/apps`
as `<name>.dll`, and .NET's runtime in `/dotnet`: `dotnet.wasm`, and in `/dotnet/managed` the
few libraries the programs use (about 15 MB in all) with a copy of each program, because the
runtime loads programs only from there. Given a `.dll`, `wasm` finds that runtime folder, makes
it the current folder and runs `dotnet.wasm <name> args`. A runtime interpreted by an
interpreter is slow to start: about 40 seconds in QEMU, where the same `wasm` program on Linux
takes under 3; after that, a small program answers at once.

Only .NET 8 works: from .NET 9 on, the output for WASI is a WebAssembly *component* (preview 2),
which wasmi does not run. And wasmi is built with its `portable-dispatch` feature: its usual way
of going from one instruction to the next is a tail call, which the compiler does not always
turn into a jump, and then a long-running program like .NET's runtime takes a little more
stack with every instruction until it runs out.

## JavaScript

`js` (`rust_apps/src/bin/js.rs`) runs JavaScript with [QuickJS](https://bellard.org/quickjs/),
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

## The text editor

`kibi` is [kibi](https://github.com/ilai-deutel/kibi), a small editor in Rust in the style of
nano, run unchanged: `kibi notes.txt`, then Ctrl+S saves, Ctrl+Q quits, Ctrl+F finds and Ctrl+G
goes to a line. It colours Rust, C, JavaScript and shell scripts with the `.ini` files in
`cd_files/share/kibi/syntax.d`. It needed what any full-screen terminal program needs: raw
keys, the escape sequences for the cursor and colours, the window size (`TIOCGWINSZ`), `poll`
and `fsync`.

## Running on real hardware

Besides QEMU and VMware, VenusOS has also booted and run on a real laptop.

## History

I started VenusOS long before I put it under version control, and the early work was moved
between folders without any history. The commits up to the end of November 2025 reconstruct
that early stage in order (boot code, console, allocator, GDT, interrupts); from
December 2025 on, the commits follow the real development history.

I also wrote a USB stack (xHCI/EHCI, mass storage) and an e1000 network driver. USB storage
worked in VMware, but on real hardware a USB flash drive only got as far as enumeration.
Both are not part of this repository.

## License

MIT, see [LICENSE](LICENSE).

The framebuffer console uses the [Spleen](https://github.com/fcambus/spleen) 8x16 font by
Frederic Cambus (BSD 2-Clause); its license text is kept in
`kernel/src/drivers/display/font.rs`.

The boot CD also carries TCC (LGPL 2.1, fetched and built from its own source) and musl's
`libc.a` and headers (MIT). The apps CD carries .NET's runtime for WebAssembly and some of its
libraries (MIT), copied from the .NET SDK, and programs built on kibi (MIT or Apache 2.0), wasmi
(MIT or Apache 2.0) and QuickJS through rquickjs (MIT), which cargo fetches. The syntax colours
in `cd_files/share/kibi/syntax.d` were written for VenusOS.
