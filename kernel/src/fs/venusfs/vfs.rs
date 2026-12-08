//! VenusFS as one of the file systems in the tree (see `fs::vfs`): it is mounted at `/`.

use alloc::{format, vec::Vec};

use crate::fs::{vfs::FileSystem, Entry, Error, Stat};

use super::{FsError, FOLDER_MARKER};

pub struct VenusFs;

impl From<FsError> for Error {
    fn from(err: FsError) -> Self {
        match err {
            FsError::NotFound | FsError::InvalidPath => Error::NotFound,
            FsError::NameTooLong => Error::NameTooLong,
            FsError::DirectoryFull => Error::TooManyFiles,
            FsError::DiskFull => Error::NoSpace,
            FsError::AlreadyExists => Error::AlreadyExists,
            FsError::InvalidFileSystem => Error::NotFormatted,
            FsError::NoBlockDevice => Error::NoDevice,
            FsError::Block(_) | FsError::NotInitialized | FsError::UnsupportedBlockSize => {
                Error::Io
            }
        }
    }
}

/// `"/notes/a.txt"` -> `"notes/a.txt"`, the folder name `list_dir` wants.
fn folder(path: &str) -> &str {
    path.trim_matches('/')
}

impl FileSystem for VenusFs {
    fn kind(&self) -> &'static str {
        "venusfs"
    }

    fn stat(&self, path: &str) -> Result<Stat, Error> {
        match super::file_size(path) {
            Ok(length) => return Ok(Stat::file(length as u64, true)),
            Err(FsError::NotFound | FsError::InvalidPath) => {}
            Err(err) => return Err(err.into()),
        }
        // A folder exists while something is in it (see `make_dir`).
        super::list_dir(folder(path), |_, _, _| {})?;
        Ok(Stat::dir(true))
    }

    fn list(&self, path: &str) -> Result<Vec<Entry>, Error> {
        let mut entries = Vec::new();
        super::list_dir(folder(path), |name, is_dir, size| {
            entries.push(Entry {
                name: name.into(),
                is_dir,
                size: size as u64,
            })
        })?;
        Ok(entries)
    }

    fn read_at(&self, path: &str, offset: u64, out: &mut [u8]) -> Result<usize, Error> {
        Ok(super::read_at(path, offset, out)?)
    }

    fn write_at(&self, path: &str, offset: u64, data: &[u8]) -> Result<(), Error> {
        Ok(super::write_at(path, offset, data)?)
    }

    fn set_length(&self, path: &str, length: u64) -> Result<(), Error> {
        Ok(super::set_length(path, length)?)
    }

    fn create(&self, path: &str) -> Result<(), Error> {
        if self.stat(path).is_ok() {
            return Err(Error::AlreadyExists);
        }
        Ok(super::write_file(path, &[])?)
    }

    /// Whole files have their own, simpler path: one run of sectors, written at once.
    fn write_file(&self, path: &str, data: &[u8]) -> Result<(), Error> {
        if matches!(self.stat(path), Ok(stat) if stat.kind == crate::fs::Kind::Dir) {
            return Err(Error::IsADirectory);
        }
        Ok(super::write_file(path, data)?)
    }

    fn delete(&self, path: &str) -> Result<(), Error> {
        if self.stat(path)?.kind == crate::fs::Kind::Dir {
            return Err(Error::IsADirectory);
        }
        Ok(super::delete_file(path)?)
    }

    fn rename(&self, from: &str, to: &str) -> Result<(), Error> {
        Ok(super::rename(from, to)?)
    }

    /// VenusFS has no folder entries: a folder is the shared beginning of file names
    /// (`notes/a.txt` is in the folder `notes`), so it exists as long as a file is in it. An
    /// empty folder is kept by an empty file named `.` in it (`notes/.`), which listings leave
    /// out.
    fn make_dir(&self, path: &str) -> Result<(), Error> {
        Ok(super::write_file(
            &format!("{}/{}", path, FOLDER_MARKER),
            &[],
        )?)
    }

    fn remove_dir(&self, path: &str) -> Result<(), Error> {
        if path == "/" {
            return Err(Error::NotEmpty);
        }
        if !self.list(path)?.is_empty() {
            return Err(Error::NotEmpty);
        }
        Ok(super::delete_file(&format!("{}/{}", path, FOLDER_MARKER))?)
    }
}
