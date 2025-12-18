use alloc::vec::Vec;
use spin::RwLock;

use super::block_device::BlockDevice;

#[derive(Debug)]
pub enum MountError {
    InvalidPrefix,
    AlreadyMounted,
    NotFound,
}

#[derive(Clone, Copy)]
pub struct MountPoint {
    pub prefix: &'static str,
    pub device: &'static dyn BlockDevice,
}

static MOUNTS: RwLock<Vec<MountPoint>> = RwLock::new(Vec::new());

pub fn mount(prefix: &'static str, device: &'static dyn BlockDevice) -> Result<(), MountError> {
    if prefix.is_empty() || !prefix.starts_with('/') {
        return Err(MountError::InvalidPrefix);
    }
    let mut mounts = MOUNTS.write();
    if mounts.iter().any(|m| m.prefix == prefix) {
        return Err(MountError::AlreadyMounted);
    }
    mounts.push(MountPoint { prefix, device });
    mounts.sort_by(|a, b| b.prefix.len().cmp(&a.prefix.len()));
    Ok(())
}

pub fn resolve(path: &str) -> Result<MountPoint, MountError> {
    let normalized = if path.starts_with('/') { path } else { "/" };
    let mounts = MOUNTS.read();
    for mount in mounts.iter() {
        if normalized.starts_with(mount.prefix) {
            return Ok(*mount);
        }
    }
    Err(MountError::NotFound)
}

pub fn resolve_path<'a>(path: &'a str) -> Result<(&'static dyn BlockDevice, &'a str), MountError> {
    let mount = resolve(path)?;
    let remainder = if path.starts_with('/') {
        let trimmed = path.strip_prefix(mount.prefix).unwrap_or(path);
        trimmed.trim_start_matches('/')
    } else {
        path
    };
    Ok((mount.device, remainder))
}
