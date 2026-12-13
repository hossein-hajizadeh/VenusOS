use crate::{
    arch, bootinfo, drivers, fs, memory, scheduler, services, services::console::ConsoleClient,
    syscall, trace_info,
};
use x86_64::instructions::interrupts;

const ENABLE_DISK_INIT: bool = true;
const ENABLE_CONSOLE_TRACE_AFTER_INIT: bool = true;

/// Initialize the console service and return a console client
pub fn init_console() -> ConsoleClient {
    services::init_services().expect("failed to init core services");
    let console = ConsoleClient::connect().expect("console service unavailable");
    console.clear();
    console.blink();
    console.writeline("Booting VenusOS V8...");
    console
}

/// Start the main runtime after all initialization
pub fn start_runtime() -> ! {
    drivers::keyboard::init();
    scheduler::init();
    drivers::timer::init();
    drivers::rtc::init();
    drivers::pci::init();

    if ENABLE_DISK_INIT {
        drivers::disk::init();
        drivers::disk::self_test();
    }
    drivers::disk::atapi::init();
    fs::mount::set_disk_mount_enabled(ENABLE_DISK_INIT);
    fs::venusfs::init();
    fs::init();
    drivers::mouse::init();

    trace_info!("[BOOT] Runtime initialization complete");

    interrupts::enable();
    trace_info!("[BOOT] Interrupts enabled, starting scheduler");

    scheduler::spawn(services::shell::start).expect("failed to create shell thread");
    if services::status::ENABLED {
        scheduler::spawn(services::status::status_thread).expect("failed to create status thread");
    }
    scheduler::start();
}

/// Interactive username prompt (currently unused but kept for future)
#[allow(dead_code)] // not called yet
pub fn prompt_for_username(console: &ConsoleClient) {
    const PROMPT_ROW: usize = 2;
    const GREETING_ROW: usize = PROMPT_ROW + 1;

    console.clear_row(PROMPT_ROW);
    console.clear_row(GREETING_ROW);
    console.set_position(PROMPT_ROW, 0);
    trace_info!("[PROMPT] Enter your name:");

    let mut buffer = [0u8; 64];
    let len = console.read_line("Enter your name: ", &mut buffer);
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

/// Main kernel entry point (calls from lib.rs)
pub fn boot_kernel(multiboot_magic: u32, multiboot_info_addr: u64) -> ! {
    drivers::serial::init();
    trace_info!("[BOOT] VenusOS boot sequence started");

    let boot_summary = bootinfo::parse(multiboot_magic, multiboot_info_addr);
    if let Some(info) = boot_summary.framebuffer {
        services::console::init_framebuffer(info);
    }
    let _console = init_console();

    trace_info!("[BOOT] Console initialized, starting system initialization");
    if ENABLE_CONSOLE_TRACE_AFTER_INIT {
        crate::diagnostics::trace::set_console_log_enabled(true);
    }
    arch::x86_64::init();
    memory::init(&boot_summary);
    syscall::linux::init();
    crate::process::apps::register_boot_modules(boot_summary.modules());

    start_runtime();
}
