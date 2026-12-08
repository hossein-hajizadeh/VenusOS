//! Text colours: the escape sequence `ESC[...m` ("select graphic rendition", SGR) that
//! programs such as editors send to colour their text and draw status bars.
//!
//! A colour on the screen is a VGA attribute byte, as in VGA text mode: the foreground colour
//! (0 to 15) in the low four bits and the background in the high four. The framebuffer draws
//! the same 16 colours (`framebuffer::PALETTE`).

use crate::drivers::display::framebuffer::PALETTE;

/// Bright white on black: the colours before any program changes them.
pub(super) const DEFAULT_COLOR: u8 = 0x0F;
const DEFAULT_FOREGROUND: u8 = DEFAULT_COLOR & 0x0F;
const DEFAULT_BACKGROUND: u8 = DEFAULT_COLOR >> 4;

/// ANSI numbers its eight colours black, red, green, yellow, blue, magenta, cyan, white; VGA
/// has the same colours in another order. `ANSI_TO_VGA[n]` is the VGA number of ANSI colour n,
/// and adding 8 gives the bright one.
const ANSI_TO_VGA: [u8; 8] = [0, 4, 2, 6, 1, 5, 3, 7];

/// How new text looks, as the `ESC[...m` sequences so far have set it.
#[derive(Clone, Copy)]
pub(super) struct Style {
    foreground: u8,
    background: u8,
    bold: bool,
    inverse: bool,
}

impl Style {
    pub(super) const fn new() -> Self {
        Self {
            foreground: DEFAULT_FOREGROUND,
            background: DEFAULT_BACKGROUND,
            bold: false,
            inverse: false,
        }
    }

    /// The attribute byte for new text. Bold shows as the bright form of the colour, as on the
    /// Linux console; inverse swaps foreground and background.
    pub(super) fn color(&self) -> u8 {
        let mut foreground = self.foreground;
        if self.bold && foreground < 8 {
            foreground += 8;
        }
        let (foreground, background) = if self.inverse {
            (self.background, foreground)
        } else {
            (foreground, self.background)
        };
        background << 4 | foreground
    }

    /// Apply one `ESC[...m` sequence, given the numbers between `[` and `m`, such as `1;31`
    /// (bold red) or `38;5;240` (colour 240 of 256). Numbers it does not know, such as
    /// underline (4), change nothing.
    pub(super) fn apply(&mut self, params: &[u8]) {
        // ESC[m, with no number, is a reset like ESC[0m.
        if params.is_empty() {
            *self = Self::new();
            return;
        }
        let mut numbers = params.split(|&b| b == b';').map(parse_number);
        while let Some(number) = numbers.next() {
            match number {
                0 => *self = Self::new(),
                1 => self.bold = true,
                22 => self.bold = false,
                7 => self.inverse = true,
                27 => self.inverse = false,
                30..=37 => self.foreground = ANSI_TO_VGA[number - 30],
                39 => self.foreground = DEFAULT_FOREGROUND,
                40..=47 => self.background = ANSI_TO_VGA[number - 40],
                49 => self.background = DEFAULT_BACKGROUND,
                90..=97 => self.foreground = ANSI_TO_VGA[number - 90] + 8,
                100..=107 => self.background = ANSI_TO_VGA[number - 100] + 8,
                // 38;5;n and 48;5;n pick one of 256 colours, 38;2;r;g;b and 48;2;r;g;b any
                // colour; the screen shows the nearest of its 16.
                38 | 48 => {
                    let color = match numbers.next() {
                        Some(5) => numbers.next().map(from_256),
                        Some(2) => {
                            let mut part = || numbers.next().unwrap_or(0).min(255) as u32;
                            Some(nearest(part() << 16 | part() << 8 | part()))
                        }
                        _ => None,
                    };
                    match (number, color) {
                        (38, Some(color)) => self.foreground = color,
                        (_, Some(color)) => self.background = color,
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }
}

/// The number in one part of the parameters; an empty part is 0.
fn parse_number(part: &[u8]) -> usize {
    part.iter()
        .filter(|b| b.is_ascii_digit())
        .fold(0, |n, &digit| (n * 10 + (digit - b'0') as usize).min(1000))
}

/// One of the 256 colours of `ESC[38;5;nm` as a VGA colour: 0 to 15 are the ANSI colours,
/// 16 to 231 a 6×6×6 cube of red, green and blue, 232 to 255 greys from dark to light.
fn from_256(n: usize) -> u8 {
    const CUBE_LEVELS: [u32; 6] = [0, 95, 135, 175, 215, 255];
    match n {
        0..=7 => ANSI_TO_VGA[n],
        8..=15 => ANSI_TO_VGA[n - 8] + 8,
        16..=231 => {
            let i = n - 16;
            let (r, g, b) = (
                CUBE_LEVELS[i / 36],
                CUBE_LEVELS[i / 6 % 6],
                CUBE_LEVELS[i % 6],
            );
            nearest(r << 16 | g << 8 | b)
        }
        232..=255 => {
            let grey = 8 + 10 * (n as u32 - 232);
            nearest(grey << 16 | grey << 8 | grey)
        }
        _ => DEFAULT_FOREGROUND,
    }
}

/// The VGA colour closest to `rgb` (0xRRGGBB).
fn nearest(rgb: u32) -> u8 {
    let channels = |c: u32| [(c >> 16) & 0xFF, (c >> 8) & 0xFF, c & 0xFF];
    let distance = |c: u32| {
        channels(c)
            .iter()
            .zip(channels(rgb))
            .map(|(&a, b)| a.abs_diff(b).pow(2))
            .sum::<u32>()
    };
    (0..PALETTE.len())
        .min_by_key(|&i| distance(PALETTE[i]))
        .unwrap_or(0) as u8
}
