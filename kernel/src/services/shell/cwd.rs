//! The shell's current folder. A path that does not start with `/` starts here, for every
//! command and for the programs the shell starts (they begin in it, see `process::details`).

use alloc::string::String;
use spin::RwLock;

use crate::fs;

/// Empty until the first `cd`, which means `/`.
static CWD: RwLock<String> = RwLock::new(String::new());

/// The current folder, always absolute.
pub fn current() -> String {
    let cwd = CWD.read();
    if cwd.is_empty() {
        String::from("/")
    } else {
        cwd.clone()
    }
}

/// Go to folder `path` (relative to the current one). `NotADirectory` if it is a file.
pub fn change(path: &str) -> Result<String, fs::Error> {
    let target = absolute(path);
    let stat = fs::stat(&target)?;
    if stat.kind != fs::Kind::Dir {
        return Err(fs::Error::NotADirectory);
    }
    *CWD.write() = target.clone();
    Ok(target)
}

/// The full path for `path`: as it is if it starts with `/`, else from the current folder.
pub fn absolute(path: &str) -> String {
    fs::join(&current(), path)
}
