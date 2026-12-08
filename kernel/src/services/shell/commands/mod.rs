mod app;
mod debug;
mod fs;
mod rest;
mod runtime_testing;
mod system;
mod test;

pub use app::{run_program, AppCommand, PathCommand, WelcomeAppCommand};
pub use debug::DebugCommand;
pub use fs::{CdCommand, FsCommand, PwdCommand};
pub use rest::RestCommand;
pub use runtime_testing::RuntimeTestingCommand;
pub use system::SystemCommand;
pub use test::TestCommand;

use crate::services::shell::registry::CommandRegistry;

/// Initialize and register all shell commands
pub fn init_commands(registry: &mut CommandRegistry) {
    registry.register(AppCommand);
    registry.register(WelcomeAppCommand);
    registry.register(DebugCommand);
    registry.register(FsCommand);
    registry.register(CdCommand);
    registry.register(PwdCommand);
    registry.register(PathCommand);
    registry.register(TestCommand);
    registry.register(RuntimeTestingCommand);
    registry.register(SystemCommand);
    registry.register(RestCommand);
}
