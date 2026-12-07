use x86_64::structures::idt::InterruptStackFrame;

use crate::trace_error;

use super::handlers::halt_loop;
use super::handlers::{
    describe_exception_origin, end_user_program, log_interrupt_context, privilege_label,
    EXIT_ARITHMETIC, EXIT_BREAKPOINT, EXIT_ILLEGAL_INSTRUCTION,
};

fn report_exception(kind: &'static str, stack: InterruptStackFrame) -> ! {
    trace_error!("[IDT] === {} ===", kind);
    describe_exception_origin(&stack);
    log_interrupt_context(&stack);
    trace_error!(
        "[IDT] Suggestions: inspect instruction at {:#x} and ensure memory mappings/state \
         transitions for {} mode are valid",
        stack.instruction_pointer.as_u64(),
        privilege_label(stack.code_segment as u16)
    );
    trace_error!("[IDT] === END {} ===", kind);
    halt_loop();
}

macro_rules! simple_handler {
    ($name:ident, $label:expr) => {
        pub extern "x86-interrupt" fn $name(stack: InterruptStackFrame) {
            report_exception($label, stack);
        }
    };
    // Exceptions a user program can cause: they end the program with `$exit_code`.
    ($name:ident, $label:expr, $exit_code:expr) => {
        pub extern "x86-interrupt" fn $name(stack: InterruptStackFrame) {
            end_user_program(&stack, $label, $exit_code);
            report_exception($label, stack);
        }
    };
}

simple_handler!(divide_error, "Divide Error Exception", EXIT_ARITHMETIC);
simple_handler!(debug, "Debug Exception");
simple_handler!(non_maskable_interrupt, "Non-Maskable Interrupt");
simple_handler!(breakpoint, "Breakpoint Exception", EXIT_BREAKPOINT);
simple_handler!(overflow, "Overflow Exception", EXIT_ARITHMETIC);
simple_handler!(bound_range_exceeded, "Bound Range Exceeded Exception", EXIT_ARITHMETIC);
simple_handler!(device_not_available, "Device Not Available Exception", EXIT_ILLEGAL_INSTRUCTION);
simple_handler!(x87_floating_point, "x87 Floating Point Exception", EXIT_ARITHMETIC);
simple_handler!(simd_floating_point, "SIMD Floating Point Exception", EXIT_ARITHMETIC);
simple_handler!(virtualization, "Virtualization Exception");
