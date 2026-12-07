//! Filesystems and one path namespace over them:
//! `/cdrom0/...`, `/cdrom1/...` are the CD drives (ISO9660, read-only), `/cdrom/...` is short
//! for `/cdrom0/...`, and every other path is the disk (VenusFS).

use alloc::{format, string::String, vec::Vec};

use crate::drivers::disk::atapi;

pub mod block_device;
pub mod iso9660;
pub mod mount;
pub mod venusfs;

pub const CDROM_PREFIX: &str = "/cdrom";

#[derive(Debug)]
pub enum Error {
    Disk(venusfs::FsError),
    Cdrom(iso9660::IsoError),
    /// The CD cannot be written.
    ReadOnly,
}

/// One entry of a directory listing.
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub size: u32,
}

/// Split a CD path into (drive, path on that CD):
/// `/cdrom1/apps/fib.elf` -> `(1, "/apps/fib.elf")`, `/cdrom` -> `(0, "/")`, `/a.txt` -> `None`.
pub fn cdrom_path(path: &str) -> Option<(usize, &str)> {
    let rest = path.strip_prefix(CDROM_PREFIX)?;
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let drive = if digits == 0 {
        0
    } else {
        rest[..digits].parse().ok()?
    };
    match &rest[digits..] {
        "" => Some((drive, "/")),
        tail if tail.starts_with('/') => Some((drive, tail)),
        _ => None, // e.g. "/cdromfile" is a file on the disk
    }
}

/// The CD drives as they appear in `/`: ("cdrom0", (channel, position)), ...
pub fn cdrom_drives() -> Vec<(String, (u8, u8))> {
    (0..atapi::drive_count())
        .filter_map(|drive| Some((format!("cdrom{}", drive), atapi::drive_slot(drive)?)))
        .collect()
}

pub fn read_file(path: &str) -> Result<Vec<u8>, Error> {
    match cdrom_path(path) {
        Some((drive, cd)) => iso9660::read_file(drive, cd).map_err(Error::Cdrom),
        None => {
            let mut data = Vec::new();
            venusfs::read_file(path, &mut data).map_err(Error::Disk)?;
            Ok(data)
        }
    }
}

/// List a directory. VenusFS has no folders yet, so on the disk only `/` exists.
pub fn list_dir(path: &str) -> Result<Vec<Entry>, Error> {
    if let Some((drive, cd)) = cdrom_path(path) {
        let entries = iso9660::list_dir(drive, cd).map_err(Error::Cdrom)?;
        return Ok(entries
            .into_iter()
            .map(|e| Entry {
                name: e.name,
                is_dir: e.is_dir,
                size: e.size,
            })
            .collect());
    }
    if path != "/" {
        return Err(Error::Disk(venusfs::FsError::NotFound));
    }
    let mut entries = Vec::new();
    venusfs::list_files(|name, size| {
        entries.push(Entry {
            name: String::from(name),
            is_dir: false,
            size,
        })
    })
    .map_err(Error::Disk)?;
    Ok(entries)
}

pub fn write_file(path: &str, data: &[u8]) -> Result<(), Error> {
    if cdrom_path(path).is_some() {
        return Err(Error::ReadOnly);
    }
    venusfs::write_file(path, data).map_err(Error::Disk)
}

pub fn delete_file(path: &str) -> Result<(), Error> {
    if cdrom_path(path).is_some() {
        return Err(Error::ReadOnly);
    }
    venusfs::delete_file(path).map_err(Error::Disk)
}
