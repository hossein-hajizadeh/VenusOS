//! Registry of user programs the shell can start by name.

use super::bundled_apps;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AppSource {
    /// Embedded in the kernel image at build time.
    Builtin,
}

impl AppSource {
    pub fn label(self) -> &'static str {
        match self {
            AppSource::Builtin => "built-in",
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

pub fn for_each(mut visit: impl FnMut(&App)) {
    BUILTIN.iter().for_each(&mut visit);
}

pub fn find(name: &str) -> Option<App> {
    BUILTIN.iter().find(|app| app.name == name).copied()
}
