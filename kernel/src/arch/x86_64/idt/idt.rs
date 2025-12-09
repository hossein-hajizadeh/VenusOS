#![allow(dead_code, static_mut_refs)]

use x86_64::structures::idt::{InterruptDescriptorTable, InterruptStackFrame, PageFaultErrorCode};

use crate::{
    arch::x86_64::{gdt::DF_IST, interrupts::InterruptIndex, pic},
    drivers::{keyboard, timer},
};

static mut IDT: InterruptDescriptorTable = InterruptDescriptorTable::new();

extern "x86-interrupt" fn no_err(_stack: InterruptStackFrame) {
    loop {}
}

extern "x86-interrupt" fn has_err(_stack: InterruptStackFrame, _code: u64) {
    loop {}
}

extern "x86-interrupt" fn pf(_stack: InterruptStackFrame, _code: PageFaultErrorCode) {
    loop {}
}

extern "x86-interrupt" fn df(_stack: InterruptStackFrame, _code: u64) -> ! {
    loop {}
}

extern "x86-interrupt" fn apic_timer(_stack: InterruptStackFrame) {
    timer::handle_interrupt();
}

extern "x86-interrupt" fn keyboard_irq(_stack: InterruptStackFrame) {
    keyboard::handle_interrupt();
    pic::notify_end_of_interrupt(1);
}

pub fn init() {
    unsafe {
        IDT.divide_error.set_handler_fn(no_err);
        IDT.debug.set_handler_fn(no_err);
        IDT.non_maskable_interrupt.set_handler_fn(no_err);
        IDT.breakpoint.set_handler_fn(no_err);
        IDT.overflow.set_handler_fn(no_err);
        IDT.bound_range_exceeded.set_handler_fn(no_err);
        IDT.invalid_opcode.set_handler_fn(no_err);
        IDT.device_not_available.set_handler_fn(no_err);

        IDT.double_fault
            .set_handler_fn(df)
            .set_stack_index(DF_IST as u16);

        IDT.invalid_tss.set_handler_fn(has_err);
        IDT.segment_not_present.set_handler_fn(has_err);
        IDT.stack_segment_fault.set_handler_fn(has_err);
        IDT.general_protection_fault.set_handler_fn(has_err);

        IDT.page_fault.set_handler_fn(pf);

        IDT.x87_floating_point.set_handler_fn(no_err);
        IDT.alignment_check.set_handler_fn(has_err);
        IDT.simd_floating_point.set_handler_fn(no_err);
        IDT.virtualization.set_handler_fn(no_err);

        IDT[InterruptIndex::ApicTimer.as_usize()].set_handler_fn(apic_timer);
        IDT[InterruptIndex::Keyboard.as_usize()].set_handler_fn(keyboard_irq);

        IDT.load();
    }
}
