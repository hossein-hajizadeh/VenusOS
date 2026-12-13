use core::ptr;
use x86_64::{
    registers::control::Cr3,
    structures::paging::{PageSize, PageTable, PageTableFlags, PhysFrame, Size4KiB},
};

use crate::drivers::display::framebuffer;
use crate::memory::mem::{self, VmError};

/// 1 MiB, mapped when the program starts: C and C++ programs keep arrays on the stack, and the
/// WebAssembly interpreter with WASI (Rust, userland/runtimes/wasm) goes past 64 KiB.
pub const DEFAULT_USER_STACK_SIZE: u64 = 0x10_0000;
/// How far the stack may grow, as on Linux: 8 MiB. Below the first `DEFAULT_USER_STACK_SIZE` a
/// page is mapped the first time the program touches it ([`AddressSpace::grow_stack`]), so a
/// program pays only for the stack it uses. .NET's runtime run by the WebAssembly interpreter
/// needs more than 1 MiB.
pub const USER_STACK_LIMIT: u64 = 0x80_0000;
pub const USER_VIRT_BASE: u64 = 0x0000_0080_0000_0000;
const USER_VIRT_SPAN: u64 = 0x0000_0080_0000_0000;
/// The first address above user space.
pub const USER_VIRT_END: u64 = USER_VIRT_BASE + USER_VIRT_SPAN;
pub const DEFAULT_USER_STACK_TOP: u64 = USER_VIRT_BASE + USER_VIRT_SPAN - 0x1000;
/// The lowest address the stack may grow down to; nothing else is put above it.
pub const USER_STACK_LOWEST: u64 = DEFAULT_USER_STACK_TOP - USER_STACK_LIMIT;
pub(crate) const KERNEL_PML4_BASE: usize = 256;
pub(crate) const PML4_ENTRIES: usize = 512;

#[derive(Clone, Copy, Debug)]
pub struct AddressSpace {
    root: PhysFrame,
}

#[derive(Debug)]
pub enum AddressSpaceError {
    FrameExhausted,
    MapFailed,
}

impl From<VmError> for AddressSpaceError {
    fn from(_: VmError) -> Self {
        AddressSpaceError::MapFailed
    }
}

impl AddressSpace {
    pub fn kernel() -> Self {
        let (frame, _) = Cr3::read();
        Self { root: frame }
    }

    #[allow(dead_code)] // not called yet
    pub fn new_from_current() -> Result<Self, AddressSpaceError> {
        let frame = mem::allocate_frame().ok_or(AddressSpaceError::FrameExhausted)?;
        unsafe {
            clone_active_root(frame);
        }
        Ok(Self { root: frame })
    }

    pub fn new_user() -> Result<Self, AddressSpaceError> {
        let frame = mem::allocate_frame().ok_or(AddressSpaceError::FrameExhausted)?;
        mem::zero_frame(frame);
        unsafe {
            debug_kernel_entries();
            inherit_kernel_half(frame);
        }
        Ok(Self { root: frame })
    }

    /// Give back every frame this address space owns: the pages mapped for the program, the
    /// page tables under the PML4 entries it created (those are marked USER_ACCESSIBLE), and the
    /// PML4 itself. Entries copied from the kernel are shared and stay untouched.
    ///
    /// # Safety
    /// The address space must not be active (CR3) and must not be used afterwards.
    pub unsafe fn free(self) -> usize {
        let pml4 = &*pml4_ptr(self.root);
        let mut freed = 0;
        for entry in pml4.iter().take(KERNEL_PML4_BASE) {
            if !entry.is_unused() && entry.flags().contains(PageTableFlags::USER_ACCESSIBLE) {
                freed += free_table(PhysFrame::containing_address(entry.addr()), 3);
            }
        }
        mem::free_frame(self.root);
        freed + 1
    }

    /// The pages of memory in user space, without the page tables themselves.
    pub fn resident_pages(&self) -> usize {
        fn count(frame: PhysFrame, level: u8) -> usize {
            let table = unsafe { &*pml4_ptr(frame) };
            let entries = table.iter().filter(|e| !e.is_unused());
            if level == 1 {
                return entries
                    .filter(|e| !framebuffer::contains(e.addr().as_u64()))
                    .count();
            }
            entries
                .map(|e| count(PhysFrame::containing_address(e.addr()), level - 1))
                .sum()
        }
        let pml4 = unsafe { &*pml4_ptr(self.root) };
        pml4.iter()
            .take(KERNEL_PML4_BASE)
            .filter(|e| !e.is_unused() && e.flags().contains(PageTableFlags::USER_ACCESSIBLE))
            .map(|e| count(PhysFrame::containing_address(e.addr()), 3))
            .sum()
    }

    pub fn cr3_frame(&self) -> PhysFrame {
        self.root
    }

    /// Copy `data` into this address space at `addr`, which must already be mapped for the
    /// user. Works while another address space is active: the frames are written through the
    /// identity map.
    pub fn write_user(&self, addr: u64, data: &[u8]) -> Result<(), AddressSpaceError> {
        let mut done = 0usize;
        while done < data.len() {
            let at = addr + done as u64;
            let (phys, flags) =
                mem::translate_in_space(self.root, at).ok_or(AddressSpaceError::MapFailed)?;
            if !flags.contains(PageTableFlags::USER_ACCESSIBLE) {
                return Err(AddressSpaceError::MapFailed);
            }
            let room = (Size4KiB::SIZE - (at & (Size4KiB::SIZE - 1))) as usize;
            let len = room.min(data.len() - done);
            unsafe {
                ptr::copy_nonoverlapping(data.as_ptr().add(done), phys.as_u64() as *mut u8, len);
            }
            done += len;
        }
        Ok(())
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

    /// Map the page of device memory at physical address `phys`.
    pub fn map_device_user(
        &self,
        virt_addr: u64,
        phys: u64,
        flags: PageTableFlags,
    ) -> Result<(), AddressSpaceError> {
        let frame = PhysFrame::containing_address(x86_64::PhysAddr::new(phys));
        let flags = flags | PageTableFlags::USER_ACCESSIBLE | PageTableFlags::PRESENT;
        mem::map_frame_in_space(self.root, virt_addr, frame, flags).map_err(AddressSpaceError::from)
    }

    /// Grow the running program's stack down to `addr`, if `addr` is in the part of the stack
    /// that is not mapped when the program starts: map a zeroed page there. True if it did, and
    /// the access that faulted can be tried again.
    pub fn grow_stack(addr: u64) -> bool {
        if !(USER_STACK_LOWEST..DEFAULT_USER_STACK_TOP - DEFAULT_USER_STACK_SIZE).contains(&addr) {
            return false;
        }
        let (root, _) = Cr3::read();
        let space = AddressSpace { root };
        let page = addr & !(Size4KiB::SIZE - 1);
        if mem::translate_in_space(root, page).is_some() {
            return false;
        }
        space
            .map_zeroed_user(page, PageTableFlags::WRITABLE | PageTableFlags::NO_EXECUTE)
            .is_ok()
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

#[allow(dead_code)] // not called yet
unsafe fn clone_active_root(target: PhysFrame) {
    let src = active_root_table() as *const PageTable;
    let dst = pml4_ptr(target);
    ptr::copy_nonoverlapping(src, dst, 1);
}

unsafe fn inherit_kernel_half(target: PhysFrame) {
    let src = active_root_table();
    let dst = &mut *pml4_ptr(target);
    for idx in 0..PML4_ENTRIES {
        let entry = src[idx].clone();
        if idx >= KERNEL_PML4_BASE {
            dst[idx] = entry;
            continue;
        }
        if entry.is_unused() {
            dst[idx].set_unused();
            continue;
        }
        if !entry.flags().contains(PageTableFlags::USER_ACCESSIBLE) {
            dst[idx] = entry;
        } else {
            dst[idx].set_unused();
        }
    }
}

unsafe fn active_root_table() -> &'static PageTable {
    &*(pml4_ptr(active_cr3_frame()))
}

fn active_cr3_frame() -> PhysFrame {
    let (frame, _) = Cr3::read();
    frame
}

/// Free a page table and everything below it. `level` 3 is a PDPT, 1 a page table whose
/// entries are the program's pages. User space only uses 4 KiB pages, so there are no huge
/// pages to handle.
unsafe fn free_table(frame: PhysFrame, level: u8) -> usize {
    let table = &*pml4_ptr(frame);
    let mut freed = 0;
    for entry in table.iter().filter(|e| !e.is_unused()) {
        let child = PhysFrame::containing_address(entry.addr());
        if level > 1 {
            freed += free_table(child, level - 1);
        } else if !framebuffer::contains(entry.addr().as_u64()) {
            mem::free_frame(child);
            freed += 1;
        }
    }
    mem::free_frame(frame);
    freed + 1
}

fn pml4_ptr(frame: PhysFrame) -> *mut PageTable {
    frame.start_address().as_u64() as *mut PageTable
}

unsafe fn debug_kernel_entries() {
    let src = active_root_table();
    let mut low = 0;
    let mut high = 0;
    for idx in 0..KERNEL_PML4_BASE {
        if !src[idx].is_unused() {
            low += 1;
            crate::trace_info!(
                "[ADDR] low entry {} addr={:#x} flags={:?}",
                idx,
                src[idx].addr().as_u64(),
                src[idx].flags()
            );
        }
    }
    for idx in KERNEL_PML4_BASE..PML4_ENTRIES {
        if !src[idx].is_unused() {
            high += 1;
            crate::trace_info!(
                "[ADDR] high entry {} addr={:#x} flags={:?}",
                idx,
                src[idx].addr().as_u64(),
                src[idx].flags()
            );
        }
    }
    crate::trace_info!(
        "[ADDR] kernel entries low={} high={} base={}",
        low,
        high,
        KERNEL_PML4_BASE
    );
}
