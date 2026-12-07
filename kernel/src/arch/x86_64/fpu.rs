//! The SSE and x87 floating point registers, for user programs.
//!
//! C compilers use the SSE registers (xmm0-15) even for plain code such as copying memory, and
//! for every `double`. The kernel itself is built without them (the `x86_64-unknown-none`
//! target is soft-float), so only user tasks need them saved.
//!
//! On a task switch, `fxsave` stores the 512 bytes of SSE and x87 state of the user task that
//! stops, and `fxrstor` loads them for the user task that starts. A new task starts from a
//! clean state (taken once at boot, after `fninit`).

/// The `fxsave` area: 512 bytes, which the CPU wants 16-byte aligned.
#[derive(Clone, Copy)]
#[repr(C, align(16))]
pub struct FpuState([u8; 512]);

/// The state a new task starts with.
static mut INITIAL: FpuState = FpuState([0; 512]);

/// Switch the registers on (CR0, CR4) and take the clean starting state. Called once at boot.
pub fn init() {
    use x86_64::registers::control::{Cr0, Cr0Flags, Cr4, Cr4Flags};
    unsafe {
        Cr0::update(|flags| {
            flags.remove(Cr0Flags::EMULATE_COPROCESSOR);
            flags.insert(Cr0Flags::MONITOR_COPROCESSOR);
        });
        Cr4::update(|flags| {
            flags.insert(Cr4Flags::OSFXSR | Cr4Flags::OSXMMEXCPT_ENABLE);
        });
        core::arch::asm!("fninit", options(nomem, nostack));
        save(&mut *core::ptr::addr_of_mut!(INITIAL));
    }
}

/// A clean state for a new task.
pub fn initial() -> FpuState {
    unsafe { *core::ptr::addr_of!(INITIAL) }
}

/// Store the current registers in `state`.
pub fn save(state: &mut FpuState) {
    unsafe {
        core::arch::asm!("fxsave64 [{}]", in(reg) state.0.as_mut_ptr(), options(nostack));
    }
}

/// Load the registers from `state`.
pub fn restore(state: &FpuState) {
    unsafe {
        core::arch::asm!("fxrstor64 [{}]", in(reg) state.0.as_ptr(), options(nostack, readonly));
    }
}
