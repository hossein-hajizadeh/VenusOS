use core::sync::atomic::{AtomicU16, Ordering};

use crate::diagnostics::trace::{self, Level};
use crate::input::ScreenHooks;
use crate::ipc::services::{
    self, ServiceDescriptor, ServiceError, ServiceHandle, ServiceId, ServiceMessage,
    ServiceResponse, ServiceResult,
};

use super::input;
use super::state;

const SERVICE_NAME: &str = "console";

#[repr(u16)]
pub(super) enum ConsoleOpcode {
    Clear = 1,
    ClearRow,
    SetPosition,
    Write,
    WriteLine,
    Writeline,
    Blink,
    ReadLine,
    WriteAt,
    WriteCharAt,
    ScrollPageUp,
    ScrollPageDown,
}

impl ConsoleOpcode {
    pub(super) const fn as_u16(self) -> u16 {
        self as u16
    }

    fn from_u16(raw: u16) -> Option<Self> {
        match raw {
            x if x == Self::Clear as u16 => Some(Self::Clear),
            x if x == Self::ClearRow as u16 => Some(Self::ClearRow),
            x if x == Self::SetPosition as u16 => Some(Self::SetPosition),
            x if x == Self::Write as u16 => Some(Self::Write),
            x if x == Self::WriteLine as u16 => Some(Self::WriteLine),
            x if x == Self::Writeline as u16 => Some(Self::Writeline),
            x if x == Self::Blink as u16 => Some(Self::Blink),
            x if x == Self::ReadLine as u16 => Some(Self::ReadLine),
            x if x == Self::WriteAt as u16 => Some(Self::WriteAt),
            x if x == Self::WriteCharAt as u16 => Some(Self::WriteCharAt),
            x if x == Self::ScrollPageUp as u16 => Some(Self::ScrollPageUp),
            x if x == Self::ScrollPageDown as u16 => Some(Self::ScrollPageDown),
            _ => None,
        }
    }
}

static SERVICE_ID: AtomicU16 = AtomicU16::new(0);

pub fn init() -> ServiceResult<()> {
    state::init_vga();
    let descriptor = ServiceDescriptor {
        name: SERVICE_NAME,
        handler: handle_console_message,
    };
    let handle = services::register_service(descriptor)?;
    let id = handle.id().raw();
    SERVICE_ID.store(id, Ordering::Release);
    crate::input::set_screen_hooks(ScreenHooks {
        scroll_page,
        move_pointer,
    });
    trace::set_screen(show_log_line);
    Ok(())
}

fn scroll_page(up: bool) {
    if up {
        state::scroll_up_page();
    } else {
        state::scroll_down_page();
    }
}

/// The mouse pointer is the cell under it with its colours swapped.
fn move_pointer(from: Option<(usize, usize)>, (row, col): (usize, usize)) {
    if let Some((row, col)) = from {
        state::restore_cell(row, col);
    }
    state::invert_cell(row, col);
}

fn show_log_line(level: Level, message: &str) {
    state::write("[");
    state::write(level.as_str());
    state::write("] ");
    state::write_line(message);
}

pub(super) fn service_handle() -> Option<ServiceHandle> {
    let id = SERVICE_ID.load(Ordering::Acquire);
    if id != 0 {
        return Some(ServiceHandle::new(ServiceId::new(id)));
    }
    let handle = services::find_service(SERVICE_NAME)?;
    SERVICE_ID.store(handle.id().raw(), Ordering::Release);
    Some(handle)
}

fn handle_console_message(message: ServiceMessage<'_>) -> ServiceResult<ServiceResponse<'_>> {
    let opcode = ConsoleOpcode::from_u16(message.opcode).ok_or(ServiceError::InvalidPayload)?;
    match opcode {
        ConsoleOpcode::Clear => {
            state::clear();
            Ok(ServiceResponse::None)
        }
        ConsoleOpcode::ClearRow => {
            state::clear_row(message.value);
            Ok(ServiceResponse::None)
        }
        ConsoleOpcode::SetPosition => {
            state::set_position(message.value, message.aux);
            Ok(ServiceResponse::None)
        }
        ConsoleOpcode::Write => {
            if let Some(text) = message.str0 {
                state::write(text);
                Ok(ServiceResponse::None)
            } else {
                Err(ServiceError::InvalidPayload)
            }
        }
        ConsoleOpcode::WriteLine => {
            if let Some(text) = message.str0 {
                state::write_line(text);
                Ok(ServiceResponse::None)
            } else {
                Err(ServiceError::InvalidPayload)
            }
        }
        ConsoleOpcode::Writeline => {
            if let Some(text) = message.str0 {
                state::writeline(text);
                Ok(ServiceResponse::None)
            } else {
                Err(ServiceError::InvalidPayload)
            }
        }
        ConsoleOpcode::Blink => {
            state::blink();
            Ok(ServiceResponse::None)
        }
        ConsoleOpcode::ReadLine => {
            let prompt = message.str0.ok_or(ServiceError::InvalidPayload)?;
            let buffer = message.buffer.ok_or(ServiceError::InvalidPayload)?;
            let len = input::read_line(prompt, buffer);
            Ok(ServiceResponse::Usize(len))
        }
        ConsoleOpcode::WriteAt => {
            if let Some(text) = message.str0 {
                state::write_str_at(message.value, message.aux, text);
                Ok(ServiceResponse::None)
            } else {
                Err(ServiceError::InvalidPayload)
            }
        }

        ConsoleOpcode::WriteCharAt => {
            if let Some(bytes) = message.bytes {
                if let Some(&byte) = bytes.first() {
                    state::write_char_at(message.value, message.aux, byte as char);
                    return Ok(ServiceResponse::None);
                }
            }
            Err(ServiceError::InvalidPayload)
        }
        ConsoleOpcode::ScrollPageUp => {
            state::scroll_up_page();
            Ok(ServiceResponse::None)
        }
        ConsoleOpcode::ScrollPageDown => {
            state::scroll_down_page();
            Ok(ServiceResponse::None)
        }
    }
}
