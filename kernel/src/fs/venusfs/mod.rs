//! VenusFS: a small filesystem on the IDE disk.
//!
//! Layout (512-byte sectors):
//! - sector 1: superblock ("VENUSFS", version, directory position, high-water mark);
//! - sectors 2..66: one flat table of 512 entries of 64 bytes: name (48 bytes), first sector,
//!   sector count, length in bytes, flags;
//! - after that: file data, each file in one run of consecutive sectors.
//!
//! There are no directory objects. A folder is a name prefix: the file "apps/fib.elf" is
//! listed as "fib.elf" in the folder "apps", and the folder exists while a file is in it.

use alloc::{
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};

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
const DIR_SECTORS: usize = 64;
const NAME_LEN: usize = 48;
const ENTRY_SIZE: usize = 64;
const SIGNATURE: &[u8; 8] = b"VENUSFS\0";
/// Version 1 had 16-byte names and 64 entries; such disks have to be formatted again.
const VERSION: u32 = 2;
/// First sector after the directory table.
const DATA_START_LBA: u32 = DIR_START_LBA + DIR_SECTORS as u32;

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
        if mounted.block_size == 0 || mounted.block_size % ENTRY_SIZE != 0 {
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

/// The name of the empty file that keeps an empty folder (see `fs::make_dir`).
pub const FOLDER_MARKER: &str = ".";

/// List one folder: `""` is the root, `"apps"` the folder apps. Calls `visit(name, is_dir,
/// size)` once per file and once per sub-folder.
pub fn list_dir<F>(folder: &str, mut visit: F) -> Result<(), FsError>
where
    F: FnMut(&str, bool, u32),
{
    let mounts = MOUNTED_DEVICES.read();
    let mounted = mounts
        .iter()
        .find(|entry| entry.prefix == mount::DEFAULT_MOUNT)
        .ok_or(FsError::NoBlockDevice)?;
    if !mounted.is_valid_format {
        return Err(FsError::InvalidFileSystem);
    }
    let prefix = if folder.is_empty() {
        String::new()
    } else {
        format!("{}/", folder)
    };
    let mut folders: Vec<&str> = Vec::new();
    let mut found = folder.is_empty();
    for entry in mounted.directory.entries().iter().filter(|e| e.is_used()) {
        let Some(rest) = entry
            .name_str()
            .and_then(|n| n.strip_prefix(prefix.as_str()))
        else {
            continue;
        };
        found = true;
        match rest.split_once('/') {
            Some((sub, _)) => {
                if !folders.contains(&sub) {
                    folders.push(sub);
                    visit(sub, true, 0);
                }
            }
            None if rest == FOLDER_MARKER => {} // only keeps an empty folder
            None => visit(rest, false, entry.length),
        }
    }
    if found {
        Ok(())
    } else {
        Err(FsError::NotFound)
    }
}

/// Give a file a new name, which may put it in another folder. The data does not move.
pub fn rename(from: &str, to: &str) -> Result<(), FsError> {
    let from = resolve_path(from)?;
    let to = resolve_path(to)?;
    check_name(&to.relative_path)?;
    let mut mounts = MOUNTED_DEVICES.write();
    let mounted = mounts
        .get_mut(from.mounted_index)
        .ok_or(FsError::NoBlockDevice)?;
    if !mounted.is_valid_format {
        return Err(FsError::InvalidFileSystem);
    }
    if mounted
        .directory
        .find_entry_index(&to.relative_path)
        .is_some()
    {
        return Err(FsError::AlreadyExists);
    }
    let idx = mounted
        .directory
        .find_entry_index(&from.relative_path)
        .ok_or(FsError::NotFound)?;
    mounted.directory.entries_mut()[idx].set_name(&to.relative_path);
    mounted.directory.flush(mounted.device)?;
    Ok(())
}

/// A stored name: not empty, at most NAME_LEN bytes, no empty parts ("a//b", "/a", "a/").
fn check_name(name: &str) -> Result<(), FsError> {
    if name.len() > NAME_LEN {
        return Err(FsError::NameTooLong);
    }
    if name.is_empty() || name.split('/').any(|part| part.is_empty()) {
        return Err(FsError::InvalidPath);
    }
    Ok(())
}

/// Find room for `needed` consecutive sectors: the first gap between files that is big
/// enough, otherwise after the last file. `skip` is an entry whose space may be reused
/// because it is about to be overwritten.
fn allocate(mounted: &FsVolumeContext, needed: u32, skip: Option<usize>) -> Result<u32, FsError> {
    let mut used: Vec<(u32, u32)> = mounted
        .directory
        .entries()
        .iter()
        .enumerate()
        .filter(|(idx, e)| e.is_used() && Some(*idx) != skip)
        .map(|(_, e)| (e.start_lba, e.sectors))
        .collect();
    used.sort_unstable();
    let mut start = DATA_START_LBA;
    for (lba, sectors) in used {
        if lba >= start + needed {
            break;
        }
        start = start.max(lba + sectors);
    }
    let end = mounted.device.block_count();
    if end != 0 && start + needed > end {
        return Err(FsError::DiskFull);
    }
    Ok(start)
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
    let mut sector = vec![0u8; resolved.mounted.block_size];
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
        let take = remaining.min(resolved.mounted.block_size);
        out.extend_from_slice(&sector[..take]);
        remaining -= take;
    }
    Ok(())
}

pub fn write_file(name: &str, data: &[u8]) -> Result<(), FsError> {
    let resolved = resolve_path(name)?;
    let filename = resolved.relative_path.as_str();
    check_name(filename)?;
    let mut mounts = MOUNTED_DEVICES.write();
    let mounted = mounts
        .get_mut(resolved.mounted_index)
        .ok_or(FsError::NoBlockDevice)?;
    if !mounted.is_valid_format {
        return Err(FsError::InvalidFileSystem);
    }

    let block_size = mounted.block_size;
    let sectors_needed = ((data.len() + block_size - 1) / block_size).max(1) as u32;

    let existing = mounted.directory.find_entry_index(filename);
    let idx = existing
        .or_else(|| mounted.directory.find_free_entry())
        .ok_or(FsError::DirectoryFull)?;
    let start_lba = allocate(mounted, sectors_needed, existing)?;

    let mut sector = vec![0u8; block_size];
    for i in 0..sectors_needed as usize {
        let offset = i * block_size;
        sector.fill(0);
        if offset < data.len() {
            let chunk = &data[offset..data.len().min(offset + block_size)];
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
    let end = start_lba + sectors_needed;
    mounted.superblock.next_free_lba = mounted.superblock.next_free_lba.max(end);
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
