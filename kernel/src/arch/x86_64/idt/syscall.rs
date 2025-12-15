use crate::kernel_core::syscall::{self, SyscallArgs};

extern "C" {
    pub fn syscall_int80_stub();
}

/// C-compatible register structure for syscall handling
#[repr(C)]
pub struct SavedRegisters {
    pub r11: u64,
    pub r10: u64,
    pub r9: u64,
    pub r8: u64,
    pub rdi: u64,
    pub rsi: u64,
    pub rdx: u64,
    pub rcx: u64,
    pub rbx: u64,
    pub rax: u64,
}

/// Syscall handler for int 0x80 interrupts
#[no_mangle]
pub extern "C" fn syscall_int80_handler(regs: *mut SavedRegisters) -> u64 {
    let regs = unsafe { &mut *regs };
    let args = SyscallArgs::new(
        regs.rax, regs.rbx, regs.rcx, regs.rdx, regs.rsi, regs.rdi, regs.r8,
    );
    syscall::handle(&args).encode()
}
