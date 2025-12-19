use alloc::{string::ToString, vec::Vec};
use core::convert::TryInto;

use crate::{
    fs::{
        block_device::BlockDevice,
        mount::{self, FileSystemKind},
    },
    trace_info,
};
use spin::RwLock;

const SUPERBLOCK_LBA: u32 = 1;
const DIR_START_LBA: u32 = 2;
const DIR_SECTORS: usize = 4;
const BLOCK_SIZE: usize = 512;
const DIR_BUFFER_LEN: usize = DIR_SECTORS * BLOCK_SIZE;
const NAME_LEN: usize = 16;
const ENTRY_SIZE: usize = 32;
const DIRECTORY_ENTRIES: usize = (DIR_BUFFER_LEN / ENTRY_SIZE);
const SIGNATURE: &[u8; 8] = b"VENUSFS\0";
const VERSION: u32 = 1;

mod types;
pub use types::FsError;
use types::{DirEntry, FsVolumeContext, ResolvedPath};

mod directory;
mod format;
use format::{flush_superblock, format_mounted_device, load_superblock};

static MOUNTED_DEVICES: RwLock<Vec<FsVolumeContext>> = RwLock::new(Vec::new());

pub fn init() {
    if mount::init().is_err() {
        return;
    }
    let mounts = mount::mounts();
    let mut mounted_devices = MOUNTED_DEVICES.write();
    mounted_devices.clear();
    for mount in mounts {
        let mut mounted = FsVolumeContext::new(mount.prefix, mount.device);
        if mount.device.block_size() != BLOCK_SIZE {
            mounted_devices.push(mounted);
            continue;
        }
        if mount.device.block_size() == 0 {
            mounted_devices.push(mounted);
            continue;
        }
        match load_superblock(&mut mounted) {
            Ok(()) => {
                if mounted.directory.load_if_needed(mounted.device).is_ok() {
                    mounted.is_valid_format = true;
                    let _ = set_filesystem(mount.prefix);
                }
            }
            Err(_) => {}
        }
        mounted_devices.push(mounted);
    }
    trace_info!("[FS] venusfs mounts initialized");
}

pub fn list_files<F>(mut visit: F) -> Result<(), FsError>
where
    F: FnMut(&str, u32),
{
    let mounts = MOUNTED_DEVICES.read();
    let mounted = mounts
        .iter()
        .find(|entry| entry.prefix == mount::DEFAULT_MOUNT)
        .ok_or(FsError::NoBlockDevice)?;
    if !mounted.is_valid_format {
        return Err(FsError::InvalidFileSystem);
    }
    for entry in mounted.directory.entries().iter() {
        if entry.is_used() {
            if let Some(name) = entry.name_str() {
                visit(name, entry.length);
            }
        }
    }
    Ok(())
}

pub fn read_file(name: &str, out: &mut Vec<u8>) -> Result<(), FsError> {
    let resolved = resolve_path(name)?;
    if !resolved.mounted.is_valid_format {
        return Err(FsError::InvalidFileSystem);
    }
    let entry = resolved
        .mounted
        .directory
        .find_entry(&resolved.relative_path)?;
    out.clear();
    out.reserve(entry.length as usize);
    let mut sector = [0u8; BLOCK_SIZE];
    let mut remaining = entry.length as usize;
    for offset in 0..entry.sectors {
        read_block(
            resolved.mounted.device,
            entry.start_lba + offset,
            &mut sector,
        )?;
        if remaining == 0 {
            break;
        }
        let take = remaining.min(BLOCK_SIZE);
        out.extend_from_slice(&sector[..take]);
        remaining -= take;
    }
    Ok(())
}

pub fn write_file(name: &str, data: &[u8]) -> Result<(), FsError> {
    let resolved = resolve_path(name)?;
    let filename = resolved.relative_path.as_str();
    if filename.is_empty() || filename.len() > NAME_LEN {
        return Err(FsError::NameTooLong);
    }
    let mut mounts = MOUNTED_DEVICES.write();
    let mounted = mounts
        .get_mut(resolved.mounted_index)
        .ok_or(FsError::NoBlockDevice)?;
    if !mounted.is_valid_format {
        return Err(FsError::InvalidFileSystem);
    }

    let sectors_needed = ((data.len() + BLOCK_SIZE - 1) / BLOCK_SIZE).max(1) as u32;

    let mut entry_idx = mounted.directory.find_entry_index(filename);
    if entry_idx.is_none() {
        entry_idx = mounted.directory.find_free_entry();
    }
    let idx = entry_idx.ok_or(FsError::DirectoryFull)?;

    let start_lba = mounted.superblock.next_free_lba;

    let mut sector = [0u8; BLOCK_SIZE];
    for i in 0..sectors_needed as usize {
        let offset = i * BLOCK_SIZE;
        sector.fill(0);
        if offset < data.len() {
            let chunk = &data[offset..data.len().min(offset + BLOCK_SIZE)];
            sector[..chunk.len()].copy_from_slice(chunk);
        }
        write_block(mounted.device, start_lba + i as u32, &sector)?;
    }

    {
        let entry = &mut mounted.directory.entries_mut()[idx];
        entry.set_name(filename);
        entry.start_lba = start_lba;
        entry.sectors = sectors_needed;
        entry.length = data.len() as u32;
        entry.flags = 1;
    }
    mounted.superblock.next_free_lba = start_lba + sectors_needed;
    mounted.directory.flush(mounted.device)?;
    flush_superblock(mounted)?;
    Ok(())
}

pub fn delete_file(name: &str) -> Result<(), FsError> {
    let resolved = resolve_path(name)?;
    let mut mounts = MOUNTED_DEVICES.write();
    let mounted = mounts
        .get_mut(resolved.mounted_index)
        .ok_or(FsError::NoBlockDevice)?;
    if !mounted.is_valid_format {
        return Err(FsError::InvalidFileSystem);
    }
    let idx = mounted
        .directory
        .find_entry_index(&resolved.relative_path)
        .ok_or(FsError::NotFound)?;
    mounted.directory.entries_mut()[idx] = DirEntry::empty();
    mounted.directory.flush(mounted.device)?;
    Ok(())
}

pub fn format() -> Result<(), FsError> {
    let mut mounts = MOUNTED_DEVICES.write();
    let mounted = mounts
        .iter_mut()
        .find(|entry| entry.prefix == mount::DEFAULT_MOUNT)
        .ok_or(FsError::NoBlockDevice)?;
    format_mounted_device(mounted)?;
    set_filesystem(mount::DEFAULT_MOUNT)?;
    Ok(())
}

fn read_block(
    device: &'static dyn BlockDevice,
    lba: u32,
    buffer: &mut [u8],
) -> Result<(), FsError> {
    device.read_block(lba, buffer).map_err(FsError::from)
}

fn write_block(device: &'static dyn BlockDevice, lba: u32, buffer: &[u8]) -> Result<(), FsError> {
    device.write_block(lba, buffer).map_err(FsError::from)
}

fn map_mount_error(err: mount::MountError) -> FsError {
    match err {
        mount::MountError::InvalidPrefix
        | mount::MountError::AlreadyMounted
        | mount::MountError::NotFound
        | mount::MountError::FilesystemMismatch
        | mount::MountError::DeviceInitFailed => FsError::InvalidPath,
    }
}

pub(super) fn normalize_path(path: &str) -> (&str, bool) {
    if path.starts_with('/') {
        (path, true)
    } else {
        (mount::DEFAULT_MOUNT, false)
    }
}

pub(super) fn strip_prefix<'a>(full: &'a str, prefix: &str) -> &'a str {
    let rest = &full[prefix.len()..];
    rest.strip_prefix('/').unwrap_or(rest)
}

fn locate_mounted_device(normalized_path: &str) -> Result<(usize, FsVolumeContext), FsError> {
    let mounts = MOUNTED_DEVICES.read();

    mounts
        .iter()
        .enumerate()
        .filter(|(_, m)| normalized_path.starts_with(m.prefix))
        .max_by_key(|(_, m)| m.prefix.len())
        .map(|(idx, m)| (idx, m.clone()))
        .ok_or(FsError::NotFound)
}

pub fn resolve_path(path: &str) -> Result<ResolvedPath, FsError> {
    let (normalized_path, is_absolute) = normalize_path(path);

    let (mounted_index, mount) = locate_mounted_device(normalized_path)?;
    if !mount.is_valid_format {
        return Err(FsError::InvalidFileSystem);
    }

    let prefix = mount.prefix;
    let relative_path = if is_absolute {
        strip_prefix(path, prefix)
    } else {
        path
    };
    if relative_path.is_empty() {
        return Err(FsError::InvalidPath);
    }

    Ok(ResolvedPath {
        mounted: mount,
        mounted_index,
        prefix,
        relative_path: relative_path.to_string(),
    })
}

pub fn set_filesystem(prefix: &'static str) -> Result<(), FsError> {
    mount::set_filesystem(prefix, FileSystemKind::Venus).map_err(map_mount_error)
}
