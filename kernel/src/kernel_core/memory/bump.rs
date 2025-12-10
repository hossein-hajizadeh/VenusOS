use core::{
    alloc::{GlobalAlloc, Layout},
    ptr::null_mut,
    sync::atomic::{AtomicUsize, Ordering},
};

pub const HEAP_START: usize = 0x4444_0000;
pub const HEAP_SIZE: usize = 1024 * 1024; // 1 MiB
pub const HEAP_END: usize = HEAP_START + HEAP_SIZE;

pub struct BumpAllocator {
    next: AtomicUsize,
}

impl BumpAllocator {
    pub const fn new() -> Self {
        Self {
            next: AtomicUsize::new(HEAP_START),
        }
    }
}

unsafe impl GlobalAlloc for BumpAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let mut current = self.next.load(Ordering::Relaxed);
        loop {
            let aligned = align_up(current, layout.align());
            let alloc_end = match aligned.checked_add(layout.size()) {
                Some(end) => end,
                None => return null_mut(),
            };
            if alloc_end > HEAP_END {
                return null_mut();
            }
            match self.next.compare_exchange(
                current,
                alloc_end,
                Ordering::SeqCst,
                Ordering::Relaxed,
            ) {
                Ok(_) => return aligned as *mut u8,
                Err(next) => current = next,
            }
        }
    }

    unsafe fn dealloc(&self, _ptr: *mut u8, _layout: Layout) {
        // bump allocator does not support deallocation
    }
}

const fn align_up(addr: usize, align: usize) -> usize {
    (addr + align - 1) & !(align - 1)
}

pub fn init_heap() {}
