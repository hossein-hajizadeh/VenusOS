use spin::Once;

pub mod registry;
pub mod runtime;
pub mod suites;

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
