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
    let fault_addr = Cr2::read();
    let error_code_bits = code.bits();

    // Page fault reporting
    trace_error!("[PAGE_FAULT] === DETAILED PAGE FAULT ANALYSIS ===");
    trace_error!("[PAGE_FAULT] Fault Address: {:#x}", fault_addr.as_u64());
    trace_error!("[PAGE_FAULT] Error Code: {:#x}", error_code_bits);

    // Analyze error code bits manually
    let present = (error_code_bits & 0x1) == 0; // Bit 0: 0=not present, 1=present
    let write = (error_code_bits & 0x2) != 0; // Bit 1: 0=read, 1=write
    let user_mode = (error_code_bits & 0x4) != 0; // Bit 2: 0=supervisor, 1=user
    let reserved = (error_code_bits & 0x8) != 0; // Bit 3: reserved bit violation
    let instruction_fetch = (error_code_bits & 0x10) != 0; // Bit 4: instruction fetch

    trace_error!("[PAGE_FAULT] Error Code Analysis:");
    trace_error!(
        "  - Present: {}",
        if present {
            "NO (page not present)"
        } else {
            "YES (page was present)"
        }
    );
    trace_error!(
        "  - Write: {}",
        if write {
            "YES (write operation)"
        } else {
            "NO (read operation)"
        }
    );
    trace_error!(
        "  - User Mode: {}",
        if user_mode {
            "YES (user mode access)"
        } else {
            "NO (supervisor mode)"
        }
    );
    trace_error!(
        "  - Reserved: {}",
        if reserved {
            "YES (reserved bit set)"
        } else {
            "NO"
        }
    );
    trace_error!(
        "  - Instruction Fetch: {}",
        if instruction_fetch { "YES" } else { "NO" }
    );

    // Determine fault type
    let fault_type = match (present, write, user_mode) {
        (false, false, false) => "Supervisor Read - Page Not Present",
        (false, false, true) => "User Read - Page Not Present",
        (false, true, false) => "Supervisor Write - Page Not Present",
        (false, true, true) => "User Write - Page Not Present",
        (true, false, false) => "Supervisor Read - Protection Violation",
        (true, false, true) => "User Read - Protection Violation",
        (true, true, false) => "Supervisor Write - Protection Violation",
        (true, true, true) => "User Write - Protection Violation",
    };
    trace_error!("[PAGE_FAULT] Fault Type: {}", fault_type);

    // Memory region analysis
    trace_error!("[PAGE_FAULT] Memory Region Analysis:");
    if fault_addr.as_u64() < 0x1000 {
        trace_error!("  - NULL pointer access (address < 0x1000)");
    } else if fault_addr.as_u64() >= 0xFFFF_8000_0000_0000 {
        trace_error!("  - Kernel space access");
    } else {
        trace_error!("  - User space access");
    }

    // Page table analysis for user addresses
    if fault_addr.as_u64() < 0xFFFF_8000_0000_0000 {
        trace_error!("[PAGE_FAULT] Attempting page table analysis...");

        // Get CR3 for current process
        let mut cr3_value: u64 = 0;
        unsafe {
            core::arch::asm!("mov {}, cr3", out(reg) cr3_value);
        }
        trace_error!("[PAGE_FAULT] Current CR3 (PML4): {:#x}", cr3_value & !0xFFF);

        // Extract page table indices
        let offset = (fault_addr.as_u64() & 0xFFF) as u64;
        let pte_index = ((fault_addr.as_u64() >> 12) & 0x1FF) as u64;
        let pd_index = ((fault_addr.as_u64() >> 21) & 0x1FF) as u64;
        let pdpt_index = ((fault_addr.as_u64() >> 30) & 0x1FF) as u64;
        let pml4_index = ((fault_addr.as_u64() >> 39) & 0x1FF) as u64;

        trace_error!("[PAGE_FAULT] Page Table Indices:");
        trace_error!(
            "  - PML4: {}, PDPT: {}, PD: {}, PTE: {}, Offset: {:#x}",
            pml4_index,
            pdpt_index,
            pd_index,
            pte_index,
            offset
        );

        // Try to analyze PML4 entry
        unsafe {
            let pml4_addr = (cr3_value & !0xFFF) + (pml4_index * 8);
            let pml4_entry = core::ptr::read_volatile(pml4_addr as *const u64);
            trace_error!(
                "[PAGE_FAULT] PML4 Entry: {:#x} (Present: {}, RW: {}, US: {})",
                pml4_entry,
                if pml4_entry & 1 != 0 { "Yes" } else { "No" },
                if pml4_entry & 2 != 0 { "RW" } else { "RO" },
                if pml4_entry & 4 != 0 { "US" } else { "SU" }
            );
        }
    }

    // Stack trace from interrupt frame
    trace_error!("[PAGE_FAULT] Interrupt Stack Frame:");
    trace_error!(
        "  - Instruction Pointer: {:#x}",
        stack.instruction_pointer.as_u64()
    );
    trace_error!("  - Code Segment: {:#x}", stack.code_segment);
    trace_error!("  - Stack Pointer: {:#x}", stack.stack_pointer.as_u64());
    trace_error!("  - Stack Segment: {:#x}", stack.stack_segment);

    // Suggestions
    trace_error!("[PAGE_FAULT] === TROUBLESHOOTING SUGGESTIONS ===");
    if !present {
        trace_error!("[PAGE_FAULT] - Page is not present in memory");
        trace_error!("[PAGE_FAULT] - This could indicate:");
        trace_error!("  * Uninitialized page table entry");
        trace_error!("  * Memory allocation failure");
        trace_error!("  * Access to unmapped memory region");
    } else {
        trace_error!("[PAGE_FAULT] - Page is present but access is denied");
        trace_error!("[PAGE_FAULT] - This could indicate:");
        trace_error!("  * Write protection violation");
        trace_error!("  * User mode trying to access supervisor page");
        trace_error!("  * Invalid page permissions");
    }

    if user_mode {
        trace_error!("[PAGE_FAULT] - User mode process caused this fault");
        trace_error!("[PAGE_FAULT] - Check process memory mappings and permissions");
    } else {
        trace_error!("[PAGE_FAULT] - Kernel caused this fault");
        trace_error!("[PAGE_FAULT] - Check kernel memory management code");
    }

    trace_error!("[PAGE_FAULT] === END PAGE FAULT ANALYSIS ===");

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
