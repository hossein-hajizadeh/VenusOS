//! The `syscall` instruction: the second way from user mode into the kernel, beside `int 0x80`.
//!
//! The two doors are kept on purpose:
//! - `int 0x80` is an ordinary interrupt. The CPU switches to the kernel stack from the TSS and
//!   pushes a return frame by itself. The Rust programs use it with VenusOS's own call numbers.
//! - `syscall` is the fast door that Linux uses. The CPU only jumps to the address in the LSTAR
//!   register, saving the return address in `rcx` and the flags in `r11`. It does not switch
//!   stacks and pushes nothing, so the entry stub (`syscall_entry_stub` in `isr_stub.S`) does
//!   that by hand. C programs built with musl libc come in this way, with Linux call numbers
//!   (see `kernel_core::syscall::linux`).
//!
//! The stub returns with `iretq`, not `sysretq`. `sysretq` needs the user code and data
//! descriptors in the opposite order from our GDT, and returning with it to a bad address is a
//! known trap on Intel CPUs. `iretq` is a little slower but simple and safe.

use x86_64::registers::{
    control::{Cr0, Cr0Flags, Cr4, Cr4Flags},
    model_specific::{Efer, EferFlags, FsBase, LStar, Msr, SFMask},
    rflags::RFlags,
};
use x86_64::VirtAddr;

use crate::{kernel_core::syscall::linux, trace_info};

extern "C" {
    fn syscall_entry_stub();
}

/// The kernel stack the entry stub switches to: the top of the current user task's kernel
/// stack, updated on every task switch. One CPU, so one value is enough.
#[export_name = "syscall_kernel_rsp"]
static mut SYSCALL_KERNEL_RSP: u64 = 0;

/// Scratch space for the user stack pointer while the stub changes stacks. It is copied onto
/// the kernel stack before anything else can run, so one value is enough here too.
#[export_name = "syscall_user_rsp"]
static mut SYSCALL_USER_RSP: u64 = 0;

/// STAR model-specific register: bits 32..47 hold the kernel code selector for `syscall`
/// (the CPU takes the stack selector as that plus 8). Bits 48..63 are for `sysret`, unused.
const MSR_STAR: u32 = 0xC000_0081;
const KERNEL_CODE_SELECTOR: u64 = 0x08; // kernel data 0x10 follows it, as `syscall` needs

/// Switch on SSE and the `syscall` instruction. Called once at boot.
pub fn init() {
    enable_sse();
    unsafe {
        Msr::new(MSR_STAR).write(KERNEL_CODE_SELECTOR << 32);
        LStar::write(VirtAddr::new(syscall_entry_stub as *const () as u64));
        // Flags cleared on entry: interrupts stay off until the stub is on the kernel stack,
        // like for `int 0x80`, and the direction, trap and alignment-check flags start clean.
        SFMask::write(
            RFlags::INTERRUPT_FLAG
                | RFlags::TRAP_FLAG
                | RFlags::DIRECTION_FLAG
                | RFlags::ALIGNMENT_CHECK,
        );
        Efer::update(|flags| flags.insert(EferFlags::SYSTEM_CALL_EXTENSIONS));
    }
    trace_info!("[SYSCALL] syscall instruction enabled (Linux system calls for C programs)");
}

/// C compilers use the SSE registers (xmm0-15) even for plain code such as copying memory, so
/// user programs need them. The kernel itself is built without SSE.
///
/// The registers are not yet saved on a task switch: that is fine while only one user program
/// runs at a time, which is the case today (the shell waits for it).
fn enable_sse() {
    unsafe {
        Cr0::update(|flags| {
            flags.remove(Cr0Flags::EMULATE_COPROCESSOR);
            flags.insert(Cr0Flags::MONITOR_COPROCESSOR);
        });
        Cr4::update(|flags| {
            flags.insert(Cr4Flags::OSFXSR | Cr4Flags::OSXMMEXCPT_ENABLE);
        });
        core::arch::asm!("fninit", options(nomem, nostack));
    }
}

/// The kernel stack for `syscall` from the task about to run (see [`SYSCALL_KERNEL_RSP`]).
pub fn set_kernel_stack(top: u64) {
    unsafe {
        SYSCALL_KERNEL_RSP = top;
    }
}

/// Load the FS segment base, where a C program keeps its thread-local data.
pub fn set_fs_base(value: u64) {
    FsBase::write(VirtAddr::new_truncate(value));
}

/// What the entry stub saved on the kernel stack, lowest address first. The registers are put
/// back on return; Linux keeps all of them except `rax` (the result), `rcx` and `r11`.
#[repr(C)]
pub struct SyscallFrame {
    pub r9: u64,
    pub r8: u64,
    pub r10: u64,
    pub rdx: u64,
    pub rsi: u64,
    pub rdi: u64,
    /// The call number.
    pub rax: u64,
    // The frame for `iretq`.
    pub rip: u64,
    pub cs: u64,
    pub rflags: u64,
    pub rsp: u64,
    pub ss: u64,
}

/// Called by the entry stub. Linux passes the arguments in rdi, rsi, rdx, r10, r8 and r9
/// (r10, not rcx, because `syscall` overwrites rcx). The result goes back in rax.
#[no_mangle]
extern "C" fn syscall_linux_handler(frame: *mut SyscallFrame) -> u64 {
    let frame = unsafe { &mut *frame };
    let args = [
        frame.rdi, frame.rsi, frame.rdx, frame.r10, frame.r8, frame.r9,
    ];
    linux::handle(frame.rax, &args) as u64
}
