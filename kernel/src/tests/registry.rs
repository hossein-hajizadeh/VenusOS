use crate::services::console::ConsoleClient;
use alloc::collections::BTreeMap;
use spin::{Mutex, Once};

/// Descriptor for a runtime test suite (e.g., filesystem).
pub struct UTestSuite {
    pub name: &'static str,
    pub description: &'static str,
    pub list: fn(&ConsoleClient),
    pub run: fn(Option<&str>) -> bool,
}

struct SuiteRegistry {
    suites: BTreeMap<&'static str, &'static UTestSuite>,
}

impl SuiteRegistry {
    fn new() -> Self {
        Self {
            suites: BTreeMap::new(),
        }
    }

    fn register(&mut self, suite: &'static UTestSuite) {
        self.suites.insert(suite.name, suite);
    }

    fn get(&self, name: &str) -> Option<&'static UTestSuite> {
        self.suites.get(name).copied()
    }
}

static SUITE_REGISTRY: Once<Mutex<SuiteRegistry>> = Once::new();

fn registry() -> &'static Mutex<SuiteRegistry> {
    SUITE_REGISTRY.call_once(|| Mutex::new(SuiteRegistry::new()))
}

/// Register a suite so it becomes available to the shell command.
pub fn register_suite(suite: &'static UTestSuite) {
    registry().lock().register(suite);
}

/// Visit each registered suite.
pub fn for_each_suite<F>(mut visit: F)
where
    F: FnMut(&'static UTestSuite),
{
    let guard = registry().lock();
    for suite in guard.suites.values() {
        visit(*suite);
    }
}

/// Retrieve a suite by name.
pub fn get_suite(name: &str) -> Option<&'static UTestSuite> {
    registry().lock().get(name)
}
