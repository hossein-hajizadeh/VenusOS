//! The stack a program finds when it starts, laid out the way Linux does it on x86_64.
//!
//! A C program's startup code (musl's `_start`) reads it to find its arguments, its environment
//! and the "auxiliary vector", a list of facts from the kernel such as where the program headers
//! are. The Rust programs ignore it. From the stack pointer upwards:
//!
//! ```text
//! rsp ->  argc
//!         argv[0] ... argv[argc - 1], 0
//!         envp[0] ... envp[n - 1], 0   ("NAME=value" strings)
//!         auxv: (type, value) pairs, ending with (AT_NULL, 0)
//!         padding
//!         the argument and environment strings and 16 bytes for AT_RANDOM
//! top ->  (end of the stack)
//! ```
//!
//! `rsp` must be a multiple of 16 when the program starts.

use alloc::vec::Vec;

use crate::kernel_core::process::{AddressSpace, AddressSpaceError};

use super::loader::{ElfLoadResult, PROGRAM_HEADER_ENTRY_SIZE};

// Auxiliary vector entry types (from the Linux <elf.h>).
const AT_NULL: u64 = 0;
const AT_PHDR: u64 = 3;
const AT_PHENT: u64 = 4;
const AT_PHNUM: u64 = 5;
const AT_PAGESZ: u64 = 6;
const AT_ENTRY: u64 = 9;
const AT_RANDOM: u64 = 25;

const PAGE_SIZE: u64 = 4096;

/// Write the initial stack below `top` in `space` and return the stack pointer the program
/// starts with. `args` become `argv` (by convention `args[0]` is the program name) and `env`
/// the environment, which C's `getenv` reads.
pub fn build(
    space: &AddressSpace,
    top: u64,
    args: &[&str],
    env: &[&str],
    program: &ElfLoadResult,
) -> Result<u64, AddressSpaceError> {
    // The strings go at the top: the arguments and the environment, each ending in a 0 byte,
    // then 16 bytes for AT_RANDOM.
    let mut strings: Vec<u8> = Vec::new();
    let mut offsets: Vec<usize> = Vec::new();
    for text in args.iter().chain(env) {
        offsets.push(strings.len());
        strings.extend_from_slice(text.as_bytes());
        strings.push(0);
    }
    let random_offset = strings.len();
    strings.extend_from_slice(&random_bytes());

    let strings_at = top - strings.len() as u64;
    let random_at = strings_at + random_offset as u64;

    // The table of 8-byte words that rsp points to.
    let mut words: Vec<u64> = Vec::new();
    words.push(args.len() as u64);
    let (arg_offsets, env_offsets) = offsets.split_at(args.len());
    for offset in arg_offsets {
        words.push(strings_at + *offset as u64);
    }
    words.push(0); // end of argv
    for offset in env_offsets {
        words.push(strings_at + *offset as u64);
    }
    words.push(0); // end of envp
    let mut aux = |kind: u64, value: u64| {
        words.push(kind);
        words.push(value);
    };
    if let Some(phdr) = program.program_headers {
        aux(AT_PHDR, phdr);
    }
    aux(AT_PHENT, PROGRAM_HEADER_ENTRY_SIZE);
    aux(AT_PHNUM, program.program_header_count as u64);
    aux(AT_PAGESZ, PAGE_SIZE);
    aux(AT_ENTRY, program.entry.as_u64());
    aux(AT_RANDOM, random_at);
    aux(AT_NULL, 0);

    let rsp = (strings_at - words.len() as u64 * 8) & !0xF;
    let mut table: Vec<u8> = Vec::with_capacity(words.len() * 8);
    for word in &words {
        table.extend_from_slice(&word.to_le_bytes());
    }

    space.write_user(strings_at, &strings)?;
    space.write_user(rsp, &table)?;
    Ok(rsp)
}

/// 16 bytes for AT_RANDOM; musl takes its stack-protector value from them. They come from the
/// CPU's time-stamp counter, so they differ from run to run but are not secret.
fn random_bytes() -> [u8; 16] {
    let mut out = [0u8; 16];
    for chunk in out.chunks_mut(8) {
        let tsc = unsafe { core::arch::x86_64::_rdtsc() };
        // Mix the bits so two close readings do not look alike.
        let mixed = tsc.wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
        chunk.copy_from_slice(&mixed.to_le_bytes());
    }
    out
}
