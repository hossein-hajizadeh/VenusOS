//! x86_64-specific user mode operations

use x86_64::structures::paging::PageTableFlags;
use x86_64::{registers::control::Cr3, VirtAddr};

use crate::kernel_core::process::{AddressSpace, ProcessHandle, DEFAULT_USER_STACK_TOP};
use crate::trace_error;
use crate::trace_info;

extern "C" {
    fn user_entry_stub();
    fn user_return_stub();
    fn syscall_entry_stub();
}

/// Map user program space (code, data, stack)
pub fn map_user_program_space(address_space: &AddressSpace) -> Result<(), &'static str> {
    trace_info!("[USER] Mapping user program space");

    let code_flags =
        PageTableFlags::PRESENT | PageTableFlags::USER_ACCESSIBLE | PageTableFlags::NO_EXECUTE;
    if let Err(_err) = address_space.map_zeroed_user(0x1000, code_flags) {
        return Err("Failed to map user code");
    }

    let data_flags =
        PageTableFlags::PRESENT | PageTableFlags::USER_ACCESSIBLE | PageTableFlags::WRITABLE;
    if let Err(_err) = address_space.map_zeroed_user(0x2000, data_flags) {
        return Err("Failed to map user data");
    }

    // Now that pages are mapped with proper flags, we can safely write to them
    unsafe {
        let code_ptr = 0x1000 as *mut u8;
        code_ptr.write(0xf4); // hlt instruction - safest user space code
        code_ptr.offset(1).write(0xeb); // jmp short -2 (infinite loop)
        code_ptr.offset(2).write(0xfd);
    }

    trace_info!("[USER] User program space mapped successfully");
    Ok(())
}
