//! The virtual file system: one tree of folders, made of several file systems.
//!
//! Each file system knows only its own files, with paths that start at its own root (`/`). The
//! mount table says where in the one tree each of them is attached:
//!
//! ```text
//! /              VenusFS on the disk
//! /dev           devfs: null, zero, random, tty
//! /proc          procfs: facts about the system, made when they are read
//! /tmp           tmpfs: files in memory, gone at the next boot
//! /media/cdrom0  ISO9660 on CD drive 0 (/media/cdrom is the same CD)
//! /media/cdrom1  ISO9660 on CD drive 1
//! ```
//!
//! To find a file, the longest mount point that the path starts with wins, and the rest of the
//! path goes to that file system: `/media/cdrom1/apps/fib.elf` is `/apps/fib.elf` on CD drive 1.
//! This is how Linux does it, and why a new kind of file system only needs to implement the
//! [`FileSystem`] trait and be mounted.
//!
//! A folder that only leads to mount points (`/media`) belongs to no file system; it exists
//! because something is mounted under it, and listings of its parent show it.

use alloc::{string::String, sync::Arc, vec::Vec};
use spin::RwLock;

use super::{Entry, Error, Stat};

/// What every file system offers. `path` is always absolute inside the file system and
/// already cleaned up (no `.`, `..` or doubled `/`); its root is `/`.
///
/// Only reading is required. A read-only file system (a CD, `/proc`) keeps the default
/// methods, which refuse every change.
pub trait FileSystem: Send + Sync {
    /// The name `/proc/mounts` shows: "venusfs", "iso9660", ...
    fn kind(&self) -> &'static str;

    /// What `path` is: a file, a folder or a device, and its size.
    fn stat(&self, path: &str) -> Result<Stat, Error>;

    /// The names in folder `path`.
    fn list(&self, path: &str) -> Result<Vec<Entry>, Error>;

    /// Read up to `out.len()` bytes from `offset`; returns how many (0 at the end).
    fn read_at(&self, path: &str, offset: u64, out: &mut [u8]) -> Result<usize, Error>;

    /// Write `data` at `offset`; the file grows if needed.
    fn write_at(&self, _path: &str, _offset: u64, _data: &[u8]) -> Result<(), Error> {
        Err(Error::ReadOnly)
    }

    /// Cut the file to `length` bytes, or add zeros up to it.
    fn set_length(&self, _path: &str, _length: u64) -> Result<(), Error> {
        Err(Error::ReadOnly)
    }

    /// Make a new, empty file. `AlreadyExists` if there is one.
    fn create(&self, _path: &str) -> Result<(), Error> {
        Err(Error::ReadOnly)
    }

    /// Replace the whole contents of a file, making it if needed.
    fn write_file(&self, path: &str, data: &[u8]) -> Result<(), Error> {
        match self.create(path) {
            Ok(()) | Err(Error::AlreadyExists) => {}
            Err(err) => return Err(err),
        }
        self.set_length(path, 0)?;
        self.write_at(path, 0, data)
    }

    fn delete(&self, _path: &str) -> Result<(), Error> {
        Err(Error::ReadOnly)
    }

    fn rename(&self, _from: &str, _to: &str) -> Result<(), Error> {
        Err(Error::ReadOnly)
    }

    fn make_dir(&self, _path: &str) -> Result<(), Error> {
        Err(Error::ReadOnly)
    }

    /// Remove an empty folder.
    fn remove_dir(&self, _path: &str) -> Result<(), Error> {
        Err(Error::ReadOnly)
    }
}

struct Mount {
    /// Where it is attached, e.g. `/media/cdrom0`.
    point: String,
    /// What is mounted, for `/proc/mounts`: a device such as `cdrom0`, or `none`.
    source: String,
    fs: Arc<dyn FileSystem>,
}

static MOUNTS: RwLock<Vec<Mount>> = RwLock::new(Vec::new());

/// Attach `fs` at `point`, replacing whatever was there.
pub fn mount(point: &str, source: &str, fs: Arc<dyn FileSystem>) {
    let mut mounts = MOUNTS.write();
    mounts.retain(|mount| mount.point != point);
    mounts.push(Mount {
        point: String::from(point),
        source: String::from(source),
        fs,
    });
}

/// Every mount as (source, mount point, kind), in the order they were made.
pub fn mounts() -> Vec<(String, String, &'static str)> {
    MOUNTS
        .read()
        .iter()
        .map(|m| (m.source.clone(), m.point.clone(), m.fs.kind()))
        .collect()
}

/// The file system that holds `path`, and the path inside it.
pub fn resolve(path: &str) -> Result<(Arc<dyn FileSystem>, String), Error> {
    let mounts = MOUNTS.read();
    let mount = mounts
        .iter()
        .filter(|m| is_under(path, &m.point))
        .max_by_key(|m| m.point.len())
        .ok_or(Error::NotFound)?;
    let rest = &path[mount.point.len()..];
    let inner = if rest.starts_with('/') {
        String::from(rest)
    } else {
        let mut inner = String::from("/");
        inner.push_str(rest);
        inner
    };
    Ok((mount.fs.clone(), inner))
}

/// The names of the folders directly in `path` that lead to mount points: for `/`, `media`,
/// `dev`, `proc` and `tmp`.
pub fn mount_children(path: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for mount in MOUNTS.read().iter() {
        if mount.point == path || !is_under(&mount.point, path) {
            continue;
        }
        let rest = mount.point[path.len()..].trim_start_matches('/');
        let name = rest.split('/').next().unwrap_or(rest);
        if !name.is_empty() && !names.iter().any(|n| n == name) {
            names.push(String::from(name));
        }
    }
    names
}

/// True if `path` is a mount point.
pub fn is_mount_point(path: &str) -> bool {
    MOUNTS.read().iter().any(|m| m.point == path)
}

/// The kind of file system that holds `path` ("venusfs", "iso9660", "tmpfs", ...).
pub fn kind_of(path: &str) -> Option<&'static str> {
    MOUNTS
        .read()
        .iter()
        .filter(|m| is_under(path, &m.point))
        .max_by_key(|m| m.point.len())
        .map(|m| m.fs.kind())
}

/// The kind of file system mounted exactly at `path`, if any.
pub fn kind_at(path: &str) -> Option<&'static str> {
    MOUNTS
        .read()
        .iter()
        .find(|m| m.point == path)
        .map(|m| m.fs.kind())
}

/// True if `path` is `point` or inside it: `/media/cdrom1/x` is under `/media/cdrom1` but not
/// under `/media/cdrom`.
fn is_under(path: &str, point: &str) -> bool {
    if point == "/" {
        return path.starts_with('/');
    }
    match path.strip_prefix(point) {
        Some(rest) => rest.is_empty() || rest.starts_with('/'),
        None => false,
    }
}
