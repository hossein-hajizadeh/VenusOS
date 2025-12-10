use core::ptr;

use x86_64::structures::paging::PageTableFlags;

use crate::{bootinfo::BootSummary, trace_info, trace_warn};

use super::mem::{self, VmError};

const SCRATCH_VIRT_ADDR: u64 = 0x0000_0002_0000_0000;

pub fn log_boot_summary(summary: &BootSummary) {
    if !summary.magic_valid {
        trace_warn!("[BOOT] invalid multiboot info detected");
        return;
    }
    if let Some(cmd) = summary.command_line {
        if !cmd.is_empty() {
            trace_info!("[BOOT] cmdline: {}", cmd);
        }
    }
    trace_info!(
        "[BOOT] detected {} KiB usable memory across {} regions",
        summary.usable_memory_bytes / 1024,
        summary.usable_regions().len()
    );
}

pub fn init(summary: &BootSummary) {
    mem::init(summary);
    let frames = mem::remaining_frames();
    trace_info!("[MEM] initialized frame pool ({} frames available)", frames);
    if frames == 0 {
        trace_warn!("[MEM] skipping scratch page mapping (no free frames)");
        return;
    }
    setup_scratch_page();
}

fn setup_scratch_page() {
    if mem::remaining_frames() == 0 {
        trace_warn!(
            "[MEM] skip scratch page setup (no free frames available for paging structures)"
        );
        return;
    }
    let flags = PageTableFlags::WRITABLE | PageTableFlags::NO_EXECUTE;
    match mem::map_page(SCRATCH_VIRT_ADDR, flags) {
        Ok(frame) => {
            unsafe {
                ptr::write_bytes(SCRATCH_VIRT_ADDR as *mut u8, 0, 4096);
            }
            trace_info!(
                "[MEM] scratch page mapped {:#x} -> {:#x}",
                SCRATCH_VIRT_ADDR,
                frame.start_address().as_u64()
            );
        }
        Err(VmError::AlreadyMapped) => {
            trace_warn!("[MEM] scratch page {:#x} already mapped", SCRATCH_VIRT_ADDR)
        }
        Err(err) => trace_warn!(
            "[MEM] unable to map scratch page {:#x}: {:?}",
            SCRATCH_VIRT_ADDR,
            err
        ),
    }
}
