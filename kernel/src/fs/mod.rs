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
    /// A folder that still has something in it cannot be removed.
    NotEmpty,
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

/// A file found once by [`open`], to read or write parts of it.
///
/// A file on the disk is kept by its path, so it follows the directory table (a file that is
/// written may move on the disk). A file on a CD cannot change, so its place is kept.
pub enum File {
    Disk(String),
    Cdrom { drive: usize, lba: u32, size: u32 },
}

/// Find a file to read or write parts of it.
pub fn open(path: &str) -> Result<File, Error> {
    match cdrom_path(path) {
        Some((drive, cd)) => {
            let (lba, size) = iso9660::locate_file(drive, cd).map_err(Error::Cdrom)?;
            Ok(File::Cdrom { drive, lba, size })
        }
        None => {
            venusfs::file_size(path).map_err(Error::Disk)?;
            Ok(File::Disk(String::from(path)))
        }
    }
}

impl File {
    /// The length in bytes.
    pub fn size(&self) -> Result<u64, Error> {
        match self {
            File::Disk(path) => Ok(venusfs::file_size(path).map_err(Error::Disk)? as u64),
            File::Cdrom { size, .. } => Ok(*size as u64),
        }
    }

    /// Read up to `out.len()` bytes from `offset`; returns how many (0 at the end).
    pub fn read_at(&self, offset: u64, out: &mut [u8]) -> Result<usize, Error> {
        match self {
            File::Disk(path) => venusfs::read_at(path, offset, out).map_err(Error::Disk),
            File::Cdrom { drive, lba, size } => {
                iso9660::read_at(*drive, *lba, *size, offset, out).map_err(Error::Cdrom)
            }
        }
    }

    /// Write `data` at `offset`; the file grows if needed.
    pub fn write_at(&self, offset: u64, data: &[u8]) -> Result<(), Error> {
        match self {
            File::Disk(path) => venusfs::write_at(path, offset, data).map_err(Error::Disk),
            File::Cdrom { .. } => Err(Error::ReadOnly),
        }
    }

    /// Cut the file to `length` bytes, or add zeros up to it.
    pub fn set_length(&self, length: u64) -> Result<(), Error> {
        match self {
            File::Disk(path) => venusfs::set_length(path, length).map_err(Error::Disk),
            File::Cdrom { .. } => Err(Error::ReadOnly),
        }
    }
}

/// The length of a file in bytes, without reading it.
pub fn file_size(path: &str) -> Result<u64, Error> {
    open(path)?.size()
}

/// List a folder on a CD or on the disk.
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
    let folder = path.trim_matches('/');
    let mut entries = Vec::new();
    venusfs::list_dir(folder, |name, is_dir, size| {
        entries.push(Entry {
            name: String::from(name),
            is_dir,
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

/// True if `path` is a folder (on a disk folder: a name prefix that some file has).
pub fn is_dir(path: &str) -> bool {
    path == "/" || list_dir(path).is_ok()
}

/// Make an empty folder on the disk.
///
/// VenusFS has no folder entries: a folder is the shared beginning of file names (`notes/a.txt`
/// is in the folder `notes`), so a folder exists as long as a file is in it. An empty folder
/// is kept by an empty file named `.` in it (`notes/.`), which listings leave out.
pub fn make_dir(path: &str) -> Result<(), Error> {
    if cdrom_path(path).is_some() {
        return Err(Error::ReadOnly);
    }
    let path = path.trim_end_matches('/');
    if is_dir(path) || read_file(path).is_ok() {
        return Err(Error::Disk(venusfs::FsError::AlreadyExists));
    }
    let parent = &path[..path.rfind('/').unwrap_or(0)];
    if !parent.is_empty() && !is_dir(parent) {
        return Err(Error::Disk(venusfs::FsError::NotFound));
    }
    write_file(&format!("{}/{}", path, venusfs::FOLDER_MARKER), &[])
}

/// Remove an empty folder from the disk.
pub fn remove_dir(path: &str) -> Result<(), Error> {
    if cdrom_path(path).is_some() {
        return Err(Error::ReadOnly);
    }
    let path = path.trim_end_matches('/');
    if path.is_empty() {
        return Err(Error::NotEmpty); // the root stays
    }
    if !list_dir(path)?.is_empty() {
        return Err(Error::NotEmpty);
    }
    delete_file(&format!("{}/{}", path, venusfs::FOLDER_MARKER))
}

/// Copy a file from anywhere (a CD or the disk) to the disk.
pub fn copy_file(from: &str, to: &str) -> Result<usize, Error> {
    let data = read_file(from)?;
    write_file(to, &data)?;
    Ok(data.len())
}

/// Rename or move a file on the disk. A file on a CD cannot be moved, only copied.
pub fn rename(from: &str, to: &str) -> Result<(), Error> {
    if cdrom_path(from).is_some() || cdrom_path(to).is_some() {
        return Err(Error::ReadOnly);
    }
    venusfs::rename(from, to).map_err(Error::Disk)
}

/// The last part of a path: `/cdrom1/apps/primes.elf` -> `primes.elf`.
pub fn file_name(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(path)
}
