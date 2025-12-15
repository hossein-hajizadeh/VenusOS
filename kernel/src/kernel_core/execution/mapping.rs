//! User space memory mapping operations
//!
//! Handles user program and stack space mapping.

use x86_64::structures::paging::PageTableFlags;
use x86_64::VirtAddr;

use crate::kernel_core::process::{AddressSpace, DEFAULT_USER_STACK_SIZE, DEFAULT_USER_STACK_TOP};
use crate::trace_error;
use crate::trace_info;

/// Map user program and data space
pub fn map_user_program_space(address_space: &AddressSpace) -> Result<(), &'static str> {
    trace_info!("[USER] Mapping user program space");

    // Map user code at 0x1000 - executable
    let code_flags =
        PageTableFlags::PRESENT | PageTableFlags::USER_ACCESSIBLE | PageTableFlags::WRITABLE;
    if let Err(_err) = address_space.map_zeroed_user(0x1000, code_flags) {
        return Err("Failed to map user code");
    }

    // Map user data at 0x2000
    let data_flags =
        PageTableFlags::PRESENT | PageTableFlags::USER_ACCESSIBLE | PageTableFlags::WRITABLE;
    if let Err(_err) = address_space.map_zeroed_user(0x2000, data_flags) {
        return Err("Failed to map user data");
    }

    trace_info!("[USER] User program space mapped successfully");
    Ok(())
}

/// Setup user stack with proper alignment
pub fn setup_user_stack(address_space: &AddressSpace) -> Result<VirtAddr, &'static str> {
    use crate::kernel_core::process::{DEFAULT_USER_STACK_SIZE, DEFAULT_USER_STACK_TOP};

    let stack_flags =
        PageTableFlags::PRESENT | PageTableFlags::USER_ACCESSIBLE | PageTableFlags::WRITABLE;

    match address_space.map_user_stack(DEFAULT_USER_STACK_SIZE, DEFAULT_USER_STACK_TOP) {
        Ok(stack_top) => {
            trace_info!("[USER] User stack setup complete at {:#x}", stack_top);
            Ok(VirtAddr::new(stack_top))
        }
        Err(_) => Err("Failed to map user stack"),
    }
}
