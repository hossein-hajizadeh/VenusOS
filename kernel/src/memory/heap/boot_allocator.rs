use core::alloc::{GlobalAlloc, Layout};
use core::ptr::null_mut;
use core::sync::atomic::{AtomicUsize, Ordering};

/// The kernel heap, a fixed array in .bss (it adds nothing to the kernel file). 16 MiB: a
/// program is read whole into the heap before it is loaded, and a C++ program with its
/// libraries is about 2 MiB.
pub const HEAP_SIZE: usize = 16 * 1024 * 1024;

#[repr(align(4096))]
struct AlignedHeap([u8; HEAP_SIZE]);

#[link_section = ".bss.heap"]
static mut HEAP: AlignedHeap = AlignedHeap([0; HEAP_SIZE]);

pub struct BootAllocator {
    next: AtomicUsize,
}

impl BootAllocator {
    pub const fn new() -> Self {
        Self {
            next: AtomicUsize::new(0),
        }
    }

    fn base(&self) -> usize {
        unsafe { HEAP.0.as_ptr() as usize }
    }
}

unsafe impl GlobalAlloc for BootAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let mut cur = self.next.load(Ordering::Relaxed);

        loop {
            let aligned = (cur + layout.align() - 1) & !(layout.align() - 1);
            let end = aligned.saturating_add(layout.size());

            if end > HEAP_SIZE {
                return null_mut();
            }

            match self
                .next
                .compare_exchange(cur, end, Ordering::SeqCst, Ordering::Relaxed)
            {
                Ok(_) => return (self.base() + aligned) as *mut u8,
                Err(v) => cur = v,
            }
        }
    }

    unsafe fn dealloc(&self, _: *mut u8, _: Layout) {
        // bump allocator: no free
    }
}

pub fn heap_start_addr() -> usize {
    unsafe { HEAP.0.as_ptr() as usize }
}

pub const fn heap_size() -> usize {
    HEAP_SIZE
}

pub fn heap_end_addr() -> usize {
    heap_start_addr() + heap_size()
}
