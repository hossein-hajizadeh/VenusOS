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
- Local APIC / IO APIC, APIC timer, legacy PIC handling
- Physical memory: bitmap frame allocator built from the Multiboot2 memory map
- Virtual memory: 4-level paging, per-process address spaces
- Kernel heap: bump allocator during boot, then a free-list allocator
- DMA buffers and MMIO register helpers
- Preemptive round-robin scheduler with kernel threads
- User mode (ring 3) processes, `int 0x80` system calls
- ELF64 loader; a separate user program (`welcome_app`) is embedded into the kernel and started from the shell
- PCI enumeration, ATA PIO disk driver
- VenusFS: a small custom filesystem with a mount table
- VGA text console and a linear framebuffer console with a bitmap font
- PS/2 keyboard and mouse (with a cursor on the framebuffer), serial port (COM1)
- An interactive shell with history and tab completion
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
welcome_app/          a user-space program built separately and embedded in the kernel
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
