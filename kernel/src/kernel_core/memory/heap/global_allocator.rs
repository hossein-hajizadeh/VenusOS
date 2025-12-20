use core::alloc::{GlobalAlloc, Layout};
use core::ptr::null_mut;
use core::sync::atomic::{AtomicBool, Ordering};

use super::boot_allocator::BootAllocator;
use super::runtime_allocator::RUNTIME_ALLOCATOR;

static USE_RUNTIME: AtomicBool = AtomicBool::new(false);

#[global_allocator]
static GLOBAL_ALLOCATOR: SwitchableAllocator = SwitchableAllocator;

pub struct SwitchableAllocator;

unsafe impl GlobalAlloc for SwitchableAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if USE_RUNTIME.load(Ordering::Acquire) {
            RUNTIME_ALLOCATOR.lock().alloc(layout)
        } else {
            BOOT_ALLOC.alloc(layout)
        }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if USE_RUNTIME.load(Ordering::Acquire) {
            RUNTIME_ALLOCATOR.lock().dealloc(ptr)
        } else {
            // boot allocator: ignore
        }
    }
}

static BOOT_ALLOC: BootAllocator = BootAllocator::new();

pub fn switch_to_runtime() {
    if USE_RUNTIME
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        panic!("heap already switched to runtime allocator");
    }
}
