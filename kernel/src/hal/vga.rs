const VGA: *mut u8 = 0xb8000 as *mut u8;
static mut POS: usize = 0;

pub fn print(msg: &[u8]) {
    unsafe {
        for &c in msg {
            *VGA.add(POS) = c;
            *VGA.add(POS + 1) = 0x0F;
            POS += 2;
        }
    }
}
