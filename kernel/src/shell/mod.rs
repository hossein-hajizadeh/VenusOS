use crate::hal::vga;

pub fn start() {
    vga::print(b"VenusOS Shell> ");
}
