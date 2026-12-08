//! Files: one tree of folders over several file systems (see `vfs.rs` for how it is put
//! together and where each file system is mounted).
//!
//! Everything else in the kernel (the shell, the system calls, the program loader) uses the
//! functions here with full paths such as `/media/cdrom1/apps/fib.elf`, and never needs to
//! know which file system answers.

use alloc::{format, string::String, sync::Arc, vec, vec::Vec};

use crate::{drivers::disk::atapi, trace_info};

pub mod block_device;
pub mod devfs;
pub mod iso9660;
pub mod mount;
pub mod procfs;
pub mod tmpfs;
pub mod venusfs;
pub mod vfs;

/// Where the CD drives are mounted: `/media/cdrom0`, `/media/cdrom1`, ... and `/media/cdrom`
/// for the one VenusOS booted from.
pub const MEDIA_DIR: &str = "/media";

/// What can go wrong, the same for every file system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    NotFound,
    NotADirectory,
    IsADirectory,
    AlreadyExists,
    /// A folder that still has something in it cannot be removed.
    NotEmpty,
    /// A CD, `/proc`, or a mount point.
    ReadOnly,
    /// No room left on the disk (or in `/tmp`).
    NoSpace,
    NameTooLong,
    /// The disk's file table is full.
    TooManyFiles,
    /// The disk is not formatted (`fs format`).
    NotFormatted,
    /// No disk or no CD in the drive.
    NoDevice,
    /// A rename from one file system to another.
    CrossDevice,
    /// The device failed to read or write.
    Io,
}

/// What a path is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Dir,
    /// A device in `/dev`: reading and writing it does something instead of storing bytes.
    Device,
}

/// What `stat` says about a path.
#[derive(Debug, Clone, Copy)]
pub struct Stat {
    pub kind: Kind,
    pub size: u64,
    pub writable: bool,
}

impl Stat {
    pub const fn dir(writable: bool) -> Self {
        Self {
            kind: Kind::Dir,
            size: 0,
            writable,
        }
    }

    pub const fn file(size: u64, writable: bool) -> Self {
        Self {
            kind: Kind::File,
            size,
            writable,
        }
    }
}

/// One entry of a folder listing.
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

/// Mount every file system. Called once at boot, after the disk and CD drivers.
pub fn init() {
    vfs::mount("/", "disk0", Arc::new(venusfs::VenusFs));
    vfs::mount("/dev", "none", Arc::new(devfs::DevFs));
    vfs::mount("/proc", "none", Arc::new(procfs::ProcFs));
    vfs::mount("/tmp", "none", Arc::new(tmpfs::TmpFs::new()));
    let mut cds = Vec::new();
    for drive in 0..atapi::drive_count() {
        let cd: Arc<dyn vfs::FileSystem> = Arc::new(iso9660::CdFs::new(drive));
        vfs::mount(
            &format!("{}/cdrom{}", MEDIA_DIR, drive),
            &format!("cdrom{}", drive),
            cd.clone(),
        );
        cds.push(cd);
    }
    // The boot CD is the one with the kernel on it. The drives are numbered in the order they
    // are found, and which IDE slot holds which CD depends on the machine (in VMware the apps
    // CD can come first), so drive 0 is only the fallback.
    let boot = (0..cds.len())
        .find(|drive| {
            let kernel = format!("{}/cdrom{}/boot/kernel.elf", MEDIA_DIR, drive);
            matches!(stat(&kernel), Ok(info) if info.kind == Kind::File)
        })
        .unwrap_or(0);
    if let Some(cd) = cds.get(boot) {
        vfs::mount(
            &format!("{}/cdrom", MEDIA_DIR),
            &format!("cdrom{}", boot),
            cd.clone(),
        );
    }
    for (source, point, kind) in vfs::mounts() {
        trace_info!("[FS] mounted {} ({}) at {}", source, kind, point);
    }
}

// PATHS

/// Clean up an absolute path: no `.`, no `..`, no doubled or trailing `/`.
/// `/apps/../notes/./a.txt` -> `/notes/a.txt`.
pub fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            name => parts.push(name),
        }
    }
    let mut out = String::new();
    for part in &parts {
        out.push('/');
        out.push_str(part);
    }
    if out.is_empty() {
        out.push('/');
    }
    out
}

/// A path from `base` (an absolute folder): absolute paths stay as they are, others start at
/// `base`. The result is cleaned up.
pub fn join(base: &str, path: &str) -> String {
    if path.starts_with('/') {
        normalize(path)
    } else {
        normalize(&format!("{}/{}", base, path))
    }
}

/// The last part of a path: `/media/cdrom1/apps/primes.elf` -> `primes.elf`.
pub fn file_name(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(path)
}

/// The folder a path is in: `/apps/fib.elf` -> `/apps`, `/a.txt` -> `/`.
pub fn parent(path: &str) -> &str {
    match path.trim_end_matches('/').rfind('/') {
        Some(0) | None => "/",
        Some(i) => &path[..i],
    }
}

// INFORMATION

/// What `path` is. A folder that only leads to mount points (`/media`) is a folder too.
pub fn stat(path: &str) -> Result<Stat, Error> {
    let path = normalize(path);
    let (fs, inner) = vfs::resolve(&path)?;
    match fs.stat(&inner) {
        Ok(stat) => Ok(stat),
        Err(_) if !vfs::mount_children(&path).is_empty() => Ok(Stat::dir(false)),
        Err(err) => Err(err),
    }
}

pub fn is_dir(path: &str) -> bool {
    matches!(
        stat(path),
        Ok(Stat {
            kind: Kind::Dir,
            ..
        })
    )
}

/// The kind of file system mounted exactly at `path`, if one is (for `fs ls`).
pub fn mount_kind(path: &str) -> Option<&'static str> {
    vfs::kind_at(&normalize(path))
}

/// List a folder: its own entries, and the folders that lead to mount points under it.
pub fn list_dir(path: &str) -> Result<Vec<Entry>, Error> {
    let path = normalize(path);
    let (fs, inner) = vfs::resolve(&path)?;
    let children = vfs::mount_children(&path);
    let mut entries = match fs.list(&inner) {
        Ok(entries) => entries,
        Err(_) if !children.is_empty() => Vec::new(),
        Err(err) => return Err(err),
    };
    for name in children {
        if !entries.iter().any(|e| e.name == name) {
            entries.push(Entry {
                name,
                is_dir: true,
                size: 0,
            });
        }
    }
    Ok(entries)
}

// WHOLE FILES

/// Read a whole file. A device gives one read's worth (`/dev/zero` never ends).
pub fn read_file(path: &str) -> Result<Vec<u8>, Error> {
    let file = open(path)?;
    let size = match file.kind {
        Kind::Device => 4096,
        _ => file.size()? as usize,
    };
    let mut data = vec![0u8; size];
    let n = file.read_at(0, &mut data)?;
    data.truncate(n);
    Ok(data)
}

/// Write a whole file, making it if needed.
pub fn write_file(path: &str, data: &[u8]) -> Result<(), Error> {
    let path = normalize(path);
    refuse_mount_point(&path)?;
    let (fs, inner) = vfs::resolve(&path)?;
    fs.write_file(&inner, data)
}

/// Copy a file from anywhere to anywhere that can be written.
pub fn copy_file(from: &str, to: &str) -> Result<usize, Error> {
    let data = read_file(from)?;
    write_file(to, &data)?;
    Ok(data.len())
}

// CHANGING NAMES AND FOLDERS

pub fn delete_file(path: &str) -> Result<(), Error> {
    let path = normalize(path);
    refuse_mount_point(&path)?;
    let (fs, inner) = vfs::resolve(&path)?;
    fs.delete(&inner)
}

/// Rename or move a file inside one file system.
pub fn rename(from: &str, to: &str) -> Result<(), Error> {
    let (from, to) = (normalize(from), normalize(to));
    refuse_mount_point(&from)?;
    refuse_mount_point(&to)?;
    let (fs, inner_from) = vfs::resolve(&from)?;
    let (other, inner_to) = vfs::resolve(&to)?;
    if !Arc::ptr_eq(&fs, &other) {
        return Err(Error::CrossDevice);
    }
    fs.rename(&inner_from, &inner_to)
}

/// Make an empty folder.
pub fn make_dir(path: &str) -> Result<(), Error> {
    let path = normalize(path);
    if stat(&path).is_ok() {
        return Err(Error::AlreadyExists);
    }
    if !is_dir(parent(&path)) {
        return Err(Error::NotFound);
    }
    let (fs, inner) = vfs::resolve(&path)?;
    fs.make_dir(&inner)
}

/// Remove an empty folder.
pub fn remove_dir(path: &str) -> Result<(), Error> {
    let path = normalize(path);
    if vfs::is_mount_point(&path) || !vfs::mount_children(&path).is_empty() {
        return Err(Error::ReadOnly);
    }
    let (fs, inner) = vfs::resolve(&path)?;
    fs.remove_dir(&inner)
}

/// A mount point (or a folder that leads to one) cannot be written, deleted or renamed.
fn refuse_mount_point(path: &str) -> Result<(), Error> {
    if vfs::is_mount_point(path) || !vfs::mount_children(path).is_empty() {
        return Err(Error::IsADirectory);
    }
    Ok(())
}

// OPEN FILES

/// A file found once by [`open`], to read or write parts of it.
pub struct File {
    fs: Arc<dyn vfs::FileSystem>,
    /// The path inside its file system.
    inner: String,
    kind: Kind,
    writable: bool,
}

/// Find a file (or device) to read or write parts of it. Folders are listed, not opened.
pub fn open(path: &str) -> Result<File, Error> {
    let path = normalize(path);
    let stat = stat(&path)?;
    if stat.kind == Kind::Dir {
        return Err(Error::IsADirectory);
    }
    let (fs, inner) = vfs::resolve(&path)?;
    Ok(File {
        fs,
        inner,
        kind: stat.kind,
        writable: stat.writable,
    })
}

impl File {
    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn writable(&self) -> bool {
        self.writable
    }

    /// The length in bytes (0 for a device).
    pub fn size(&self) -> Result<u64, Error> {
        Ok(self.fs.stat(&self.inner)?.size)
    }

    /// Read up to `out.len()` bytes from `offset`; returns how many (0 at the end).
    pub fn read_at(&self, offset: u64, out: &mut [u8]) -> Result<usize, Error> {
        self.fs.read_at(&self.inner, offset, out)
    }

    /// Write `data` at `offset`; the file grows if needed.
    pub fn write_at(&self, offset: u64, data: &[u8]) -> Result<(), Error> {
        self.fs.write_at(&self.inner, offset, data)
    }

    /// Cut the file to `length` bytes, or add zeros up to it.
    pub fn set_length(&self, length: u64) -> Result<(), Error> {
        self.fs.set_length(&self.inner, length)
    }
}
