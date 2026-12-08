#![allow(dead_code, static_mut_refs)]

use x86_64::{
    registers::control::Cr2,
    structures::idt::{InterruptStackFrame, PageFaultErrorCode},
};

use crate::{arch::x86_64::idt::handlers, kernel_core::process::AddressSpace, trace_error};

/// Page fault handler with detailed analysis
pub extern "x86-interrupt" fn pf(stack: InterruptStackFrame, code: PageFaultErrorCode) {
    let fault_addr = Cr2::read();
    let error_code_bits = code.bits();

    // A user program touched memory it does not have: one line, and only that program ends.
    // Unless it is the next page of its stack, which is mapped now (bit 0 clear: not present).
    if stack.code_segment & 0x3 == 0x3 {
        if error_code_bits & 0x1 == 0 && AddressSpace::grow_stack(fault_addr.as_u64()) {
            return;
        }
        trace_error!(
            "[PAGE_FAULT] user {} at {:#x} (error code {:#x})",
            if error_code_bits & 0x10 != 0 {
                "instruction fetch"
            } else if error_code_bits & 0x2 != 0 {
                "write"
            } else {
                "read"
            },
            fault_addr.as_u64(),
            error_code_bits
        );
        handlers::end_user_program(&stack, "Page fault", handlers::EXIT_BAD_MEMORY);
    }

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

    handlers::halt_loop();
}
