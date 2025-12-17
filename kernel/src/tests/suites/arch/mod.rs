use crate::{
    arch::x86_64::{
        gdt::selectors,
        idt,
        interrupts::{InterruptIndex, SYSCALL_VECTOR},
    },
    services::console::ConsoleClient,
    tests::{
        registry::UTestSuite,
        runtime::{self, TestCase},
    },
    trace_warn,
};
use alloc::{vec, vec::Vec};
use x86_64::instructions::segmentation::{Segment, CS, DS};

const ARCH_CASES: &[TestCase] = &[
    TestCase {
        name: "gdt",
        description: "GDT selectors align with loaded segments",
        run: case_gdt_selectors,
    },
    TestCase {
        name: "idt",
        description: "IDT entries point to non-zero handlers",
        run: case_idt_entries,
    },
];

pub static SUITE: UTestSuite = UTestSuite {
    name: "arch",
    description: "Architecture descriptor tables",
    list: list_cases,
    run,
};

pub fn list_cases(console: &ConsoleClient) {
    runtime::list_cases("Architecture", "arch", ARCH_CASES, console);
}

pub fn run(selection: Option<&str>) -> bool {
    runtime::run_suite("ARCH", "arch", selection, ARCH_CASES)
}

fn case_gdt_selectors() -> bool {
    let selectors = selectors();
    let cs = CS::get_reg();
    if selectors.code != cs {
        trace_warn!(
            "[UTEST][ARCH] CS selector mismatch (GDT: {:?} loaded: {:?})",
            selectors.code,
            cs
        );
        return false;
    }

    let ds = DS::get_reg();
    if selectors.data != ds {
        trace_warn!(
            "[UTEST][ARCH] DS selector mismatch (GDT data: {:?}, DS: {:?})",
            selectors.data,
            ds
        );
        return false;
    }

    true
}

fn case_idt_entries() -> bool {
    let idt = unsafe { idt::get_idt() };
    let handlers = vec![
        idt.divide_error.handler_addr(),
        idt.double_fault.handler_addr(),
        idt.page_fault.handler_addr(),
        idt[InterruptIndex::Keyboard.as_usize()].handler_addr(),
        idt[InterruptIndex::Serial.as_usize()].handler_addr(),
        idt[SYSCALL_VECTOR as usize].handler_addr(),
    ];

    for addr in handlers {
        if addr.as_u64() == 0 {
            trace_warn!("[UTEST][ARCH] IDT entry reports null handler");
            return false;
        }
    }

    true
}
