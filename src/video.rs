//! The four 320x200 pages, the 16-colour palette and the polygon filler.
//!
//! Every picture in the game is drawn by the bytecode into one of four
//! pages of palette indices. A shape is either a polygon (a strip of
//! vertex pairs, left and right edge, filled scanline by scanline) or a
//! group of shapes at offsets. Two colours are special: 0x10 lightens
//! what is already there (ORs in 8, the palette's upper half), and 0x11
//! copies the pixel from page 0, where backgrounds are kept.

pub const W: usize = 320;
pub const H: usize = 200;
const PAGE: usize = W * H;

const COL_ALPHA: u8 = 0x10;
const COL_PAGE: u8 = 0x11;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pt {
    pub x: i16,
    pub y: i16,
}

/// A read cursor over shape data (big-endian, like the original's 68000).
struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Cursor<'_> {
    fn byte(&mut self) -> u8 {
        let b = self.data.get(self.pos).copied().unwrap_or(0);
        self.pos += 1;
        b
    }
    fn word(&mut self) -> u16 {
        ((self.byte() as u16) << 8) | self.byte() as u16
    }
}

pub struct Video {
    pub pages: Vec<u8>,
    /// the page being drawn into
    work: usize,
    /// the page on screen
    pub front: usize,
    /// the page that becomes the front on the next swap
    back: usize,
    /// palette waiting for the next display update
    pub next_pal: u8,
    cur_pal: u8,
    pub palette: [[u8; 3]; 16],
}

fn zoom(v: u8, z: u16) -> i16 {
    (v as i32 * z as i32 / 64) as i16
}

impl Video {
    pub fn new() -> Video {
        let mut v = Video {
            pages: vec![0; PAGE * 4],
            work: 0,
            front: 2,
            back: 1,
            next_pal: 0xFF,
            cur_pal: 0xFF,
            palette: [[0; 3]; 16],
        };
        v.work = v.page(0xFE);
        v
    }

    pub fn page(&self, p: u8) -> usize {
        match p {
            0..=3 => p as usize,
            0xFF => self.back,
            0xFE => self.front,
            _ => {
                log::warn!("page {p:#x} unknown, using 0");
                0
            }
        }
    }

    pub fn front_page(&self) -> &[u8] {
        &self.pages[self.front * PAGE..(self.front + 1) * PAGE]
    }

    pub fn select_page(&mut self, p: u8) {
        self.work = self.page(p);
    }

    pub fn fill_page(&mut self, p: u8, color: u8) {
        let p = self.page(p);
        self.pages[p * PAGE..(p + 1) * PAGE].fill(color);
    }

    pub fn copy_page(&mut self, src: u8, dst: u8, vscroll: i16) {
        let mut src = src;
        let plain = src >= 0xFE || {
            src &= !0x40;
            src & 0x80 == 0
        };
        if plain {
            let (s, d) = (self.page(src), self.page(dst));
            self.copy(s, d, 0);
        } else {
            let (s, d) = (self.page(src & 3), self.page(dst));
            if s != d && (-199..=199).contains(&vscroll) {
                self.copy(s, d, vscroll);
            }
        }
    }

    fn copy(&mut self, s: usize, d: usize, dy: i16) {
        if s == d {
            return;
        }
        let dy = dy as isize;
        let n = (H as isize - dy.abs()) as usize * W;
        let (src, dst) = if dy < 0 {
            (s * PAGE + (-dy) as usize * W, d * PAGE)
        } else {
            (s * PAGE, d * PAGE + dy as usize * W)
        };
        self.pages.copy_within(src..src + n, dst);
    }

    /// A whole bitmap into page 0, where the original's loader put it.
    pub fn draw_bitmap(&mut self, pixels: &[u8]) {
        for (d, s) in self.pages[..PAGE].iter_mut().zip(pixels) {
            *d = s & 0x0F;
        }
    }

    /// A string at column `x` (8 pixels each) and pixel row `y`. `\n`,
    /// written out or real, starts a new line under the first character;
    /// `\2x` and `\3x` name glyphs 20 to 39, the remaster's own symbols.
    pub fn draw_string(&mut self, glyphs: &[[u8; 8]], s: &[u8], x: u16, y: u16, color: u8) {
        let (mut cx, mut cy) = (x, y);
        let mut i = 0;
        while i < s.len() {
            let c = s[i];
            if c == b'\n' || c == b'\r' {
                cy += 8;
                cx = x;
            } else if c == b'\\' && i + 1 < s.len() {
                i += 1;
                match s[i] {
                    b'n' => {
                        cy += 8;
                        cx = x;
                    }
                    d @ (b'2' | b'3') if i + 1 < s.len() => {
                        let code = (d - b'0') * 10 + s[i + 1].wrapping_sub(b'0');
                        self.draw_char(glyphs, code, cx * 8, cy, color);
                        cx += 1;
                        i += 1;
                    }
                    _ => {}
                }
            } else {
                self.draw_char(glyphs, c, cx * 8, cy, color);
                cx += 1;
            }
            i += 1;
        }
    }

    fn draw_char(&mut self, glyphs: &[[u8; 8]], c: u8, x: u16, y: u16, color: u8) {
        let (x, y) = (x as usize, y as usize);
        if x > W - 8 || y > H - 8 || c as usize >= glyphs.len() {
            return;
        }
        let g = glyphs[c as usize];
        let base = self.work * PAGE;
        for (j, row) in g.iter().enumerate() {
            for i in 0..8 {
                if row & (0x80 >> i) != 0 {
                    self.pages[base + (y + j) * W + x + i] = color;
                }
            }
        }
    }

    /// The display update: swap or choose the front page, apply a pending
    /// palette.
    pub fn update_display(&mut self, page: u8, palettes: &[u8]) {
        if page != 0xFE {
            if page == 0xFF {
                std::mem::swap(&mut self.front, &mut self.back);
            } else {
                self.front = self.page(page);
            }
        }
        if self.next_pal != 0xFF {
            self.change_palette(self.next_pal, palettes);
            self.next_pal = 0xFF;
        }
    }

    /// Palettes are 32 banks of 16 colours, 12-bit Amiga RGB, big-endian.
    pub fn change_palette(&mut self, num: u8, palettes: &[u8]) {
        if num >= 32 || num == self.cur_pal {
            return;
        }
        for i in 0..16 {
            let o = num as usize * 32 + i * 2;
            let c = palettes.get(o..o + 2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]]));
            let ch = |s: u16| {
                let v = ((c >> s) & 0xF) as u8;
                (v << 4) | v
            };
            self.palette[i] = [ch(8), ch(4), ch(0)];
        }
        self.cur_pal = num;
        log::debug!("palette {num}");
    }

    /// Draw the shape at `off` in `data`.
    pub fn draw_shape(&mut self, data: &[u8], off: u16, color: u8, zoom: u16, pt: Pt) {
        let mut c = Cursor { data, pos: off as usize };
        self.shape(&mut c, color, zoom, pt, 0);
    }

    fn shape(&mut self, c: &mut Cursor, mut color: u8, z: u16, pt: Pt, depth: u32) {
        let i = c.byte();
        if i >= 0xC0 {
            if color & 0x80 != 0 {
                color = i & 0x3F;
            }
            self.fill_polygon(c, color, z, pt);
        } else if i & 0x3F == 2 {
            if depth > 16 {
                log::warn!("shape groups nest too deep");
                return;
            }
            self.shape_parts(c, z, pt, depth);
        } else {
            log::warn!("shape type {i:#x} unknown at {:#x}", c.pos - 1);
        }
    }

    fn shape_parts(&mut self, c: &mut Cursor, z: u16, pgc: Pt, depth: u32) {
        let pt = Pt { x: pgc.x - zoom(c.byte(), z), y: pgc.y - zoom(c.byte(), z) };
        let n = c.byte() as i16;
        for _ in 0..=n {
            let offset = c.word();
            let po = Pt { x: pt.x + zoom(c.byte(), z), y: pt.y + zoom(c.byte(), z) };
            let mut color = 0xFF;
            if offset & 0x8000 != 0 {
                color = c.byte() & 0x7F;
                let _sprite = c.byte();
            }
            let mut sub = Cursor { data: c.data, pos: (offset << 1) as usize };
            self.shape(&mut sub, color, z, po, depth + 1);
        }
    }

    fn fill_polygon(&mut self, c: &mut Cursor, color: u8, z: u16, pt: Pt) {
        let bbw = zoom(c.byte(), z);
        let bbh = zoom(c.byte(), z);
        let x1 = pt.x - bbw / 2;
        let x2 = pt.x + bbw / 2;
        let y1 = pt.y - bbh / 2;
        let y2 = pt.y + bbh / 2;
        if x1 > 319 || x2 < 0 || y1 > 199 || y2 < 0 {
            return;
        }
        let n = c.byte() as usize;
        if n % 2 != 0 || n < 4 {
            log::warn!("polygon with {n} vertices");
            return;
        }
        let mut v = Vec::with_capacity(n);
        for _ in 0..n {
            v.push(Pt { x: x1 + zoom(c.byte(), z), y: y1 + zoom(c.byte(), z) });
        }
        if n == 4 && bbw == 0 && bbh <= 1 {
            self.point(color, pt);
        } else {
            self.quad_strip(color, &v);
        }
    }

    fn point(&mut self, color: u8, p: Pt) {
        if !(0..W as i16).contains(&p.x) || !(0..H as i16).contains(&p.y) {
            return;
        }
        let o = p.y as usize * W + p.x as usize;
        let base = self.work * PAGE;
        match color {
            COL_ALPHA => self.pages[base + o] |= 8,
            COL_PAGE => self.pages[base + o] = self.pages[o],
            _ => self.pages[base + o] = color,
        }
    }

    /// Fill a strip: vertices run down the right edge, then back up the
    /// left. Both edges are stepped in 16.16 fixed point, one scanline at
    /// a time, as the original does.
    fn quad_strip(&mut self, color: u8, v: &[Pt]) {
        let n = v.len();
        let mut i = 0;
        let mut j = n - 1;
        let mut x2 = v[i].x;
        let mut x1 = v[j].x;
        let mut y = v[i].y.min(v[j].y);
        i += 1;
        j -= 1;
        let step = |a: Pt, b: Pt| -> (u32, u16) {
            let dy = b.y.wrapping_sub(a.y) as u16;
            let delta = if dy <= 1 { 1 } else { dy as i32 };
            let s = ((b.x as i32 - a.x as i32) * (0x4000 / delta)) << 2;
            (s as u32, dy)
        };
        let mut cpt1 = (x1 as i32 as u32) << 16;
        let mut cpt2 = (x2 as i32 as u32) << 16;
        let mut left = n;
        loop {
            left -= 2;
            if left == 0 {
                return;
            }
            let (step1, _) = step(v[j + 1], v[j]);
            let (step2, h) = step(v[i - 1], v[i]);
            i += 1;
            j = j.wrapping_sub(1);
            cpt1 = (cpt1 & 0xFFFF_0000) | 0x7FFF;
            cpt2 = (cpt2 & 0xFFFF_0000) | 0x8000;
            if h == 0 {
                cpt1 = cpt1.wrapping_add(step1);
                cpt2 = cpt2.wrapping_add(step2);
                continue;
            }
            for _ in 0..h {
                if (0..H as i16).contains(&y) {
                    x1 = (cpt1 >> 16) as u16 as i16;
                    x2 = (cpt2 >> 16) as u16 as i16;
                    if x1 < W as i16 && x2 >= 0 {
                        self.hline(x1.max(0), x2.min(W as i16 - 1), y, color);
                    }
                }
                cpt1 = cpt1.wrapping_add(step1);
                cpt2 = cpt2.wrapping_add(step2);
                y += 1;
                if y >= H as i16 {
                    return;
                }
            }
        }
    }

    fn hline(&mut self, a: i16, b: i16, y: i16, color: u8) {
        let (lo, hi) = (a.min(b) as usize, a.max(b) as usize);
        let row = y as usize * W;
        let base = self.work * PAGE + row;
        match color {
            COL_ALPHA => self.pages[base + lo..=base + hi].iter_mut().for_each(|p| *p |= 8),
            COL_PAGE => {
                if self.work != 0 {
                    self.pages.copy_within(row + lo..=row + hi, base + lo);
                }
            }
            _ => self.pages[base + lo..=base + hi].fill(color),
        }
    }
}
