//! Reading and writing part of a file, sector by sector.
//!
//! `read_file` and `write_file` (in `mod.rs`) move a whole file at once, which is simple but
//! costly: adding one byte to a 1 MiB file would write the whole MiB again. The functions here
//! touch only the sectors that hold the bytes asked for. Writing part of a sector has to read
//! it first, change the bytes in it and write it back, because a disk only reads and writes
//! whole sectors.
//!
//! A file is still one run of consecutive sectors. When it grows past its run, it takes the
//! free sectors right after the run if there are enough; otherwise the whole run is copied to a
//! free place, one sector at a time. It then gets twice the room it needs, so a file that grows
//! by small writes (a log, say) moves only now and then. A file's `sectors` count is the room
//! it has, `length` how much of it is used.

use alloc::{string::String, vec, vec::Vec};

use super::{
    allocate, flush_superblock, normalize_path, read_block, strip_prefix, write_block, DirEntry,
    FsError, FsVolumeContext, MOUNTED_DEVICES,
};

/// The mount a path is on (its index in `MOUNTED_DEVICES`) and the name stored on that disk.
pub(super) fn locate(path: &str) -> Result<(usize, String), FsError> {
    let (normalized, is_absolute) = normalize_path(path);
    let mounts = MOUNTED_DEVICES.read();
    let (index, mounted) = mounts
        .iter()
        .enumerate()
        .filter(|(_, m)| normalized.starts_with(m.prefix))
        .max_by_key(|(_, m)| m.prefix.len())
        .ok_or(FsError::NotFound)?;
    if !mounted.is_valid_format {
        return Err(FsError::InvalidFileSystem);
    }
    let name = if is_absolute {
        strip_prefix(path, mounted.prefix)
    } else {
        path
    };
    if name.is_empty() {
        return Err(FsError::InvalidPath);
    }
    Ok((index, String::from(name)))
}

/// The length of a file in bytes, from the directory table alone.
pub fn file_size(path: &str) -> Result<u32, FsError> {
    let (index, name) = locate(path)?;
    let mounts = MOUNTED_DEVICES.read();
    let mounted = mounts.get(index).ok_or(FsError::NoBlockDevice)?;
    Ok(mounted.directory.find_entry(&name)?.length)
}

/// Read up to `out.len()` bytes from `offset`; returns how many (0 at the end of the file).
pub fn read_at(path: &str, offset: u64, out: &mut [u8]) -> Result<usize, FsError> {
    let (index, name) = locate(path)?;
    let mounts = MOUNTED_DEVICES.read();
    let mounted = mounts.get(index).ok_or(FsError::NoBlockDevice)?;
    let entry = mounted.directory.find_entry(&name)?;
    let length = entry.length as u64;
    if offset >= length {
        return Ok(0);
    }
    let n = out.len().min((length - offset) as usize);
    let block_size = mounted.block_size;
    let mut sector = vec![0u8; block_size];
    let mut done = 0;
    while done < n {
        let pos = offset as usize + done;
        let within = pos % block_size;
        let take = (block_size - within).min(n - done);
        read_block(
            mounted.device,
            entry.start_lba + (pos / block_size) as u32,
            &mut sector,
        )?;
        out[done..done + take].copy_from_slice(&sector[within..within + take]);
        done += take;
    }
    Ok(n)
}

/// Write `data` at `offset`. The file grows if the data goes past its end; a gap between the
/// old end and `offset` reads as zeros.
pub fn write_at(path: &str, offset: u64, data: &[u8]) -> Result<(), FsError> {
    let (index, name) = locate(path)?;
    if data.is_empty() {
        return Ok(());
    }
    let mut mounts = MOUNTED_DEVICES.write();
    let mounted = mounts.get_mut(index).ok_or(FsError::NoBlockDevice)?;
    let idx = mounted
        .directory
        .find_entry_index(&name)
        .ok_or(FsError::NotFound)?;
    let old = mounted.directory.entries()[idx];
    let end = offset
        .checked_add(data.len() as u64)
        .filter(|end| *end <= u32::MAX as u64)
        .ok_or(FsError::DiskFull)?;
    if end > old.length as u64 {
        make_room(mounted, idx, end)?;
    }
    let entry = mounted.directory.entries()[idx];
    if offset > old.length as u64 {
        fill_zeros(mounted, &entry, old.length as u64, offset)?;
    }
    write_range(mounted, &entry, offset, data)?;
    if end > old.length as u64 {
        mounted.directory.entries_mut()[idx].length = end as u32;
    }
    save_entry(mounted, idx, &old)
}

/// Make a file `length` bytes long: cut it, or add zeros at the end. Cutting gives the sectors
/// after the new end back to the free space.
pub fn set_length(path: &str, length: u64) -> Result<(), FsError> {
    let (index, name) = locate(path)?;
    let mut mounts = MOUNTED_DEVICES.write();
    let mounted = mounts.get_mut(index).ok_or(FsError::NoBlockDevice)?;
    let idx = mounted
        .directory
        .find_entry_index(&name)
        .ok_or(FsError::NotFound)?;
    let old = mounted.directory.entries()[idx];
    if length > u32::MAX as u64 {
        return Err(FsError::DiskFull);
    }
    if length > old.length as u64 {
        make_room(mounted, idx, length)?;
        let entry = mounted.directory.entries()[idx];
        fill_zeros(mounted, &entry, old.length as u64, length)?;
    } else {
        // At least one sector, as every file has (a used entry has sectors > 0).
        let sectors = sectors_for(mounted, length).max(1);
        let entry = &mut mounted.directory.entries_mut()[idx];
        entry.sectors = entry.sectors.min(sectors);
    }
    mounted.directory.entries_mut()[idx].length = length as u32;
    save_entry(mounted, idx, &old)
}

/// Make sure file `idx` has room for `length` bytes.
fn make_room(mounted: &mut FsVolumeContext, idx: usize, length: u64) -> Result<(), FsError> {
    let entry = mounted.directory.entries()[idx];
    let needed = sectors_for(mounted, length);
    if needed <= entry.sectors {
        return Ok(());
    }
    let wanted = needed.max(entry.sectors.saturating_mul(2));

    // The free sectors right after the run: up to the next file, or the end of the disk.
    let run_end = entry.start_lba + entry.sectors;
    let next_start = mounted
        .directory
        .entries()
        .iter()
        .enumerate()
        .filter(|(i, e)| *i != idx && e.is_used() && e.start_lba >= run_end)
        .map(|(_, e)| e.start_lba)
        .min();
    let disk_end = match mounted.device.block_count() {
        0 => u32::MAX, // size unknown
        count => count,
    };
    let free_after = next_start.unwrap_or(disk_end).saturating_sub(run_end);
    for size in [wanted, needed] {
        if size - entry.sectors <= free_after {
            mounted.directory.entries_mut()[idx].sectors = size;
            return Ok(());
        }
    }

    // Move the run somewhere with room. The old run stays reserved while it is copied, so the
    // new place cannot overlap it.
    let (start, size) = match allocate(mounted, wanted, None) {
        Ok(start) => (start, wanted),
        Err(_) => (allocate(mounted, needed, None)?, needed),
    };
    let mut sector = vec![0u8; mounted.block_size];
    let used = sectors_for(mounted, entry.length as u64).min(entry.sectors);
    for i in 0..used {
        read_block(mounted.device, entry.start_lba + i, &mut sector)?;
        write_block(mounted.device, start + i, &sector)?;
    }
    let moved = &mut mounted.directory.entries_mut()[idx];
    moved.start_lba = start;
    moved.sectors = size;
    Ok(())
}

/// Write `data` into the file's run at byte `offset`, sector by sector.
fn write_range(
    mounted: &FsVolumeContext,
    entry: &DirEntry,
    offset: u64,
    data: &[u8],
) -> Result<(), FsError> {
    let block_size = mounted.block_size;
    let mut sector = vec![0u8; block_size];
    let mut done = 0;
    while done < data.len() {
        let pos = offset as usize + done;
        let lba = entry.start_lba + (pos / block_size) as u32;
        let within = pos % block_size;
        let take = (block_size - within).min(data.len() - done);
        if take < block_size {
            // Only part of the sector changes: keep the rest of it.
            read_block(mounted.device, lba, &mut sector)?;
        }
        sector[within..within + take].copy_from_slice(&data[done..done + take]);
        write_block(mounted.device, lba, &sector)?;
        done += take;
    }
    Ok(())
}

/// Write zeros over bytes `from..to` of the file.
fn fill_zeros(
    mounted: &FsVolumeContext,
    entry: &DirEntry,
    from: u64,
    to: u64,
) -> Result<(), FsError> {
    const CHUNK: u64 = 4096;
    let zeros: Vec<u8> = vec![0u8; CHUNK as usize];
    let mut pos = from;
    while pos < to {
        let take = (to - pos).min(CHUNK);
        write_range(mounted, entry, pos, &zeros[..take as usize])?;
        pos += take;
    }
    Ok(())
}

/// Save entry `idx` if it changed: its directory sector, and the superblock if the file now
/// reaches further into the disk than any before.
fn save_entry(mounted: &mut FsVolumeContext, idx: usize, old: &DirEntry) -> Result<(), FsError> {
    let entry = mounted.directory.entries()[idx];
    if (entry.start_lba, entry.sectors, entry.length) == (old.start_lba, old.sectors, old.length) {
        return Ok(());
    }
    mounted.directory.flush_entry(mounted.device, idx)?;
    let end = entry.start_lba + entry.sectors;
    if end > mounted.superblock.next_free_lba {
        mounted.superblock.next_free_lba = end;
        flush_superblock(mounted)?;
    }
    Ok(())
}

fn sectors_for(mounted: &FsVolumeContext, length: u64) -> u32 {
    length.div_ceil(mounted.block_size as u64) as u32
}
