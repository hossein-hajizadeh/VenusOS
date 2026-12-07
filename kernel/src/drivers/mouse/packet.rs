#[derive(Debug, Clone, Copy)]
pub struct MousePacket {
    pub dx: i8,
    pub dy: i8,
    #[allow(dead_code)] // kept for debugging
    pub left: bool,
    #[allow(dead_code)] // kept for debugging
    pub right: bool,
    #[allow(dead_code)] // kept for debugging
    pub middle: bool,
}

static mut INDEX: u8 = 0;
static mut BYTES: [u8; 3] = [0; 3];

pub fn reset() {
    unsafe {
        INDEX = 0;
    }
}

pub fn push(byte: u8) -> Option<MousePacket> {
    unsafe {
        // Sync bit (bit 3 must be set)
        if INDEX == 0 && (byte & 0x08) == 0 {
            return None;
        }

        BYTES[INDEX as usize] = byte;
        INDEX += 1;

        if INDEX < 3 {
            return None;
        }

        INDEX = 0;

        let b0 = BYTES[0];
        let b1 = BYTES[1] as i8;
        let b2 = BYTES[2] as i8;

        Some(MousePacket {
            left: b0 & 0x01 != 0,
            right: b0 & 0x02 != 0,
            middle: b0 & 0x04 != 0,
            dx: b1,
            dy: -b2, // PS/2 Y is inverted
        })
    }
}
