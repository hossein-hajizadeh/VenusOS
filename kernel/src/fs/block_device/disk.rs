use crate::drivers::disk;

use super::{BlockDevice, BlockError};

pub struct DiskBlockDevice;

pub static DEVICE: DiskBlockDevice = DiskBlockDevice;

impl BlockDevice for DiskBlockDevice {
    fn init(&self) -> Result<(), BlockError> {
        if !disk::is_ready() {
            disk::init();
        }
        Ok(())
    }

    fn block_size(&self) -> usize {
        disk::SECTOR_SIZE
    }

    fn block_count(&self) -> u32 {
        disk::total_sectors()
    }

    fn read_block(&self, lba: u32, buffer: &mut [u8]) -> Result<(), BlockError> {
        if buffer.len() < disk::SECTOR_SIZE {
            return Err(BlockError::BufferTooSmall);
        }
        disk::read_sector(lba, buffer).map_err(BlockError::from)
    }

    fn write_block(&self, lba: u32, buffer: &[u8]) -> Result<(), BlockError> {
        if buffer.len() < disk::SECTOR_SIZE {
            return Err(BlockError::BufferTooSmall);
        }
        disk::write_sector(lba, buffer).map_err(BlockError::from)
    }
}

pub fn device() -> &'static dyn BlockDevice {
    &DEVICE
}

impl From<disk::DiskError> for BlockError {
    fn from(_: disk::DiskError) -> Self {
        BlockError::Io
    }
}
