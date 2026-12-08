use core::ptr;
use crate::libs::utils::IrqMutex;
use x86_64::{
    structures::paging::{FrameAllocator, PhysFrame, Size4KiB},
    PhysAddr,
};

use crate::{bootinfo::BootSummary, trace_warn};

use super::{align_down, align_up};
use x86_64::structures::paging::PageSize;

const PAGE_SIZE: u64 = Size4KiB::SIZE;
const MAX_RAM_BYTES: u64 = 32 * 1024 * 1024 * 1024;
const MAX_FRAMES: usize = (MAX_RAM_BYTES / PAGE_SIZE) as usize;
const BITMAP_SIZE: usize = (MAX_FRAMES + 63) / 64;

#[derive(Clone, Copy, Debug)]
pub struct FrameRangeInfo {
    pub start: u64,
    pub end: u64,
}

pub fn bootstrap(summary: &BootSummary, reserved_until: u64) {
    let mut frame_alloc = FRAME_ALLOCATOR.lock();
    frame_alloc.bootstrap(summary, reserved_until);
}

pub fn allocate_frame() -> Option<PhysFrame> {
    FRAME_ALLOCATOR.lock().allocate_frame()
}

pub fn free_frame(frame: PhysFrame) {
    FRAME_ALLOCATOR.lock().free_frame(frame);
}

pub fn remaining_frames() -> u64 {
    FRAME_ALLOCATOR.lock().remaining_frames()
}

/// How many 4 KiB frames the allocator manages, used or not.
pub fn total_frames() -> u64 {
    FRAME_ALLOCATOR.lock().total_frames as u64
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

pub fn inspect_ranges<F>(mut visit: F)
where
    F: FnMut(FrameRangeInfo),
{
    let guard = FRAME_ALLOCATOR.lock();
    guard.inspect_ranges(&mut visit);
}

pub struct BitmapFrameAllocator {
    bitmap: &'static mut [u64; BITMAP_SIZE],
    total_frames: usize,
    last_hint: usize,
}

impl BitmapFrameAllocator {
    pub const fn new(bitmap: &'static mut [u64; BITMAP_SIZE]) -> Self {
        Self {
            bitmap,
            total_frames: 0,
            last_hint: 0,
        }
    }

    pub fn bootstrap(&mut self, summary: &BootSummary, reserved_until: u64) {
        for word in self.bitmap.iter_mut() {
            *word = u64::MAX;
        }

        let mut max_addr = 0;
        for region in summary.usable_regions() {
            let start = region.start.max(reserved_until);
            let end = (region.start + region.len).min(MAX_RAM_BYTES);
            if start >= end {
                continue;
            }
            self.mark_region_free(start, end);
            max_addr = max_addr.max(end);
        }

        self.total_frames = ((max_addr / PAGE_SIZE) as usize).min(MAX_FRAMES);
        self.last_hint = 0;

        if self.total_frames == 0 {
            trace_warn!(
                "[MEM] no usable frames beyond reserved region (reserved end: {:#x}); \
                 increase RAM or lower heap placement",
                reserved_until
            );
        }
    }

    fn mark_region_free(&mut self, start: u64, end: u64) {
        let aligned_start = align_up(start, Size4KiB::SIZE);
        let aligned_end = align_down(end, Size4KiB::SIZE);
        if aligned_start >= aligned_end {
            return;
        }

        let first = (aligned_start / PAGE_SIZE) as usize;
        let mut last = (aligned_end / PAGE_SIZE) as usize;
        if first >= MAX_FRAMES {
            return;
        }
        if last > MAX_FRAMES {
            last = MAX_FRAMES;
        }

        for frame in first..last {
            self.clear_bit(frame);
        }
    }

    #[inline]
    fn test_bit(&self, idx: usize) -> bool {
        (self.bitmap[idx / 64] >> (idx % 64)) & 1 == 1
    }

    #[inline]
    fn set_bit(&mut self, idx: usize) {
        self.bitmap[idx / 64] |= 1 << (idx % 64);
    }

    #[inline]
    fn clear_bit(&mut self, idx: usize) {
        self.bitmap[idx / 64] &= !(1 << (idx % 64));
    }

    pub fn allocate_frames(&mut self, count: usize) -> Option<PhysFrame> {
        if count == 0 || self.total_frames == 0 {
            return None;
        }

        let mut run = 0;
        let start_idx = self.last_hint;

        for idx in start_idx..self.total_frames {
            if !self.test_bit(idx) {
                run += 1;
                if run == count {
                    let first = idx + 1 - count;
                    for i in first..=idx {
                        self.set_bit(i);
                    }
                    self.last_hint = idx + 1;
                    return Some(PhysFrame::containing_address(PhysAddr::new(
                        first as u64 * PAGE_SIZE,
                    )));
                }
            } else {
                run = 0;
            }
        }

        run = 0;
        for idx in 0..start_idx {
            if !self.test_bit(idx) {
                run += 1;
                if run == count {
                    let first = idx + 1 - count;
                    for i in first..=idx {
                        self.set_bit(i);
                    }
                    self.last_hint = idx + 1;
                    return Some(PhysFrame::containing_address(PhysAddr::new(
                        first as u64 * PAGE_SIZE,
                    )));
                }
            } else {
                run = 0;
            }
        }

        None
    }

    pub fn free_frames(&mut self, start: PhysFrame, count: usize) {
        let base = (start.start_address().as_u64() / PAGE_SIZE) as usize;
        for i in 0..count {
            let idx = base + i;
            if idx >= self.total_frames {
                break;
            }
            self.clear_bit(idx);
        }
        self.last_hint = base;
    }

    pub fn remaining_frames(&self) -> u64 {
        let mut available = 0;
        for idx in 0..self.total_frames {
            if !self.test_bit(idx) {
                available += 1;
            }
        }
        available
    }

    pub fn inspect_ranges<F>(&self, visit: &mut F)
    where
        F: FnMut(FrameRangeInfo),
    {
        let mut current_start = None;
        for idx in 0..self.total_frames {
            if !self.test_bit(idx) {
                if current_start.is_none() {
                    current_start = Some(idx);
                }
            } else if let Some(start) = current_start.take() {
                visit(FrameRangeInfo {
                    start: start as u64 * PAGE_SIZE,
                    end: idx as u64 * PAGE_SIZE,
                });
            }
        }
        if let Some(start) = current_start {
            visit(FrameRangeInfo {
                start: start as u64 * PAGE_SIZE,
                end: self.total_frames as u64 * PAGE_SIZE,
            });
        }
    }

    pub fn free_frame(&mut self, frame: PhysFrame) {
        self.free_frames(frame, 1);
    }
}

unsafe impl FrameAllocator<Size4KiB> for BitmapFrameAllocator {
    fn allocate_frame(&mut self) -> Option<PhysFrame> {
        self.allocate_frames(1)
    }
}

static mut FRAME_BITMAP: [u64; BITMAP_SIZE] = [0; BITMAP_SIZE];
pub(super) static FRAME_ALLOCATOR: IrqMutex<BitmapFrameAllocator> =
    IrqMutex::new(BitmapFrameAllocator::new(unsafe { &mut FRAME_BITMAP }));
