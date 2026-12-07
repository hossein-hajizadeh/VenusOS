//! x86_64-specific user mode operations.

#![allow(dead_code)] // driver/helper API: not every function has a caller yet

use x86_64::VirtAddr;

use crate::trace_info;

extern "C" {
    fn user_entry_stub();
}

/// Enter user mode with architecture-specific transition stub.
pub fn enter_user_mode(entry_point: VirtAddr, stack_top: VirtAddr) -> ! {
    trace_info!(
        "[USER][x86_64] enter at {:#x} stack {:#x}",
        entry_point.as_u64(),
        stack_top.as_u64()
    );

    unsafe {
        let user_stack = stack_top.as_u64();
        let entry = entry_point.as_u64();

        core::arch::asm!(
            "mov rdi, {}",
            "mov rsi, {}",
            "call user_entry_stub",
            in(reg) user_stack,
            in(reg) entry,
            options(noreturn)
        );
    }
}

/// Determine if the CPU currently runs in ring3.
pub fn is_user_mode() -> bool {
    unsafe {
        let cs: u64;
        core::arch::asm!("mov {}, cs", out(reg) cs);
        (cs & 0x3) == 3
    }
}

/// Fetch the active privilege level (0-3).
pub fn current_privilege_level() -> u64 {
    unsafe {
        let cs: u64;
        core::arch::asm!("mov {}, cs", out(reg) cs);
        cs & 0x3
    }
}
