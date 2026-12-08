//! `/tmp`: files kept in memory. They are quick and need no disk, and they are gone at the next
//! boot, which is what temporary files are for.
//!
//! The files and folders are two sorted maps keyed by path. Everything lives in the kernel
//! heap, so `/tmp` holds at most [`MAX_BYTES`] in all.

use alloc::{
    collections::{BTreeMap, BTreeSet},
    string::String,
    vec::Vec,
};
use spin::Mutex;

use crate::fs::{parent, vfs::FileSystem, Entry, Error, Stat};

/// How much all the files in `/tmp` may hold together.
pub const MAX_BYTES: usize = 4 * 1024 * 1024;

pub struct TmpFs {
    inner: Mutex<Tree>,
}

struct Tree {
    files: BTreeMap<String, Vec<u8>>,
    /// Every folder but the root.
    dirs: BTreeSet<String>,
    used: usize,
}

impl Tree {
    fn is_dir(&self, path: &str) -> bool {
        path == "/" || self.dirs.contains(path)
    }

    /// The names directly in folder `path`.
    fn children(&self, path: &str) -> Vec<Entry> {
        let prefix = if path == "/" {
            String::from("/")
        } else {
            let mut p = String::from(path);
            p.push('/');
            p
        };
        fn direct<'a>(p: &'a str, prefix: &str) -> Option<&'a str> {
            p.strip_prefix(prefix).filter(|rest| !rest.contains('/'))
        }
        let mut entries: Vec<Entry> = Vec::new();
        for dir in &self.dirs {
            if let Some(name) = direct(dir, &prefix) {
                entries.push(Entry {
                    name: String::from(name),
                    is_dir: true,
                    size: 0,
                });
            }
        }
        for (file, data) in &self.files {
            if let Some(name) = direct(file, &prefix) {
                entries.push(Entry {
                    name: String::from(name),
                    is_dir: false,
                    size: data.len() as u64,
                });
            }
        }
        entries
    }

    /// Change the size of a file by `new - old` bytes, if there is room.
    fn resize(&mut self, path: &str, length: usize) -> Result<(), Error> {
        let old = self.files.get(path).ok_or(Error::NotFound)?.len();
        let used = self.used - old + length;
        if used > MAX_BYTES {
            return Err(Error::NoSpace);
        }
        self.used = used;
        if let Some(data) = self.files.get_mut(path) {
            data.resize(length, 0);
        }
        Ok(())
    }
}

impl TmpFs {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Tree {
                files: BTreeMap::new(),
                dirs: BTreeSet::new(),
                used: 0,
            }),
        }
    }
}

impl FileSystem for TmpFs {
    fn kind(&self) -> &'static str {
        "tmpfs"
    }

    fn stat(&self, path: &str) -> Result<Stat, Error> {
        let tree = self.inner.lock();
        if tree.is_dir(path) {
            return Ok(Stat::dir(true));
        }
        let data = tree.files.get(path).ok_or(Error::NotFound)?;
        Ok(Stat::file(data.len() as u64, true))
    }

    fn list(&self, path: &str) -> Result<Vec<Entry>, Error> {
        let tree = self.inner.lock();
        if !tree.is_dir(path) {
            return Err(if tree.files.contains_key(path) {
                Error::NotADirectory
            } else {
                Error::NotFound
            });
        }
        Ok(tree.children(path))
    }

    fn read_at(&self, path: &str, offset: u64, out: &mut [u8]) -> Result<usize, Error> {
        let tree = self.inner.lock();
        let data = tree.files.get(path).ok_or(Error::NotFound)?;
        let start = (offset as usize).min(data.len());
        let n = out.len().min(data.len() - start);
        out[..n].copy_from_slice(&data[start..start + n]);
        Ok(n)
    }

    fn write_at(&self, path: &str, offset: u64, data: &[u8]) -> Result<(), Error> {
        let mut tree = self.inner.lock();
        let end = offset as usize + data.len();
        let length = tree.files.get(path).ok_or(Error::NotFound)?.len();
        if end > length {
            tree.resize(path, end)?;
        }
        if let Some(file) = tree.files.get_mut(path) {
            file[offset as usize..end].copy_from_slice(data);
        }
        Ok(())
    }

    fn set_length(&self, path: &str, length: u64) -> Result<(), Error> {
        self.inner.lock().resize(path, length as usize)
    }

    fn create(&self, path: &str) -> Result<(), Error> {
        let mut tree = self.inner.lock();
        if tree.is_dir(path) || tree.files.contains_key(path) {
            return Err(Error::AlreadyExists);
        }
        if !tree.is_dir(parent(path)) {
            return Err(Error::NotFound);
        }
        tree.files.insert(String::from(path), Vec::new());
        Ok(())
    }

    fn delete(&self, path: &str) -> Result<(), Error> {
        let mut tree = self.inner.lock();
        if tree.is_dir(path) {
            return Err(Error::IsADirectory);
        }
        let data = tree.files.remove(path).ok_or(Error::NotFound)?;
        tree.used -= data.len();
        Ok(())
    }

    fn rename(&self, from: &str, to: &str) -> Result<(), Error> {
        let mut tree = self.inner.lock();
        if tree.is_dir(from) {
            return Err(Error::IsADirectory);
        }
        if tree.is_dir(to) || tree.files.contains_key(to) {
            return Err(Error::AlreadyExists);
        }
        if !tree.is_dir(parent(to)) {
            return Err(Error::NotFound);
        }
        let data = tree.files.remove(from).ok_or(Error::NotFound)?;
        tree.files.insert(String::from(to), data);
        Ok(())
    }

    fn make_dir(&self, path: &str) -> Result<(), Error> {
        let mut tree = self.inner.lock();
        if tree.is_dir(path) || tree.files.contains_key(path) {
            return Err(Error::AlreadyExists);
        }
        tree.dirs.insert(String::from(path));
        Ok(())
    }

    fn remove_dir(&self, path: &str) -> Result<(), Error> {
        let mut tree = self.inner.lock();
        if path == "/" || !tree.children(path).is_empty() {
            return Err(Error::NotEmpty);
        }
        if !tree.dirs.remove(path) {
            return Err(Error::NotFound);
        }
        Ok(())
    }
}
