pub mod boot_allocator;
pub mod global_allocator;
pub mod runtime_allocator;

pub use boot_allocator::{heap_end_addr, heap_size, heap_start_addr};
pub use global_allocator::switch_to_runtime;

pub fn init_runtime_heap() {
    let heap_start = heap_start_addr();
    let heap_size = heap_size();
    let mut allocator = runtime_allocator::RUNTIME_ALLOCATOR.lock();
    unsafe {
        allocator.init(heap_start, heap_size);
    }
    switch_to_runtime();
}
