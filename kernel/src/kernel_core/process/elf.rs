use alloc::{vec, vec::Vec};

use super::address_space::USER_VIRT_BASE;

pub const DEMO_ENTRY_ADDR: u64 = USER_VIRT_BASE + 0x0040_0000;
const HEADER_SIZE: usize = 64;
const PROGRAM_HEADER_SIZE: usize = 56;
const PROGRAM_OFFSET: usize = 0x200;

/// Build a minimal 64-bit ELF image that writes a message via syscalls and exits.
pub fn build_console_demo_elf(message: &str) -> Vec<u8> {
    let message_bytes = message.as_bytes();
    let mut code: Vec<u8> = Vec::new();

    // mov rax, 1 (ConsoleWrite)
    code.extend_from_slice(&[0x48, 0xC7, 0xC0, 0x01, 0x00, 0x00, 0x00]);

    // lea rbx, [rip + msg]
    code.extend_from_slice(&[0x48, 0x8D, 0x1D]);
    let lea_disp_pos = code.len();
    code.extend_from_slice(&[0u8; 4]);
    let lea_next_offset = code.len();

    // mov rcx, message_len
    code.extend_from_slice(&[0x48, 0xB9]);
    let len_patch = code.len();
    code.extend_from_slice(&[0u8; 8]);

    // int 0x80
    code.extend_from_slice(&[0xCD, 0x80]);

    // mov rax, 20 (ProcessExit)
    code.extend_from_slice(&[0x48, 0xC7, 0xC0, 0x14, 0x00, 0x00, 0x00]);
    // xor rbx, rbx (exit code 0)
    code.extend_from_slice(&[0x48, 0x31, 0xDB]);
    // int 0x80
    code.extend_from_slice(&[0xCD, 0x80]);
    // hlt (should never reach)
    code.push(0xF4);

    let message_offset = code.len();
    code.extend_from_slice(message_bytes);
    let message_len = message_bytes.len() as u64;

    let disp = (message_offset as isize - lea_next_offset as isize) as i32;
    code[lea_disp_pos..lea_disp_pos + 4].copy_from_slice(&disp.to_le_bytes());
    code[len_patch..len_patch + 8].copy_from_slice(&message_len.to_le_bytes());

    let total_len = PROGRAM_OFFSET + code.len();
    let mut image = vec![0u8; total_len];

    image[..4].copy_from_slice(b"\x7FELF");
    image[4] = 2;
    image[5] = 1;
    image[6] = 1;

    write_u16(&mut image, 16, 2);
    write_u16(&mut image, 18, 0x3E);
    write_u32(&mut image, 20, 1);
    write_u64(&mut image, 24, DEMO_ENTRY_ADDR);
    write_u64(&mut image, 32, HEADER_SIZE as u64);
    write_u64(&mut image, 40, 0);
    write_u32(&mut image, 48, 0);
    write_u16(&mut image, 52, HEADER_SIZE as u16);
    write_u16(&mut image, 54, PROGRAM_HEADER_SIZE as u16);
    write_u16(&mut image, 56, 1);

    let ph = HEADER_SIZE;
    write_u32(&mut image, ph, 1);
    write_u32(&mut image, ph + 4, 5);
    write_u64(&mut image, ph + 8, PROGRAM_OFFSET as u64);
    write_u64(&mut image, ph + 16, DEMO_ENTRY_ADDR);
    write_u64(&mut image, ph + 24, DEMO_ENTRY_ADDR);
    write_u64(&mut image, ph + 32, code.len() as u64);
    write_u64(&mut image, ph + 40, code.len() as u64);
    write_u64(&mut image, ph + 48, 0x1000);

    image[PROGRAM_OFFSET..PROGRAM_OFFSET + code.len()].copy_from_slice(&code);
    image
}

fn write_u16(buf: &mut [u8], offset: usize, value: u16) {
    buf[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn write_u32(buf: &mut [u8], offset: usize, value: u32) {
    buf[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn write_u64(buf: &mut [u8], offset: usize, value: u64) {
    buf[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
}
