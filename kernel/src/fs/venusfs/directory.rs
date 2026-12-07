use alloc::vec;
use alloc::vec::Vec;

use crate::fs::block_device::BlockDevice;

use super::{DirEntry, FsError, DIR_SECTORS, DIR_START_LBA, ENTRY_SIZE, NAME_LEN};

pub(crate) struct DirectoryTable {
    entries: Vec<DirEntry>,
    block_size: usize,
    is_loaded: bool,
}

impl DirectoryTable {
    pub(super) fn new(block_size: usize) -> Self {
        let entry_count = entry_count(block_size);
        Self {
            entries: vec![DirEntry::empty(); entry_count],
            block_size,
            is_loaded: false,
        }
    }

    pub(super) fn entries(&self) -> &[DirEntry] {
        &self.entries
    }

    pub(super) fn entries_mut(&mut self) -> &mut [DirEntry] {
        &mut self.entries
    }

    pub(super) fn reset(&mut self) {
        let entry_count = entry_count(self.block_size);
        self.entries = vec![DirEntry::empty(); entry_count];
        self.is_loaded = true;
    }

    pub(super) fn load_if_needed(&mut self, device: &dyn BlockDevice) -> Result<(), FsError> {
        if self.is_loaded {
            return Ok(());
        }
        if self.block_size == 0 || self.block_size % ENTRY_SIZE != 0 {
            return Err(FsError::UnsupportedBlockSize);
        }
        let dir_buffer_len = DIR_SECTORS * self.block_size;
        let mut buffer = vec![0u8; dir_buffer_len];
        for i in 0..DIR_SECTORS {
            let mut sector = vec![0u8; self.block_size];
            device
                .read_block(DIR_START_LBA + i as u32, &mut sector)
                .map_err(FsError::from)?;
            let start = i * self.block_size;
            buffer[start..start + self.block_size].copy_from_slice(&sector);
        }

        for (idx, entry) in self.entries_mut().iter_mut().enumerate() {
            let base = idx * ENTRY_SIZE;
            if base + ENTRY_SIZE > buffer.len() {
                break;
            }
            let slice = &buffer[base..base + ENTRY_SIZE];
            entry.name.copy_from_slice(&slice[..NAME_LEN]);
            entry.start_lba = u32::from_le_bytes(slice[NAME_LEN..NAME_LEN + 4].try_into().unwrap());
            entry.sectors =
                u32::from_le_bytes(slice[NAME_LEN + 4..NAME_LEN + 8].try_into().unwrap());
            entry.length =
                u32::from_le_bytes(slice[NAME_LEN + 8..NAME_LEN + 12].try_into().unwrap());
            entry.flags =
                u32::from_le_bytes(slice[NAME_LEN + 12..NAME_LEN + 16].try_into().unwrap());
        }
        self.is_loaded = true;
        Ok(())
    }

    pub(super) fn flush(&self, device: &dyn BlockDevice) -> Result<(), FsError> {
        for i in 0..DIR_SECTORS {
            self.flush_sector(device, i)?;
        }
        Ok(())
    }

    /// Write back only the sector that holds entry `idx`: one sector instead of the whole
    /// table, when a single file changed.
    pub(super) fn flush_entry(&self, device: &dyn BlockDevice, idx: usize) -> Result<(), FsError> {
        self.flush_sector(device, idx * ENTRY_SIZE / self.block_size.max(1))
    }

    fn flush_sector(&self, device: &dyn BlockDevice, sector_index: usize) -> Result<(), FsError> {
        if self.block_size == 0 || self.block_size % ENTRY_SIZE != 0 {
            return Err(FsError::UnsupportedBlockSize);
        }
        let per_sector = self.block_size / ENTRY_SIZE;
        let mut sector = vec![0u8; self.block_size];
        let first = sector_index * per_sector;
        for (i, entry) in self.entries.iter().skip(first).take(per_sector).enumerate() {
            let base = i * ENTRY_SIZE;
            sector[base..base + NAME_LEN].copy_from_slice(&entry.name);
            sector[base + NAME_LEN..base + NAME_LEN + 4]
                .copy_from_slice(&entry.start_lba.to_le_bytes());
            sector[base + NAME_LEN + 4..base + NAME_LEN + 8]
                .copy_from_slice(&entry.sectors.to_le_bytes());
            sector[base + NAME_LEN + 8..base + NAME_LEN + 12]
                .copy_from_slice(&entry.length.to_le_bytes());
            sector[base + NAME_LEN + 12..base + NAME_LEN + 16]
                .copy_from_slice(&entry.flags.to_le_bytes());
        }
        device
            .write_block(DIR_START_LBA + sector_index as u32, &sector)
            .map_err(FsError::from)
    }

    pub(super) fn find_entry(&self, name: &str) -> Result<DirEntry, FsError> {
        self.find_entry_index(name)
            .map(|idx| self.entries()[idx])
            .ok_or(FsError::NotFound)
    }

    pub(super) fn find_entry_index(&self, name: &str) -> Option<usize> {
        self.entries.iter().position(|entry| {
            entry.is_used() && entry.name_str().map(|n| n == name).unwrap_or(false)
        })
    }

    pub(super) fn find_free_entry(&self) -> Option<usize> {
        self.entries.iter().position(|entry| !entry.is_used())
    }
}

impl Clone for DirectoryTable {
    fn clone(&self) -> Self {
        Self {
            entries: self.entries.clone(),
            block_size: self.block_size,
            is_loaded: self.is_loaded,
        }
    }
}

fn entry_count(block_size: usize) -> usize {
    if block_size == 0 {
        0
    } else {
        (DIR_SECTORS * block_size) / ENTRY_SIZE
    }
}
