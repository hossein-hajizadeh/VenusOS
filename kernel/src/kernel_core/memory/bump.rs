use core::{
    alloc::{GlobalAlloc, Layout},
    ptr::null_mut,
    sync::atomic::{AtomicUsize, Ordering},
};

pub const HEAP_SIZE: usize = 1024 * 1024; // 1 MiB

#[link_section = ".bss.heap"]
static mut HEAP: [u8; HEAP_SIZE] = [0; HEAP_SIZE];

pub struct BumpAllocator {
    next: AtomicUsize,
}

impl BumpAllocator {
    pub const fn new() -> Self {
        Self {
            next: AtomicUsize::new(0),
        }
    }

    fn heap_base(&self) -> usize {
        unsafe { HEAP.as_ptr() as usize }
    }

    fn heap_end(&self) -> usize {
        self.heap_base() + HEAP_SIZE
    }
}

unsafe impl GlobalAlloc for BumpAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let mut current = self.next.load(Ordering::Relaxed);
        let limit = HEAP_SIZE;
        loop {
            let aligned = align_up(current, layout.align());
            let alloc_end = match aligned.checked_add(layout.size()) {
                Some(end) => end,
                None => return null_mut(),
            };
            if alloc_end > limit {
                return null_mut();
            }
            match self.next.compare_exchange(
                current,
                alloc_end,
                Ordering::SeqCst,
                Ordering::Relaxed,
            ) {
                Ok(_) => return (self.heap_base() + aligned) as *mut u8,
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

pub fn heap_end_addr() -> usize {
    unsafe { HEAP.as_ptr() as usize + HEAP_SIZE }
}
