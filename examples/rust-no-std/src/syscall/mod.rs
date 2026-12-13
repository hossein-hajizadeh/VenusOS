//! System call wrappers shared by the welcome app and the programs in `bin/`. Each program
//! uses only some of them.
#![allow(dead_code)]

pub mod console;
pub mod fs;
pub mod process;

mod raw;
