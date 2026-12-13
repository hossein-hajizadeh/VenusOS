TARGET_TRIPLE = x86_64-unknown-none
BUILD_DIR    ?= target
KERNEL_LIB    = $(BUILD_DIR)/$(TARGET_TRIPLE)/release/libkernel.a
KERNEL_ELF    = $(BUILD_DIR)/$(TARGET_TRIPLE)/release/kernel.elf
KERNEL_DEBUG  = $(KERNEL_ELF).debug
LINKER_SCRIPT = kernel/linker.ld
OBJCOPY       ?= llvm-objcopy
GRUB_MKRESCUE ?= grub-mkrescue
GRUB_MKSTANDALONE ?= grub-mkstandalone
DISK_IMG     ?= disk.img
DISK_SIZE    ?= 64M
EXAMPLES     = examples
# Rust programs without the standard library (examples/rust-no-std/src/bin/<name>.rs); they use
# VenusOS's own system calls. `welcome` is built into the kernel.
NATIVE_DIR   = $(EXAMPLES)/rust-no-std/target/$(TARGET_TRIPLE)/release
WELCOME_ELF  = $(NATIVE_DIR)/welcome
# user programs that GRUB loads as Multiboot2 modules (see boot/grub.cfg)
MODULE_APPS  = hello
# user programs put on the CD in /apps; the kernel reads them when they are started
CDROM_APPS   = fib notes launch
# user programs for the separate apps CD (make apps-iso), to try a second CD drive
APPS_CD_APPS = primes calc
# C programs (examples/c/<name>.c), built with musl libc and also put on the apps CD. They
# are position-independent (-static-pie): the kernel places them at 0x8000400000, and musl's
# startup code fixes up its own pointers. They talk to the kernel through Linux system calls.
# Each is linked with posix_spawn for VenusOS.
POSIX_SPAWN  = userland/libc/posix_spawn.c
C_APPS       = c_hello c_files c_memory c_float c_names c_dirs c_clock c_snake c_bigfile c_keys c_menu c_mandelbrot
MUSL_CC     ?= musl-gcc
C_APP_FLAGS  = -static-pie -O2 -Wall -s
C_APP_ELFS   = $(patsubst %,$(BUILD_DIR)/examples/c/%,$(C_APPS))
# C++ programs (examples/cpp/<name>.cpp), built with the system's own g++ and glibc: the
# C++ library that comes with g++ is built for glibc, not musl. glibc's start-up needs a few more
# Linux system calls than musl's, but the kernel answers those too.
CPP_APPS     = cpp_hello
CXX         ?= g++
CPP_APP_FLAGS = -static-pie -O2 -Wall -s
CPP_APP_ELFS = $(patsubst %,$(BUILD_DIR)/examples/cpp/%,$(CPP_APPS))
# The programs that belong to VenusOS (a folder each in userland/runtimes and
# userland/utilities): Rust with the standard library, built for Linux with musl like the C
# programs (static and position-independent), and put on the apps CD.
RUST_APPS    = wasm kibi js grep wc sort head more top
RUST_APPS_DIR = userland/target/x86_64-unknown-linux-musl/release
# Rust examples built the same way (examples/rust/src/bin/<name>.rs).
RUST_EXAMPLES = rs_hello
RUST_EXAMPLES_DIR = $(EXAMPLES)/rust/target/x86_64-unknown-linux-musl/release
# Rust programs that go on the boot CD instead, so they are there without the apps CD.
BOOT_RUST_APPS = cat
# WebAssembly programs (examples/rust-wasm/src/bin/<name>.rs), built for wasm32-wasip1; `wasm`
# runs them.
WASM_APPS    = wasm_hello wasm_files
WASM_APPS_DIR = $(EXAMPLES)/rust-wasm/target/wasm32-wasip1/release
# C# programs (examples/csharp/<name>/), built with .NET 8 for WebAssembly (WASI). They go
# on the apps CD in /apps as <name>.dll, and `wasm` runs them with .NET's runtime, dotnet.wasm, which goes in
# /dotnet with the libraries they use. Needs the .NET SDK with the wasi-experimental-net8
# workload (see docs/building.md); without `dotnet`, the apps CD has no C# programs.
CS_APPS      = cscalc
DOTNET_ROOT ?= $(HOME)/.dotnet
DOTNET      ?= $(firstword $(shell command -v dotnet) $(wildcard $(DOTNET_ROOT)/dotnet))
DOTNET_WASI  = $(lastword $(sort $(wildcard $(DOTNET_ROOT)/packs/Microsoft.NETCore.App.Runtime.Mono.wasi-wasm/8.0.*/runtimes/wasi-wasm)))
# The libraries of .NET a program here may use (more can be added from $(DOTNET_WASI)/lib).
CS_LIBS      = System.Runtime System.Console System.Runtime.InteropServices System.Threading
CS_ROOT      = $(BUILD_DIR)/cs_root
# TCC, the Tiny C Compiler (LGPL), so C can be compiled on VenusOS itself. Its source is fetched
# at a fixed commit and built with musl like the C programs. It goes on the boot CD with what it
# needs in /tcc: its own headers and libtcc1.a, and musl's headers, libc.a and start-up files.
# Every path it uses is relative to /media/cdrom/tcc, and what it makes is static and linked at
# 0x8000400000, where VenusOS puts programs.
TCC_REPO     = https://repo.or.cz/tinycc.git
TCC_COMMIT   = 79ba9908
TCC_SRC      = $(BUILD_DIR)/tinycc
TCC_ROOT     = $(BUILD_DIR)/tcc_root
TCC_LIBC     = $(TCC_ROOT)/tcc/musl/lib/libc.a
MUSL_LIB    ?= /usr/lib/x86_64-linux-musl
MUSL_INCLUDE ?= /usr/include/x86_64-linux-musl
# What `make release` makes, and the licences it puts on both CDs (empty in other builds).
RELEASE_DIR  = $(BUILD_DIR)/release-files
LICENSES    ?=

BOOT_SRCS    = kernel/src/boot/multiboot2_header.S \
               kernel/src/boot/long_mode.S
BOOT_OBJS    = $(patsubst kernel/src/boot/%.S,$(BUILD_DIR)/boot/%.o,$(BOOT_SRCS))


# Assembly stubs for user mode
ENTRY_SRCS   = kernel/src/arch/x86_64/assembly/user_mode_transition.S \
               kernel/src/arch/x86_64/gdt/gdt_flush.S \
               kernel/src/arch/x86_64/idt/idt_load.S \
               kernel/src/arch/x86_64/idt/default_handler.S \
               kernel/src/arch/x86_64/interrupts/isr_stub.S
ENTRY_OBJS   = $(patsubst kernel/src/arch/x86_64/%.S,$(BUILD_DIR)/arch/%.o,$(ENTRY_SRCS))

all: iso

build: $(WELCOME_ELF)
	CARGO_TARGET_DIR=$(BUILD_DIR) cargo build --release -Z build-std=core,alloc,compiler_builtins --target $(TARGET_TRIPLE)

err: $(WELCOME_ELF)
	CARGO_TARGET_DIR=$(BUILD_DIR) RUSTFLAGS="-A warnings" cargo build --release -Z build-std=core,alloc,compiler_builtins --target $(TARGET_TRIPLE)


$(BUILD_DIR)/boot/%.o: kernel/src/boot/%.S
	mkdir -p $(dir $@)
	cc -m64 -c $< -o $@

$(BUILD_DIR)/arch/%.o: kernel/src/arch/x86_64/%.S
	mkdir -p $(dir $@)
	cc -m64 -c $< -o $@


$(KERNEL_ELF): $(KERNEL_LIB) $(BOOT_OBJS) $(ENTRY_OBJS) $(LINKER_SCRIPT)
	@echo "Building kernel with:"
	@echo "  BOOT_OBJS: $(BOOT_OBJS)"
	@echo "  ENTRY_OBJS: $(ENTRY_OBJS)"
	@echo "  KERNEL_LIB: $(KERNEL_LIB)"
	ld -m elf_x86_64 -T $(LINKER_SCRIPT) -nostdlib -o $(KERNEL_ELF) $(BOOT_OBJS) $(ENTRY_OBJS) $(KERNEL_LIB)
	$(OBJCOPY) --only-keep-debug $(KERNEL_ELF) $(KERNEL_DEBUG)
	$(OBJCOPY) --strip-unneeded $(KERNEL_ELF)
	$(OBJCOPY) --add-gnu-debuglink=$(KERNEL_DEBUG) $(KERNEL_ELF)

iso: build $(KERNEL_ELF) $(TCC_ROOT)/apps/tcc.elf $(TCC_LIBC) rust-apps
	rm -rf iso_root
	mkdir -p iso_root/boot/grub
	cp $(KERNEL_ELF) iso_root/boot/kernel.elf
	mkdir -p iso_root/boot/apps
	for app in $(MODULE_APPS); do cp $(NATIVE_DIR)/$$app iso_root/boot/apps/$$app.elf; done
	mkdir -p iso_root/apps
	for app in $(CDROM_APPS); do cp $(NATIVE_DIR)/$$app iso_root/apps/$$app.elf; done
	for app in $(BOOT_RUST_APPS); do cp $(RUST_APPS_DIR)/$$app iso_root/apps/$$app.elf; done
	echo 'VenusOS CD. Programs in /media/cdrom/apps run by their name, e.g. fib' > iso_root/README.TXT
	cp -r examples/cd-files/. iso_root/
	mkdir -p iso_root/share/kibi
	cp -r userland/utilities/kibi/syntax.d iso_root/share/kibi/
	cp -r $(TCC_ROOT)/. iso_root/
	if [ -n "$(LICENSES)" ]; then cp $(LICENSES) iso_root/; fi
	cp boot/grub.cfg iso_root/boot/grub/grub.cfg
	@command -v $(GRUB_MKSTANDALONE) >/dev/null || (echo "Missing $(GRUB_MKSTANDALONE) for UEFI boot; install grub-efi-amd64 (or equivalent)" && exit 1)
	mkdir -p iso_root/EFI/BOOT
	$(GRUB_MKSTANDALONE) -O x86_64-efi -o iso_root/EFI/BOOT/BOOTX64.EFI "boot/grub/grub.cfg=boot/grub/grub.cfg"
	$(GRUB_MKRESCUE) -o VenusOS.iso iso_root


runm0: iso $(DISK_IMG)
	DISPLAY=:0 qemu-system-x86_64 -cdrom VenusOS.iso -drive format=raw,file=$(DISK_IMG),if=ide -serial stdio -m 512M

run: iso $(DISK_IMG)
	qemu-system-x86_64 -cdrom VenusOS.iso -drive format=raw,file=$(DISK_IMG),if=ide -serial stdio -m 512M

# A second CD with only programs in /apps; inside VenusOS it shows up as /media/cdrom1.
apps-iso: build $(C_APP_ELFS) $(CPP_APP_ELFS) rust-apps rust-examples wasm-examples cs-examples
	rm -rf apps_root && mkdir -p apps_root/apps
	if [ -d $(CS_ROOT) ]; then cp -r $(CS_ROOT)/. apps_root/; fi
	for app in $(APPS_CD_APPS); do cp $(NATIVE_DIR)/$$app apps_root/apps/$$app.elf; done
	for elf in $(C_APP_ELFS) $(CPP_APP_ELFS); do cp $$elf apps_root/apps/$$(basename $$elf).elf; done
	for app in $(RUST_APPS); do cp $(RUST_APPS_DIR)/$$app apps_root/apps/$$app.elf; done
	for app in $(RUST_EXAMPLES); do cp $(RUST_EXAMPLES_DIR)/$$app apps_root/apps/$$app.elf; done
	for app in $(WASM_APPS); do cp $(WASM_APPS_DIR)/$$app.wasm apps_root/apps/$$app.wasm; done
	if [ -n "$(LICENSES)" ]; then cp $(LICENSES) apps_root/; fi
	xorriso -as mkisofs -R -V VENUS_APPS -o apps.iso apps_root

# The files of a GitHub release, in $(RELEASE_DIR): both CDs, the licences of the third-party
# software on them, and the source of GRUB (GPL) and TCC (LGPL), which has to go with them. The
# C++ programs stay out: they have glibc (LGPL) inside, and its source would have to go along too.
# Needs Ubuntu, because GRUB's source is looked up by the version of the installed packages.
release: tcc
	rm -rf $(RELEASE_DIR) && mkdir -p $(RELEASE_DIR)
	python3 scripts/third_party_licenses.py $(TCC_SRC) "$(if $(DOTNET_WASI),$(DOTNET_ROOT))" $(RELEASE_DIR)/THIRD_PARTY_LICENSES.txt
	bash scripts/third_party_sources.sh $(TCC_SRC) $(TCC_COMMIT) $(RELEASE_DIR)/VenusOS-sources.tar.gz
	$(MAKE) iso apps-iso CPP_APPS= LICENSES="LICENSE $(RELEASE_DIR)/THIRD_PARTY_LICENSES.txt"
	cp VenusOS.iso apps.iso $(RELEASE_DIR)/
	cd $(RELEASE_DIR) && sha256sum * > SHA256SUMS && ls -l

# Boot with the apps CD in a second drive (IDE 0:1)
run-apps-cd: iso apps-iso $(DISK_IMG)
	qemu-system-x86_64 -cdrom VenusOS.iso -drive format=raw,file=$(DISK_IMG),if=ide 		-drive file=apps.iso,media=cdrom,if=ide,index=1 -serial stdio -m 512M

runmouse:iso $(DISK_IMG)
	qemu-system-x86_64 \
	-machine pc,usb=off \
	-cdrom VenusOS.iso \
	-drive format=raw,file=disk.img,if=ide \
	-serial stdio \
	-m 512M \
	-no-reboot


debug: iso $(DISK_IMG)
	qemu-system-x86_64 -cdrom VenusOS.iso -drive format=raw,file=$(DISK_IMG),if=ide \
	-serial stdio -m 512M -S -s -monitor telnet:127.0.0.1:4444,server,nowait

# QEMU monitor in separate terminal
debug-monitor: iso $(DISK_IMG)
	qemu-system-x86_64 -cdrom VenusOS.iso -drive format=raw,file=$(DISK_IMG),if=ide \
	-serial stdio -m 512M -S -s -monitor telnet:127.0.0.1:4444,server,nowait &
	@echo "QEMU Monitor running on telnet://127.0.0.1:4444"
	@echo "Connect with: telnet 127.0.0.1 4444"

# GDB debugging
debug-gdb: iso $(DISK_IMG)
	qemu-system-x86_64 -cdrom VenusOS.iso -drive format=raw,file=$(DISK_IMG),if=ide \
	-serial stdio -m 512M -S -s &
	@echo "GDB server running on port 1234"
	@echo "Connect with: gdb kernel.elf"
	@echo "Then in GDB: target remote localhost:1234"

$(DISK_IMG):
	qemu-img create -f raw $(DISK_IMG) $(DISK_SIZE)

$(BUILD_DIR)/examples/c/%: $(EXAMPLES)/c/%.c $(POSIX_SPAWN)
	@command -v $(MUSL_CC) >/dev/null || (echo "Missing $(MUSL_CC) for the C programs; install musl-tools" && exit 1)
	mkdir -p $(dir $@)
	$(MUSL_CC) $(C_APP_FLAGS) -o $@ $< $(POSIX_SPAWN)

$(BUILD_DIR)/examples/cpp/%: $(EXAMPLES)/cpp/%.cpp
	mkdir -p $(dir $@)
	$(CXX) $(CPP_APP_FLAGS) -o $@ $<

c-examples: $(C_APP_ELFS)

cpp-examples: $(CPP_APP_ELFS)

tcc: $(TCC_ROOT)/apps/tcc.elf

$(TCC_ROOT)/apps/tcc.elf:
	@command -v $(MUSL_CC) >/dev/null || (echo "Missing $(MUSL_CC) for tcc; install musl-tools" && exit 1)
	test -d $(TCC_SRC) || git clone -q $(TCC_REPO) $(TCC_SRC)
	cd $(TCC_SRC) && git checkout -q $(TCC_COMMIT) && ./configure --cc=$(MUSL_CC) --config-musl \
	  --extra-ldflags="-static-pie -s" --tccdir=/media/cdrom/tcc \
	  --sysincludepaths="{B}/include:{B}/musl/include" --libpaths="{B}:{B}/musl/lib" \
	  --crtprefix="{B}/musl/lib" --elfinterp=/none --tcc-switches="-static -Wl,-Ttext=0x8000400000" \
	  --config-backtrace=no --config-bcheck=no
	# libtcc1.a is compiled by the new tcc, which looks for headers where VenusOS has them.
	$(MAKE) -C $(TCC_SRC) "XFLAGS-unx=-B$(abspath $(TCC_SRC)) -I$(MUSL_INCLUDE)"
	rm -rf $(TCC_ROOT) && mkdir -p $(TCC_ROOT)/apps $(TCC_ROOT)/tcc/musl/lib
	cp -r $(TCC_SRC)/include $(TCC_ROOT)/tcc/include
	cp $(TCC_SRC)/libtcc1.a $(TCC_ROOT)/tcc/
	cp -r $(MUSL_INCLUDE) $(TCC_ROOT)/tcc/musl/include
	cp $(MUSL_LIB)/crt1.o $(MUSL_LIB)/crti.o $(MUSL_LIB)/crtn.o $(TCC_ROOT)/tcc/musl/lib/
	cp $(TCC_SRC)/tcc $@

# musl's libc.a for tcc, with posix_spawn and posix_spawnp from userland/libc/posix_spawn.c
# in place of musl's, so a program compiled on VenusOS can start others too.
$(TCC_LIBC): $(TCC_ROOT)/apps/tcc.elf $(POSIX_SPAWN)
	$(MUSL_CC) -O2 -Wall -fPIE -c $(POSIX_SPAWN) -o $(BUILD_DIR)/venus_spawn.o
	cp $(MUSL_LIB)/libc.a $@
	ar d $@ posix_spawn.lo posix_spawnp.lo
	ar rs $@ $(BUILD_DIR)/venus_spawn.o

rust-apps:
	cd userland && cargo build --release

rust-examples:
	cd $(EXAMPLES)/rust && cargo build --release

wasm-examples:
	cd $(EXAMPLES)/rust-wasm && cargo build --release

# The C# programs and .NET's runtime, in $(CS_ROOT) as they go on the apps CD: /apps/<name>.dll,
# and /dotnet/dotnet.wasm with the libraries and a copy of each program in /dotnet/managed,
# where the runtime loads them from.
cs-examples:
	rm -rf $(CS_ROOT)
	@if [ -z "$(DOTNET)" ] || [ -z "$(DOTNET_WASI)" ]; then \
		echo "no .NET SDK with the wasi-experimental-net8 workload: no C# programs on the apps CD"; \
		exit 0; \
	fi; \
	set -e; \
	mkdir -p $(CS_ROOT)/apps $(CS_ROOT)/dotnet/managed; \
	cp $(DOTNET_WASI)/native/dotnet.wasm $(CS_ROOT)/dotnet/; \
	cp $(DOTNET_WASI)/native/System.Private.CoreLib.dll $(CS_ROOT)/dotnet/managed/; \
	for lib in $(CS_LIBS); do cp $(DOTNET_WASI)/lib/net8.0/$$lib.dll $(CS_ROOT)/dotnet/managed/; done; \
	for app in $(CS_APPS); do \
		DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1 $(DOTNET) build -c Release -v quiet \
			$(EXAMPLES)/csharp/$$app -o $(BUILD_DIR)/examples/csharp/$$app; \
		cp $(BUILD_DIR)/examples/csharp/$$app/$$app.dll $(CS_ROOT)/apps/; \
		cp $(BUILD_DIR)/examples/csharp/$$app/$$app.dll $(CS_ROOT)/dotnet/managed/; \
	done

$(WELCOME_ELF): $(wildcard $(EXAMPLES)/rust-no-std/src/*/*.rs)
	cd $(EXAMPLES)/rust-no-std && cargo build --release

clean:
	cargo clean
	cargo clean --manifest-path $(EXAMPLES)/rust-no-std/Cargo.toml
	cargo clean --manifest-path userland/Cargo.toml
	cargo clean --manifest-path $(EXAMPLES)/rust/Cargo.toml
	cargo clean --manifest-path $(EXAMPLES)/rust-wasm/Cargo.toml
	rm -rf iso_root VenusOS.iso apps_root apps.iso
