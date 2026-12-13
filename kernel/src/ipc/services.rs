use core::{
    hint::spin_loop,
    sync::atomic::{AtomicBool, AtomicU16, Ordering},
};

pub const MAX_SERVICES: usize = 16;

static REGISTRY_LOCK: AtomicBool = AtomicBool::new(false);
static NEXT_ID: AtomicU16 = AtomicU16::new(1);
static mut SERVICE_REGISTRY: [Option<ServiceEntry>; MAX_SERVICES] = [None; MAX_SERVICES];

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ServiceId(u16);

#[derive(Copy, Clone, Debug)]
pub struct ServiceHandle {
    id: ServiceId,
}

#[derive(Clone, Copy)]
struct ServiceEntry {
    id: ServiceId,
    descriptor: ServiceDescriptor,
}

pub type ServiceResult<T> = Result<T, ServiceError>;

pub type ServiceHandler = fn(ServiceMessage<'_>) -> ServiceResult<ServiceResponse<'_>>;

#[derive(Clone, Copy)]
pub struct ServiceDescriptor {
    pub name: &'static str,
    pub handler: ServiceHandler,
}

pub struct ServiceMessage<'a> {
    pub opcode: u16,
    pub value: usize,
    pub aux: usize,
    pub str0: Option<&'a str>,
    pub bytes: Option<&'a [u8]>,
    pub buffer: Option<&'a mut [u8]>,
}

impl<'a> ServiceMessage<'a> {
    pub fn new(opcode: u16) -> Self {
        Self {
            opcode,
            value: 0,
            aux: 0,
            str0: None,
            bytes: None,
            buffer: None,
        }
    }

    pub fn with_str(mut self, text: &'a str) -> Self {
        self.str0 = Some(text);
        self
    }

    #[allow(dead_code)] // not called yet
    pub fn with_bytes(mut self, bytes: &'a [u8]) -> Self {
        self.bytes = Some(bytes);
        self
    }

    pub fn with_buffer(mut self, buffer: &'a mut [u8]) -> Self {
        self.buffer = Some(buffer);
        self
    }

    pub fn with_value(mut self, value: usize) -> Self {
        self.value = value;
        self
    }

    pub fn with_aux(mut self, aux: usize) -> Self {
        self.aux = aux;
        self
    }
}

pub enum ServiceResponse<'a> {
    None,
    Usize(usize),
    #[allow(dead_code)] // error variant kept for completeness
    Str(&'a str),
    #[allow(dead_code)] // error variant kept for completeness
    Bytes(&'a [u8]),
}

#[derive(Debug)]
pub enum ServiceError {
    NotFound,
    RegistryFull,
    InvalidPayload,
}

impl ServiceId {
    pub const fn new(raw: u16) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u16 {
        self.0
    }
}

impl ServiceHandle {
    pub const fn new(id: ServiceId) -> Self {
        Self { id }
    }

    pub const fn id(self) -> ServiceId {
        self.id
    }

    pub fn call<'a>(self, message: ServiceMessage<'a>) -> ServiceResult<ServiceResponse<'a>> {
        send(self.id, message)
    }
}

pub fn register_service(descriptor: ServiceDescriptor) -> ServiceResult<ServiceHandle> {
    let id = next_service_id();
    let mut inserted = false;
    with_registry(|registry| {
        for slot in registry.iter_mut() {
            if slot.is_none() {
                *slot = Some(ServiceEntry { id, descriptor });
                inserted = true;
                break;
            }
        }
    });

    if inserted {
        Ok(ServiceHandle::new(id))
    } else {
        Err(ServiceError::RegistryFull)
    }
}

pub fn find_service(name: &str) -> Option<ServiceHandle> {
    let mut handle = None;
    with_registry(|registry| {
        for entry in registry.iter() {
            if let Some(entry) = entry {
                if entry.descriptor.name == name {
                    handle = Some(ServiceHandle::new(entry.id));
                    break;
                }
            }
        }
    });
    handle
}

pub fn send<'a>(
    target: ServiceId,
    message: ServiceMessage<'a>,
) -> ServiceResult<ServiceResponse<'a>> {
    let descriptor = lookup_descriptor(target).ok_or(ServiceError::NotFound)?;
    (descriptor.handler)(message)
}

fn lookup_descriptor(target: ServiceId) -> Option<ServiceDescriptor> {
    let mut descriptor = None;
    with_registry(|registry| {
        for entry in registry.iter() {
            if let Some(entry) = entry {
                if entry.id == target {
                    descriptor = Some(entry.descriptor);
                    break;
                }
            }
        }
    });
    descriptor
}

fn next_service_id() -> ServiceId {
    let raw = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    ServiceId::new(raw)
}

fn with_registry<F, R>(f: F) -> R
where
    F: FnOnce(&mut [Option<ServiceEntry>; MAX_SERVICES]) -> R,
{
    while REGISTRY_LOCK
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        spin_loop();
    }

    let result = f(unsafe { &mut SERVICE_REGISTRY });
    REGISTRY_LOCK.store(false, Ordering::Release);
    result
}
