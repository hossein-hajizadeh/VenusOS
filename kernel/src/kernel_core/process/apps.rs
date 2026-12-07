//! Registry of user programs the shell can start by name.

use alloc::{borrow::Cow, format, string::String, vec::Vec};
use spin::Once;

use super::bundled_apps;
use crate::{bootinfo::BootModule, fs::iso9660, trace_info, trace_warn};

/// Folder on the CD that `app list` scans; `<name>.elf` there runs as `app run <name>`.
pub const CDROM_APP_DIR: &str = "/apps";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AppSource {
    /// Embedded in the kernel image at build time.
    Builtin,
    /// Loaded by GRUB as a Multiboot2 module, so it can change without rebuilding the kernel.
    BootModule,
    /// Read from the CD when it is started.
    Cdrom,
}

impl AppSource {
    pub fn label(self) -> &'static str {
        match self {
            AppSource::Builtin => "built-in",
            AppSource::BootModule => "boot module",
            AppSource::Cdrom => "cdrom",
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
}

/// Every program that `app run` can start: built-in, boot modules, then the CD's app folder.
pub fn list() -> Vec<AppInfo> {
    let mut apps: Vec<AppInfo> = BUILTIN
        .iter()
        .chain(module_apps())
        .map(|app| AppInfo {
            name: String::from(app.name),
            source: app.source,
            size: app.image.len(),
        })
        .collect();
    if let Ok(entries) = iso9660::list_dir(CDROM_APP_DIR) {
        for entry in entries.iter().filter(|e| !e.is_dir) {
            if let Some(name) = entry.name.strip_suffix(".elf") {
                apps.push(AppInfo {
                    name: String::from(name),
                    source: AppSource::Cdrom,
                    size: entry.size as usize,
                });
            }
        }
    }
    apps
}

#[derive(Debug)]
pub enum AppError {
    NotFound,
    Cdrom(iso9660::IsoError),
}

/// Get a program's ELF image by name, or by a full CD path such as `/apps/fib.elf`.
pub fn load(name: &str) -> Result<Cow<'static, [u8]>, AppError> {
    if name.contains('/') {
        return iso9660::read_file(name)
            .map(Cow::Owned)
            .map_err(AppError::Cdrom);
    }
    if let Some(app) = BUILTIN
        .iter()
        .chain(module_apps())
        .find(|app| app.name == name)
    {
        return Ok(Cow::Borrowed(app.image));
    }
    match iso9660::read_file(&format!("{}/{}.elf", CDROM_APP_DIR, name)) {
        Ok(image) => Ok(Cow::Owned(image)),
        Err(iso9660::IsoError::NotFound) => Err(AppError::NotFound),
        Err(err) => Err(AppError::Cdrom(err)),
    }
}
