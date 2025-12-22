use alloc::vec;
use core::convert::TryInto;

use crate::trace_info;

use super::types::{FsError, FsVolumeContext, Superblock};
use super::{DIR_SECTORS, DIR_START_LBA, SIGNATURE, SUPERBLOCK_LBA, VERSION};

pub(super) fn load_superblock(mounted: &mut FsVolumeContext) -> Result<(), FsError> {
    if mounted.block_size == 0 || mounted.block_size % super::ENTRY_SIZE != 0 {
        return Err(FsError::UnsupportedBlockSize);
    }
    let mut sector = vec![0u8; mounted.block_size];
    super::read_block(mounted.device, SUPERBLOCK_LBA, &mut sector)?;
    if &sector[..SIGNATURE.len()] != SIGNATURE {
        return Err(FsError::NotFound);
    }
    let version = u32::from_le_bytes(sector[8..12].try_into().unwrap());
    if version != VERSION {
        return Err(FsError::NotFound);
    }
    let next_free = u32::from_le_bytes(sector[20..24].try_into().unwrap());
    mounted.superblock.next_free_lba = next_free.max(DIR_START_LBA + DIR_SECTORS as u32);
    Ok(())
}

pub(super) fn write_superblock_with_signature(mounted: &FsVolumeContext) -> Result<(), FsError> {
    if mounted.block_size == 0 || mounted.block_size % super::ENTRY_SIZE != 0 {
        return Err(FsError::UnsupportedBlockSize);
    }
    let mut sector = vec![0u8; mounted.block_size];
    sector[..SIGNATURE.len()].copy_from_slice(SIGNATURE);
    sector[8..12].copy_from_slice(&VERSION.to_le_bytes());
    sector[12..16].copy_from_slice(&(DIR_START_LBA as u32).to_le_bytes());
    sector[16..20].copy_from_slice(&(DIR_SECTORS as u32).to_le_bytes());
    let next = mounted.superblock.next_free_lba;
    sector[20..24].copy_from_slice(&next.to_le_bytes());
    super::write_block(mounted.device, SUPERBLOCK_LBA, &sector)?;
    Ok(())
}

pub(super) fn flush_superblock(mounted: &FsVolumeContext) -> Result<(), FsError> {
    write_superblock_with_signature(mounted)
}

pub(super) fn format_mounted_device(mounted: &mut FsVolumeContext) -> Result<(), FsError> {
    trace_info!("[FS] formatting device {}...", mounted.prefix);
    if mounted.block_size == 0 || mounted.block_size % super::ENTRY_SIZE != 0 {
        return Err(FsError::UnsupportedBlockSize);
    }
    mounted.superblock = Superblock::empty();
    mounted.is_valid_format = true;
    mounted.directory.reset();
    let mut zero = vec![0u8; mounted.block_size];
    super::write_block(mounted.device, SUPERBLOCK_LBA, &zero)?;
    for i in 0..DIR_SECTORS {
        super::write_block(mounted.device, DIR_START_LBA + i as u32, &zero)?;
    }
    write_superblock_with_signature(mounted)?;
    mounted.directory.flush(mounted.device)?;
    trace_info!("[FS] formatting device {} Done", mounted.prefix);

    Ok(())
}
