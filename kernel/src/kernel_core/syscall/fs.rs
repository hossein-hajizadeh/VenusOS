//! File system calls. Paths work as in the shell: `/cdromN/...` is a CD (read-only), every
//! other path is the disk.

use alloc::format;

use crate::fs;

use super::{
    helpers,
    types::{SyscallArgs, SyscallError, SyscallReturn},
};

/// Write a file. arg0/arg1 = path, arg2/arg3 = data. Returns the number of bytes written.
pub fn write(args: &SyscallArgs) -> SyscallReturn {
    let path = match unsafe { helpers::str_from_raw(args.arg0, args.arg1 as usize) } {
        Ok(text) => text,
        Err(err) => return SyscallReturn::error(err),
    };
    let data = match unsafe { helpers::bytes_from_raw(args.arg2, args.arg3 as usize) } {
        Ok(bytes) => bytes,
        Err(err) => return SyscallReturn::error(err),
    };

    match fs::write_file(path, data) {
        Ok(()) => SyscallReturn::value(data.len() as u64),
        Err(err) => SyscallReturn::error(map_fs_error(err)),
    }
}

/// Read a whole file into a buffer. arg0/arg1 = path, arg2/arg3 = buffer. Returns the file
/// length; BufferTooSmall if it does not fit.
pub fn read(args: &SyscallArgs) -> SyscallReturn {
    let path = match unsafe { helpers::str_from_raw(args.arg0, args.arg1 as usize) } {
        Ok(text) => text,
        Err(err) => return SyscallReturn::error(err),
    };
    let buffer = match unsafe { helpers::bytes_from_raw_mut(args.arg2, args.arg3 as usize) } {
        Ok(bytes) => bytes,
        Err(err) => return SyscallReturn::error(err),
    };
    if buffer.is_empty() {
        return SyscallReturn::error(SyscallError::BufferTooSmall);
    }

    match fs::read_file(path) {
        Ok(data) => {
            if data.len() > buffer.len() {
                return SyscallReturn::error(SyscallError::BufferTooSmall);
            }
            buffer[..data.len()].copy_from_slice(&data);
            SyscallReturn::value(data.len() as u64)
        }
        Err(err) => SyscallReturn::error(map_fs_error(err)),
    }
}

/// Delete a file. arg0/arg1 = path.
pub fn delete(args: &SyscallArgs) -> SyscallReturn {
    let path = match unsafe { helpers::str_from_raw(args.arg0, args.arg1 as usize) } {
        Ok(text) => text,
        Err(err) => return SyscallReturn::error(err),
    };
    match fs::delete_file(path) {
        Ok(()) => SyscallReturn::value(0),
        Err(err) => SyscallReturn::error(map_fs_error(err)),
    }
}

/// List a folder. arg0/arg1 = path, arg2/arg3 = buffer. Fills the buffer with one line per
/// entry, `name\n` for a file and `name/\n` for a folder, and returns the number of bytes.
pub fn list(args: &SyscallArgs) -> SyscallReturn {
    let path = match unsafe { helpers::str_from_raw(args.arg0, args.arg1 as usize) } {
        Ok(text) => text,
        Err(err) => return SyscallReturn::error(err),
    };
    let buffer = match unsafe { helpers::bytes_from_raw_mut(args.arg2, args.arg3 as usize) } {
        Ok(bytes) => bytes,
        Err(err) => return SyscallReturn::error(err),
    };
    let entries = match fs::list_dir(path) {
        Ok(entries) => entries,
        Err(err) => return SyscallReturn::error(map_fs_error(err)),
    };

    let mut len = 0;
    for entry in entries {
        let line = if entry.is_dir {
            format!("{}/\n", entry.name)
        } else {
            format!("{}\n", entry.name)
        };
        let end = len + line.len();
        if end > buffer.len() {
            return SyscallReturn::error(SyscallError::BufferTooSmall);
        }
        buffer[len..end].copy_from_slice(line.as_bytes());
        len = end;
    }
    SyscallReturn::value(len as u64)
}

fn map_fs_error(err: fs::Error) -> SyscallError {
    use fs::{iso9660::IsoError, venusfs::FsError};
    match err {
        fs::Error::ReadOnly => SyscallError::FsReadOnly,
        fs::Error::Disk(FsError::NotFound | FsError::InvalidPath)
        | fs::Error::Cdrom(IsoError::NotFound) => SyscallError::FsNotFound,
        fs::Error::Disk(FsError::NameTooLong) => SyscallError::FsNameTooLong,
        fs::Error::Disk(FsError::DirectoryFull) => SyscallError::FsDirectoryFull,
        fs::Error::Disk(FsError::DiskFull) => SyscallError::FsDiskFull,
        fs::Error::Disk(FsError::AlreadyExists) => SyscallError::FsAlreadyExists,
        fs::Error::Disk(FsError::NotInitialized | FsError::InvalidFileSystem) => {
            SyscallError::FsNotInitialized
        }
        _ => SyscallError::Io,
    }
}
