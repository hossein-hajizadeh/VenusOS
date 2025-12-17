use core::ptr;
use spin::Mutex;
use x86_64::{
    structures::paging::{FrameAllocator, PageSize, PhysFrame, Size4KiB},
    PhysAddr,
};

use crate::{bootinfo::BootSummary, trace_warn};

use super::{align_down, align_up, FRAME_RANGE_CAP};

#[derive(Clone, Copy, Debug)]
pub struct FrameRangeInfo {
    pub start: u64,
    pub end: u64,
}

pub fn bootstrap(summary: &BootSummary, reserved_until: u64) {
    let mut frame_alloc = FRAME_ALLOCATOR.lock();
    frame_alloc.bootstrap_from(summary, reserved_until);
}

pub fn allocate_frame() -> Option<PhysFrame> {
    FRAME_ALLOCATOR.lock().allocate_frame()
}

pub fn remaining_frames() -> u64 {
    FRAME_ALLOCATOR.lock().remaining_frames()
}

pub fn zero_frame(frame: PhysFrame) {
    unsafe {
        ptr::write_bytes(
            frame.start_address().as_u64() as *mut u8,
            0,
            Size4KiB::SIZE as usize,
        );
    }
}

pub(super) struct SimpleFrameAllocator {
    ranges: [FrameRange; FRAME_RANGE_CAP],
    range_count: usize,
    current: usize,
}

impl SimpleFrameAllocator {
    pub(super) const fn empty() -> Self {
        Self {
            ranges: [FrameRange { start: 0, end: 0 }; FRAME_RANGE_CAP],
            range_count: 0,
            current: 0,
        }
    }

    fn bootstrap_from(&mut self, summary: &BootSummary, reserved_until: u64) {
        self.reset();
        for region in summary.usable_regions() {
            self.add_region(region.start, region.len, reserved_until);
        }
        if self.range_count == 0 {
            trace_warn!(
                "[MEM] no usable frames beyond reserved region (reserved end: {:#x}); \
                 increase RAM or lower heap placement",
                reserved_until
            );
        }
    }

    fn remaining_frames(&self) -> u64 {
        let mut total = 0;
        for range in &self.ranges[..self.range_count] {
            if range.end > range.start {
                total += (range.end - range.start) / Size4KiB::SIZE;
            }
        }
        total
    }

    fn reset(&mut self) {
        self.range_count = 0;
        self.current = 0;
    }

    fn add_region(&mut self, base: u64, len: u64, reserved_until: u64) {
        let region_end = base.saturating_add(len);
        if region_end <= reserved_until {
            return;
        }
        let usable_start = base.max(reserved_until);
        let start = align_up(usable_start, Size4KiB::SIZE);
        let end = align_down(region_end, Size4KiB::SIZE);
        if start >= end || self.range_count >= FRAME_RANGE_CAP {
            return;
        }
        self.ranges[self.range_count] = FrameRange { start, end };
        self.range_count += 1;
    }
}

unsafe impl FrameAllocator<Size4KiB> for SimpleFrameAllocator {
    fn allocate_frame(&mut self) -> Option<PhysFrame> {
        while self.current < self.range_count {
            let range = &mut self.ranges[self.current];
            if range.start >= range.end {
                self.current += 1;
                continue;
            }
            let addr = range.start;
            range.start = range.start.saturating_add(Size4KiB::SIZE);
            return Some(PhysFrame::containing_address(PhysAddr::new(addr)));
        }
        None
    }
}

#[derive(Clone, Copy)]
struct FrameRange {
    start: u64,
    end: u64,
}

pub(super) static FRAME_ALLOCATOR: Mutex<SimpleFrameAllocator> =
    Mutex::new(SimpleFrameAllocator::empty());

pub fn inspect_ranges<F>(mut visit: F)
where
    F: FnMut(FrameRangeInfo),
{
    let guard = FRAME_ALLOCATOR.lock();
    for range in guard.ranges[..guard.range_count].iter() {
        visit(FrameRangeInfo {
            start: range.start,
            end: range.end,
        });
    }
}
