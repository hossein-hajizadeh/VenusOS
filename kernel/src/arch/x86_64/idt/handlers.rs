#![allow(dead_code, static_mut_refs)]

use x86_64::{instructions::hlt, registers::control::Cr3, structures::idt::InterruptStackFrame};

use crate::{
    arch::x86_64::{
        apic::local_apic,
        interrupts::{APIC_ERROR_VECTOR, SPURIOUS_VECTOR},
    },
    drivers::{ps2, serial, timer},
    memory::mem,
    process, trace_error, trace_info,
};

/// Helper function for CPU halt loop
pub fn halt_loop() -> ! {
    loop {
        hlt();
    }
}

/// Exit codes for a program the CPU stopped, as a Linux shell reports them: 128 plus the signal
/// number Linux would send.
pub(super) const EXIT_ILLEGAL_INSTRUCTION: i32 = 128 + 4; // SIGILL
pub(super) const EXIT_BREAKPOINT: i32 = 128 + 5; // SIGTRAP
pub(super) const EXIT_ARITHMETIC: i32 = 128 + 8; // SIGFPE
pub(super) const EXIT_BAD_MEMORY: i32 = 128 + 11; // SIGSEGV

/// A fault in a user program ends that program, not the whole system. Returns only when the
/// fault came from kernel code; the caller then reports it and halts.
pub(super) fn end_user_program(stack: &InterruptStackFrame, what: &str, exit_code: i32) {
    if stack.code_segment & 0x3 != 0x3 {
        return;
    }
    trace_error!(
        "[IDT] {} in user program (PID {:?}) at rip={:#x}, rsp={:#x}; ending it with code {}",
        what,
        process::get_current_pid(),
        stack.instruction_pointer.as_u64(),
        stack.stack_pointer.as_u64(),
        exit_code
    );
    process::process_exit(exit_code);
}

/// CPU exception handler for exceptions with error code
pub extern "x86-interrupt" fn has_err(stack: InterruptStackFrame, code: u64) {
    // In user mode these are mostly general protection faults: a privileged instruction or a
    // bad address.
    end_user_program(&stack, "Protection fault", EXIT_BAD_MEMORY);
    trace_error!("[IDT] CPU exception code={:#x}: {:?}", code, stack);
    log_fault_process_info();
    log_interrupt_context(&stack);
    halt_loop();
}

/// Double fault handler
pub extern "x86-interrupt" fn df(stack: InterruptStackFrame, _code: u64) -> ! {
    trace_error!("[IDT] Double fault encountered");
    log_fault_process_info();
    log_interrupt_context(&stack);
    trace_error!(
        "[IDT] remaining frames before halt: {}",
        mem::remaining_frames()
    );
    halt_loop();
}

/// APIC timer interrupt handler
pub extern "x86-interrupt" fn apic_timer(stack: InterruptStackFrame) {
    timer::handle_interrupt();
    // Only when it stopped a program's own code: the kernel may hold a lock.
    if stack.code_segment & 3 == 3 {
        crate::process::end_if_killed();
    }
}

/// Keyboard interrupt handler
pub extern "x86-interrupt" fn keyboard_irq(_stack: InterruptStackFrame) {
    ps2::handle_interrupt();
    local_apic::eoi();
}

pub extern "x86-interrupt" fn mouse_irq(_stack: InterruptStackFrame) {
    ps2::handle_interrupt();
    local_apic::eoi();
}

/// Serial interrupt handler
pub extern "x86-interrupt" fn serial_irq(_stack: InterruptStackFrame) {
    serial::handle_interrupt();
    local_apic::eoi();
}

/// Spurious interrupt handler
pub extern "x86-interrupt" fn spurious(_stack: InterruptStackFrame) {
    trace_info!(
        "[IDT] Spurious APIC interrupt (vector {:#x})",
        SPURIOUS_VECTOR
    );
    // Send an EOI so the APIC is not left waiting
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

pub(super) fn privilege_label(cs: u16) -> &'static str {
    if cs & 0x3 == 0x3 {
        "user"
    } else {
        "kernel"
    }
}

pub(super) fn describe_exception_origin(stack: &InterruptStackFrame) {
    let rip = stack.instruction_pointer.as_u64();
    if rip < 0x1000 {
        trace_error!("[IDT] Likely NULL or very low instruction pointer");
    } else if rip >= 0xFFFF_8000_0000_0000 {
        trace_error!("[IDT] Fault originated in kernel space");
    } else {
        trace_error!("[IDT] Fault originated in user space");
    }
}

pub(super) fn log_interrupt_context(stack: &InterruptStackFrame) {
    let rip = stack.instruction_pointer.as_u64();
    let rsp = stack.stack_pointer.as_u64();
    let (cr3_frame, _) = Cr3::read();
    trace_error!(
        "[IDT] Context: rip={:#x}, cs={:#x}, rflags={:#x}, rsp={:#x}, ss={:#x}",
        rip,
        stack.code_segment,
        stack.cpu_flags,
        rsp,
        stack.stack_segment
    );
    trace_error!(
        "[IDT] Current address space (CR3): {:#x}",
        cr3_frame.start_address().as_u64()
    );
    trace_error!(
        "[IDT] {} mode stack pointer region: {} space",
        privilege_label(stack.code_segment as u16),
        if rsp >= 0xFFFF_8000_0000_0000 {
            "kernel"
        } else {
            "user"
        }
    );
}

fn log_fault_process_info() {
    if let Some(pid) = process::get_current_pid() {
        trace_error!("[IDT] fault while running PID {}", pid);
    } else {
        trace_error!("[IDT] fault with no associated process");
    }
}
