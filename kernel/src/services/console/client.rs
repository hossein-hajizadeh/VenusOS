use crate::kernel_core::ipc::{
    ServiceError, ServiceHandle, ServiceMessage, ServiceResponse, ServiceResult,
};

use super::{
    capture,
    service::{service_handle, ConsoleOpcode},
};

#[derive(Clone, Copy)]
pub struct ConsoleClient {
    handle: ServiceHandle,
}

impl ConsoleClient {
    pub fn connect() -> ServiceResult<Self> {
        let handle = service_handle().ok_or(ServiceError::NotFound)?;
        Ok(Self { handle })
    }

    pub fn clear(&self) {
        let _ = self
            .handle
            .call(ServiceMessage::new(ConsoleOpcode::Clear.as_u16()));
    }

    pub fn blink(&self) {
        let _ = self
            .handle
            .call(ServiceMessage::new(ConsoleOpcode::Blink.as_u16()));
    }

    // write, write_line and writeline go into the task's capture instead of onto the screen
    // when it has one (`capture.rs`); the rest always works on the screen.

    pub fn write(&self, text: &str) {
        if capture::write(text) {
            return;
        }
        let _ = self
            .handle
            .call(ServiceMessage::new(ConsoleOpcode::Write.as_u16()).with_str(text));
    }

    pub fn write_line(&self, text: &str) {
        if capture::write(&alloc::format!("{}\n", text)) {
            return;
        }
        let _ = self
            .handle
            .call(ServiceMessage::new(ConsoleOpcode::WriteLine.as_u16()).with_str(text));
    }

    pub fn writeline(&self, text: &str) {
        if capture::write(&alloc::format!("{}\n", text)) {
            return;
        }
        let _ = self
            .handle
            .call(ServiceMessage::new(ConsoleOpcode::Writeline.as_u16()).with_str(text));
    }

    #[allow(dead_code)] // not called yet
    pub fn clear_row(&self, row: usize) {
        let _ = self
            .handle
            .call(ServiceMessage::new(ConsoleOpcode::ClearRow.as_u16()).with_value(row));
    }

    pub fn set_position(&self, row: usize, col: usize) {
        let _ = self.handle.call(
            ServiceMessage::new(ConsoleOpcode::SetPosition.as_u16())
                .with_value(row)
                .with_aux(col),
        );
    }

    pub fn write_str_at(&self, row: usize, col: usize, text: &str) {
        let _ = self.handle.call(
            ServiceMessage::new(ConsoleOpcode::WriteAt.as_u16())
                .with_value(row)
                .with_aux(col)
                .with_str(text),
        );
    }

    #[allow(dead_code)] // not called yet
    pub fn write_char_at(&self, row: usize, col: usize, ch: char) {
        let byte = [ch as u8];
        let _ = self.handle.call(
            ServiceMessage::new(ConsoleOpcode::WriteCharAt.as_u16())
                .with_value(row)
                .with_aux(col)
                .with_bytes(&byte),
        );
    }

    pub fn read_line(&self, prompt: &str, buffer: &mut [u8]) -> usize {
        match self.handle.call(
            ServiceMessage::new(ConsoleOpcode::ReadLine.as_u16())
                .with_str(prompt)
                .with_buffer(buffer),
        ) {
            Ok(ServiceResponse::Usize(len)) => len,
            _ => 0,
        }
    }
}
