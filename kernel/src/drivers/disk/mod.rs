//! Block device drivers on the legacy IDE controller (PIO, polling):
//! `ata` for hard disks and `atapi` for CD/DVD drives.

use core::arch::asm;

use spin::{Mutex, MutexGuard};

use crate::kernel_core::scheduler;

mod ata;
pub mod atapi;

pub use ata::{
    init, is_ready, read_sector, self_test, total_sectors, write_sector, DiskError, SECTOR_SIZE,
};

/// One command at a time on each IDE channel (0, the primary, has the disk; 1, the secondary,
/// the CDs). Programs run side by side, and a pipe starts several at once: if one reads a CD
/// while another loads a program from the other CD on the same channel, the two commands mix
/// and each gets the other's data.
static CHANNEL_LOCKS: [Mutex<()>; 2] = [const { Mutex::new(()) }; 2];

/// Hold IDE channel `channel` until the guard is dropped. A task that finds it in use lets
/// the others run meanwhile instead of spinning.
fn lock_channel(channel: usize) -> MutexGuard<'static, ()> {
    loop {
        if let Some(guard) = CHANNEL_LOCKS[channel].try_lock() {
            return guard;
        }
        scheduler::yield_now();
    }
}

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
