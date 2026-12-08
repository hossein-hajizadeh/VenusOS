//! The shell's environment variables: `NAME=value` pairs that every program it starts gets a
//! copy of (C's `getenv` reads them), and that the command line can use as `$NAME`.
//!
//! - `PATH`: where a program's name is looked for (see `process::apps`);
//! - `HOME`: `/`;
//! - `PWD`: the current folder, always up to date (it is not stored, `cd` changes it).
//!
//! `set` (or `export`) shows and changes them; `set NAME=` or `unset NAME` removes one.

use alloc::{collections::BTreeMap, format, string::String, vec::Vec};
use spin::{Mutex, Once};

use super::cwd;
use crate::kernel_core::process::apps;

static VARS: Once<Mutex<BTreeMap<String, String>>> = Once::new();

fn vars() -> &'static Mutex<BTreeMap<String, String>> {
    VARS.call_once(|| {
        let mut vars = BTreeMap::new();
        vars.insert(String::from("PATH"), String::from(apps::DEFAULT_PATH));
        vars.insert(String::from("HOME"), String::from("/"));
        Mutex::new(vars)
    })
}

pub fn get(name: &str) -> Option<String> {
    if name == "PWD" {
        return Some(cwd::current());
    }
    vars().lock().get(name).cloned()
}

/// Set `name` to `value`; an empty value removes it.
pub fn set(name: &str, value: &str) {
    let mut vars = vars().lock();
    if value.is_empty() {
        vars.remove(name);
    } else {
        vars.insert(String::from(name), String::from(value));
    }
}

/// A name may hold letters, digits and `_`, and not start with a digit.
pub fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Every variable, sorted by name.
pub fn all() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vars()
        .lock()
        .iter()
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    out.push((String::from("PWD"), cwd::current()));
    out.sort();
    out
}

/// The environment for a program: `NAME=value` strings.
pub fn for_program() -> Vec<String> {
    all()
        .into_iter()
        .map(|(name, value)| format!("{}={}", name, value))
        .collect()
}

/// The search path for programs.
pub fn path() -> String {
    get("PATH").unwrap_or_default()
}

/// Replace `$NAME` and `${NAME}` in `text` with the variable's value (nothing if it is not
/// set). A `$` that no name follows stays as it is, and `\$` is a plain `$`.
pub fn expand(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('$') {
        if rest[..at].ends_with('\\') {
            out.push_str(&rest[..at - 1]);
            out.push('$');
            rest = &rest[at + 1..];
            continue;
        }
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let (name, skip) = if let Some(braced) = after.strip_prefix('{') {
            match braced.find('}') {
                Some(end) => (&braced[..end], end + 2),
                None => ("", 0),
            }
        } else {
            let len = after
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(after.len());
            (&after[..len], len)
        };
        if name.is_empty() {
            out.push('$');
            rest = after;
            continue;
        }
        out.push_str(&get(name).unwrap_or_default());
        rest = &after[skip..];
    }
    out.push_str(rest);
    out
}
