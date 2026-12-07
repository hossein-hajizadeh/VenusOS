//! Filesystems and one path namespace over them:
//! `/cdrom/...` is the CD (ISO9660, read-only), every other path is the disk (VenusFS).

use alloc::{string::String, vec::Vec};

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

/// `/cdrom/apps/fib.elf` -> `Some("/apps/fib.elf")`, `/cdrom` -> `Some("/")`, `/a.txt` -> `None`.
pub fn cdrom_path(path: &str) -> Option<&str> {
    let rest = path.strip_prefix(CDROM_PREFIX)?;
    match rest {
        "" => Some("/"),
        _ if rest.starts_with('/') => Some(rest),
        _ => None, // e.g. "/cdromfile" is a file on the disk
    }
}

pub fn read_file(path: &str) -> Result<Vec<u8>, Error> {
    match cdrom_path(path) {
        Some(cd) => iso9660::read_file(cd).map_err(Error::Cdrom),
        None => {
            let mut data = Vec::new();
            venusfs::read_file(path, &mut data).map_err(Error::Disk)?;
            Ok(data)
        }
    }
}

/// List a directory. VenusFS has no folders yet, so on the disk only `/` exists.
pub fn list_dir(path: &str) -> Result<Vec<Entry>, Error> {
    if let Some(cd) = cdrom_path(path) {
        let entries = iso9660::list_dir(cd).map_err(Error::Cdrom)?;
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
