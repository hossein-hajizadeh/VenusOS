use crate::fs::block_device::BlockDevice;

use super::{
    DirEntry, FsError, BLOCK_SIZE, DIRECTORY_ENTRIES, DIR_BUFFER_LEN, DIR_SECTORS, DIR_START_LBA,
    ENTRY_SIZE, NAME_LEN,
};

pub(super) struct DirectoryTable {
    entries: [DirEntry; DIRECTORY_ENTRIES],
    is_loaded: bool,
}

impl DirectoryTable {
    pub(super) const fn empty() -> Self {
        Self {
            entries: [DirEntry::empty(); DIRECTORY_ENTRIES],
            is_loaded: false,
        }
    }

    pub(super) fn entries(&self) -> &[DirEntry; DIRECTORY_ENTRIES] {
        &self.entries
    }

    pub(super) fn entries_mut(&mut self) -> &mut [DirEntry; DIRECTORY_ENTRIES] {
        &mut self.entries
    }

    pub(super) fn reset(&mut self) {
        self.entries = [DirEntry::empty(); DIRECTORY_ENTRIES];
        self.is_loaded = true;
    }

    pub(super) fn load_if_needed(&mut self, device: &dyn BlockDevice) -> Result<(), FsError> {
        if self.is_loaded {
            return Ok(());
        }
        let mut buffer = [0u8; DIR_BUFFER_LEN];
        for i in 0..DIR_SECTORS {
            let mut sector = [0u8; BLOCK_SIZE];
            device
                .read_block(DIR_START_LBA + i as u32, &mut sector)
                .map_err(FsError::from)?;
            let start = i * BLOCK_SIZE;
            buffer[start..start + BLOCK_SIZE].copy_from_slice(&sector);
        }

        for (idx, entry) in self.entries_mut().iter_mut().enumerate() {
            let base = idx * ENTRY_SIZE;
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
        let mut buffer = [0u8; DIR_BUFFER_LEN];
        for (idx, entry) in self.entries().iter().enumerate() {
            let base = idx * ENTRY_SIZE;
            buffer[base..base + NAME_LEN].copy_from_slice(&entry.name);
            buffer[base + NAME_LEN..base + NAME_LEN + 4]
                .copy_from_slice(&entry.start_lba.to_le_bytes());
            buffer[base + NAME_LEN + 4..base + NAME_LEN + 8]
                .copy_from_slice(&entry.sectors.to_le_bytes());
            buffer[base + NAME_LEN + 8..base + NAME_LEN + 12]
                .copy_from_slice(&entry.length.to_le_bytes());
            buffer[base + NAME_LEN + 12..base + NAME_LEN + 16]
                .copy_from_slice(&entry.flags.to_le_bytes());
        }

        for i in 0..DIR_SECTORS {
            let start = i * BLOCK_SIZE;
            let sector = &buffer[start..start + BLOCK_SIZE];
            device
                .write_block(DIR_START_LBA + i as u32, sector)
                .map_err(FsError::from)?;
        }
        Ok(())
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
            entries: self.entries,
            is_loaded: self.is_loaded,
        }
    }
}
