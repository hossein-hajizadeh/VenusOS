//! Read-only ISO9660 filesystem on the CD drive, with Rock Ridge names.
//!
//! Layout in short:
//! - sector 16 holds the Primary Volume Descriptor ("CD001"); its root directory record is at
//!   byte 156;
//! - a directory is a file made of variable-length records; a record never crosses a sector
//!   boundary, and a zero length byte means "continue in the next sector";
//! - plain ISO9660 names are upper case with a ";1" version suffix. Rock Ridge adds an "NM"
//!   entry in the record's system use area that holds the original name.

use alloc::{string::String, vec, vec::Vec};

use crate::drivers::disk::atapi::{self, CD_SECTOR_SIZE};

const PVD_LBA: u32 = 16;
const ROOT_RECORD_OFFSET: usize = 156;
const FLAG_DIRECTORY: u8 = 0x02;
/// Largest file `read_file` accepts, so a corrupt length cannot exhaust the heap.
const MAX_FILE_SIZE: u32 = 16 * 1024 * 1024;

#[derive(Debug)]
pub enum IsoError {
    NoDrive,
    ReadFailed,
    NotIso9660,
    NotFound,
    NotADirectory,
    IsADirectory,
    TooLarge,
}

#[derive(Clone)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u32,
    lba: u32,
}

/// List a directory on CD drive `drive`, e.g. `/` or `/apps`.
pub fn list_dir(drive: usize, path: &str) -> Result<Vec<DirEntry>, IsoError> {
    let dir = lookup(drive, path)?;
    if !dir.is_dir {
        return Err(IsoError::NotADirectory);
    }
    read_dir(drive, &dir)
}

/// Read a whole file into memory.
pub fn read_file(drive: usize, path: &str) -> Result<Vec<u8>, IsoError> {
    let file = lookup(drive, path)?;
    if file.is_dir {
        return Err(IsoError::IsADirectory);
    }
    if file.size > MAX_FILE_SIZE {
        return Err(IsoError::TooLarge);
    }
    let mut data = Vec::with_capacity(file.size as usize);
    let mut sector = vec![0u8; CD_SECTOR_SIZE];
    let mut lba = file.lba;
    while data.len() < file.size as usize {
        read_sector(drive, lba, &mut sector)?;
        let take = (file.size as usize - data.len()).min(CD_SECTOR_SIZE);
        data.extend_from_slice(&sector[..take]);
        lba += 1;
    }
    Ok(data)
}

/// Find a file once, for reading parts of it later with [`read_at`]: its first sector and its
/// length. A file on a CD is one run of consecutive sectors.
pub fn locate_file(drive: usize, path: &str) -> Result<(u32, u32), IsoError> {
    let file = lookup(drive, path)?;
    if file.is_dir {
        return Err(IsoError::IsADirectory);
    }
    Ok((file.lba, file.size))
}

/// Read up to `out.len()` bytes from `offset` of the file that starts at sector `lba` and is
/// `size` bytes long; returns how many (0 at the end). Only the sectors needed are read.
pub fn read_at(
    drive: usize,
    lba: u32,
    size: u32,
    offset: u64,
    out: &mut [u8],
) -> Result<usize, IsoError> {
    if offset >= size as u64 {
        return Ok(0);
    }
    let n = out.len().min((size as u64 - offset) as usize);
    let mut sector = vec![0u8; CD_SECTOR_SIZE];
    let mut done = 0;
    while done < n {
        let pos = offset as usize + done;
        let within = pos % CD_SECTOR_SIZE;
        let take = (CD_SECTOR_SIZE - within).min(n - done);
        read_sector(drive, lba + (pos / CD_SECTOR_SIZE) as u32, &mut sector)?;
        out[done..done + take].copy_from_slice(&sector[within..within + take]);
        done += take;
    }
    Ok(n)
}

/// Walk the path from the root directory. Names are compared without case, because a CD
/// without Rock Ridge only has upper-case names.
fn lookup(drive: usize, path: &str) -> Result<DirEntry, IsoError> {
    let mut current = root(drive)?;
    for part in path.split('/').filter(|p| !p.is_empty()) {
        if !current.is_dir {
            return Err(IsoError::NotADirectory);
        }
        current = read_dir(drive, &current)?
            .into_iter()
            .find(|entry| entry.name.eq_ignore_ascii_case(part))
            .ok_or(IsoError::NotFound)?;
    }
    Ok(current)
}

fn root(drive: usize) -> Result<DirEntry, IsoError> {
    let mut sector = vec![0u8; CD_SECTOR_SIZE];
    read_sector(drive, PVD_LBA, &mut sector)?;
    if sector[0] != 1 || &sector[1..6] != b"CD001" {
        return Err(IsoError::NotIso9660);
    }
    let record = &sector[ROOT_RECORD_OFFSET..ROOT_RECORD_OFFSET + 34];
    Ok(DirEntry {
        name: String::from("/"),
        is_dir: true,
        size: u32_le(record, 10),
        lba: u32_le(record, 2),
    })
}

fn read_dir(drive: usize, dir: &DirEntry) -> Result<Vec<DirEntry>, IsoError> {
    let mut entries = Vec::new();
    let mut sector = vec![0u8; CD_SECTOR_SIZE];
    let sectors = (dir.size as usize).div_ceil(CD_SECTOR_SIZE) as u32;
    for i in 0..sectors {
        read_sector(drive, dir.lba + i, &mut sector)?;
        let mut pos = 0;
        while pos < CD_SECTOR_SIZE {
            let len = sector[pos] as usize;
            if len == 0 || pos + len > CD_SECTOR_SIZE {
                break; // rest of this sector is padding
            }
            if let Some(entry) = parse_record(&sector[pos..pos + len]) {
                entries.push(entry);
            }
            pos += len;
        }
    }
    Ok(entries)
}

fn parse_record(record: &[u8]) -> Option<DirEntry> {
    if record.len() < 34 {
        return None;
    }
    let name_len = record[32] as usize;
    let raw_name = record.get(33..33 + name_len)?;
    // "\0" and "\1" are the "." and ".." entries.
    if name_len == 1 && raw_name[0] <= 1 {
        return None;
    }
    let is_dir = record[25] & FLAG_DIRECTORY != 0;

    // The system use area starts after the name, padded to an even offset.
    let su_start = 33 + name_len + (name_len + 1) % 2;
    let name = record
        .get(su_start..)
        .and_then(rock_ridge_name)
        .unwrap_or_else(|| plain_name(raw_name, is_dir));

    Some(DirEntry {
        name,
        is_dir,
        size: u32_le(record, 10),
        lba: u32_le(record, 2),
    })
}

/// "HELLO.ELF;1" -> "hello.elf".
fn plain_name(raw: &[u8], is_dir: bool) -> String {
    let mut name = String::from_utf8_lossy(raw).to_ascii_lowercase();
    if !is_dir {
        if let Some(pos) = name.find(';') {
            name.truncate(pos);
        }
        if name.ends_with('.') {
            name.pop();
        }
    }
    name
}

/// Find the Rock Ridge "NM" entry: 'N' 'M' length version flags name...
fn rock_ridge_name(mut area: &[u8]) -> Option<String> {
    while area.len() >= 4 {
        let len = area[2] as usize;
        if len < 4 || len > area.len() {
            return None;
        }
        if &area[..2] == b"NM" && len > 5 {
            return Some(String::from_utf8_lossy(&area[5..len]).into_owned());
        }
        area = &area[len..];
    }
    None
}

fn read_sector(drive: usize, lba: u32, buffer: &mut [u8]) -> Result<(), IsoError> {
    if drive >= atapi::drive_count() {
        return Err(IsoError::NoDrive);
    }
    atapi::read_sector(drive, lba, buffer).map_err(|_| IsoError::ReadFailed)
}

fn u32_le(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}
