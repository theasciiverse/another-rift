//! The game's text: strings and the 8x8 font, both from the player's copy.
//!
//! The 20th Anniversary Edition keeps each language's strings in
//! `TXT/Linux/<LANG>.txt`, one per line, Latin-1, with `\n` written out as
//! two characters. Line `i` is the string the bytecode knows by `IDS[i]`
//! (the same order rawgl uses for this edition). The 8x8 font is
//! `BGZ/Font_small.bgz`: a 128x128 BMP of 256 glyphs, 16 a row, by character code.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

/// String ids, in the order of the lines in the text files.
const IDS: [u16; 157] = [
    0x001, 0x002, 0x003, 0x004, 0x005, 0x006, 0x007, 0x008, 0x00A, 0x00B, 0x00C, 0x00D, 0x00E, 0x00F, 0x010, 0x011,
    0x012, 0x013, 0x014, 0x015, 0x016, 0x017, 0x018, 0x019, 0x01A, 0x01B, 0x01C, 0x021, 0x022, 0x023, 0x024, 0x025,
    0x026, 0x027, 0x028, 0x029, 0x02A, 0x02B, 0x02C, 0x031, 0x032, 0x033, 0x034, 0x035, 0x036, 0x037, 0x038, 0x039,
    0x03C, 0x03D, 0x03E, 0x03F, 0x040, 0x041, 0x042, 0x043, 0x044, 0x045, 0x046, 0x047, 0x048, 0x04B, 0x04C, 0x12C,
    0x12D, 0x12E, 0x12F, 0x130, 0x131, 0x132, 0x133, 0x134, 0x135, 0x136, 0x137, 0x138, 0x139, 0x13C, 0x13D, 0x13E,
    0x13F, 0x140, 0x141, 0x142, 0x143, 0x144, 0x258, 0x259, 0x25A, 0x25B, 0x25C, 0x25D, 0x25E, 0x25F, 0x260, 0x261,
    0x263, 0x264, 0x265, 0x181, 0x182, 0x183, 0x184, 0x185, 0x186, 0x187, 0x188, 0x190, 0x191, 0x192, 0x193, 0x194,
    0x193, 0x1F4, 0x1F5, 0x1F6, 0x1F7, 0x1F8, 0x1F9, 0x1FA, 0x384, 0x385, 0x386, 0x387, 0x15E, 0x17C, 0x17D, 0x15F,
    0x17A, 0x17B, 0x160, 0x164, 0x163, 0x177, 0x175, 0x161, 0x176, 0x162, 0x179, 0x165, 0x178, 0x166, 0x167, 0x168,
    0x16C, 0x16D, 0x16E, 0x16F, 0x170, 0x169, 0x172, 0x17F, 0x173, 0x17E, 0x174, 0x16A, 0x16B,
];

pub struct Text {
    strings: HashMap<u16, Vec<u8>>,
    /// 256 glyphs by character code, 8 rows of 8 bits, top row first
    pub glyphs: Vec<[u8; 8]>,
}

impl Text {
    pub fn load(root: &Path, lang: &str) -> Text {
        let mut strings = HashMap::new();
        let p = root.join("TXT").join("Linux").join(format!("{}.txt", lang.to_uppercase()));
        match std::fs::read(&p) {
            Ok(bytes) => {
                for (i, line) in bytes.split(|&b| b == b'\n').enumerate() {
                    let line = line.strip_suffix(b"\r").unwrap_or(line);
                    if let Some(&id) = IDS.get(i) {
                        // an id listed twice keeps its first line
                        strings.entry(id).or_insert_with(|| line.to_vec());
                    }
                }
            }
            Err(e) => log::warn!("{}: {e}; no text", p.display()),
        }
        let glyphs = Self::font(root).unwrap_or_else(|| {
            log::warn!("font missing; no text");
            vec![[0; 8]; 256]
        });
        Text { strings, glyphs }
    }

    fn font(root: &Path) -> Option<Vec<[u8; 8]>> {
        let f = std::fs::File::open(root.join("BGZ").join("Font_small.bgz")).ok()?;
        let mut bmp = Vec::new();
        flate2::read::GzDecoder::new(f).read_to_end(&mut bmp).ok()?;
        let le32 = |o: usize| u32::from_le_bytes([bmp[o], bmp[o + 1], bmp[o + 2], bmp[o + 3]]) as usize;
        let (off, w, h) = (le32(0x0A), le32(0x12), le32(0x16));
        if w != 128 || h != 128 || bmp[0x1C] != 8 || bmp.len() < off + w * h {
            return None;
        }
        let px = |x: usize, y: usize| bmp[off + (h - 1 - y) * w + x] != 0;
        Some(
            (0..256)
                .map(|g| {
                    let (gx, gy) = ((g % 16) * 8, (g / 16) * 8);
                    let mut rows = [0u8; 8];
                    for (r, row) in rows.iter_mut().enumerate() {
                        for c in 0..8 {
                            if px(gx + c, gy + r) {
                                *row |= 0x80 >> c;
                            }
                        }
                    }
                    rows
                })
                .collect(),
        )
    }

    pub fn get(&self, id: u16) -> Option<&[u8]> {
        self.strings.get(&id).map(|v| v.as_slice())
    }
}
