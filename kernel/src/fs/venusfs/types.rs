use alloc::string::String;

use crate::fs::block_device::{BlockDevice, BlockError};

use core::str;

use super::{directory::DirectoryTable, DIR_SECTORS, DIR_START_LBA, NAME_LEN};

pub(crate) struct FsVolumeContext {
    pub prefix: &'static str,
    pub device: &'static dyn BlockDevice,
    pub directory: DirectoryTable,
    pub superblock: Superblock,
    pub is_valid_format: bool,
    pub block_size: usize,
}

impl FsVolumeContext {
    pub(crate) fn new(prefix: &'static str, device: &'static dyn BlockDevice) -> Self {
        let block_size = device.block_size();
        Self {
            prefix,
            device,
            directory: DirectoryTable::new(block_size),
            superblock: Superblock::empty(),
            is_valid_format: false,
            block_size,
        }
    }
}

impl Clone for FsVolumeContext {
    fn clone(&self) -> Self {
        Self {
            prefix: self.prefix,
            device: self.device,
            directory: self.directory.clone(),
            superblock: self.superblock,
            is_valid_format: self.is_valid_format,
            block_size: self.block_size,
        }
    }
}
pub struct ResolvedPath {
    pub mounted: FsVolumeContext,
    pub mounted_index: usize,
    #[allow(dead_code)] // kept for debugging
    pub prefix: &'static str,
    pub relative_path: String,
}

#[derive(Clone, Copy)]
pub(crate) struct Superblock {
    pub(crate) next_free_lba: u32,
}

impl Superblock {
    pub(super) const fn empty() -> Self {
        Self {
            next_free_lba: DIR_START_LBA as u32 + DIR_SECTORS as u32,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct DirEntry {
    pub name: [u8; NAME_LEN],
    pub start_lba: u32,
    pub sectors: u32,
    pub length: u32,
    pub flags: u32,
}

impl DirEntry {
    pub(super) const fn empty() -> Self {
        Self {
            name: [0; NAME_LEN],
            start_lba: 0,
            sectors: 0,
            length: 0,
            flags: 0,
        }
    }

    pub(super) fn is_used(&self) -> bool {
        self.flags & 1 != 0 && self.sectors > 0
    }

    pub(super) fn set_name(&mut self, name: &str) {
        self.name.fill(0);
        let bytes = name.as_bytes();
        let len = bytes.len().min(NAME_LEN);
        self.name[..len].copy_from_slice(&bytes[..len]);
    }

    pub(super) fn name_str(&self) -> Option<&str> {
        let end = self.name.iter().position(|&b| b == 0).unwrap_or(NAME_LEN);
        str::from_utf8(&self.name[..end]).ok()
    }
}

#[derive(Debug)]
pub enum FsError {
    #[allow(dead_code)] // kept for debugging
    Block(BlockError),
    NameTooLong,
    NotFound,
    DirectoryFull,
    #[allow(dead_code)] // error variant kept for completeness
    NotInitialized,
    UnsupportedBlockSize,
    NoBlockDevice,
    InvalidPath,
    InvalidFileSystem,
    AlreadyExists,
    DiskFull,
}

impl From<BlockError> for FsError {
    fn from(value: BlockError) -> Self {
        FsError::Block(value)
    }
}
