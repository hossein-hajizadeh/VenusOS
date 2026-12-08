//! The programs the shell can start by name, and where it looks for them.
//!
//! A name such as `snake` is looked up in this order: the programs built into the kernel, the
//! GRUB boot modules, then the folders of the search path, in order: `snake`, then
//! `snake.elf`, `snake.sh` (a script), `snake.wasm` (WebAssembly), `snake.js` (JavaScript) and
//! `snake.dll` (a .NET program, C#).
//! The first one found runs. The search path is the
//! shell's `PATH` variable, [`DEFAULT_PATH`] at first; the caller passes it in.

use alloc::{borrow::Cow, format, string::String, vec::Vec};
use spin::Once;

use super::bundled_apps;
use crate::{bootinfo::BootModule, fs, trace_info, trace_warn};

/// The folder on the disk that `app install` copies programs into.
pub const APP_DIR: &str = "/apps";

/// Where programs are looked for at first, `:` between folders: the disk first, so an installed copy
/// wins over the one on a CD. A folder that does not exist (no second CD) is skipped.
pub const DEFAULT_PATH: &str = "/apps:/media/cdrom0/apps:/media/cdrom1/apps";

fn search_dirs(search_path: &str) -> Vec<String> {
    search_path
        .split(':')
        .filter(|dir| !dir.is_empty())
        .map(String::from)
        .collect()
}

#[derive(Clone, PartialEq, Eq)]
pub enum AppSource {
    /// Embedded in the kernel image at build time.
    Builtin,
    /// Loaded by GRUB as a Multiboot2 module, so it can change without rebuilding the kernel.
    BootModule,
    /// A file in a folder of the search path, read when it is started.
    Folder(String),
}

impl AppSource {
    pub fn label(&self) -> &str {
        match self {
            AppSource::Builtin => "built-in",
            AppSource::BootModule => "boot module",
            AppSource::Folder(dir) => dir,
        }
    }
}

#[derive(Clone, Copy)]
struct App {
    name: &'static str,
    image: &'static [u8],
}

const BUILTIN: &[App] = &[App {
    name: "welcome",
    image: bundled_apps::WELCOME_APP_ELF,
}];

static MODULE_APPS: Once<Vec<App>> = Once::new();

/// Copy the GRUB modules into kernel memory and register them as apps.
///
/// Runs after `memory::init`, which keeps the frames under the modules out of the frame
/// allocator, so they are still intact here. The copies live in the runtime heap.
pub fn register_boot_modules(modules: &[BootModule]) {
    MODULE_APPS.call_once(|| {
        let mut apps = Vec::new();
        for module in modules {
            let len = module.end.saturating_sub(module.start) as usize;
            if len == 0 {
                continue;
            }
            let bytes = unsafe { core::slice::from_raw_parts(module.start as *const u8, len) };
            let image: &'static [u8] = bytes.to_vec().leak();
            let name = module_name(module.cmdline);
            if name.is_empty() || BUILTIN.iter().any(|app| app.name == name) {
                trace_warn!("[APP] skipping boot module '{}'", module.cmdline);
                continue;
            }
            let name: &'static str = String::from(name).leak();
            trace_info!("[APP] boot module '{}' ({} bytes)", name, len);
            apps.push(App { name, image });
        }
        apps
    });
}

/// `module2 /boot/apps/hello.elf hello` gives the cmdline "hello"; without one, use the file name.
fn module_name(cmdline: &str) -> &str {
    let first = cmdline.split_whitespace().next().unwrap_or("");
    let file = first.rsplit('/').next().unwrap_or(first);
    file.strip_suffix(".elf").unwrap_or(file)
}

fn module_apps() -> &'static [App] {
    MODULE_APPS.get().map(|apps| apps.as_slice()).unwrap_or(&[])
}

pub struct AppInfo {
    pub name: String,
    pub source: AppSource,
    pub size: usize,
    /// Where the file is read from, for programs that are not in memory already.
    pub path: Option<String>,
}

/// Every program the shell knows by name, in the order they are looked for. When two have the
/// same name, the first one wins.
pub fn list(search_path: &str) -> Vec<AppInfo> {
    let mut apps: Vec<AppInfo> = in_memory()
        .map(|(app, source)| AppInfo {
            name: String::from(app.name),
            source,
            size: app.image.len(),
            path: None,
        })
        .collect();
    for dir in search_dirs(search_path) {
        let Ok(entries) = fs::list_dir(&dir) else {
            continue;
        };
        for entry in entries.iter().filter(|e| !e.is_dir) {
            if let Some(name) = entry.name.strip_suffix(".elf") {
                apps.push(AppInfo {
                    name: String::from(name),
                    source: AppSource::Folder(dir.clone()),
                    size: entry.size as usize,
                    path: Some(fs::join(&dir, &entry.name)),
                });
            }
        }
    }
    apps
}

fn in_memory() -> impl Iterator<Item = (&'static App, AppSource)> {
    BUILTIN
        .iter()
        .map(|app| (app, AppSource::Builtin))
        .chain(module_apps().iter().map(|app| (app, AppSource::BootModule)))
}

/// Where the program called `name` is: in memory, or the path of its file in the search path.
fn find(name: &str, search_path: &str) -> Option<Result<&'static App, String>> {
    if let Some((app, _)) = in_memory().find(|(app, _)| app.name == name) {
        return Some(Ok(app));
    }
    for dir in search_dirs(search_path) {
        for file in [
            String::from(name),
            format!("{}.elf", name),
            format!("{}.sh", name),
            format!("{}.wasm", name),
            format!("{}.js", name),
            format!("{}.dll", name),
        ] {
            let path = fs::join(&dir, &file);
            if matches!(fs::stat(&path), Ok(stat) if stat.kind == fs::Kind::File) {
                return Some(Err(path));
            }
        }
    }
    None
}

#[derive(Debug)]
pub enum AppError {
    /// Not a known program name, and not a path.
    UnknownName,
    File(fs::Error),
}

/// Get a program's ELF image. Anything with a `/` is a path, from the folder `cwd` if it does
/// not start with `/` (`./hello.elf`, `/media/cdrom1/apps/fib.elf`); a plain name is looked
/// up (see the top of this file).
pub fn load(
    name_or_path: &str,
    cwd: &str,
    search_path: &str,
) -> Result<Cow<'static, [u8]>, AppError> {
    let path = if name_or_path.contains('/') {
        fs::join(cwd, name_or_path)
    } else {
        match find(name_or_path, search_path).ok_or(AppError::UnknownName)? {
            Ok(app) => return Ok(Cow::Borrowed(app.image)),
            Err(path) => path,
        }
    };
    fs::read_file(&path).map(Cow::Owned).map_err(AppError::File)
}

/// The path of the file `load` reads for `name_or_path`; None for a program in memory or an
/// unknown name.
pub fn path_of(name_or_path: &str, cwd: &str, search_path: &str) -> Option<String> {
    if name_or_path.contains('/') {
        return Some(fs::join(cwd, name_or_path));
    }
    find(name_or_path, search_path)?.err()
}

/// Copy a program onto the disk into /apps, from a path (usually on a CD) or from a name found
/// in the search path outside /apps. Returns the new path, e.g. `/apps/primes.elf`.
pub fn install(name_or_path: &str, cwd: &str, search_path: &str) -> Result<String, AppError> {
    let from = if name_or_path.contains('/') {
        fs::join(cwd, name_or_path)
    } else {
        list(search_path)
            .into_iter()
            .filter(|app| app.name == name_or_path)
            .filter_map(|app| app.path)
            .find(|path| fs::parent(path) != APP_DIR)
            .ok_or(AppError::UnknownName)?
    };
    let mut file = String::from(fs::file_name(&from));
    if !file.ends_with(".elf") {
        file.push_str(".elf");
    }
    let to = format!("{}/{}", APP_DIR, file);
    fs::copy_file(&from, &to).map_err(AppError::File)?;
    Ok(to)
}

/// Delete an installed program from /apps on the disk.
pub fn remove(name: &str) -> Result<String, AppError> {
    let path = format!("{}/{}.elf", APP_DIR, name);
    fs::delete_file(&path).map_err(AppError::File)?;
    Ok(path)
}
