use x86_64::structures::idt::InterruptStackFrame;

use crate::trace_error;

use super::handlers::halt_loop;
use super::handlers::{describe_exception_origin, log_interrupt_context, privilege_label};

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
}

simple_handler!(divide_error, "Divide Error Exception");
simple_handler!(debug, "Debug Exception");
simple_handler!(non_maskable_interrupt, "Non-Maskable Interrupt");
simple_handler!(breakpoint, "Breakpoint Exception");
simple_handler!(overflow, "Overflow Exception");
simple_handler!(bound_range_exceeded, "Bound Range Exceeded Exception");
simple_handler!(invalid_opcode, "Invalid Opcode Exception");
simple_handler!(device_not_available, "Device Not Available Exception");
simple_handler!(x87_floating_point, "x87 Floating Point Exception");
simple_handler!(simd_floating_point, "SIMD Floating Point Exception");
simple_handler!(virtualization, "Virtualization Exception");
