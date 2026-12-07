//! Registry of user programs the shell can start by name.

use alloc::{string::String, vec::Vec};
use spin::Once;

use super::bundled_apps;
use crate::{bootinfo::BootModule, trace_info, trace_warn};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AppSource {
    /// Embedded in the kernel image at build time.
    Builtin,
    /// Loaded by GRUB as a Multiboot2 module, so it can change without rebuilding the kernel.
    BootModule,
}

impl AppSource {
    pub fn label(self) -> &'static str {
        match self {
            AppSource::Builtin => "built-in",
            AppSource::BootModule => "boot module",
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

pub fn for_each(mut visit: impl FnMut(&App)) {
    BUILTIN.iter().chain(module_apps()).for_each(&mut visit);
}

pub fn find(name: &str) -> Option<App> {
    BUILTIN
        .iter()
        .chain(module_apps())
        .find(|app| app.name == name)
        .copied()
}
