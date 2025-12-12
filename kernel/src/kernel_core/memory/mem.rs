use core::{
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

use spin::Mutex;
use x86_64::{
    registers::control::Cr3,
    structures::paging::{
        mapper::{MapToError, TranslateError, UnmapError},
        FrameAllocator, Mapper, OffsetPageTable, Page, PageSize, PageTable, PageTableFlags,
        PhysFrame, Size4KiB, Translate,
    },
    PhysAddr, VirtAddr,
};

use crate::{bootinfo::BootSummary, kernel_core::memory::bump, trace_warn};

const FRAME_RANGE_CAP: usize = 32;

static INITIALIZED: AtomicBool = AtomicBool::new(false);
static MAPPER: Mutex<Option<OffsetPageTable<'static>>> = Mutex::new(None);
static FRAME_ALLOCATOR: Mutex<SimpleFrameAllocator> = Mutex::new(SimpleFrameAllocator::empty());

#[derive(Debug)]
pub enum VmError {
    NotInitialized,
    AlreadyMapped,
    NotMapped,
    FrameExhausted,
    MapError,
    Unaligned,
}

pub fn init(summary: &BootSummary) {
    if INITIALIZED
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    let reserved = bump::heap_end_addr() as u64;
    {
        let mut frame_alloc = FRAME_ALLOCATOR.lock();
        frame_alloc.bootstrap_from(summary, reserved);
    }

    let offset = VirtAddr::new(0);
    unsafe {
        let level_4_table = active_level_4_table(offset);
        *MAPPER.lock() = Some(OffsetPageTable::new(level_4_table, offset));
    }
}

pub fn map_page(virt_addr: u64, flags: PageTableFlags) -> Result<PhysFrame, VmError> {
    ensure_page_aligned(virt_addr)?;
    let mut mapper_guard = MAPPER.lock();
    let mapper = mapper_guard.as_mut().ok_or(VmError::NotInitialized)?;
    let mut allocator = FRAME_ALLOCATOR.lock();
    let frame = allocator.allocate_frame().ok_or(VmError::FrameExhausted)?;
    map_internal(mapper, &mut *allocator, virt_addr, frame, flags)?;
    Ok(frame)
}

pub fn map_to(virt_addr: u64, phys_addr: u64, flags: PageTableFlags) -> Result<(), VmError> {
    ensure_page_aligned(virt_addr)?;
    let frame = PhysFrame::containing_address(PhysAddr::new(align_down(phys_addr, Size4KiB::SIZE)));
    let mut mapper_guard = MAPPER.lock();
    let mapper = mapper_guard.as_mut().ok_or(VmError::NotInitialized)?;
    let mut allocator = FRAME_ALLOCATOR.lock();
    map_internal(mapper, &mut *allocator, virt_addr, frame, flags)?;
    Ok(())
}

pub fn unmap_page(virt_addr: u64) -> Result<(), VmError> {
    ensure_page_aligned(virt_addr)?;
    let mut mapper_guard = MAPPER.lock();
    let mapper = mapper_guard.as_mut().ok_or(VmError::NotInitialized)?;
    let page = Page::<Size4KiB>::containing_address(VirtAddr::new(virt_addr));
    let (_, flush) = mapper.unmap(page).map_err(VmError::from)?;
    flush.flush();
    Ok(())
}

pub fn translate(addr: u64) -> Option<PhysAddr> {
    let mapper_guard = MAPPER.lock();
    mapper_guard
        .as_ref()
        .and_then(|mapper| mapper.translate_addr(VirtAddr::new(addr)))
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

pub fn map_frame_in_space(
    root: PhysFrame,
    virt_addr: u64,
    frame: PhysFrame,
    flags: PageTableFlags,
) -> Result<(), VmError> {
    ensure_page_aligned(virt_addr)?;
    unsafe {
        with_mapper(root, |mapper, allocator| {
            map_internal(mapper, allocator, virt_addr, frame, flags)
        })
    }
}

unsafe fn with_mapper<R>(
    root: PhysFrame,
    f: impl FnOnce(&mut OffsetPageTable<'static>, &mut SimpleFrameAllocator) -> R,
) -> R {
    let table = root_table_from_frame(root);
    let mut mapper = OffsetPageTable::new(table, VirtAddr::new(0));
    let mut allocator = FRAME_ALLOCATOR.lock();
    f(&mut mapper, &mut *allocator)
}

unsafe fn root_table_from_frame(frame: PhysFrame) -> &'static mut PageTable {
    &mut *(frame.start_address().as_u64() as *mut PageTable)
}

fn map_internal(
    mapper: &mut OffsetPageTable<'static>,
    allocator: &mut SimpleFrameAllocator,
    virt_addr: u64,
    frame: PhysFrame,
    flags: PageTableFlags,
) -> Result<(), VmError> {
    let page = Page::<Size4KiB>::containing_address(VirtAddr::new(virt_addr));
    match mapper.translate_page(page) {
        Ok(_) => return Err(VmError::AlreadyMapped),
        Err(TranslateError::PageNotMapped) => {}
        Err(_) => return Err(VmError::MapError),
    }

    let flags = flags | PageTableFlags::PRESENT;
    unsafe {
        mapper
            .map_to(page, frame, flags, allocator)
            .map_err(VmError::from)?
            .flush();
    }
    Ok(())
}

unsafe fn active_level_4_table(offset: VirtAddr) -> &'static mut PageTable {
    let (frame, _) = Cr3::read();
    let phys = frame.start_address();
    let virt = offset + phys.as_u64();
    let table_ptr: *mut PageTable = virt.as_mut_ptr();
    &mut *table_ptr
}

impl From<MapToError<Size4KiB>> for VmError {
    fn from(_: MapToError<Size4KiB>) -> Self {
        VmError::MapError
    }
}

impl From<UnmapError> for VmError {
    fn from(value: UnmapError) -> Self {
        match value {
            UnmapError::PageNotMapped => VmError::NotMapped,
            _ => VmError::MapError,
        }
    }
}

#[derive(Clone, Copy)]
struct FrameRange {
    start: u64,
    end: u64,
}

struct SimpleFrameAllocator {
    ranges: [FrameRange; FRAME_RANGE_CAP],
    range_count: usize,
    current: usize,
}

impl SimpleFrameAllocator {
    const fn empty() -> Self {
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

const fn align_up(value: u64, align: u64) -> u64 {
    if align == 0 {
        return value;
    }
    ((value + align - 1) / align) * align
}

const fn align_down(value: u64, align: u64) -> u64 {
    if align == 0 {
        return value;
    }
    (value / align) * align
}

fn ensure_page_aligned(addr: u64) -> Result<(), VmError> {
    if addr & (Size4KiB::SIZE - 1) != 0 {
        return Err(VmError::Unaligned);
    }
    Ok(())
}
