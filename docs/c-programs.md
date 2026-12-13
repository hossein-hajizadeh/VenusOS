[Documentation](README.md)

# C and C++ programs

A C or C++ program is built on Linux and runs on VenusOS unchanged:

```sh
musl-gcc -static-pie -O2 -o hello hello.c        # C with musl: as for examples/c
g++ -static-pie -O2 -o hello hello.cpp           # C++ with the system's g++ and glibc (examples/cpp)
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
| used by | the Rust programs in `examples/rust-no-std` | C programs (musl) |
| call numbers | VenusOS's own ([table](system-calls.md)) | Linux's (`write` = 1, `open` = 2, ...) |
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
- **Graphics**: `/dev/fb0` is the screen, as on Linux without a window system. `ioctl` gives its
  size and the form of a pixel (`FBIOGET_VSCREENINFO`, `FBIOGET_FSCREENINFO`), `mmap` puts its
  pixels into the program's memory, and `KDSETMODE` on the terminal keeps the text away until
  the program gives the screen back or ends, even by a crash. `examples/c/c_mandelbrot.c` shows
  it all. It is a file too: `cat /dev/fb0 > /tmp/shot` saves the screen and
  `cat /tmp/shot > /dev/fb0` shows it again. There is no `/dev/fb0` in VGA text mode.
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
  pools by it). `times` counts clock ticks since boot; it and `getrusage` give the CPU
  time of the process, but not that of its children.
- **Memory**: `brk` for the heap and anonymous `mmap`/`munmap`, which is what `malloc` uses. Files
  cannot be mapped, only the screen.
  The stack grows as it is used, up to 8 MiB as on Linux.
- **Memory protection**: `mprotect` (glibc makes part of its data read-only after start-up).
- **Start and end**: the Linux start-up stack (`argc`, `argv`, the environment, the auxiliary vector), every
  register zero at entry, `arch_prctl` for the thread pointer, `exit`/`exit_group`.
- **The rest glibc asks for**: `getrandom`, `prlimit64`, `futex` (one thread, so nothing ever waits),
  `rt_sigaction`/`rt_sigprocmask` (accepted, but no signal ever comes), `kill`/`tgkill`
  (always end the program, with 128 + the signal, so `abort()` gives 134), `gettid`, `getuid` and friends
  (always 0).

Any other call returns `-ENOSYS` (libc reports "Function not implemented") and is written to the
log, so it is easy to see what a program is missing. There is no `fork`/`exec`, no threads, no
signals and no dynamic linking: the program has to be static.

![Output of the pipes example](pipes.png)

**Starting other programs.** Instead of `fork` and `execve`, VenusOS has one call that starts a
program (`syscall(1000, path, argv, envp, fds)`, `syscall/linux/spawn.rs`), and
`userland/libc/posix_spawn.c` builds the standard `posix_spawn` and `posix_spawnp` (which searches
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

## Compiling C on VenusOS itself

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
