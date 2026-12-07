use crate::{
    kernel_core::{
        memory::mem,
        process::{
            address_space::{KERNEL_PML4_BASE, PML4_ENTRIES},
            AddressSpace, DEFAULT_USER_STACK_SIZE, DEFAULT_USER_STACK_TOP,
        },
    },
    runtime_testing::{TestCase, TestSuite},
    trace_info, trace_warn,
};
use x86_64::structures::paging::PageSize;
use x86_64::{
    registers::control::Cr3,
    structures::paging::{
        page_table::PageTableEntry, PageTable, PageTableFlags, PhysFrame, Size4KiB,
    },
};

const ADDRESS_SPACE_CASES: &[TestCase] = &[
    TestCase {
        name: "inherit_kernel_half",
        description: "user spaces keep supervisor kernel mappings and clear user entries",
        run: case_inherit_kernel_half,
    },
    TestCase {
        name: "stack_mapping_layout",
        description: "user stacks map the expected range and size",
        run: case_stack_mapping_layout,
    }, /*,
       TestCase {
           name: "capacity_probe",
           description: "measure how many address spaces we can create sequentially",
           run: case_capacity_probe,
       },*/
];

pub static SUITE: TestSuite = TestSuite {
    name: "process_address_space",
    description: "Address space creation and mapping",
    category_label: "Process/AddressSpace",
    category_tag: "PROC-AS",
    cases: ADDRESS_SPACE_CASES,
};

fn case_inherit_kernel_half() -> bool {
    let (kernel_frame, _) = Cr3::read();
    let kernel_root = unsafe { table_from_frame(kernel_frame) };

    let space = match AddressSpace::new_user() {
        Ok(space) => space,
        Err(err) => {
            trace_warn!("[UTEST][PROC-AS] new_user failed: {:?}", err);
            return false;
        }
    };

    let user_frame = space.cr3_frame();
    if user_frame == kernel_frame {
        trace_warn!("[UTEST][PROC-AS] new user space reused the active kernel frame");
        return false;
    }
    let user_root = unsafe { table_from_frame(user_frame) };

    for idx in 0..KERNEL_PML4_BASE {
        let kernel_entry = &kernel_root[idx];
        let user_entry = &user_root[idx];
        if kernel_entry.is_unused() {
            if !user_entry.is_unused() {
                trace_warn!(
                    "[UTEST][PROC-AS] entry {} expected unused (kernel {:?}, user {:?})",
                    idx,
                    kernel_entry,
                    user_entry
                );
                return false;
            }
            continue;
        }
        let kernel_flags = kernel_entry.flags();
        if kernel_flags.contains(PageTableFlags::USER_ACCESSIBLE) {
            if !user_entry.is_unused() {
                trace_warn!(
                    "[UTEST][PROC-AS] entry {} should be cleared due to USER flag (user {:?})",
                    idx,
                    user_entry
                );
                return false;
            }
            continue;
        }
        if user_entry.addr() != kernel_entry.addr() || user_entry.flags() != kernel_flags {
            trace_warn!(
                "[UTEST][PROC-AS] supervisor entry {} mismatch (kernel {:?}, user {:?})",
                idx,
                kernel_entry,
                user_entry
            );
            return false;
        }
    }

    for idx in KERNEL_PML4_BASE..PML4_ENTRIES {
        if user_root[idx].addr() != kernel_root[idx].addr()
            || user_root[idx].flags() != kernel_root[idx].flags()
        {
            trace_warn!(
                "[UTEST][PROC-AS] kernel half entry {} mismatch (user {:?} vs kernel {:?})",
                idx,
                user_root[idx],
                kernel_root[idx]
            );
            return false;
        }
    }

    true
}

fn case_stack_mapping_layout() -> bool {
    let space = match AddressSpace::new_user() {
        Ok(space) => space,
        Err(err) => {
            trace_warn!("[UTEST][PROC-AS] new_user failed: {:?}", err);
            return false;
        }
    };

    let base = match space.map_user_stack(DEFAULT_USER_STACK_SIZE, DEFAULT_USER_STACK_TOP) {
        Ok(base) => base,
        Err(err) => {
            trace_warn!("[UTEST][PROC-AS] map_user_stack failed: {:?}", err);
            return false;
        }
    };
    let expected_base = DEFAULT_USER_STACK_TOP - DEFAULT_USER_STACK_SIZE;
    if base != expected_base {
        trace_warn!(
            "[UTEST][PROC-AS] stack base mismatch (got {:#x}, expected {:#x})",
            base,
            expected_base
        );
        return false;
    }

    let user_root = unsafe { table_from_frame(space.cr3_frame()) };
    let mut addr = base;
    while addr < DEFAULT_USER_STACK_TOP {
        if let Err(reason) = ensure_page_mapped(user_root, addr) {
            trace_warn!("[UTEST][PROC-AS] stack page {:#x}: {}", addr, reason);
            return false;
        }
        addr += Size4KiB::SIZE as u64;
    }

    true
}

#[allow(dead_code)] // not called yet
fn case_capacity_probe() -> bool {
    trace_info!(
        "[UTEST][PROC-AS] capacity probe starting with {} frames remaining",
        mem::remaining_frames()
    );
    let mut count = 0usize;
    loop {
        match AddressSpace::new_user() {
            Ok(space) => {
                count += 1;
                trace_info!(
                    "[UTEST][PROC-AS] created AddressSpace #{}, frames remaining: {}",
                    count,
                    mem::remaining_frames()
                );
                if let Err(err) =
                    space.map_user_stack(DEFAULT_USER_STACK_SIZE, DEFAULT_USER_STACK_TOP)
                {
                    trace_warn!(
                        "[UTEST][PROC-AS] map_user_stack failed for space {}: {:?}",
                        count,
                        err
                    );
                    break;
                }
            }
            Err(err) => {
                trace_warn!(
                    "[UTEST][PROC-AS] new_user failed after {} spaces: {:?}",
                    count,
                    err
                );
                break;
            }
        }

        if count == 100 {
            break;
        }
    }
    trace_info!(
        "[UTEST][PROC-AS] capacity probe finished after {} spaces, frames remaining: {}",
        count,
        mem::remaining_frames()
    );
    count > 0
}

unsafe fn table_from_frame(frame: PhysFrame) -> &'static PageTable {
    &*(frame.start_address().as_u64() as *const PageTable)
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

fn page_indices(addr: u64) -> (usize, usize, usize, usize) {
    const MASK: u64 = 0x1ff;
    (
        ((addr >> 39) & MASK) as usize,
        ((addr >> 30) & MASK) as usize,
        ((addr >> 21) & MASK) as usize,
        ((addr >> 12) & MASK) as usize,
    )
}
