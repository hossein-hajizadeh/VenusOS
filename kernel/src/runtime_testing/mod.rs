use crate::services::console::ConsoleClient;
use spin::Once;

pub mod demo_elf;
pub mod helpers;
pub mod registry;
pub mod suites;
pub mod user_processes;

/// Reusable description of a runtime test case.
pub struct TestCase {
    pub name: &'static str,
    pub description: &'static str,
    pub run: fn() -> bool,
}

/// Descriptor for a runtime test suite (e.g., filesystem).
pub struct TestSuite {
    pub name: &'static str,
    pub description: &'static str,
    #[allow(dead_code)] // kept for debugging
    pub category_label: &'static str,
    pub category_tag: &'static str,
    pub cases: &'static [TestCase],
}

impl TestSuite {
    pub fn list_cases(&self, console: &ConsoleClient) {
        helpers::list_cases(self.cases, console);
    }

    pub fn run_cases(&self, selection: Option<&str>) -> bool {
        helpers::run_suite(self.category_tag, self.name, selection, self.cases)
    }
}

static REGISTER_ONCE: Once<()> = Once::new();

/// Ensure all built-in suites are registered with the runtime registry.
pub fn ensure_registry_ready() {
    REGISTER_ONCE.call_once(|| {
        registry::register_suite(&suites::fs::SUITE);
        registry::register_suite(&suites::arch::SUITE);
        registry::register_suite(&suites::memory::FRAME_SUITE);
        registry::register_suite(&suites::memory::PAGING_SUITE);
        registry::register_suite(&suites::process::ADDRESS_SPACE_SUITE);
        registry::register_suite(&suites::process::CREATE_SUITE);
    });
}
