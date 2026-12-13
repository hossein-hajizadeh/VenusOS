use core::alloc::Layout;
use core::ptr::{null_mut, NonNull};
use crate::libs::utils::IrqMutex;

use crate::kernel_core::memory::paging;
use x86_64::structures::paging::{PageTableFlags, Size4KiB};

const PAGE_SIZE: usize = Size4KiB::SIZE as usize;
use x86_64::structures::paging::PageSize;

#[repr(C)]
struct BlockHeader {
    size: usize,
    free: bool,
    next: Option<NonNull<BlockHeader>>,
}

pub struct RuntimeAllocator {
    head: Option<NonNull<BlockHeader>>,
}

unsafe impl Send for RuntimeAllocator {}

impl RuntimeAllocator {
    pub const fn new() -> Self {
        Self { head: None }
    }

    pub unsafe fn init(&mut self, heap_start: usize, heap_size: usize) {
        let head = heap_start as *mut BlockHeader;
        (*head).size = heap_size - core::mem::size_of::<BlockHeader>();
        (*head).free = true;
        (*head).next = None;
        self.head = NonNull::new(head);
    }

    unsafe fn grow_heap(&mut self, size: usize) -> bool {
        let pages = (size + PAGE_SIZE - 1) / PAGE_SIZE;
        let base = align_up(self.end_of_heap(), PAGE_SIZE);

        for i in 0..pages {
            let vaddr = base + i * PAGE_SIZE;
            if paging::map_page(
                vaddr as u64,
                PageTableFlags::WRITABLE | PageTableFlags::NO_EXECUTE,
            )
            .is_err()
            {
                return false;
            }
        }

        let block = base as *mut BlockHeader;
        (*block).size = pages * PAGE_SIZE - core::mem::size_of::<BlockHeader>();
        (*block).free = true;
        (*block).next = None;

        self.append_block(block);
        true
    }

    unsafe fn end_of_heap(&self) -> usize {
        let mut cur = self.head.unwrap().as_ptr();
        loop {
            match (*cur).next {
                Some(n) => cur = n.as_ptr(),
                None => {
                    return cur as usize + core::mem::size_of::<BlockHeader>() + (*cur).size;
                }
            }
        }
    }

    unsafe fn append_block(&mut self, block: *mut BlockHeader) {
        let mut cur = self.head.unwrap().as_ptr();
        loop {
            match (*cur).next {
                Some(n) => cur = n.as_ptr(),
                None => {
                    (*cur).next = NonNull::new(block);
                    break;
                }
            }
        }
    }

    pub unsafe fn alloc(&mut self, layout: Layout) -> *mut u8 {
        let layout_size = layout.size().max(8);
        let layout_align = layout.align().max(core::mem::align_of::<BlockHeader>());
        let size = align_up(layout_size, layout_align);
        let mut cur = self.head;

        while let Some(mut blk) = cur {
            let b = blk.as_mut();
            if b.free {
                merge_free_neighbours(b);
            }
            if b.free && b.size >= size {
                let remaining = b.size - size;
                let header_size = core::mem::size_of::<BlockHeader>();
                if remaining > header_size + 8 {
                    let split_addr = (b as *mut _ as usize) + header_size + size;
                    let split_block = split_addr as *mut BlockHeader;
                    (*split_block).size = remaining - header_size;
                    (*split_block).free = true;
                    (*split_block).next = b.next;
                    b.next = NonNull::new(split_block);
                    b.size = size;
                }
                b.free = false;
                return (b as *mut _ as usize + header_size) as *mut u8;
            }
            cur = b.next;
        }

        if self.grow_heap(size) {
            self.alloc(layout)
        } else {
            null_mut()
        }
    }

    pub unsafe fn dealloc(&mut self, ptr: *mut u8) {
        if ptr.is_null() {
            return;
        }
        let header = (ptr as usize - core::mem::size_of::<BlockHeader>()) as *mut BlockHeader;
        (*header).free = true;
        // alloc joins neighbouring free blocks when it looks for room.
    }
}

/// Join the free blocks that directly follow `block` in memory into it. Without this, a big
/// block that was split once could never be handed out whole again.
unsafe fn merge_free_neighbours(block: &mut BlockHeader) {
    let header_size = core::mem::size_of::<BlockHeader>();
    while let Some(next) = block.next {
        let next = next.as_ptr();
        let end = block as *mut BlockHeader as usize + header_size + block.size;
        if !(*next).free || next as usize != end {
            break;
        }
        block.size += header_size + (*next).size;
        block.next = (*next).next;
    }
}

fn align_up(value: usize, align: usize) -> usize {
    if align == 0 {
        return value;
    }
    (value + align - 1) & !(align - 1)
}

pub static RUNTIME_ALLOCATOR: IrqMutex<RuntimeAllocator> =
    IrqMutex::new(RuntimeAllocator::new());
