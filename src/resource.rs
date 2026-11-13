//! The game's own data, read from the player's copy.
//!
//! The 20th Anniversary Edition keeps every original resource as its own
//! uncompressed file, `DAT/FILEnnn.DAT`, numbered as in the 1991 memory
//! list. Each part of the game needs four of them: a palette bank, its
//! bytecode, its polygons, and (for most parts) the shared polygon bank 0x11.
//! The few full-screen pictures the original drew as bitmaps are in
//! `BGZ/filennn.bgz`: gzip'd 320x200 8-bit BMPs.

use std::io::Read;
use std::path::{Path, PathBuf};

/// Parts of the game, as the bytecode names them.
pub const PART_INTRO: u16 = 16001;
pub const PART_LAST: u16 = 16009;

/// Resource numbers per part: palette, code, polygons, shared polygons.
const PARTS: [[u8; 4]; 10] = [
    [0x14, 0x15, 0x16, 0x00], // 16000 protection screens (not in this edition)
    [0x17, 0x18, 0x19, 0x00], // 16001 intro
    [0x1A, 0x1B, 0x1C, 0x11], // 16002 water
    [0x1D, 0x1E, 0x1F, 0x11], // 16003 jail
    [0x20, 0x21, 0x22, 0x11], // 16004 city
    [0x23, 0x24, 0x25, 0x00], // 16005 arena
    [0x26, 0x27, 0x28, 0x11], // 16006 baths
    [0x29, 0x2A, 0x2B, 0x11], // 16007 final
    [0x7D, 0x7E, 0x7F, 0x00], // 16008 password screen
    [0x7D, 0x7E, 0x7F, 0x00], // 16009 password screen
];

/// Bitmaps the original loads as whole screens.
const BITMAPS: [u16; 10] = [145, 144, 73, 72, 71, 70, 69, 68, 67, 83];

pub struct Part {
    pub id: u16,
    pub palette: Vec<u8>,
    pub code: Vec<u8>,
    pub video1: Vec<u8>,
    pub video2: Vec<u8>,
}

pub struct Data {
    /// the folder holding DAT/ and BGZ/
    root: PathBuf,
}

impl Data {
    /// Find the data under `dir`: the `game` folder of the 20th Anniversary
    /// Edition, the folder above it, or the installed game's folder.
    pub fn open(dir: &Path) -> Result<Data, String> {
        let candidates = [dir.to_path_buf(), dir.join("game"), dir.join("game").join("game")];
        for c in candidates {
            if c.join("DAT").join("FILE024.DAT").is_file() {
                log::info!("game data in {}", c.display());
                return Ok(Data { root: c });
            }
        }
        Err(format!(
            "no Another World data found in {} (looked for DAT/FILE024.DAT from the 20th Anniversary Edition)",
            dir.display()
        ))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn dat(&self, num: u8) -> Result<Vec<u8>, String> {
        let p = self.root.join("DAT").join(format!("FILE{num:03}.DAT"));
        std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))
    }

    pub fn load_part(&self, id: u16) -> Result<Part, String> {
        if !(PART_INTRO..=PART_LAST).contains(&id) {
            return Err(format!("part {id} is not in this edition"));
        }
        let r = PARTS[(id - 16000) as usize];
        let part = Part {
            id,
            palette: self.dat(r[0])?,
            code: self.dat(r[1])?,
            video1: self.dat(r[2])?,
            video2: if r[3] != 0 { self.dat(r[3])? } else { Vec::new() },
        };
        log::info!(
            "part {id}: palette {} code {} video1 {} video2 {} bytes",
            part.palette.len(),
            part.code.len(),
            part.video1.len(),
            part.video2.len()
        );
        Ok(part)
    }

    /// Is this resource number one of the full-screen bitmaps?
    pub fn is_bitmap(num: u16) -> bool {
        BITMAPS.contains(&num)
    }

    /// A full-screen picture as 320x200 palette indices, top row first.
    pub fn bitmap(&self, num: u16) -> Option<Vec<u8>> {
        let p = self.root.join("BGZ").join(format!("file{num:03}.bgz"));
        let f = std::fs::File::open(&p).ok()?;
        let mut bmp = Vec::new();
        flate2::read::GzDecoder::new(f).read_to_end(&mut bmp).ok()?;
        let le32 = |o: usize| u32::from_le_bytes([bmp[o], bmp[o + 1], bmp[o + 2], bmp[o + 3]]) as usize;
        if bmp.len() < 0x36 || &bmp[0..2] != b"BM" {
            log::warn!("{}: not a BMP", p.display());
            return None;
        }
        let (off, w, h) = (le32(0x0A), le32(0x12), le32(0x16));
        if w != 320 || h != 200 || bmp[0x1C] != 8 || bmp.len() < off + w * h {
            log::warn!("{}: unexpected bitmap {w}x{h}", p.display());
            return None;
        }
        let mut out = vec![0u8; w * h];
        for y in 0..h {
            // BMP rows run bottom up
            let src = off + (h - 1 - y) * w;
            out[y * w..(y + 1) * w].copy_from_slice(&bmp[src..src + w]);
        }
        Some(out)
    }
}
