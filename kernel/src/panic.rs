use crate::drivers;
use crate::trace_warn;
use core::alloc::Layout;

/// Global panic tracking
static PANIC_COUNT: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
static LAST_PANIC_INFO: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

#[cfg(not(test))]
#[panic_handler]
fn panic_handler(info: &core::panic::PanicInfo) -> ! {
    // Panic with detailed file/line/column information
    drivers::serial::write_str("[PANIC] === VENUSOS PANIC ===\n");

    if let Some(location) = info.location() {
        // Detailed location information - write directly without formatting
        drivers::serial::write_str("[PANIC] File: ");
        drivers::serial::write_str(location.file());
        drivers::serial::write_str("\n");

        drivers::serial::write_str("[PANIC] Line: ");
        write_number_to_serial(location.line());
        drivers::serial::write_str("\n");

        drivers::serial::write_str("[PANIC] Column: ");
        write_number_to_serial(location.column());
        drivers::serial::write_str("\n");

        // Use Display trait for panic message
        drivers::serial::write_str("[PANIC] Message: ");
        let msg = alloc::format!("{}", info);
        drivers::serial::write_str(&msg);
        drivers::serial::write_str("\n");
    } else {
        drivers::serial::write_str("[PANIC] No location info available\n");
        let msg = alloc::format!("{}", info);
        drivers::serial::write_str("[PANIC] Message: ");
        drivers::serial::write_str(&msg);
        drivers::serial::write_str("\n");
    }

    // Update panic tracking
    let panic_count = PANIC_COUNT.fetch_add(1, core::sync::atomic::Ordering::Relaxed) + 1;
    LAST_PANIC_INFO.store(panic_count as u64, core::sync::atomic::Ordering::Relaxed);

    drivers::serial::write_str("[PANIC] System halted - check serial output for details\n");

    loop {
        unsafe {
            core::arch::asm!("cli; hlt");
        }
    }
}

/// Helper function to write numbers to serial port
fn write_number_to_serial(num: u32) {
    let mut buffer = [0u8; 12];
    let mut i = 0;

    if num == 0 {
        drivers::serial::write_str("0");
        return;
    }

    let mut n = num;
    while n > 0 {
        buffer[i] = b'0' + (n % 10) as u8;
        n /= 10;
        i += 1;
    }

    // Write digits in reverse order
    for j in (0..i).rev() {
        let digit = [buffer[j]];
        if let Ok(digit_str) = core::str::from_utf8(&digit) {
            drivers::serial::write_str(digit_str);
        }
    }
}

/// Allocation error handler
#[alloc_error_handler]
fn alloc_error_handler(layout: Layout) -> ! {
    trace_warn!("allocation error: {:?}", layout);
    loop {
        unsafe {
            core::arch::asm!("hlt");
        }
    }
}

/// Get panic statistics for debugging
#[allow(dead_code)] // not called yet
pub fn get_panic_count() -> u32 {
    PANIC_COUNT.load(core::sync::atomic::Ordering::Relaxed)
}

/// Get last panic information
#[allow(dead_code)] // not called yet
pub fn get_last_panic_info() -> u64 {
    LAST_PANIC_INFO.load(core::sync::atomic::Ordering::Relaxed)
}
