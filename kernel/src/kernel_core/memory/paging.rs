use x86_64::{
    structures::paging::{
        mapper::{MapToError, TranslateError, TranslateResult, UnmapError},
        FrameAllocator, Mapper, OffsetPageTable, Page, PageSize, PageTable, PageTableFlags,
        PhysFrame, Size4KiB, Translate,
    },
    PhysAddr, VirtAddr,
};

use super::mem::{VmError, MAPPER};
use super::{align_down, frames};
use frames::BitmapFrameAllocator;

pub fn map_page(virt_addr: u64, flags: PageTableFlags) -> Result<PhysFrame, VmError> {
    ensure_page_aligned(virt_addr)?;
    let mut mapper_guard = MAPPER.lock();
    let mapper = mapper_guard.as_mut().ok_or(VmError::NotInitialized)?;
    let mut allocator = frames::FRAME_ALLOCATOR.lock();
    let frame = allocator.allocate_frame().ok_or(VmError::FrameExhausted)?;
    map_internal(mapper, &mut *allocator, virt_addr, frame, flags)?;
    Ok(frame)
}

pub fn map_to(virt_addr: u64, phys_addr: u64, flags: PageTableFlags) -> Result<(), VmError> {
    ensure_page_aligned(virt_addr)?;
    let frame = PhysFrame::containing_address(PhysAddr::new(align_down(phys_addr, Size4KiB::SIZE)));
    let mut mapper_guard = MAPPER.lock();
    let mapper = mapper_guard.as_mut().ok_or(VmError::NotInitialized)?;
    let mut allocator = frames::FRAME_ALLOCATOR.lock();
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

/// Look up `addr` in the page tables under `root`: the physical address and the flags of the
/// page. Unlike [`translate`], this works for any address space, not only the kernel's.
pub fn translate_in_space(root: PhysFrame, addr: u64) -> Option<(PhysAddr, PageTableFlags)> {
    // The page tables are reached through the identity map (physical address = virtual).
    let table = unsafe { root_table_from_frame(root) };
    let mapper = unsafe { OffsetPageTable::new(table, VirtAddr::new(0)) };
    match mapper.translate(VirtAddr::new(addr)) {
        TranslateResult::Mapped {
            frame,
            offset,
            flags,
        } => Some((frame.start_address() + offset, flags)),
        _ => None,
    }
}

/// Remove the page at `virt_addr` from the page tables under `root` and return its frame (the
/// caller frees it). The TLB entry is dropped too, in case `root` is the active space.
pub fn unmap_in_space(root: PhysFrame, virt_addr: u64) -> Option<PhysFrame> {
    let table = unsafe { root_table_from_frame(root) };
    let mut mapper = unsafe { OffsetPageTable::new(table, VirtAddr::new(0)) };
    let page = Page::<Size4KiB>::containing_address(VirtAddr::new(virt_addr));
    let (frame, flush) = mapper.unmap(page).ok()?;
    flush.flush();
    Some(frame)
}

/// Change the flags of the mapped page at `virt_addr` under `root`. Returns false if the page
/// is not mapped.
pub fn update_flags_in_space(root: PhysFrame, virt_addr: u64, flags: PageTableFlags) -> bool {
    let table = unsafe { root_table_from_frame(root) };
    let mut mapper = unsafe { OffsetPageTable::new(table, VirtAddr::new(0)) };
    let page = Page::<Size4KiB>::containing_address(VirtAddr::new(virt_addr));
    match unsafe { mapper.update_flags(page, flags | PageTableFlags::PRESENT) } {
        Ok(flush) => {
            flush.flush();
            true
        }
        Err(_) => false,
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

pub(super) fn ensure_page_aligned(addr: u64) -> Result<(), VmError> {
    if addr & (Size4KiB::SIZE - 1) != 0 {
        return Err(VmError::Unaligned);
    }
    Ok(())
}

fn map_internal(
    mapper: &mut OffsetPageTable<'static>,
    allocator: &mut BitmapFrameAllocator,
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

unsafe fn with_mapper<R>(
    root: PhysFrame,
    f: impl FnOnce(&mut OffsetPageTable<'static>, &mut BitmapFrameAllocator) -> R,
) -> R {
    let table = root_table_from_frame(root);
    let mut mapper = OffsetPageTable::new(table, VirtAddr::new(0));
    let mut allocator = frames::FRAME_ALLOCATOR.lock();
    f(&mut mapper, &mut *allocator)
}

unsafe fn root_table_from_frame(frame: PhysFrame) -> &'static mut PageTable {
    &mut *(frame.start_address().as_u64() as *mut PageTable)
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
