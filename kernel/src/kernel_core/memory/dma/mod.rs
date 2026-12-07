#![allow(dead_code)] // driver/helper API: not every function has a caller yet

use crate::libs::utils::IrqMutex;
use x86_64::{
    structures::paging::{PageTableFlags, PhysFrame, Size4KiB},
    PhysAddr, VirtAddr,
};

use crate::kernel_core::memory::{frames, paging};
use x86_64::structures::paging::PageSize;

const DMA_VIRT_BASE: u64 = 0xFFFF_9000_0000_0000;
const DMA_VIRT_LIMIT: u64 = 0xFFFF_9FFF_FFFF_FFFF;
pub const PAGE_SIZE: usize = Size4KiB::SIZE as usize;

#[derive(Debug)]
pub struct DmaRegion {
    pub phys: PhysAddr,
    pub virt: VirtAddr,
    pub frames: usize,
}

struct DmaAllocator {
    next_virt: u64,
}

impl DmaAllocator {
    const fn new() -> Self {
        Self {
            next_virt: DMA_VIRT_BASE,
        }
    }

    fn alloc(&mut self, frames_count: usize) -> Option<DmaRegion> {
        // Allocate physical frames without holding locks during mapping.
        let phys_frame = {
            let mut frame_alloc = frames::FRAME_ALLOCATOR.lock();
            frame_alloc.allocate_frames(frames_count)?
        };

        let phys = phys_frame.start_address();
        let virt_base = self.next_virt;

        if virt_base + (frames_count as u64 * PAGE_SIZE as u64) > DMA_VIRT_LIMIT {
            let mut frame_alloc = frames::FRAME_ALLOCATOR.lock();
            frame_alloc.free_frames(phys_frame, frames_count);
            return None;
        }

        for i in 0..frames_count {
            let vaddr = virt_base + (i as u64 * PAGE_SIZE as u64);
            let paddr = phys.as_u64() + (i as u64 * PAGE_SIZE as u64);

            if paging::map_to(
                vaddr,
                paddr,
                PageTableFlags::WRITABLE | PageTableFlags::NO_EXECUTE | PageTableFlags::PRESENT,
            )
            .is_err()
            {
                let mut frame_alloc = frames::FRAME_ALLOCATOR.lock();
                frame_alloc.free_frames(phys_frame, frames_count);
                return None;
            }
        }

        self.next_virt += frames_count as u64 * PAGE_SIZE as u64;

        Some(DmaRegion {
            phys,
            virt: VirtAddr::new(virt_base),
            frames: frames_count,
        })
    }

    fn free(&mut self, region: DmaRegion) {
        let phys_frame = PhysFrame::containing_address(region.phys);

        {
            let mut frame_alloc = frames::FRAME_ALLOCATOR.lock();
            frame_alloc.free_frames(phys_frame, region.frames);
        }

        for i in 0..region.frames {
            let vaddr = region.virt.as_u64() + (i as u64 * PAGE_SIZE as u64);
            let _ = paging::unmap_page(vaddr);
        }
    }
}

static DMA_ALLOCATOR: IrqMutex<DmaAllocator> = IrqMutex::new(DmaAllocator::new());

pub fn dma_alloc(frames: usize) -> Option<DmaRegion> {
    DMA_ALLOCATOR.lock().alloc(frames)
}

pub fn dma_free(region: DmaRegion) {
    DMA_ALLOCATOR.lock().free(region)
}

pub mod ring;
