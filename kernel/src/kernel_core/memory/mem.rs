use core::sync::atomic::{AtomicBool, Ordering};
use spin::Mutex;
use x86_64::{
    registers::control::Cr3,
    structures::paging::{OffsetPageTable, PageTable, Size4KiB},
    VirtAddr,
};

use crate::bootinfo::BootSummary;

use super::{align_up, bump, frames, paging};

pub use frames::{allocate_frame, remaining_frames, zero_frame};
pub use paging::{map_frame_in_space, map_page, map_to, translate, unmap_page};
use x86_64::structures::paging::PageSize;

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
pub(super) static MAPPER: Mutex<Option<OffsetPageTable<'static>>> = Mutex::new(None);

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

    let reserved = kernel_reserved_end().max(bump::heap_end_addr() as u64);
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
