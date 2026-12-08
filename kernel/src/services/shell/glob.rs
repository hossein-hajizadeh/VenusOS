//! Wildcards, expanded by the shell before a command sees its arguments, as on Linux: `*`
//! stands for any run of characters and `?` for one character, so `fs delete *.txt` deletes
//! every `.txt` file in the current folder. The command gets the matching names, sorted; it
//! never sees the `*`.
//!
//! Only the last part of a path may hold wildcards (`/apps/*.elf`, not `/*/x`). A word that
//! matches nothing is kept as it is, so the command can say what is wrong. Names that start with
//! `.` match only a pattern that starts with `.`, as on Linux.

use alloc::{string::String, vec::Vec};

use super::cwd;
use crate::fs;

/// The words of a command line with wildcards expanded.
pub fn expand_all(words: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for word in words {
        match expand(word) {
            Some(names) => out.extend(names),
            None => out.push(String::from(*word)),
        }
    }
    out
}

/// The paths `word` stands for, or None if it has no wildcard or matches nothing.
fn expand(word: &str) -> Option<Vec<String>> {
    let (dir, pattern) = match word.rfind('/') {
        Some(i) => (&word[..=i], &word[i + 1..]),
        None => ("", word),
    };
    if !has_wildcard(pattern) || has_wildcard(dir) {
        return None;
    }
    let folder = cwd::absolute(if dir.is_empty() { "." } else { dir });
    let mut names: Vec<String> = fs::list_dir(&folder)
        .ok()?
        .into_iter()
        .map(|entry| entry.name)
        .filter(|name| !name.starts_with('.') || pattern.starts_with('.'))
        .filter(|name| matches(pattern.as_bytes(), name.as_bytes()))
        .collect();
    if names.is_empty() {
        return None;
    }
    names.sort();
    Some(
        names
            .into_iter()
            .map(|name| {
                let mut path = String::from(dir);
                path.push_str(&name);
                path
            })
            .collect(),
    )
}

fn has_wildcard(text: &str) -> bool {
    text.contains(['*', '?'])
}

/// True if `name` matches `pattern`. A `*` first tries to stand for nothing, then for one more
/// character each time the rest does not match.
pub fn matches(pattern: &[u8], name: &[u8]) -> bool {
    match (pattern.first(), name.first()) {
        (None, None) => true,
        (Some(b'*'), _) => {
            matches(&pattern[1..], name) || (!name.is_empty() && matches(pattern, &name[1..]))
        }
        (Some(b'?'), Some(_)) => matches(&pattern[1..], &name[1..]),
        (Some(p), Some(n)) if p == n => matches(&pattern[1..], &name[1..]),
        _ => false,
    }
}
