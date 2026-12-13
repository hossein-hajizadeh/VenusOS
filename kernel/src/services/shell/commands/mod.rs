mod app;
mod debug;
mod fs;
mod rest;
mod runtime_testing;
mod system;
mod test;
mod vars;

pub use app::{
    default_stdio, finish, is_script, run_program, start_program, AppCommand, KillCommand, Launch,
    PathCommand, WelcomeAppCommand,
};
pub use debug::DebugCommand;
pub use fs::{CdCommand, FileShortcut, FsCommand, PwdCommand};
pub use rest::RestCommand;
pub use runtime_testing::RuntimeTestingCommand;
pub use system::SystemCommand;
pub use test::TestCommand;
pub use vars::{EchoCommand, HistoryCommand, SetCommand, UnsetCommand};

use crate::services::shell::registry::CommandRegistry;

/// Initialize and register all shell commands
pub fn init_commands(registry: &mut CommandRegistry) {
    registry.register(AppCommand);
    registry.register(WelcomeAppCommand);
    registry.register(KillCommand);
    registry.register(DebugCommand);
    registry.register(FsCommand);
    for shortcut in FileShortcut::ALL {
        registry.register(shortcut);
    }
    registry.register(CdCommand);
    registry.register(PwdCommand);
    registry.register(PathCommand);
    registry.register(SetCommand::new("set"));
    registry.register(SetCommand::new("export"));
    registry.register(UnsetCommand);
    registry.register(EchoCommand);
    registry.register(HistoryCommand);
    registry.register(TestCommand);
    registry.register(RuntimeTestingCommand);
    registry.register(SystemCommand);
    registry.register(RestCommand);
}
