use x86_64::structures::paging::{PageTableFlags, PhysFrame, Size4KiB};
use x86_64::{registers::control::Cr3, VirtAddr};

use crate::arch::x86_64::gdt;
use crate::kernel_core::process::{AddressSpace, ProcessHandle, DEFAULT_USER_STACK_TOP};
use crate::trace_error;
use crate::trace_info;

extern "C" {
    fn user_entry_stub();
    fn user_return_stub();
    fn syscall_entry_stub();
}

/// Enter user mode with the specified entry point and stack
pub fn enter_user_mode(entry_point: VirtAddr, stack_top: VirtAddr) -> ! {
    trace_info!(
        "[USER_MODE] Entering user mode at {:#x} with stack {:#x}",
        entry_point.as_u64(),
        stack_top.as_u64()
    );

    unsafe {
        // Call user_entry_stub to switch to user mode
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

/// Switch to user mode for a specific process
pub fn switch_to_user_process(process: ProcessHandle) -> ! {
    let address_space = process.address_space();
    trace_info!(
        "[USER_MODE] Switching to user process with address space {:#x}",
        address_space.cr3_frame().start_address().as_u64()
    );

    // Map user program space
    if let Err(err) = map_user_program_space(&address_space) {
        trace_error!("[USER_MODE] Failed to map user program space: {:?}", err);
        loop {
            unsafe {
                core::arch::asm!("hlt");
            }
        }
    }

    // Set up user program entry point - use simple address 0x1000
    let user_entry = VirtAddr::new(0x1000); // User code starts at 0x1000
    let user_stack = VirtAddr::new(DEFAULT_USER_STACK_TOP); // User stack at standard address

    trace_info!(
        "[USER_MODE] Starting user program at {:#x}",
        user_entry.as_u64()
    );
    trace_info!("[USER_MODE] With stack at: {:#x}", user_stack.as_u64());
    trace_info!("[USER_MODE] About to enter user mode...");

    enter_user_mode(user_entry, user_stack);
}

/// Switch from kernel mode to user mode
pub fn switch_to_user_mode(process: ProcessHandle) -> ! {
    let address_space = process.address_space();
    let (current_frame, _) = Cr3::read();
    let target_frame = address_space.cr3_frame();

    if current_frame == target_frame {
        // We're already in the right address space
        trace_info!("[USER_MODE] Already in correct address space");
    } else {
        // Switch to user's address space
        trace_info!(
            "[USER_MODE] Switching to user address space {:#x}",
            target_frame.start_address().as_u64()
        );
        unsafe {
            Cr3::write(target_frame, x86_64::registers::control::Cr3Flags::empty());
        }
    }

    // For now, we'll create a simple user program entry point
    let user_entry = VirtAddr::new(0x1000); // Code starts at 0x1000
    let user_stack = VirtAddr::new(DEFAULT_USER_STACK_TOP); // User stack at standard address

    // Map user code and data if not already mapped
    if let Err(err) = map_user_program_space(&address_space) {
        trace_error!("[USER_MODE] Failed to map user program space: {:?}", err);
        loop {
            unsafe {
                core::arch::asm!("hlt");
            }
        }
    }

    trace_info!(
        "[USER_MODE] Starting user program at {:#x}",
        user_entry.as_u64()
    );
    enter_user_mode(user_entry, user_stack);
}

/// Map user program space (code, data, stack)
fn map_user_program_space(address_space: &AddressSpace) -> Result<(), &'static str> {
    trace_info!("[USER_MODE] Mapping user program space");

    // Map user code at 0x1000 - executable (no NO_EXECUTE flag for code)
    let code_flags =
        PageTableFlags::PRESENT | PageTableFlags::USER_ACCESSIBLE | PageTableFlags::WRITABLE;
    if let Err(_err) = address_space.map_zeroed_user(0x1000, code_flags) {
        return Err("Failed to map user code");
    }

    // Write a simple user program at 0x1000 that just halts
    unsafe {
        let code_ptr = 0x1000 as *mut u8;
        // Simple user program: infinite loop with hlt
        code_ptr.write(0xf4); // hlt instruction
        code_ptr.offset(1).write(0xeb); // jmp short -1
        code_ptr.offset(2).write(0xfd); // relative offset -3 (go back 3 bytes)
    }

    // Map user data at 0x2000
    let data_flags =
        PageTableFlags::PRESENT | PageTableFlags::USER_ACCESSIBLE | PageTableFlags::WRITABLE;
    if let Err(_err) = address_space.map_zeroed_user(0x2000, data_flags) {
        return Err("Failed to map user data");
    }

    trace_info!("[USER_MODE] User program space mapped successfully");
    Ok(())
}

/// Check if current mode is user mode
pub fn is_user_mode() -> bool {
    unsafe {
        let cs: u64;
        core::arch::asm!("mov {}, cs", out(reg) cs);
        // Check if we're in ring 3 (user mode)
        (cs & 0x3) == 3
    }
}

/// Get current privilege level
pub fn current_privilege_level() -> u64 {
    unsafe {
        let cs: u64;
        core::arch::asm!("mov {}, cs", out(reg) cs);
        cs & 0x3
    }
}
