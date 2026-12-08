//! Block device drivers on the legacy IDE controller (PIO, polling):
//! `ata` for hard disks and `atapi` for CD/DVD drives.

use core::arch::asm;

mod ata;
pub mod atapi;

pub use ata::{
    init, is_ready, read_sector, self_test, total_sectors, write_sector, DiskError, SECTOR_SIZE,
};

/// Read `buffer.len() / 2` 16-bit words from the data port `port` into `buffer`, with one
/// `rep insw` instruction. A loop of single `in` instructions does the same, but in a virtual
/// machine each `in` is a separate exit to the hypervisor, which makes reading a large file
/// from a CD take seconds in VMware; a string instruction is handled in one go.
///
/// # Safety
/// `port` must be the data port of a drive that has `buffer.len()` bytes ready (DRQ set).
unsafe fn read_words(port: u16, buffer: &mut [u8]) {
    asm!(
        "rep insw",
        in("dx") port,
        inout("rdi") buffer.as_mut_ptr() => _,
        inout("rcx") buffer.len() / 2 => _,
        options(nostack, preserves_flags)
    );
}

/// Write `buffer.len() / 2` 16-bit words from `buffer` to the data port, with `rep outsw`.
///
/// # Safety
/// `port` must be the data port of a drive waiting for `buffer.len()` bytes (DRQ set).
unsafe fn write_words(port: u16, buffer: &[u8]) {
    asm!(
        "rep outsw",
        in("dx") port,
        inout("rsi") buffer.as_ptr() => _,
        inout("rcx") buffer.len() / 2 => _,
        options(nostack, preserves_flags, readonly)
    );
}
