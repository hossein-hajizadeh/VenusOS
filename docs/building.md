[Documentation](README.md)

# Building and running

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
make iso          # builds the programs, the kernel and VenusOS.iso
make run          # boots it in QEMU with an IDE disk image
make apps-iso     # builds apps.iso, the second CD, with more programs
make run-apps-cd  # boots with both CDs
```

The toolchain is pinned in `rust-toolchain.toml`, because newer nightlies no longer build the
`x86_64` crate version used here.

`make release` (on Ubuntu) collects the files of a release in `target/release-files`: both CDs,
the licences of the third-party software on them (also on the CDs), and the source of GRUB (GPL)
and TCC (LGPL) in the versions used, which has to be offered with them. Its apps CD leaves out
`cpp_hello`, the only program with glibc (LGPL) inside.

## A second CD with programs

`make apps-iso` builds `apps.iso` with the programs from `APPS_CD_APPS` (`primes`, and `calc`, a
calculator for the four basic operations) in `/apps`.
`make run-apps-cd` boots VenusOS with it in a second drive, at `/media/cdrom1` (`fs ls /media`).
Its `apps` folder is in the search path, so its programs run by name. Any CD works, as long as
the programs are in a top-level `apps` folder.

## Running in VMware

Make a virtual machine of type "Other" with an IDE disk, and put `VenusOS.iso` and `apps.iso` in
two CD drives on the IDE controller. It boots from `VenusOS.iso`.

In VMware the CD drives have to be on the IDE controller (not SATA), because only the legacy IDE
ports are supported. Drives are numbered in this order: IDE 1:0, IDE 1:1, IDE 0:1.

## Running on real hardware

Besides QEMU and VMware, VenusOS has also booted and run on a real machine, an old laptop of mine.

## Adding a user program without rebuilding the kernel

The simplest way is to put it on the CD:

1. Add `examples/rust-no-std/src/bin/<name>.rs` (copy `fib.rs`).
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

A program can also be loaded by GRUB as a Multiboot2 module (`MODULE_APPS` in the `Makefile` and a
`module2 /boot/apps/<name>.elf <name>` line in `boot/grub.cfg`). GRUB puts it in memory next to the
kernel; the kernel finds it in the boot information and copies it into its heap.
