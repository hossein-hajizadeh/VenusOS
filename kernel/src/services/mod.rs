pub mod console;
pub mod shell;
pub mod status;

use crate::ipc::services::ServiceResult;

pub fn init_services() -> ServiceResult<()> {
    console::init()?;
    Ok(())
}
