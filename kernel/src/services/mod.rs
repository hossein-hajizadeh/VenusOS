pub mod console;
pub mod shell;

use crate::kernel_core::ipc::ServiceResult;

pub fn init_services() -> ServiceResult<()> {
    console::init()?;
    Ok(())
}
