//! Going to ring 3 for the first time (the assembly is in `assembly/user_mode_transition.S`).

use x86_64::VirtAddr;

use crate::trace_info;

extern "C" {
    fn user_entry_stub();
}

/// Start running a program at `entry_point` with its stack at `stack_top`.
pub fn enter_user_mode(entry_point: VirtAddr, stack_top: VirtAddr) -> ! {
    trace_info!(
        "[USER][x86_64] enter at {:#x} stack {:#x}",
        entry_point.as_u64(),
        stack_top.as_u64()
    );

    unsafe {
        core::arch::asm!(
            "call {stub}",
            stub = sym user_entry_stub,
            in("rdi") stack_top.as_u64(),
            in("rsi") entry_point.as_u64(),
            options(noreturn)
        );
    }
}
