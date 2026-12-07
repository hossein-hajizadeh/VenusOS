pub mod disk;

#[derive(Debug, Clone, Copy)]
pub enum BlockError {
    #[allow(dead_code)] // error variant kept for completeness
    NotReady,
    Io,
    BufferTooSmall,
}

pub trait BlockDevice: Send + Sync {
    fn init(&self) -> Result<(), BlockError> {
        Ok(())
    }
    fn block_size(&self) -> usize;
    /// Number of blocks on the device.
    fn block_count(&self) -> u32;
    fn read_block(&self, lba: u32, buffer: &mut [u8]) -> Result<(), BlockError>;
    fn write_block(&self, lba: u32, buffer: &[u8]) -> Result<(), BlockError>;
}
