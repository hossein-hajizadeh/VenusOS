use core::ptr;

use x86_64::{
    registers::control::Cr3,
    structures::paging::{PageSize, PageTable, PageTableFlags, PhysFrame, Size4KiB},
};

use crate::kernel_core::memory::mem::{self, VmError};

#[derive(Clone, Copy, Debug)]
pub struct AddressSpace {
    root: PhysFrame,
}

pub const DEFAULT_USER_STACK_SIZE: u64 = 0x4000;
pub const DEFAULT_USER_STACK_TOP: u64 = 0x0000_0000_8000_0000;

#[derive(Debug)]
pub enum AddressSpaceError {
    FrameExhausted,
    MapFailed,
}

impl AddressSpace {
    pub fn kernel() -> Self {
        let (frame, _) = Cr3::read();
        Self { root: frame }
    }

    pub fn new_from_current() -> Result<Self, AddressSpaceError> {
        let frame = mem::allocate_frame().ok_or(AddressSpaceError::FrameExhausted)?;
        unsafe {
            clone_active_root(frame);
        }
        Ok(Self { root: frame })
    }

    pub fn cr3_frame(&self) -> PhysFrame {
        self.root
    }

    pub fn map_zeroed_user(
        &self,
        virt_addr: u64,
        flags: PageTableFlags,
    ) -> Result<(), AddressSpaceError> {
        let frame = mem::allocate_frame().ok_or(AddressSpaceError::FrameExhausted)?;
        mem::zero_frame(frame);
        let mut combined = flags | PageTableFlags::USER_ACCESSIBLE;
        combined |= PageTableFlags::PRESENT;
        mem::map_frame_in_space(self.root, virt_addr, frame, combined)
            .map_err(AddressSpaceError::from)
    }

    pub fn map_user_stack(&self, size_bytes: u64, top: u64) -> Result<u64, AddressSpaceError> {
        if size_bytes == 0 {
            return Ok(top);
        }
        let page_size = Size4KiB::SIZE as u64;
        let pages = (size_bytes + page_size - 1) / page_size;
        let mut current_top = top;
        for _ in 0..pages {
            current_top = current_top
                .checked_sub(Size4KiB::SIZE)
                .ok_or(AddressSpaceError::MapFailed)?;
            self.map_zeroed_user(
                current_top,
                PageTableFlags::WRITABLE | PageTableFlags::NO_EXECUTE,
            )?;
        }
        Ok(current_top)
    }
}

unsafe fn clone_active_root(target: PhysFrame) {
    let (current, _) = Cr3::read();
    let src = current.start_address().as_u64() as *const PageTable;
    let dst = target.start_address().as_u64() as *mut PageTable;
    ptr::copy_nonoverlapping(src, dst, 1);
}

impl From<VmError> for AddressSpaceError {
    fn from(_: VmError) -> Self {
        AddressSpaceError::MapFailed
    }
}
