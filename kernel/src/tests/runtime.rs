use crate::{services::console::ConsoleClient, trace_info, trace_warn};
use alloc::format;

/// Reusable description of a runtime test case.
pub struct TestCase {
    pub name: &'static str,
    pub description: &'static str,
    pub run: fn() -> bool,
}

/// List available cases for a category to the console (for interactive discovery).
pub fn list_cases(
    category_label: &str,
    command_name: &str,
    cases: &[TestCase],
    console: &ConsoleClient,
) {
    console.write_line(&format!(
        "{} tests (use 'utest {} <case>' to run one):",
        category_label, command_name
    ));
    for case in cases {
        console.write_line(&format!("  {:<12} - {}", case.name, case.description));
    }
}

/// Execute a suite of cases, optionally filtering to a single case.
pub fn run_suite(
    category_tag: &str,
    command_name: &str,
    selection: Option<&str>,
    cases: &[TestCase],
) -> bool {
    if let Some(requested) = selection.filter(|name| *name != "all") {
        if let Some(case) = cases.iter().find(|case| case.name == requested) {
            return run_case(category_tag, case);
        } else {
            trace_warn!(
                "[UTEST][{}] unknown case '{}', use 'utest {} list' to inspect",
                category_tag,
                requested,
                command_name
            );
            return false;
        }
    }

    let mut passed = 0;
    for case in cases {
        if run_case(category_tag, case) {
            passed += 1;
        }
    }

    trace_info!(
        "[UTEST][{}] summary: {}/{} passed",
        category_tag,
        passed,
        cases.len()
    );
    passed == cases.len()
}

fn run_case(category_tag: &str, case: &TestCase) -> bool {
    trace_info!("[UTEST][{}] {} ...", category_tag, case.name);
    let success = (case.run)();
    if success {
        trace_info!("[UTEST][{}] {} ok", category_tag, case.name);
    } else {
        trace_warn!("[UTEST][{}] {} FAILED", category_tag, case.name);
    }
    success
}
