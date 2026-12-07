# VenusOS

A small hobby operating system kernel for x86_64, written in Rust (`no_std`) with a bit of assembly.

I wrote VenusOS out of curiosity, to learn how an operating system really works below the
abstractions we use every day: how a CPU gets from the bootloader into 64-bit long mode, how
interrupts reach a handler, how memory is mapped, and how a program ends up running in ring 3.
It is an educational project, not a production system.

The name is a tribute to my wife, Venus.

## What it does

- Boots through GRUB (Multiboot2), switches from 32-bit protected mode into long mode
- GDT, TSS and IDT setup, CPU exception handlers with page-fault diagnostics
- Local APIC / IO APIC, legacy PIC handling; the APIC timer is measured against the PIT at
  boot and gives a 10 ms tick
- Physical memory: bitmap frame allocator built from the Multiboot2 memory map
- Virtual memory: 4-level paging, per-process address spaces
- Kernel heap: bump allocator during boot, then a free-list allocator
- DMA buffers and MMIO register helpers
- Preemptive round-robin scheduler with kernel threads
- User mode (ring 3) processes, `int 0x80` system calls
- ELF64 loader and user programs started from the shell with `app list` / `app run <name>`:
  `welcome` is embedded in the kernel, `hello` is loaded by GRUB as a Multiboot2 module and
  `fib` is read from the CD when it is started. The shell waits until the program exits, and
  the keyboard belongs to the program meanwhile
- PCI enumeration, ATA PIO disk driver, ATAPI CD-ROM driver
- VenusFS: a small custom filesystem on the disk: 512 files, 48-character names, folders as name
  prefixes, free space reused; `fs copy`, `fs move`, `fs rename`, `fs delete`
- Read-only ISO9660 (with Rock Ridge names) for CDs; one path namespace: `/cdrom0/...`,
  `/cdrom1/...` are the CD drives (`/cdrom` is short for `/cdrom0`), every other path is the disk
  (`fs ls /cdrom/apps`, `fs cat /cdrom/readme.txt`)
- VGA text console and a linear framebuffer console with a bitmap font
- PS/2 keyboard and mouse (with a cursor on the framebuffer; the mouse is switched off for now,
  `MOUSE_ENABLED` in `drivers/mouse/mod.rs`), serial port (COM1)
- An interactive shell with history, tab completion and line editing (Left/Right, Home/End,
  Backspace and Delete anywhere in the line; programs get the same editing in `read_line`)
- A runtime test framework that runs test suites inside the kernel (`utest`)
- A trace/log system with levels and filters, printed to serial and console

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
    kernel_core/
      memory/         frames, paging, heap, DMA
      scheduler/      tasks, run queue, context switch, timer tick
      process/        processes, address spaces, ELF images
      execution/      loading and entering user programs
      syscall/        system call dispatch
      ipc/, mmio/
    drivers/          serial, keyboard, mouse, timer, PCI, ATA disk, display
    fs/               block devices, mount table, VenusFS
    services/         console service, shell and its commands, status bar
    runtime_testing/  in-kernel test suites
    libs/             trace, syscall wrappers, small utilities
welcome_app/          user-space programs: `welcome` (embedded in the kernel), `src/bin/hello.rs`
                      (a GRUB module) and `src/bin/fib.rs` (a file in /apps on the CD)
```

## Building

The kernel was developed on Linux. You need:

- Rust nightly with `rust-src` (the build uses `-Z build-std`)
- a C compiler for the assembly files (`cc`/`gcc` or `clang`), GNU `ld`, `llvm-objcopy`
- `grub-mkrescue`, `grub-mkstandalone` and `xorriso` to create the ISO
- QEMU to run it

```sh
rustup toolchain install nightly-2025-12-20 --component rust-src
make iso          # builds welcome_app, the kernel and VenusOS.iso
make run          # boots it in QEMU with an IDE disk image
```

The toolchain is pinned in `rust-toolchain.toml`, because newer nightlies no longer build the
`x86_64` crate version used here.

### Adding a user program without rebuilding the kernel

The simplest way is to put it on the CD:

1. Add `welcome_app/src/bin/<name>.rs` (copy `fib.rs`).
2. Add the name to `CDROM_APPS` in the `Makefile`; it is copied to `/apps/<name>.elf` on the ISO,
   which the kernel sees as `/cdrom/apps/<name>.elf`.
3. `make iso`, boot, then `app list` and `app run <name>`.

The kernel reads `/cdrom/apps` every time `app list` runs and loads the file only when the program
is started. `app run` takes a name that `app list` shows, or a path to any ELF file:
`app run /cdrom/apps/fib.elf` (CD) or `app run /fib.elf` (disk).

A program can also be loaded by GRUB as a Multiboot2 module (`MODULE_APPS` in the `Makefile` and a
`module2 /boot/apps/<name>.elf <name>` line in `boot/grub.cfg`). GRUB puts it in memory next to the
kernel; the kernel finds it in the boot information and copies it into its heap.

### Files and installing programs

```
fs format                                # once, on a new disk
fs copy /cdrom/readme.txt /docs/         # CD -> disk; a path ending in / is a folder
fs rename /docs/readme.txt notes.txt     # stays in /docs
fs move /docs/notes.txt /                # also: fs cut
fs ls /docs
app install /cdrom1/apps/primes.elf      # copies to /apps/primes.elf on the disk
app install fib                          # by name, if app list shows it on a CD
app run primes                           # the copy on the disk is used first
app remove primes
```

### A second CD with programs

`make apps-iso` builds `apps.iso` with the programs from `APPS_CD_APPS` (`primes`, and `calc`, a
calculator for the four basic operations) in `/apps`.
`make run-apps-cd` boots VenusOS with it in a second drive. `fs ls` shows each drive with its IDE
position (`cdrom0/  CD drive on IDE 1:0`), and `app list` collects the `apps` folder of every CD.
Any CD works, as long as the programs are in a top-level `apps` folder.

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

File paths are the same as in the shell, so a program can read from `/cdrom/...`; CDs are
read-only (error -30).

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
