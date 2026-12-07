use core::sync::atomic::{AtomicBool, Ordering};
use crate::libs::utils::IrqMutex;
use x86_64::{
    registers::control::Cr3,
    structures::paging::{OffsetPageTable, PageTable, Size4KiB},
    VirtAddr,
};

use crate::bootinfo::BootSummary;

use super::{align_up, frames, heap, paging};
use x86_64::structures::paging::PageSize;

pub use frames::{allocate_frame, free_frame, remaining_frames, zero_frame};
pub use paging::{
    map_frame_in_space, map_page, translate, translate_in_space, unmap_in_space, unmap_page,
    update_flags_in_space,
};
#[derive(Debug)]
pub enum VmError {
    NotInitialized,
    AlreadyMapped,
    NotMapped,
    FrameExhausted,
    MapError,
    Unaligned,
}

static INITIALIZED: AtomicBool = AtomicBool::new(false);
pub(super) static MAPPER: IrqMutex<Option<OffsetPageTable<'static>>> =
    IrqMutex::new(None);

extern "C" {
    static kernel_end: u8;
}

pub fn init(summary: &BootSummary) {
    if INITIALIZED
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    // GRUB puts boot modules right after the kernel; keep the frame allocator away from them
    // until they have been copied into the heap.
    let modules_end = summary
        .modules()
        .iter()
        .map(|module| align_up(module.end, Size4KiB::SIZE))
        .max()
        .unwrap_or(0);
    let reserved = kernel_reserved_end()
        .max(heap::heap_end_addr() as u64)
        .max(modules_end);
    frames::bootstrap(summary, reserved);

    let offset = VirtAddr::new(0);
    unsafe {
        let level_4_table = active_level_4_table(offset);
        *MAPPER.lock() = Some(OffsetPageTable::new(level_4_table, offset));
    }
}

unsafe fn active_level_4_table(offset: VirtAddr) -> &'static mut PageTable {
    let (frame, _) = Cr3::read();
    let phys = frame.start_address();
    let virt = offset + phys.as_u64();
    let table_ptr: *mut PageTable = virt.as_mut_ptr();
    &mut *table_ptr
}

fn kernel_reserved_end() -> u64 {
    let end = unsafe { (&kernel_end as *const u8) as u64 };
    align_up(end, Size4KiB::SIZE)
}
