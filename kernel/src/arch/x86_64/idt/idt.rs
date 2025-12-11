#![allow(dead_code, static_mut_refs)]

use x86_64::{
    instructions::hlt,
    registers::control::Cr2,
    structures::idt::{InterruptDescriptorTable, InterruptStackFrame, PageFaultErrorCode},
    PrivilegeLevel, VirtAddr,
};

use crate::{
    arch::x86_64::{
        apic::local_apic,
        gdt::DF_IST,
        interrupts::{InterruptIndex, APIC_ERROR_VECTOR, SPURIOUS_VECTOR, SYSCALL_VECTOR},
    },
    drivers::{keyboard, serial, timer},
    kernel_core::syscall::{self, SyscallArgs},
    trace_error, trace_info,
};

static mut IDT: InterruptDescriptorTable = InterruptDescriptorTable::new();

fn halt_loop() -> ! {
    loop {
        hlt();
    }
}

extern "x86-interrupt" fn no_err(stack: InterruptStackFrame) {
    trace_error!("[IDT] CPU exception: {:?}", stack);
    halt_loop();
}

extern "x86-interrupt" fn has_err(stack: InterruptStackFrame, code: u64) {
    trace_error!("[IDT] CPU exception code={:#x}: {:?}", code, stack);
    halt_loop();
}

extern "x86-interrupt" fn pf(stack: InterruptStackFrame, code: PageFaultErrorCode) {
    let addr = Cr2::read();
    trace_error!(
        "[IDT] Page fault addr={:?} code={:?} stack={:?}",
        addr,
        code,
        stack
    );
    halt_loop();
}

extern "x86-interrupt" fn df(stack: InterruptStackFrame, _code: u64) -> ! {
    trace_error!("[IDT] Double fault: {:?}", stack);
    halt_loop();
}

extern "x86-interrupt" fn apic_timer(_stack: InterruptStackFrame) {
    timer::handle_interrupt();
}

extern "x86-interrupt" fn keyboard_irq(_stack: InterruptStackFrame) {
    keyboard::handle_interrupt();
    local_apic::eoi();
}

extern "x86-interrupt" fn serial_irq(_stack: InterruptStackFrame) {
    serial::handle_interrupt();
    local_apic::eoi();
}

extern "x86-interrupt" fn spurious(_stack: InterruptStackFrame) {
    trace_info!(
        "[IDT] Spurious APIC interrupt (vector {:#x})",
        SPURIOUS_VECTOR
    );
    // لااقل یک EOI بدهیم تا APIC منتظر نماند
    local_apic::eoi();
}

extern "x86-interrupt" fn apic_error(_stack: InterruptStackFrame) {
    trace_error!(
        "[IDT] Local APIC error interrupt (vector {:#x})",
        APIC_ERROR_VECTOR
    );
    local_apic::eoi();
}

extern "C" {
    fn syscall_int80_stub();
}

#[repr(C)]
struct SavedRegisters {
    r11: u64,
    r10: u64,
    r9: u64,
    r8: u64,
    rdi: u64,
    rsi: u64,
    rdx: u64,
    rcx: u64,
    rbx: u64,
    rax: u64,
}

#[no_mangle]
extern "C" fn syscall_int80_handler(regs: *mut SavedRegisters) -> u64 {
    let regs = unsafe { &mut *regs };
    let args = SyscallArgs::new(
        regs.rax, regs.rbx, regs.rcx, regs.rdx, regs.rsi, regs.rdi, regs.r8,
    );
    syscall::handle(&args).encode()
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
        IDT[InterruptIndex::Serial.as_usize()].set_handler_fn(serial_irq);
        IDT[InterruptIndex::Spurious.as_usize()].set_handler_fn(spurious);
        IDT[APIC_ERROR_VECTOR as usize].set_handler_fn(apic_error);
        IDT[SYSCALL_VECTOR as usize]
            .set_handler_addr(VirtAddr::new(syscall_int80_stub as *const () as u64))
            .set_privilege_level(PrivilegeLevel::Ring3);

        IDT.load();
    }
}
