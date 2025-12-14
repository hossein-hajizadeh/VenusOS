#![no_std]
#![no_main]
#![feature(abi_x86_interrupt, alloc_error_handler)]
#![allow(
    dead_code,
    unused_imports,
    unused_mut,
    unused_parens,
    function_casts_as_integer,
    static_mut_refs
)]

extern crate alloc;

// #[path = "../../apps/mod.rs"]
// mod apps;
mod arch;
mod bootinfo;
mod drivers;
mod fs;
mod kernel_core;
mod libs;
mod services;

use core::{alloc::Layout, panic::PanicInfo};
use kernel_core::memory::{bump::BumpAllocator, init as memory_init};
use kernel_core::process;
use kernel_core::scheduler;
use services::console::ConsoleClient;
use x86_64::instructions::interrupts;

#[global_allocator]
static GLOBAL_ALLOCATOR: BumpAllocator = BumpAllocator::new();

#[no_mangle]
pub extern "C" fn kmain(multiboot_magic: u32, multiboot_info_addr: u64) -> ! {
    drivers::serial::init();
    trace_info!("[BOOT] VenusOS init start v2.");

    let boot_summary = bootinfo::parse(multiboot_magic, multiboot_info_addr);
    let _console = init_console();
    trace_info!("[BOOT] VenusOS starting");
    //memory_init::log_boot_summary(&boot_summary);
    arch::x86_64::init();
    memory_init::init(&boot_summary);
    start_runtime();
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    if let Some(location) = info.location() {
        trace_error!(
            "[PANIC] {}:{}:{} {}",
            location.file(),
            location.line(),
            location.column(),
            info
        );
    } else {
        trace_error!("[PANIC] {}", info);
    }
    drivers::serial::write_str("[PANIC] system halted\n");
    loop {
        unsafe {
            core::arch::asm!("cli; hlt");
        }
    }
}

#[alloc_error_handler]
fn alloc_error(layout: Layout) -> ! {
    trace_warn!("allocation error: {:?}", layout);
    loop {
        unsafe {
            core::arch::asm!("hlt");
        }
    }
}

fn init_console() -> ConsoleClient {
    services::init_services().expect("failed to init core services");
    let console = ConsoleClient::connect().expect("console service unavailable");
    console.clear();
    console.blink();
    console.writeline("Booting VenusOS...");
    console
}

fn start_runtime() -> ! {
    drivers::keyboard::init();
    scheduler::init();
    drivers::timer::init();
    drivers::disk::init();
    drivers::disk::self_test();
    fs::simple::init();
    trace_info!("[BOOT] VenusOS starting1");

    interrupts::enable();
    trace_info!("[BOOT] VenusOS starting1");

    scheduler::spawn(services::shell::start).expect("failed to create shell thread");
    scheduler::spawn(services::shell::status_thread).expect("failed to create status thread");
    scheduler::start();
}

fn prompt_for_username(console: &ConsoleClient) {
    const PROMPT_ROW: usize = 2;
    const GREETING_ROW: usize = PROMPT_ROW + 1;
    const PROMPT_TEXT: &str = "Enter your name: ";

    console.clear_row(PROMPT_ROW);
    console.clear_row(GREETING_ROW);
    console.set_position(PROMPT_ROW, 0);
    trace_info!("[PROMPT] Enter your name:");

    let mut buffer = [0u8; 64];
    let len = console.read_line(PROMPT_TEXT, &mut buffer);
    let entered = core::str::from_utf8(&buffer[..len]).unwrap_or("friend");
    let entered = if entered.is_empty() {
        "friend"
    } else {
        entered
    };
    console.clear_row(GREETING_ROW);
    console.set_position(GREETING_ROW, 0);
    console.write("Welcome, ");
    console.write(entered);
    console.write("!\n");

    trace_info!("[BOOT] Welcome, {}!", entered);
}

/// Exit the current process with the given exit code
///
/// This function never returns - it terminates the current process
/// and transfers control back to the scheduler.
#[no_mangle]
pub extern "C" fn process_exit(exit_code: i32) -> ! {
    process::process_exit(exit_code)
}
