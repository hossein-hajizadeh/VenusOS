use crate::{
    kernel_core::memory,
    services::console::ConsoleClient,
    tests::{
        registry::UTestSuite,
        runtime::{self, TestCase},
    },
    trace_warn,
};
use x86_64::structures::paging::PageSize;
use x86_64::structures::paging::Size4KiB;

const FRAME_CASES: &[TestCase] = &[
    TestCase {
        name: "alignment",
        description: "frame ranges are page aligned with non-zero length",
        run: case_range_alignment,
    },
    TestCase {
        name: "ordering",
        description: "frame ranges are sorted and non-overlapping",
        run: case_range_ordering,
    },
    TestCase {
        name: "count_consistency",
        description: "remaining_frames matches summed range capacity",
        run: case_remaining_consistency,
    },
];

pub static SUITE: UTestSuite = UTestSuite {
    name: "mem_frame",
    description: "Frame allocator health checks",
    list: list_cases,
    run,
};

pub fn list_cases(console: &ConsoleClient) {
    runtime::list_cases("Frame Allocator", "mem_frame", FRAME_CASES, console);
}

pub fn run(selection: Option<&str>) -> bool {
    runtime::run_suite("MEM-FRAME", "mem_frame", selection, FRAME_CASES)
}

fn case_range_alignment() -> bool {
    let mut found = false;
    let mut ok = true;
    let mask = Size4KiB::SIZE as u64 - 1;
    memory::frames::inspect_ranges(|range| {
        found = true;
        if range.start & mask != 0 || range.end & mask != 0 {
            trace_warn!(
                "[UTEST][MEM-FRAME] range not aligned (start {:#x}, end {:#x})",
                range.start,
                range.end
            );
            ok = false;
        }
        if range.end <= range.start {
            trace_warn!(
                "[UTEST][MEM-FRAME] empty or inverted range (start {:#x}, end {:#x})",
                range.start,
                range.end
            );
            ok = false;
        }
    });
    if !found {
        trace_warn!("[UTEST][MEM-FRAME] allocator reported zero usable ranges");
        return false;
    }
    ok
}

fn case_range_ordering() -> bool {
    let mut prev_end = None;
    let mut ok = true;
    memory::frames::inspect_ranges(|range| {
        if let Some(end) = prev_end {
            if range.start < end {
                trace_warn!(
                    "[UTEST][MEM-FRAME] overlapping ranges detected (prev end {:#x}, next start {:#x})",
                    end,
                    range.start
                );
                ok = false;
            }
        }
        prev_end = Some(range.end);
    });
    if prev_end.is_none() {
        trace_warn!("[UTEST][MEM-FRAME] ordering test saw zero ranges");
        return false;
    }
    ok
}

fn case_remaining_consistency() -> bool {
    let mut sum = 0u64;
    memory::frames::inspect_ranges(|range| {
        sum = sum.saturating_add((range.end - range.start) / Size4KiB::SIZE as u64);
    });
    let reported = memory::frames::remaining_frames();
    if sum != reported {
        trace_warn!(
            "[UTEST][MEM-FRAME] remaining_frames mismatch (ranges {}, reported {})",
            sum,
            reported
        );
        return false;
    }
    if reported == 0 {
        trace_warn!("[UTEST][MEM-FRAME] allocator reports zero remaining frames");
        return false;
    }
    true
}
