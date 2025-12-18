use alloc::{vec, vec::Vec};
use x86_64::structures::paging::PageSize;
use x86_64::{
    registers::control::Cr3,
    structures::paging::{
        page_table::PageTableEntry, PageTable, PageTableFlags, PhysFrame, Size4KiB,
    },
};

use crate::{
    kernel_core::{
        memory::mem,
        process::{
            self, AddressSpace, ProcessError, ProcessHandle, DEFAULT_USER_STACK_SIZE,
            DEFAULT_USER_STACK_TOP,
        },
    },
    runtime_testing::{TestCase, TestSuite},
    trace_info, trace_warn,
};

const PROCESS_CASES: &[TestCase] = &[
    TestCase {
        name: "create_user_process_maps_stack",
        description: "successful creation sets up separate address space and stack",
        run: case_create_user_process_maps_stack,
    },
    TestCase {
        name: "create_user_process_from_elf",
        description: "runtime-built ELF image loads into a process",
        run: case_create_user_process_from_elf,
    },
    /*TestCase {
        name: "create_user_process_table_full",
        description: "table full condition surfaces as ProcessError::TableFull",
        run: case_create_user_process_table_full,
    },*/
];

pub static SUITE: TestSuite = TestSuite {
    name: "process_create",
    description: "Process creation validations",
    category_label: "Process/Create",
    category_tag: "PROC-CRT",
    cases: PROCESS_CASES,
};

fn case_create_user_process_maps_stack() -> bool {
    log_remaining("before create_user_process_maps_stack");
    let handle = match process::create_user_process(dummy_entry) {
        Ok(handle) => handle,
        Err(err) => {
            trace_warn!(
                "[UTEST][PROC-CRT] create_user_process failed unexpectedly: {:?}",
                err
            );
            return false;
        }
    };

    let result = validate_handle(&handle);
    cleanup_process(handle);
    log_remaining("after create_user_process_maps_stack");
    result
}

fn case_create_user_process_table_full() -> bool {
    log_remaining("before create_user_process_table_full");
    let mut handles: Vec<ProcessHandle> = Vec::new();
    let mut saw_table_full = false;
    let mut created = 0usize;
    loop {
        match process::create_user_process(dummy_entry) {
            Ok(handle) => {
                created += 1;
                trace_info!(
                    "[UTEST][PROC-CRT] created user process {} (frames remaining: {})",
                    created,
                    mem::remaining_frames()
                );
                handles.push(handle);
            }
            Err(ProcessError::TableFull) => {
                saw_table_full = true;
                trace_info!(
                    "[UTEST][PROC-CRT] observed TableFull after {} processes",
                    created
                );
                break;
            }
            Err(err) => {
                trace_warn!("[UTEST][PROC-CRT] expected table full but saw {:?}", err);
                break;
            }
        }
    }

    cleanup_handles(&handles);
    log_remaining("after create_user_process_table_full");
    saw_table_full
}

fn case_create_user_process_from_elf() -> bool {
    const TEST_ENTRY: u64 = 0x0040_0000;
    let image = build_runtime_test_elf(TEST_ENTRY);
    match process::create_user_process_from_elf(&image) {
        Ok(loaded) => {
            if loaded.entry_point.as_u64() != TEST_ENTRY {
                trace_warn!(
                    "[UTEST][PROC-CRT] entry mismatch (got {:#x}, expected {:#x})",
                    loaded.entry_point.as_u64(),
                    TEST_ENTRY
                );
                let _ = process::destroy_process(loaded.handle);
                return false;
            }
            cleanup_process(loaded.handle);
            true
        }
        Err(err) => {
            trace_warn!(
                "[UTEST][PROC-CRT] create_user_process_from_elf failed: {:?}",
                err
            );
            false
        }
    }
}

fn validate_handle(handle: &ProcessHandle) -> bool {
    let (kernel_frame, _) = Cr3::read();
    let user_space = handle.address_space();
    if user_space.cr3_frame() == kernel_frame {
        trace_warn!("[UTEST][PROC-CRT] user process reused active kernel CR3");
        return false;
    }
    verify_stack_mapping(&user_space)
}

fn verify_stack_mapping(space: &AddressSpace) -> bool {
    let user_root = unsafe { table_from_frame(space.cr3_frame()) };
    let expected_base = DEFAULT_USER_STACK_TOP - DEFAULT_USER_STACK_SIZE;
    let mut addr = expected_base;
    while addr < DEFAULT_USER_STACK_TOP {
        if let Err(reason) = ensure_page_mapped(user_root, addr) {
            trace_warn!(
                "[UTEST][PROC-CRT] stack page {:#x} missing/invalid: {}",
                addr,
                reason
            );
            return false;
        }
        addr += Size4KiB::SIZE as u64;
    }
    true
}

fn cleanup_process(handle: ProcessHandle) {
    let _ = process::destroy_process(handle);
}

fn cleanup_handles(handles: &[ProcessHandle]) {
    for handle in handles {
        cleanup_process(*handle);
    }
}

fn build_runtime_test_elf(entry: u64) -> Vec<u8> {
    const HEADER_SIZE: usize = 64;
    const PROGRAM_HEADER_SIZE: usize = 56;
    const PROGRAM_OFFSET: usize = 0x200;
    const MESSAGE: &[u8] = b"[ELF] Hello from runtime test!\n";

    let mut code: Vec<u8> = Vec::new();

    // mov rax, SyscallNumber::ConsoleWrite (1)
    code.extend_from_slice(&[0x48, 0xC7, 0xC0, 0x01, 0x00, 0x00, 0x00]);

    // lea rbx, [rip + msg]
    code.extend_from_slice(&[0x48, 0x8D, 0x1D]);
    let lea_disp_pos = code.len();
    code.extend_from_slice(&[0u8; 4]);
    let lea_next_offset = code.len();

    // mov rcx, message_len (placeholder)
    code.extend_from_slice(&[0x48, 0xB9]);
    let msg_len_pos = code.len();
    code.extend_from_slice(&[0u8; 8]);

    // int 0x80
    code.extend_from_slice(&[0xCD, 0x80]);

    // mov rax, SyscallNumber::ProcessExit (20)
    code.extend_from_slice(&[0x48, 0xC7, 0xC0, 0x14, 0x00, 0x00, 0x00]);
    // xor rbx, rbx (exit code 0)
    code.extend_from_slice(&[0x48, 0x31, 0xDB]);
    // int 0x80
    code.extend_from_slice(&[0xCD, 0x80]);
    // hlt (should never reach)
    code.push(0xF4);

    let message_offset = code.len();
    code.extend_from_slice(MESSAGE);
    let message_len = MESSAGE.len() as u64;

    // Patch LEA displacement
    let disp = (message_offset as isize - lea_next_offset as isize) as i32;
    code[lea_disp_pos..lea_disp_pos + 4].copy_from_slice(&disp.to_le_bytes());

    // Patch message length
    code[msg_len_pos..msg_len_pos + 8].copy_from_slice(&message_len.to_le_bytes());

    let total_len = PROGRAM_OFFSET + code.len();
    let mut image = vec![0u8; total_len];

    image[..4].copy_from_slice(b"\x7FELF");
    image[4] = 2;
    image[5] = 1;
    image[6] = 1;

    write_u16(&mut image, 16, 2);
    write_u16(&mut image, 18, 0x3E);
    write_u32(&mut image, 20, 1);
    write_u64(&mut image, 24, entry);
    write_u64(&mut image, 32, HEADER_SIZE as u64);
    write_u64(&mut image, 40, 0);
    write_u32(&mut image, 48, 0);
    write_u16(&mut image, 52, HEADER_SIZE as u16);
    write_u16(&mut image, 54, PROGRAM_HEADER_SIZE as u16);
    write_u16(&mut image, 56, 1);

    let ph = HEADER_SIZE;
    write_u32(&mut image, ph, 1);
    write_u32(&mut image, ph + 4, 5); // R + X
    write_u64(&mut image, ph + 8, PROGRAM_OFFSET as u64);
    write_u64(&mut image, ph + 16, entry);
    write_u64(&mut image, ph + 24, entry);
    write_u64(&mut image, ph + 32, code.len() as u64);
    write_u64(&mut image, ph + 40, code.len() as u64);
    write_u64(&mut image, ph + 48, 0x1000);

    image[PROGRAM_OFFSET..PROGRAM_OFFSET + code.len()].copy_from_slice(&code);

    image
}

fn write_u16(buf: &mut [u8], offset: usize, value: u16) {
    buf[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn write_u32(buf: &mut [u8], offset: usize, value: u32) {
    buf[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn write_u64(buf: &mut [u8], offset: usize, value: u64) {
    buf[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
}

fn ensure_page_mapped(root: &PageTable, addr: u64) -> Result<(), &'static str> {
    let (l4, l3, l2, l1) = page_indices(addr);
    let level3 = table_from_entry(&root[l4]).ok_or("missing level-3 table")?;
    let level2 = table_from_entry(&level3[l3]).ok_or("missing level-2 table")?;
    let level1 = table_from_entry(&level2[l2]).ok_or("missing level-1 table")?;
    let entry = &level1[l1];
    if entry.is_unused() {
        return Err("level-1 entry unused");
    }
    let flags = entry.flags();
    if !flags.contains(PageTableFlags::PRESENT) {
        return Err("level-1 entry not present");
    }
    if !flags.contains(PageTableFlags::USER_ACCESSIBLE) {
        return Err("level-1 entry missing USER flag");
    }
    if !flags.contains(PageTableFlags::WRITABLE) {
        return Err("level-1 entry missing WRITABLE flag");
    }
    if !flags.contains(PageTableFlags::NO_EXECUTE) {
        return Err("level-1 entry missing NX flag");
    }
    Ok(())
}

fn table_from_entry(entry: &PageTableEntry) -> Option<&'static PageTable> {
    if entry.is_unused() {
        return None;
    }
    let flags = entry.flags();
    if !flags.contains(PageTableFlags::PRESENT) || flags.contains(PageTableFlags::HUGE_PAGE) {
        return None;
    }
    Some(unsafe { &*(entry.addr().as_u64() as *const PageTable) })
}

unsafe fn table_from_frame(frame: PhysFrame) -> &'static PageTable {
    &*(frame.start_address().as_u64() as *const PageTable)
}

fn page_indices(addr: u64) -> (usize, usize, usize, usize) {
    const MASK: u64 = 0x1ff;
    (
        ((addr >> 39) & MASK) as usize,
        ((addr >> 30) & MASK) as usize,
        ((addr >> 21) & MASK) as usize,
        ((addr >> 12) & MASK) as usize,
    )
}

fn dummy_entry() {}

fn log_remaining(context: &str) {
    trace_info!(
        "[UTEST][PROC-CRT] {}: {} frames remaining",
        context,
        mem::remaining_frames()
    );
}
