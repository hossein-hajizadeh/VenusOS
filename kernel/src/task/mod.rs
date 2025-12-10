use crate::kernel_core::scheduler;

pub fn create(entry: scheduler::ThreadFn) -> Result<scheduler::TaskId, scheduler::SpawnError> {
    scheduler::spawn(entry)
}
