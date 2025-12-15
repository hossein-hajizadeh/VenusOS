#![allow(dead_code, static_mut_refs)]

use x86_64::{instructions::hlt, structures::idt::InterruptStackFrame};

use crate::{
    arch::x86_64::{
        apic::local_apic,
        interrupts::{InterruptIndex, APIC_ERROR_VECTOR, SPURIOUS_VECTOR},
    },
    drivers::{keyboard, serial, timer},
    services::shell,
    trace_error, trace_info,
};

/// Helper function for CPU halt loop
pub fn halt_loop() -> ! {
    loop {
        hlt();
    }
}

/// CPU exception handler for exceptions without error code
pub extern "x86-interrupt" fn no_err(stack: InterruptStackFrame) {
    trace_error!("[IDT] CPU exception: {:?}", stack);
    halt_loop();
}

/// CPU exception handler for exceptions with error code
pub extern "x86-interrupt" fn has_err(stack: InterruptStackFrame, code: u64) {
    trace_error!("[IDT] CPU exception code={:#x}: {:?}", code, stack);
    halt_loop();
}

/// Double fault handler
pub extern "x86-interrupt" fn df(stack: InterruptStackFrame, _code: u64) -> ! {
    trace_error!("[IDT] Double fault: {:?}", stack);
    halt_loop();
}

/// APIC timer interrupt handler
pub extern "x86-interrupt" fn apic_timer(_stack: InterruptStackFrame) {
    timer::handle_interrupt();
}

/// Keyboard interrupt handler
pub extern "x86-interrupt" fn keyboard_irq(_stack: InterruptStackFrame) {
    keyboard::handle_interrupt();
    local_apic::eoi();
}

/// Serial interrupt handler
pub extern "x86-interrupt" fn serial_irq(_stack: InterruptStackFrame) {
    serial::handle_interrupt();
    shell::process_serial_input();
    local_apic::eoi();
}

/// Spurious interrupt handler
pub extern "x86-interrupt" fn spurious(_stack: InterruptStackFrame) {
    trace_info!(
        "[IDT] Spurious APIC interrupt (vector {:#x})",
        SPURIOUS_VECTOR
    );
    // لااقل یک EOI بدهیم تا APIC منتظر نماند
    local_apic::eoi();
}

/// APIC error interrupt handler
pub extern "x86-interrupt" fn apic_error(_stack: InterruptStackFrame) {
    trace_error!(
        "[IDT] Local APIC error interrupt (vector {:#x})",
        APIC_ERROR_VECTOR
    );
    local_apic::eoi();
}
