//! Interrupt Descriptor Table (IDT) management
use x86_64::{
    structures::idt::{InterruptDescriptorTable, InterruptStackFrame},
    PrivilegeLevel, VirtAddr,
};

use crate::arch::x86_64::{
    gdt::DF_IST,
    interrupts::{InterruptIndex, SYSCALL_VECTOR},
};

mod handlers;
mod handlers_invalid_opcode;
mod handlers_no_error;
mod handlers_page_fault;
mod syscall;

// Global IDT declaration
static mut IDT: InterruptDescriptorTable = InterruptDescriptorTable::new();

pub use handlers::{
    apic_error, apic_timer, df, halt_loop, has_err, keyboard_irq, mouse_irq, serial_irq, spurious,
};

pub use handlers_page_fault::pf;

pub use syscall::{syscall_int80_handler, SavedRegisters};

/// Initialize the Interrupt Descriptor Table (IDT)
pub fn init() {
    unsafe {
        // Set up CPU exception handlers
        IDT.divide_error
            .set_handler_fn(handlers_no_error::divide_error);
        IDT.debug.set_handler_fn(handlers_no_error::debug);
        IDT.non_maskable_interrupt
            .set_handler_fn(handlers_no_error::non_maskable_interrupt);
        IDT.breakpoint.set_handler_fn(handlers_no_error::breakpoint);
        IDT.overflow.set_handler_fn(handlers_no_error::overflow);
        IDT.bound_range_exceeded
            .set_handler_fn(handlers_no_error::bound_range_exceeded);
        IDT.invalid_opcode
            .set_handler_fn(handlers_invalid_opcode::invalid_opcode);
        IDT.device_not_available
            .set_handler_fn(handlers_no_error::device_not_available);

        // Double fault with custom stack index
        IDT.double_fault
            .set_handler_fn(handlers::df)
            .set_stack_index(DF_IST as u16);

        // CPU exceptions with error codes
        IDT.invalid_tss.set_handler_fn(handlers::has_err);
        IDT.segment_not_present.set_handler_fn(handlers::has_err);
        IDT.stack_segment_fault.set_handler_fn(handlers::has_err);
        IDT.general_protection_fault
            .set_handler_fn(handlers::has_err);

        // Page fault handler
        IDT.page_fault.set_handler_fn(handlers_page_fault::pf);

        // Floating point exceptions
        IDT.x87_floating_point
            .set_handler_fn(handlers_no_error::x87_floating_point);
        IDT.alignment_check.set_handler_fn(handlers::has_err);
        IDT.simd_floating_point
            .set_handler_fn(handlers_no_error::simd_floating_point);
        IDT.virtualization
            .set_handler_fn(handlers_no_error::virtualization);

        // Hardware interrupt handlers
        IDT[InterruptIndex::ApicTimer.as_usize()].set_handler_fn(handlers::apic_timer);
        IDT[InterruptIndex::Keyboard.as_usize()].set_handler_fn(handlers::keyboard_irq);
        IDT[InterruptIndex::Mouse.as_usize()].set_handler_fn(handlers::mouse_irq);
        IDT[InterruptIndex::Serial.as_usize()].set_handler_fn(handlers::serial_irq);
        IDT[InterruptIndex::Spurious.as_usize()].set_handler_fn(handlers::spurious);

        // APIC error interrupt
        IDT[crate::arch::x86_64::interrupts::APIC_ERROR_VECTOR as usize]
            .set_handler_fn(handlers::apic_error);

        // Syscall handler for user mode
        IDT[SYSCALL_VECTOR as usize]
            .set_handler_addr(VirtAddr::new(
                syscall::syscall_int80_stub as *const () as u64,
            ))
            .set_privilege_level(PrivilegeLevel::Ring3);

        // Load the IDT
        IDT.load();
    }
}

/// Get access to the global IDT (for internal use only)
pub unsafe fn get_idt() -> &'static mut InterruptDescriptorTable {
    &mut IDT
}
