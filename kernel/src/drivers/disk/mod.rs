//! Block device support entry point.
//! Currently only ATA (legacy PIO) is implemented, but the module layout
//! makes it easy to plug in more controllers later.

mod ata;

pub use ata::{init, is_ready, read_sector, self_test, write_sector, DiskError, SECTOR_SIZE};
