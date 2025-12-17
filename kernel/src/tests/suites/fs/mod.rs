use crate::{
    drivers::disk::SECTOR_SIZE,
    fs,
    services::console::ConsoleClient,
    tests::{
        registry::UTestSuite,
        runtime::{self, TestCase},
    },
    trace_warn,
};
use alloc::{vec, vec::Vec};

const BASIC_FILE: &str = "__utest_fs_basic";
const MULTI_FILE: &str = "__utest_fs_multi";
const OVERWRITE_FILE: &str = "__utest_fs_overwrite";

const FS_CASES: &[TestCase] = &[
    TestCase {
        name: "basic",
        description: "write/read/delete small file",
        run: run_basic_roundtrip,
    },
    TestCase {
        name: "multisector",
        description: "verify multi-sector file io",
        run: run_multi_sector_roundtrip,
    },
    TestCase {
        name: "overwrite",
        description: "writing same file twice updates contents",
        run: run_overwrite_flow,
    },
];

pub static SUITE: UTestSuite = UTestSuite {
    name: "fs",
    description: "Filesystem validations",
    list: list_cases,
    run,
};

/// Print available filesystem tests to the console.
pub fn list_cases(console: &ConsoleClient) {
    runtime::list_cases("Filesystem", "fs", FS_CASES, console);
}

/// Run filesystem tests, logging progress via serial trace output.
pub fn run(selection: Option<&str>) -> bool {
    runtime::run_suite("FS", "fs", selection, FS_CASES)
}

fn run_basic_roundtrip() -> bool {
    cleanup(BASIC_FILE);

    let data = b"venus-utest-basic";
    if let Err(err) = fs::simple::write_file(BASIC_FILE, data) {
        report_fs_error("write basic file", err);
        return false;
    }

    let mut buffer = Vec::new();
    if let Err(err) = fs::simple::read_file(BASIC_FILE, &mut buffer) {
        report_fs_error("read basic file", err);
        cleanup(BASIC_FILE);
        return false;
    }

    if buffer.as_slice() != data {
        trace_warn!("[UTEST][FS] basic mismatch between written and read data");
        cleanup(BASIC_FILE);
        return false;
    }

    if !check_listed_length(BASIC_FILE, data.len() as u32) {
        cleanup(BASIC_FILE);
        return false;
    }

    match fs::simple::delete_file(BASIC_FILE) {
        Ok(()) => {}
        Err(err) => {
            report_fs_error("delete basic file", err);
            return false;
        }
    }

    match fs::simple::read_file(BASIC_FILE, &mut buffer) {
        Err(fs::simple::FsError::NotFound) => {}
        Ok(()) => {
            trace_warn!("[UTEST][FS] basic file still readable after delete");
            return false;
        }
        Err(err) => {
            report_fs_error("validate delete basic file", err);
            return false;
        }
    }

    true
}

fn run_multi_sector_roundtrip() -> bool {
    cleanup(MULTI_FILE);
    let mut data = Vec::new();
    data.resize(SECTOR_SIZE * 2 + 37, 0);
    for (idx, byte) in data.iter_mut().enumerate() {
        *byte = (idx as u8).wrapping_mul(13).wrapping_add(7);
    }

    if let Err(err) = fs::simple::write_file(MULTI_FILE, &data) {
        report_fs_error("write multi-sector", err);
        return false;
    }

    if !check_listed_length(MULTI_FILE, data.len() as u32) {
        cleanup(MULTI_FILE);
        return false;
    }

    let mut buffer = Vec::new();
    if let Err(err) = fs::simple::read_file(MULTI_FILE, &mut buffer) {
        report_fs_error("read multi-sector", err);
        cleanup(MULTI_FILE);
        return false;
    }

    if buffer != data {
        trace_warn!("[UTEST][FS] multi-sector read data mismatch");
        cleanup(MULTI_FILE);
        return false;
    }

    cleanup(MULTI_FILE);
    true
}

fn run_overwrite_flow() -> bool {
    cleanup(OVERWRITE_FILE);

    let first = vec![0xAA; 128];
    if let Err(err) = fs::simple::write_file(OVERWRITE_FILE, &first) {
        report_fs_error("write initial overwrite file", err);
        return false;
    }

    let second = vec![0x55; 32];
    if let Err(err) = fs::simple::write_file(OVERWRITE_FILE, &second) {
        report_fs_error("rewrite overwrite file", err);
        cleanup(OVERWRITE_FILE);
        return false;
    }

    if !check_listed_length(OVERWRITE_FILE, second.len() as u32) {
        cleanup(OVERWRITE_FILE);
        return false;
    }

    let mut buffer = Vec::new();
    if let Err(err) = fs::simple::read_file(OVERWRITE_FILE, &mut buffer) {
        report_fs_error("read overwrite file", err);
        cleanup(OVERWRITE_FILE);
        return false;
    }

    if buffer != second {
        trace_warn!("[UTEST][FS] overwrite file contents did not update");
        cleanup(OVERWRITE_FILE);
        return false;
    }

    cleanup(OVERWRITE_FILE);
    true
}

fn cleanup(name: &str) {
    match fs::simple::delete_file(name) {
        Ok(()) => {}
        Err(fs::simple::FsError::NotFound) => {}
        Err(err) => report_fs_error("cleanup", err),
    }
}

fn check_listed_length(name: &str, expected: u32) -> bool {
    let mut found = None;
    if let Err(err) = fs::simple::list_files(|n, size| {
        if n == name {
            found = Some(size);
        }
    }) {
        report_fs_error("list files", err);
        return false;
    }

    match found {
        Some(actual) if actual == expected => true,
        Some(actual) => {
            trace_warn!(
                "[UTEST][FS] {} length mismatch (expected {}, got {})",
                name,
                expected,
                actual
            );
            false
        }
        None => {
            trace_warn!("[UTEST][FS] {} missing from directory listing", name);
            false
        }
    }
}

fn report_fs_error(context: &str, err: fs::simple::FsError) {
    trace_warn!("[UTEST][FS] {} error: {:?}", context, err);
}
