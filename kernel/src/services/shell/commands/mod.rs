mod app;
mod debug;
mod fs;
mod runtime_testing;
mod system;
mod test;

pub use app::WelcomeAppCommand;
pub use debug::DebugCommand;
pub use fs::FsCommand;
pub use runtime_testing::RuntimeTestingCommand;
pub use system::SystemCommand;
pub use test::TestCommand;

use crate::services::shell::registry::CommandRegistry;

/// Initialize and register all shell commands
pub fn init_commands(registry: &mut CommandRegistry) {
    registry.register(WelcomeAppCommand);
    registry.register(DebugCommand);
    registry.register(FsCommand);
    registry.register(TestCommand);
    registry.register(RuntimeTestingCommand);
    registry.register(SystemCommand);
}
