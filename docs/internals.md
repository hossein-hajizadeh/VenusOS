[Documentation](README.md)

# Inside VenusOS

## Everything it does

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
  [C and C++ programs](c-programs.md)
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
  | `/dev` | devices: `null`, `zero`, `random`, `tty`, and `fb0`, the pixels of the screen |
  | `/proc` | system facts as text, made when read: `uptime`, `version`, `meminfo`, `cpuinfo`, `mounts`, `stat`, `<pid>/status`, `<pid>/stat` |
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
  redirection and pipes (`>`, `>>`, `<`, `|`), programs in the background (`&`, `top`, `kill`),
  and scripts (text files of commands, with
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
userland/             the programs that belong to VenusOS
  runtimes/           `wasm` (WebAssembly, and C# through it) and `js` (JavaScript)
  utilities/          `cat`, `grep`, `head`, `more`, `sort`, `top`, `wc` and the editor `kibi`
  libc/               `posix_spawn` for C programs, also the ones compiled on VenusOS with `tcc`
examples/             small programs, a folder (with its own README) for each way of building them:
                      c/, cpp/, csharp/, rust/, rust-no-std/ (on VenusOS's own system calls) and
                      rust-wasm/; cd-files/ is copied onto the boot CD as it is: sample scripts and C
                      files, and /etc/profile
docs/                 this documentation and the demo
scripts/              scripts for `make release`
```

## History

I started VenusOS long before I put it under version control, and the early work was moved
between folders without any history. The commits up to the end of November 2025 reconstruct
that early stage in order (boot code, console, allocator, GDT, interrupts); from
December 2025 on, the commits follow the real development history.

I also wrote a USB stack (xHCI/EHCI, mass storage) and an e1000 network driver. USB storage
worked in VMware, but on real hardware a USB flash drive only got as far as enumeration.
Both are not part of this repository.
