use core::{fmt, ptr};

use x86_64::{
    registers::control::{Cr0, Cr2, Cr4},
    structures::idt::InterruptStackFrame,
};

use crate::{
    kernel_core::{memory::mem, process},
    trace_error,
};

use super::handlers::{
    describe_exception_origin, end_user_program, halt_loop, log_interrupt_context,
    EXIT_ILLEGAL_INSTRUCTION,
};

/// Custom invalid opcode handler that logs extended debugging context.
pub extern "x86-interrupt" fn invalid_opcode(stack: InterruptStackFrame) {
    end_user_program(&stack, "Invalid instruction", EXIT_ILLEGAL_INSTRUCTION);
    trace_error!("[IDT][INV-OP] === Invalid Opcode Exception ===");
    describe_exception_origin(&stack);
    log_interrupt_context(&stack);
    log_extended_context(&stack);
    trace_error!("[IDT][INV-OP] === END Invalid Opcode Exception ===");
    halt_loop();
}

fn log_extended_context(stack: &InterruptStackFrame) {
    let rip = stack.instruction_pointer.as_u64();
    let pid = process::get_current_pid();
    match pid {
        Some(id) => trace_error!("[IDT][INV-OP] active process id: {}", id),
        None => trace_error!("[IDT][INV-OP] active process id: unknown"),
    }
    trace_error!(
        "[IDT][INV-OP] CR0={:?}, CR2={:#x}, CR4={:?}",
        Cr0::read(),
        Cr2::read().as_u64(),
        Cr4::read()
    );
    trace_error!(
        "[IDT][INV-OP] remaining frames: {}",
        mem::remaining_frames()
    );

    match mem::translate(rip) {
        Some(phys) => trace_error!(
            "[IDT][INV-OP] instruction physical address: {:#x}",
            phys.as_u64()
        ),
        None => trace_error!(
            "[IDT][INV-OP] unable to translate instruction pointer {:#x}",
            rip
        ),
    }

    if let Some((count, bytes)) = snapshot_instruction_bytes(rip) {
        trace_error!(
            "[IDT][INV-OP] opcode bytes ({} captured) @ {:#x}: {}",
            count,
            rip,
            HexDump(&bytes[..count])
        );
    } else {
        trace_error!("[IDT][INV-OP] unable to read opcode bytes at {:#x}", rip);
    }
}

fn snapshot_instruction_bytes(addr: u64) -> Option<(usize, [u8; 16])> {
    const SAMPLE: usize = 16;
    mem::translate(addr)?;
    let remaining_in_page = {
        let offset = (addr & 0xFFF) as usize;
        0x1000usize - offset
    };
    let count = SAMPLE.min(remaining_in_page);
    if count == 0 {
        return None;
    }
    let mut buffer = [0u8; SAMPLE];
    unsafe {
        ptr::copy_nonoverlapping(addr as *const u8, buffer.as_mut_ptr(), count);
    }
    Some((count, buffer))
}

struct HexDump<'a>(&'a [u8]);

impl fmt::Display for HexDump<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (idx, byte) in self.0.iter().enumerate() {
            if idx != 0 {
                f.write_str(" ")?;
            }
            write!(f, "{:02x}", byte)?;
        }
        Ok(())
    }
}
