use alloc::{
    string::{String, ToString},
    vec::Vec,
};
use core::cmp;

use super::registry::{CommandHandler, CommandRegistry};

#[derive(Clone, Copy)]
pub struct CompletionItem<'a> {
    pub key: &'a str,
    pub value: &'a str,
}

impl<'a> CompletionItem<'a> {
    pub const fn new(key: &'a str, value: &'a str) -> Self {
        Self { key, value }
    }
}

pub fn complete_phrases(line: &str, phrases: &[&str]) -> Option<String> {
    if line.is_empty() {
        return None;
    }

    let mut matches: Vec<&str> = phrases
        .iter()
        .copied()
        .filter(|phrase| phrase.starts_with(line))
        .collect();

    if matches.is_empty() {
        return None;
    }

    matches.sort_unstable();

    if matches.len() == 1 {
        return Some(ensure_trailing_space(matches[0]));
    }

    let lcp = longest_common_prefix(&matches);
    if lcp > line.len() {
        return Some(matches[0][..lcp].to_string());
    }

    None
}

pub fn complete_mapped(line: &str, items: &[CompletionItem<'_>]) -> Option<String> {
    if line.is_empty() {
        return None;
    }

    let mut matches: Vec<&CompletionItem<'_>> = items
        .iter()
        .filter(|item| item.key.starts_with(line))
        .collect();

    if matches.is_empty() {
        return None;
    }

    matches.sort_by(|a, b| a.key.cmp(b.key));

    if matches.len() == 1 {
        return Some(ensure_trailing_space(matches[0].value));
    }

    let keys: Vec<&str> = matches.iter().map(|entry| entry.key).collect();
    let lcp = longest_common_prefix(&keys);
    if lcp > line.len() {
        return Some(keys[0][..lcp].to_string());
    }

    None
}

pub fn complete_registry_line(registry: &CommandRegistry, line: &str) -> Option<String> {
    let leading_ws = line.bytes().take_while(|b| b.is_ascii_whitespace()).count();
    let remainder = &line[leading_ws..];

    if remainder.is_empty() {
        return None;
    }

    let (command_fragment, after_fragment) = split_first_token(remainder);
    if command_fragment.is_empty() {
        return None;
    }

    let mut matches: Vec<&'static str> = registry
        .iter()
        .map(|(name, _)| name)
        .filter(|name| name.starts_with(command_fragment))
        .collect();

    if matches.is_empty() {
        return None;
    }

    matches.sort_unstable();
    let prefix = &line[..leading_ws];

    if matches.len() == 1 {
        let matched = matches[0];
        if matched == command_fragment {
            if let Some((_, handler)) = registry.iter().find(|(name, _)| *name == matched) {
                if let Some(completed_line) = handler.complete(remainder) {
                    let mut result = String::with_capacity(prefix.len() + completed_line.len());
                    result.push_str(prefix);
                    result.push_str(&completed_line);
                    return Some(result);
                }
            }

            if after_fragment.is_empty() {
                let mut result = String::from(prefix);
                result.push_str(matched);
                result.push(' ');
                return Some(result);
            }

            return None;
        } else {
            let mut result = String::from(prefix);
            result.push_str(matched);
            if !result.ends_with(' ') {
                result.push(' ');
            }
            return Some(result);
        }
    }

    let lcp = longest_common_prefix(&matches);
    if lcp > command_fragment.len() {
        let mut result = String::from(prefix);
        result.push_str(&matches[0][..lcp]);
        if !result.ends_with(' ') {
            result.push(' ');
        }
        return Some(result);
    }

    None
}

fn split_first_token(s: &str) -> (&str, &str) {
    for (idx, ch) in s.char_indices() {
        if ch.is_ascii_whitespace() {
            return (&s[..idx], &s[idx..]);
        }
    }
    (s, "")
}

fn longest_common_prefix(entries: &[&str]) -> usize {
    if entries.is_empty() {
        return 0;
    }

    let first = entries[0].as_bytes();
    let mut prefix_len = first.len();

    for entry in entries.iter().skip(1) {
        let bytes = entry.as_bytes();
        let limit = cmp::min(prefix_len, bytes.len());
        let mut i = 0;
        while i < limit && first[i] == bytes[i] {
            i += 1;
        }
        prefix_len = i;
        if prefix_len == 0 {
            break;
        }
    }

    prefix_len
}

fn ensure_trailing_space(s: &str) -> String {
    let mut out = String::from(s);
    if !out.ends_with(' ') {
        out.push(' ');
    }
    out
}
