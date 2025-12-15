use crate::{
    kernel_core::{memory::mem, scheduler},
    libs::trace::{
        clear_filters, dump_filtered, dump_recent_with_timestamp, get_buffer_stats,
        set_filter_level, set_filter_pattern, set_level, Level,
    },
    services::console::ConsoleClient,
    trace_info, trace_warn,
};
use alloc::format;
use alloc::vec::Vec;

/// Test a memory range for accessibility and patterns
pub fn test_memory_range(console: &ConsoleClient, start_addr: u64, size: u64) {
    console.write_line(&format!(
        "[MEM_TEST] Testing memory range: {:#x} - {:#x} ({} bytes)",
        start_addr,
        start_addr + size,
        size
    ));

    let test_pattern: u8 = 0xAA;
    let readback: u8 = 0;

    // Test reading from the memory range
    console.write_line("[MEM_TEST] Step 1: Testing read accessibility...");

    let mut readable_count = 0;
    let mut total_reads = 0;

    for offset in (0..size).step_by(4096) {
        // Test every page boundary
        let addr = start_addr + offset;

        if addr > 0xFFFF_8000_0000_0000u64 {
            // Skip kernel space
            break;
        }

        // Try to read from this address using a different approach
        unsafe {
            let ptr = addr as *const u8;
            let value = core::ptr::read_volatile(ptr);
            total_reads += 1;
            if value != 0xFF && value != 0x00 {
                // Not uninitialized memory
                readable_count += 1;
            }
        }
    }

    console.write_line(&format!(
        "[MEM_TEST] Readable pages: {}/{}",
        readable_count, total_reads
    ));

    // Test writing to a safe location (kernel space)
    console.write_line("[MEM_TEST] Step 2: Testing write to kernel space...");
    let test_addr = 0xFFFF_8000_0010_0000u64; // Safe kernel address

    unsafe {
        let ptr = test_addr as *mut u8;
        core::ptr::write_volatile(ptr, test_pattern);
    }

    // Read back and verify
    unsafe {
        let ptr = test_addr as *const u8;
        let verify_value = core::ptr::read_volatile(ptr);

        if verify_value == test_pattern {
            console.write_line("[MEM_TEST] Write test: PASSED");
        } else {
            console.write_line("[MEM_TEST] Write test: FAILED");
        }
    }

    // Memory layout summary
    console.write_line("[MEM_TEST] Memory layout summary:");
    console.write_line(&format!(
        "  Kernel base:      {:#x}",
        0xFFFF_8000_0000_0000u64
    ));
    console.write_line(&format!(
        "  User space max:   {:#x}",
        0x0000_7FFF_FFFF_FFFFu64
    ));
    console.write_line(&format!("  Page size:        4 KiB"));
    console.write_line(&format!("  Page table levels: 4"));
}

/// Display page table entry for a given virtual address
pub fn show_page_table_entry(console: &ConsoleClient, virtual_addr: u64) {
    console.write_line(&format!(
        "[PAGE_TABLE] Analyzing virtual address: {:#x}",
        virtual_addr
    ));

    // Extract page table indices
    let offset = (virtual_addr & 0xFFF) as u64;
    let pte_index = ((virtual_addr >> 12) & 0x1FF) as u64;
    let pd_index = ((virtual_addr >> 21) & 0x1FF) as u64;
    let pdpt_index = ((virtual_addr >> 30) & 0x1FF) as u64;
    let pml4_index = ((virtual_addr >> 39) & 0x1FF) as u64;

    console.write_line(&format!("[PAGE_TABLE] PML4 Index:    {}", pml4_index));
    console.write_line(&format!("[PAGE_TABLE] PDPT Index:    {}", pdpt_index));
    console.write_line(&format!("[PAGE_TABLE] PD Index:      {}", pd_index));
    console.write_line(&format!("[PAGE_TABLE] PTE Index:     {}", pte_index));
    console.write_line(&format!("[PAGE_TABLE] Page Offset:   {:#x}", offset));

    // Get current page directory base register (CR3)
    let mut cr3_value: u64 = 0;
    unsafe {
        core::arch::asm!("mov {}, cr3", out(reg) cr3_value);
    }

    console.write_line(&format!(
        "[PAGE_TABLE] CR3 (PML4):    {:#x}",
        cr3_value & !0xFFF
    ));

    // Try to read PML4 entry
    let pml4_entry = unsafe {
        let pml4_addr = (cr3_value & !0xFFF) + (pml4_index * 8);
        let ptr = pml4_addr as *const u64;
        core::ptr::read_volatile(ptr)
    };

    console.write_line(&format!(
        "[PAGE_TABLE] PML4 Entry:    {:#x} (Present: {}, RW: {}, US: {})",
        pml4_entry,
        if pml4_entry & 1 != 0 { "Yes" } else { "No" },
        if pml4_entry & 2 != 0 { "RW" } else { "RO" },
        if pml4_entry & 4 != 0 { "US" } else { "SU" }
    ));

    if pml4_entry & 1 != 0 {
        // Present
        let pdpt_addr = (pml4_entry & !0xFFF) + (pdpt_index * 8);

        // Try to read PDPT entry
        let pdpt_entry = unsafe {
            let ptr = pdpt_addr as *const u64;
            core::ptr::read_volatile(ptr)
        };

        console.write_line(&format!(
            "[PAGE_TABLE] PDPT Entry:    {:#x} (Present: {}, RW: {}, US: {})",
            pdpt_entry,
            if pdpt_entry & 1 != 0 { "Yes" } else { "No" },
            if pdpt_entry & 2 != 0 { "RW" } else { "RO" },
            if pdpt_entry & 4 != 0 { "US" } else { "SU" }
        ));

        if pdpt_entry & 1 != 0 {
            // Present and points to PD
            let pd_addr = (pdpt_entry & !0xFFF) + (pd_index * 8);

            // Try to read PD entry
            let pd_entry = unsafe {
                let ptr = pd_addr as *const u64;
                core::ptr::read_volatile(ptr)
            };

            console.write_line(&format!(
                "[PAGE_TABLE] PD Entry:      {:#x} (Present: {}, RW: {}, US: {})",
                pd_entry,
                if pd_entry & 1 != 0 { "Yes" } else { "No" },
                if pd_entry & 2 != 0 { "RW" } else { "RO" },
                if pd_entry & 4 != 0 { "US" } else { "SU" }
            ));

            if pd_entry & 1 != 0 && pd_entry & 0x80 != 0 {
                // Present and 1GB page
                let physical_addr = (pd_entry & !0x3FFF_FFFF) | offset;
                console.write_line(&format!(
                    "[PAGE_TABLE] 1GB Page Physical: {:#x}",
                    physical_addr
                ));
            } else if pd_entry & 1 != 0 {
                // Present and points to PT
                let pt_addr = (pd_entry & !0xFFF) + (pte_index * 8);

                // Try to read PTE
                let pte = unsafe {
                    let ptr = pt_addr as *const u64;
                    core::ptr::read_volatile(ptr)
                };

                console.write_line(&format!(
                    "[PAGE_TABLE] PTE:           {:#x} (Present: {}, RW: {}, US: {})",
                    pte,
                    if pte & 1 != 0 { "Yes" } else { "No" },
                    if pte & 2 != 0 { "RW" } else { "RO" },
                    if pte & 4 != 0 { "US" } else { "SU" }
                ));

                if pte & 1 != 0 {
                    // Present
                    let physical_addr = (pte & !0xFFF) | offset;
                    console.write_line(&format!(
                        "[PAGE_TABLE] 4KB Page Physical: {:#x}",
                        physical_addr
                    ));
                }
            }
        }
    }

    console.write_line("[PAGE_TABLE] Analysis complete.");
}

/// Show memory mapping for a process
pub fn show_memory_map(console: &ConsoleClient, pid: u32) {
    console.write_line(&format!("[MEM_MAP] Memory mapping for PID: {}", pid));

    // For now, show basic memory regions
    console.write_line("[MEM_MAP] === Memory Regions ===");

    // Kernel space regions
    console.write_line(&format!(
        "Kernel Space (0xFFFF_8000_0000_0000u64 - 0xFFFF_FFFF_FFFF_FFFFu64)"
    ));
    console.write_line(&format!("  - Kernel code and data"));
    console.write_line(&format!("  - Kernel heap"));
    console.write_line(&format!("  - Device mappings"));

    // User space regions
    console.write_line(&format!(
        "User Space (0x0000_0000_0000_0000u64 - 0x0000_7FFF_FFFF_FFFFu64)"
    ));
    console.write_line(&format!("  - User code"));
    console.write_line(&format!("  - User data"));
    console.write_line(&format!("  - User stack"));
    console.write_line(&format!("  - User heap"));

    // Get current CR3 for current process
    let mut cr3_value: u64 = 0;
    unsafe {
        core::arch::asm!("mov {}, cr3", out(reg) cr3_value);
    }

    console.write_line(&format!(
        "Current Process Page Directory: {:#x}",
        cr3_value & !0xFFF
    ));

    // Show some sample virtual addresses and their mappings
    console.write_line("[MEM_MAP] === Sample Address Mappings ===");

    let test_addresses = [
        (0x1000u64, "User program entry"),
        (0x7FFF_FFFF_FFFF_0000u64, "User stack top"),
        (0xFFFF_8000_0000_0000u64, "Kernel base"),
    ];

    for (addr, desc) in test_addresses {
        console.write_line(&format!("  {:#x} - {}", addr, desc));
        // Basic page table analysis for each address
        let offset = (addr & 0xFFF) as u64;
        let pte_index = ((addr >> 12) & 0x1FF) as u64;

        console.write_line(&format!(
            "    Page offset: {:#x}, PTE index: {}",
            offset, pte_index
        ));
    }

    // Show basic memory info from the frame allocator
    console.write_line("[MEM_MAP] === System Memory Info ===");
    console.write_line(&format!("  Remaining frames: {}", mem::remaining_frames()));

    // Try to translate some addresses
    let test_addr = 0x1000u64;
    if let Some(phys_addr) = mem::translate(test_addr) {
        console.write_line(&format!(
            "  Virtual {:#x} -> Physical {:#x}",
            test_addr,
            phys_addr.as_u64()
        ));
    } else {
        console.write_line(&format!("  Virtual {:#x} not mapped", test_addr));
    }

    console.write_line("[MEM_MAP] Memory map display complete.");
}

/// Dump memory contents in hexadecimal format
pub fn dump_memory_contents(console: &ConsoleClient, start_addr: u64, length: u32) {
    console.write_line(&format!(
        "[DUMP_MEMORY] Dumping memory from {:#x} ({} bytes)",
        start_addr, length
    ));

    if length > 512 {
        console.write_line("[DUMP_MEMORY] Limiting dump to 512 bytes for safety");
    }

    let dump_length = core::cmp::min(length, 512u32);
    let lines = (dump_length + 15) / 16; // 16 bytes per line

    for line in 0..lines {
        let line_start = start_addr + (line * 16) as u64;
        let line_end = core::cmp::min(line_start + 16, start_addr + dump_length as u64);

        // Print address
        console.write(&format!("{:#010x}: ", line_start));

        // Print hex values
        for addr in (line_start..line_end).step_by(4) {
            if addr + 4 <= start_addr + dump_length as u64 {
                // Read 32-bit word
                let word = unsafe {
                    let ptr = addr as *const u32;
                    core::ptr::read_volatile(ptr)
                };
                console.write(&format!("{:08x} ", word));
            } else {
                console.write("         ");
            }
        }

        // Print ASCII representation
        console.write("  ");
        for addr in line_start..line_end {
            let byte = unsafe {
                let ptr = addr as *const u8;
                core::ptr::read_volatile(ptr)
            };

            if byte >= 32 && byte <= 126 {
                console.write(&format!("{}", byte as char));
            } else {
                console.write(".");
            }
        }

        console.write_line("");
    }

    console.write_line("[DUMP_MEMORY] Dump complete.");
}

/// Parse and execute memory debug commands
pub fn handle_memory_command(console: &ConsoleClient, args: &[&str]) {
    if args.len() == 0 {
        console.write_line("[DEBUG] Usage: mem_test <start> <size> | page_table <addr> | memory_map <pid> | dump_memory <addr> <length>");
        return;
    }

    match args[0] {
        "mem_test" => {
            if args.len() != 3 {
                console.write_line("[DEBUG] Usage: mem_test <start_hex> <size_hex>");
                return;
            }

            let start_addr = u64::from_str_radix(args[1].trim_start_matches("0x"), 16)
                .unwrap_or_else(|_| u64::from_str_radix(args[1], 10).unwrap_or(0));
            let size = u64::from_str_radix(args[2].trim_start_matches("0x"), 16)
                .unwrap_or_else(|_| u64::from_str_radix(args[2], 10).unwrap_or(0));

            test_memory_range(console, start_addr, size);
        }

        "page_table" => {
            if args.len() != 2 {
                console.write_line("[DEBUG] Usage: page_table <addr_hex>");
                return;
            }

            let addr = u64::from_str_radix(args[1].trim_start_matches("0x"), 16)
                .unwrap_or_else(|_| u64::from_str_radix(args[1], 10).unwrap_or(0));

            show_page_table_entry(console, addr);
        }

        "memory_map" => {
            if args.len() != 2 {
                console.write_line("[DEBUG] Usage: memory_map <pid>");
                return;
            }

            let pid = args[1].parse::<u32>().unwrap_or(0);
            show_memory_map(console, pid);
        }

        "dump_memory" => {
            if args.len() != 3 {
                console.write_line("[DEBUG] Usage: dump_memory <addr_hex> <length_dec>");
                return;
            }

            let addr = u64::from_str_radix(args[1].trim_start_matches("0x"), 16)
                .unwrap_or_else(|_| u64::from_str_radix(args[1], 10).unwrap_or(0));
            let length = args[2].parse::<u32>().unwrap_or(64);

            dump_memory_contents(console, addr, length);
        }

        _ => {
            console.write_line(&format!("[DEBUG] Unknown memory command: {}", args[0]));
        }
    }
}

/// Show trace buffer statistics
pub fn show_trace_stats(console: &ConsoleClient) {
    let (total_writes, current_count, current_level) = get_buffer_stats();
    let level_name = match Level::from_u8(current_level) {
        Level::Error => "ERROR",
        Level::Warn => "WARN",
        Level::Info => "INFO",
        Level::Debug => "DEBUG",
    };

    console.write_line("[TRACE_STATS] === Trace Buffer Statistics ===");
    console.write_line(&format!("Total log writes: {}", total_writes));
    console.write_line(&format!("Current entries: {}/256", current_count));
    console.write_line(&format!("Current log level: {}", level_name));

    console.write_line(&format!(
        "Buffer utilization: {}%",
        (current_count * 100) / 256
    ));
}

/// Show recent trace entries with timestamps
pub fn show_recent_traces(console: &ConsoleClient, count: usize) {
    console.write_line(&format!(
        "[TRACE_DUMP] Showing last {} trace entries:",
        count
    ));
    console.write_line("Timestamp | Level | Message");
    console.write_line("----------|-------|--------");

    dump_filtered(|level, timestamp, message| {
        let level_str = match level {
            Level::Error => "ERROR",
            Level::Warn => "WARN",
            Level::Info => "INFO",
            Level::Debug => "DEBUG",
        };

        console.write_line(&format!("{:8} | {:5} | {}", timestamp, level_str, message));
    });
}

/// Parse and execute trace control commands
pub fn handle_trace_command(console: &ConsoleClient, args: &[&str]) {
    if args.len() == 0 {
        console.write_line("[TRACE] Usage: trace stats | level <level> | filter <pattern> | clear | recent [count]");
        console.write_line("[TRACE] Levels: error, warn, info, debug");
        return;
    }

    match args[0] {
        "stats" => {
            show_trace_stats(console);
        }

        "level" => {
            if args.len() != 2 {
                console.write_line("[TRACE] Usage: trace level <level>");
                console.write_line("[TRACE] Levels: error, warn, info, debug");
                return;
            }

            let level = match args[1] {
                "error" => Some(Level::Error),
                "warn" => Some(Level::Warn),
                "info" => Some(Level::Info),
                "debug" => Some(Level::Debug),
                _ => {
                    console.write_line("[TRACE] Invalid level. Use: error, warn, info, debug");
                    return;
                }
            };

            set_level(level.unwrap());
            console.write_line(&format!("[TRACE] Log level set to {}", args[1]));
        }

        "filter" => {
            if args.len() < 2 {
                console.write_line("[TRACE] Usage: trace filter <pattern>");
                return;
            }

            let pattern = args[1];
            set_filter_pattern(pattern);
            console.write_line(&format!("[TRACE] Pattern filter set to: {}", pattern));
        }

        "clear" => {
            clear_filters();
            console.write_line("[TRACE] All filters cleared");
        }

        "recent" => {
            let count = if args.len() > 1 {
                args[1].parse::<usize>().unwrap_or(10)
            } else {
                10
            };

            show_recent_traces(console, count);
        }

        _ => {
            console.write_line(&format!("[TRACE] Unknown command: {}", args[0]));
        }
    }
}
