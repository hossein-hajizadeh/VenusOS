use core::ptr;

use x86_64::{
    registers::control::Cr3,
    structures::paging::{PageTable, PhysFrame},
};

use crate::kernel_core::memory::mem;

#[derive(Clone, Copy, Debug)]
pub struct AddressSpace {
    root: PhysFrame,
}

#[derive(Debug)]
pub enum AddressSpaceError {
    FrameExhausted,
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
}

unsafe fn clone_active_root(target: PhysFrame) {
    let (current, _) = Cr3::read();
    let src = current.start_address().as_u64() as *const PageTable;
    let dst = target.start_address().as_u64() as *mut PageTable;
    ptr::copy_nonoverlapping(src, dst, 1);
}
