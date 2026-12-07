#![allow(dead_code)] // driver/helper API: not every function has a caller yet

use x86_64::{PhysAddr, VirtAddr};

use crate::kernel_core::memory::dma::{dma_alloc, dma_free, DmaRegion, PAGE_SIZE};

#[derive(Debug)]
pub struct DmaRing {
    region: Option<DmaRegion>,
    entry_stride: usize,
    entry_count: usize,
}

impl DmaRing {
    pub fn new(entry_size: usize, entry_align: usize, entry_count: usize) -> Option<Self> {
        let count = entry_count.max(1);
        let stride = align_up(entry_size.max(1), entry_align.max(1));
        let total = stride.checked_mul(count)?;
        let frames = (total + PAGE_SIZE - 1) / PAGE_SIZE;
        let region = dma_alloc(frames)?;
        Some(Self {
            region: Some(region),
            entry_stride: stride,
            entry_count: count,
        })
    }

    pub fn entry_count(&self) -> usize {
        self.entry_count
    }

    pub fn entry_stride(&self) -> usize {
        self.entry_stride
    }

    pub fn total_size(&self) -> usize {
        self.entry_stride * self.entry_count
    }

    pub fn base_virt(&self) -> Option<VirtAddr> {
        self.region.as_ref().map(|reg| reg.virt)
    }

    pub fn base_phys(&self) -> Option<PhysAddr> {
        self.region.as_ref().map(|reg| reg.phys)
    }

    pub fn entry_virt(&self, index: usize) -> Option<VirtAddr> {
        self.region.as_ref().and_then(|reg| {
            self.entry_offset(index)
                .map(|offset| VirtAddr::new(reg.virt.as_u64() + offset))
        })
    }

    pub fn entry_phys(&self, index: usize) -> Option<PhysAddr> {
        self.region.as_ref().and_then(|reg| {
            self.entry_offset(index)
                .map(|offset| PhysAddr::new(reg.phys.as_u64() + offset))
        })
    }

    pub fn entry_ptr(&self, index: usize) -> Option<*mut u8> {
        self.entry_virt(index).map(|addr| addr.as_mut_ptr())
    }

    fn entry_offset(&self, index: usize) -> Option<u64> {
        if index >= self.entry_count {
            return None;
        }
        Some((index as u64) * self.entry_stride as u64)
    }

    pub fn into_region(mut self) -> Option<DmaRegion> {
        self.region.take()
    }
}

impl Drop for DmaRing {
    fn drop(&mut self) {
        if let Some(region) = self.region.take() {
            dma_free(region);
        }
    }
}

fn align_up(value: usize, align: usize) -> usize {
    if align == 0 {
        return value;
    }
    (value + align - 1) & !(align - 1)
}
