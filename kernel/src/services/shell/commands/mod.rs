mod debug;
mod fs;
mod system;
mod test;

pub use debug::DebugCommand;
pub use fs::FsCommand;
pub use system::SystemCommand;
pub use test::TestCommand;

use crate::services::shell::registry::CommandRegistry;

/// Initialize and register all shell commands
pub fn init_commands(registry: &mut CommandRegistry) {
    registry.register(DebugCommand);
    registry.register(FsCommand);
    registry.register(TestCommand);
    registry.register(SystemCommand);
}
