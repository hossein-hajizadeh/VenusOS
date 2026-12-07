use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use spin::RwLock;

use super::block_device::{self, BlockDevice};
use crate::trace_warn;

#[derive(Debug)]
pub enum MountError {
    InvalidPrefix,
    AlreadyMounted,
    NotFound,
    FilesystemMismatch,
    DeviceInitFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileSystemKind {
    Venus,
}

#[derive(Clone, Copy)]
pub struct MountPoint {
    pub prefix: &'static str,
    pub device: &'static dyn BlockDevice,
    #[allow(dead_code)] // kept for debugging
    pub is_ready: bool,
    pub filesystem: Option<FileSystemKind>,
}

pub const DEFAULT_MOUNT: &'static str = "/";

pub(super) static MOUNTS: RwLock<Vec<MountPoint>> = RwLock::new(Vec::new());
static DISK_MOUNT_ENABLED: AtomicBool = AtomicBool::new(true);

pub fn set_disk_mount_enabled(enabled: bool) {
    DISK_MOUNT_ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn init() -> Result<(), MountError> {
    if !DISK_MOUNT_ENABLED.load(Ordering::Relaxed) {
        return Ok(());
    }
    let device = block_device::disk::device();
    if let Err(err) = mount(DEFAULT_MOUNT, device) {
        trace_warn!("[FS] failed to register default mount: {:?}", err);
        Err(err)
    } else {
        Ok(())
    }
}

pub fn mount(prefix: &'static str, device: &'static dyn BlockDevice) -> Result<(), MountError> {
    if prefix.is_empty() || !prefix.starts_with('/') {
        return Err(MountError::InvalidPrefix);
    }
    device.init().map_err(|_| MountError::DeviceInitFailed)?;
    let mut mounts = MOUNTS.write();
    if mounts.iter().any(|m| m.prefix == prefix) {
        return Err(MountError::AlreadyMounted);
    }
    mounts.push(MountPoint {
        prefix,
        device,
        is_ready: true,
        filesystem: None,
    });
    mounts.sort_by(|a, b| b.prefix.len().cmp(&a.prefix.len()));
    Ok(())
}

pub fn mounts() -> Vec<MountPoint> {
    MOUNTS.read().iter().copied().collect()
}

pub fn set_filesystem(prefix: &str, filesystem: FileSystemKind) -> Result<(), MountError> {
    update_mount(prefix, |mount| {
        if let Some(existing) = mount.filesystem {
            if existing != filesystem {
                return Err(MountError::FilesystemMismatch);
            }
        }
        mount.filesystem = Some(filesystem);
        Ok(())
    })
}

fn update_mount<F>(prefix: &str, mut update: F) -> Result<(), MountError>
where
    F: FnMut(&mut MountPoint) -> Result<(), MountError>,
{
    let mut mounts = MOUNTS.write();
    let mount = mounts
        .iter_mut()
        .find(|m| m.prefix == prefix)
        .ok_or(MountError::NotFound)?;
    update(mount)
}
