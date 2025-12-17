use crate::{
    kernel_core::memory::mem::{map_page, translate, unmap_page, VmError},
    services::console::ConsoleClient,
    tests::{
        registry::UTestSuite,
        runtime::{self, TestCase},
    },
    trace_warn,
};
use x86_64::structures::paging::PageTableFlags;

const PAGING_CASES: &[TestCase] = &[
    TestCase {
        name: "map_translate",
        description: "mapped address translates to the allocated frame",
        run: case_map_translate,
    },
    TestCase {
        name: "duplicate_map",
        description: "mapping an already mapped page fails cleanly",
        run: case_duplicate_map,
    },
    TestCase {
        name: "reuse_after_unmap",
        description: "unmapping frees the page for another allocation",
        run: case_reuse_after_unmap,
    },
];

pub static SUITE: UTestSuite = UTestSuite {
    name: "mem_paging",
    description: "Paging helpers work on live mappings",
    list: list_cases,
    run,
};

pub fn list_cases(console: &ConsoleClient) {
    runtime::list_cases("Paging", "mem_paging", PAGING_CASES, console);
}

pub fn run(selection: Option<&str>) -> bool {
    runtime::run_suite("MEM-PAGING", "mem_paging", selection, PAGING_CASES)
}

fn case_map_translate() -> bool {
    const TEST_ADDR: u64 = 0x0000_0002_0010_0000;
    let flags = PageTableFlags::WRITABLE;
    let frame = match map_page(TEST_ADDR, flags) {
        Ok(frame) => frame,
        Err(err) => {
            trace_warn!("[UTEST][MEM-PAGING] map_page failed: {:?}", err);
            return false;
        }
    };
    let translated = translate(TEST_ADDR);
    if translated != Some(frame.start_address()) {
        trace_warn!(
            "[UTEST][MEM-PAGING] translate({:#x}) reported {:?}, expected {:?}",
            TEST_ADDR,
            translated,
            frame.start_address()
        );
        let _ = unmap_page(TEST_ADDR);
        return false;
    }
    if unmap_page(TEST_ADDR).is_err() {
        trace_warn!("[UTEST][MEM-PAGING] unable to unmap {:#x}", TEST_ADDR);
        return false;
    }
    true
}

fn case_duplicate_map() -> bool {
    const TEST_ADDR: u64 = 0x0000_0002_0020_0000;
    let flags = PageTableFlags::WRITABLE;
    if let Err(err) = map_page(TEST_ADDR, flags) {
        trace_warn!("[UTEST][MEM-PAGING] initial mapping failed: {:?}", err);
        return false;
    }
    let second = map_page(TEST_ADDR, flags);
    let _ = unmap_page(TEST_ADDR);
    match second {
        Err(VmError::AlreadyMapped) => true,
        result => {
            trace_warn!(
                "[UTEST][MEM-PAGING] duplicate map returned {:?}, expected AlreadyMapped",
                result
            );
            if translate(TEST_ADDR).is_some() {
                let _ = unmap_page(TEST_ADDR);
            }
            false
        }
    }
}

fn case_reuse_after_unmap() -> bool {
    const TEST_ADDR: u64 = 0x0000_0002_0030_0000;
    let flags = PageTableFlags::WRITABLE;
    let first = map_page(TEST_ADDR, flags);
    if first.is_err() {
        trace_warn!("[UTEST][MEM-PAGING] first map failed: {:?}", first.err());
        return false;
    }
    if unmap_page(TEST_ADDR).is_err() {
        trace_warn!("[UTEST][MEM-PAGING] first unmap failed");
        return false;
    }
    if map_page(TEST_ADDR, flags).is_err() {
        trace_warn!("[UTEST][MEM-PAGING] re-map after unmap failed");
        return false;
    }
    if unmap_page(TEST_ADDR).is_err() {
        trace_warn!("[UTEST][MEM-PAGING] second unmap failed");
        return false;
    }
    true
}
