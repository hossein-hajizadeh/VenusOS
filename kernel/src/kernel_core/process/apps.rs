//! Registry of user programs the shell can start by name.

use alloc::{borrow::Cow, format, string::String, vec::Vec};
use spin::Once;

use super::bundled_apps;
use crate::{bootinfo::BootModule, fs, trace_info, trace_warn};

/// Folder that `app list` scans on the disk and on every CD; `<name>.elf` there runs as
/// `app run <name>`. `app install` copies programs into it on the disk.
pub const APP_DIR: &str = "/apps";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AppSource {
    /// Embedded in the kernel image at build time.
    Builtin,
    /// Loaded by GRUB as a Multiboot2 module, so it can change without rebuilding the kernel.
    BootModule,
    /// A file in /cdromN/apps, read from CD drive N when it is started.
    Cdrom(usize),
    /// A file in /apps on the disk, put there by `app install`.
    Disk,
}

impl AppSource {
    pub fn label(self) -> String {
        match self {
            AppSource::Builtin => String::from("built-in"),
            AppSource::BootModule => String::from("boot module"),
            AppSource::Cdrom(drive) => format!("cdrom{}", drive),
            AppSource::Disk => String::from("disk"),
        }
    }
}

#[derive(Clone, Copy)]
pub struct App {
    pub name: &'static str,
    pub source: AppSource,
    pub image: &'static [u8],
}

const BUILTIN: &[App] = &[App {
    name: "welcome",
    source: AppSource::Builtin,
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
            apps.push(App {
                name,
                source: AppSource::BootModule,
                image,
            });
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

/// Every program `app run <name>` knows by name: built-in, boot modules, then the `apps`
/// folder on the disk and on every CD. When two have the same name, the first one wins, so an
/// installed copy is used before the one on the CD.
pub fn list() -> Vec<AppInfo> {
    let mut apps: Vec<AppInfo> = BUILTIN
        .iter()
        .chain(module_apps())
        .map(|app| AppInfo {
            name: String::from(app.name),
            source: app.source,
            size: app.image.len(),
            path: None,
        })
        .collect();
    collect_folder(&mut apps, String::from(APP_DIR), AppSource::Disk);
    for (drive, (cdrom, _)) in fs::cdrom_drives().into_iter().enumerate() {
        collect_folder(
            &mut apps,
            format!("/{}{}", cdrom, APP_DIR),
            AppSource::Cdrom(drive),
        );
    }
    apps
}

fn collect_folder(apps: &mut Vec<AppInfo>, dir: String, source: AppSource) {
    let Ok(entries) = fs::list_dir(&dir) else {
        return;
    };
    for entry in entries.iter().filter(|e| !e.is_dir) {
        if let Some(name) = entry.name.strip_suffix(".elf") {
            apps.push(AppInfo {
                name: String::from(name),
                source,
                size: entry.size as usize,
                path: Some(format!("{}/{}", dir, entry.name)),
            });
        }
    }
}

#[derive(Debug)]
pub enum AppError {
    /// Not a known program name, and not a path.
    UnknownName,
    File(fs::Error),
}

/// Get a program's ELF image. Anything with a `/` is a path (`/cdrom1/apps/fib.elf` on a CD,
/// `/fib.elf` on the disk); otherwise it must be a name that `list` shows.
pub fn load(name_or_path: &str) -> Result<Cow<'static, [u8]>, AppError> {
    if name_or_path.contains('/') {
        return fs::read_file(name_or_path)
            .map(Cow::Owned)
            .map_err(AppError::File);
    }
    let name = name_or_path;
    if let Some(app) = BUILTIN
        .iter()
        .chain(module_apps())
        .find(|app| app.name == name)
    {
        return Ok(Cow::Borrowed(app.image));
    }
    let path = list()
        .into_iter()
        .find(|app| app.name == name)
        .and_then(|app| app.path)
        .ok_or(AppError::UnknownName)?;
    fs::read_file(&path).map(Cow::Owned).map_err(AppError::File)
}

/// Copy a program onto the disk into /apps, from a path (usually on a CD) or from a name that
/// `list` shows. Returns the new path, e.g. `/apps/primes.elf`.
pub fn install(name_or_path: &str) -> Result<String, AppError> {
    let from = if name_or_path.contains('/') {
        String::from(name_or_path)
    } else {
        list()
            .into_iter()
            .find(|app| app.name == name_or_path && app.source != AppSource::Disk)
            .and_then(|app| app.path)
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
