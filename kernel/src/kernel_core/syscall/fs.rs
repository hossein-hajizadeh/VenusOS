use alloc::vec::Vec;

use crate::fs;

use super::{
    helpers,
    types::{SyscallArgs, SyscallError, SyscallReturn},
};

pub fn write(args: &SyscallArgs) -> SyscallReturn {
    let name = match unsafe { helpers::str_from_raw(args.arg0, args.arg1 as usize) } {
        Ok(text) => text,
        Err(err) => return SyscallReturn::error(err),
    };
    let data = match unsafe { helpers::bytes_from_raw(args.arg2, args.arg3 as usize) } {
        Ok(bytes) => bytes,
        Err(err) => return SyscallReturn::error(err),
    };

    match fs::venusfs::write_file(name, data) {
        Ok(()) => SyscallReturn::value(data.len() as u64),
        Err(err) => SyscallReturn::error(map_fs_error(err)),
    }
}

pub fn read(args: &SyscallArgs) -> SyscallReturn {
    let name = match unsafe { helpers::str_from_raw(args.arg0, args.arg1 as usize) } {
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

    let mut data = Vec::new();
    match fs::venusfs::read_file(name, &mut data) {
        Ok(()) => {
            if data.len() > buffer.len() {
                return SyscallReturn::error(SyscallError::BufferTooSmall);
            }
            buffer[..data.len()].copy_from_slice(&data);
            SyscallReturn::value(data.len() as u64)
        }
        Err(err) => SyscallReturn::error(map_fs_error(err)),
    }
}

pub fn delete(args: &SyscallArgs) -> SyscallReturn {
    let name = match unsafe { helpers::str_from_raw(args.arg0, args.arg1 as usize) } {
        Ok(text) => text,
        Err(err) => return SyscallReturn::error(err),
    };
    match fs::venusfs::delete_file(name) {
        Ok(()) => SyscallReturn::value(0),
        Err(err) => SyscallReturn::error(map_fs_error(err)),
    }
}

fn map_fs_error(err: fs::venusfs::FsError) -> SyscallError {
    use fs::venusfs::FsError::*;
    match err {
        Block(_) => SyscallError::Io,
        NameTooLong => SyscallError::FsNameTooLong,
        NotFound => SyscallError::FsNotFound,
        DirectoryFull => SyscallError::FsDirectoryFull,
        NotInitialized => SyscallError::FsNotInitialized,
        UnsupportedBlockSize => SyscallError::Io,
        NoBlockDevice => SyscallError::Io,
        InvalidPath => SyscallError::FsNotFound,
        InvalidFileSystem => SyscallError::FsNotInitialized,
        AlreadyExists => SyscallError::Io,
        DiskFull => SyscallError::FsDirectoryFull,
    }
}
