//! Block device drivers on the legacy IDE controller (PIO, polling):
//! `ata` for hard disks and `atapi` for CD/DVD drives.

mod ata;
pub mod atapi;

pub use ata::{
    init, is_ready, read_sector, self_test, total_sectors, write_sector, DiskError, SECTOR_SIZE,
};
