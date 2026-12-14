//! The 320x200 page into Braille.
//!
//! A Braille character is a 2x4 grid of dots, and a terminal cell is about
//! twice as tall as it is wide, so the dots come out nearly square. The
//! page is shown at the 4:3 shape the game was made for. Each dot takes the
//! colour most of its source pixels have; each cell then shows its two
//! commonest dot colours, the commonest as the cell's background and the
//! other as the raised dots, so edges keep their sub-cell detail.

use crate::video::{H, W};
use std::sync::atomic::{AtomicBool, Ordering};

/// The picture: Braille (false) or Mosaic (true), switched with V.
static MOSAIC: AtomicBool = AtomicBool::new(true);

pub fn mosaic() -> bool {
    MOSAIC.load(Ordering::Relaxed)
}

pub fn set_mosaic(on: bool) {
    MOSAIC.store(on, Ordering::Relaxed);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub ch: char,
    pub fg: [u8; 3],
    pub bg: [u8; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// first cell column and row of the picture
    pub x: u16,
    pub y: u16,
    /// picture size in cells
    pub cols: u16,
    pub rows: u16,
}

impl Layout {
    /// The largest 4:3 picture that fits `cols` x `rows` cells, centred.
    pub fn fit(cols: u16, rows: u16) -> Layout {
        let (max_w, max_h) = (cols as u32 * 2, rows as u32 * 4);
        let (dw, dh) = if max_w * 3 >= max_h * 4 { (max_h * 4 / 3, max_h) } else { (max_w, max_w * 3 / 4) };
        let (c, r) = ((dw / 2).max(1) as u16, (dh / 4).max(1) as u16);
        Layout { x: (cols.saturating_sub(c)) / 2, y: (rows.saturating_sub(r)) / 2, cols: c, rows: r }
    }
}

/// Dot bits of a Braille character, by column then row.
const BIT: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];

fn dist(a: [u8; 3], b: [u8; 3]) -> i32 {
    (0..3).map(|i| (a[i] as i32 - b[i] as i32).pow(2)).sum()
}

/// Render a page (palette indices) into `lay.cols * lay.rows` cells, in
/// the picture chosen (Mosaic or Braille).
pub fn render(page: &[u8], pal: &[[u8; 3]; 16], lay: Layout) -> Vec<Cell> {
    if mosaic() { render_mosaic(page, pal, lay) } else { render_braille(page, pal, lay) }
}

/// The colour most of the source pixels in a rectangle have.
fn majority(page: &[u8], (x0, x1): (usize, usize), (y0, y1): (usize, usize)) -> u8 {
    if x1 - x0 == 1 && y1 - y0 == 1 {
        return page[y0 * W + x0] & 15;
    }
    let mut n = [0u16; 16];
    for y in y0..y1 {
        for x in x0..x1 {
            n[(page[y * W + x] & 15) as usize] += 1;
        }
    }
    (0..16).max_by_key(|&c| (n[c], std::cmp::Reverse(c))).unwrap_or(0) as u8
}

fn spans(n: usize, src: usize) -> Vec<(usize, usize)> {
    (0..n).map(|d| {
        let a = d * src / n;
        (a, ((d + 1) * src / n).max(a + 1).min(src))
    }).collect()
}

/// Mosaic: each cell sampled on a 4x6 grid and drawn with the block,
/// sextant or diagonal wedge that fits best, in two colours. The game's
/// flat polygons get their slopes back.
pub fn render_mosaic(page: &[u8], pal: &[[u8; 3]; 16], lay: Layout) -> Vec<Cell> {
    use crate::mosaic::{N, SX, SY};
    let xs = spans(lay.cols as usize * SX, W);
    let ys = spans(lay.rows as usize * SY, H);
    let (cols, rows) = (lay.cols as usize, lay.rows as usize);
    let mut out = vec![Cell { ch: ' ', fg: [0; 3], bg: [0; 3] }; cols * rows];
    // rows spread over the cores; each cell stands alone
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(16);
    let per = rows.div_ceil(threads).max(1);
    std::thread::scope(|sc| {
        for (band, chunk) in out.chunks_mut(per * cols).enumerate() {
            let (xs, ys) = (&xs, &ys);
            sc.spawn(move || {
                for (i, cell) in chunk.iter_mut().enumerate() {
                    let (cy, cx) = (band * per + i / cols, i % cols);
                    let s: [(u8, u8, u8); N] = std::array::from_fn(|k| {
                        let (r, c) = (k / SX, k % SX);
                        let [a, b, d] = pal[majority(page, xs[cx * SX + c], ys[cy * SY + r]) as usize];
                        (a, b, d)
                    });
                    let (ch, f, b) = crate::mosaic::best(&s);
                    *cell = Cell { ch, fg: [f.0, f.1, f.2], bg: [b.0, b.1, b.2] };
                }
            });
        }
    });
    out
}

/// Braille: 2x4 dots a cell, its two commonest colours.
pub fn render_braille(page: &[u8], pal: &[[u8; 3]; 16], lay: Layout) -> Vec<Cell> {
    let (dw, dh) = (lay.cols as usize * 2, lay.rows as usize * 4);
    // source ranges per dot column and row
    let span = |d: usize, n: usize, src: usize| {
        let a = d * src / n;
        let b = ((d + 1) * src / n).max(a + 1).min(src);
        (a, b)
    };
    let xs: Vec<(usize, usize)> = (0..dw).map(|d| span(d, dw, W)).collect();
    let ys: Vec<(usize, usize)> = (0..dh).map(|d| span(d, dh, H)).collect();
    let dot = |dx: usize, dy: usize| -> u8 {
        let (x0, x1) = xs[dx];
        let (y0, y1) = ys[dy];
        if x1 - x0 == 1 && y1 - y0 == 1 {
            return page[y0 * W + x0] & 15;
        }
        let mut n = [0u16; 16];
        for y in y0..y1 {
            for x in x0..x1 {
                n[(page[y * W + x] & 15) as usize] += 1;
            }
        }
        (0..16).max_by_key(|&c| (n[c], std::cmp::Reverse(c))).unwrap_or(0) as u8
    };
    let mut out = Vec::with_capacity(lay.cols as usize * lay.rows as usize);
    for cy in 0..lay.rows as usize {
        for cx in 0..lay.cols as usize {
            let mut d = [[0u8; 4]; 2];
            let mut n = [0u8; 16];
            for (col, dcol) in d.iter_mut().enumerate() {
                for (row, v) in dcol.iter_mut().enumerate() {
                    *v = dot(cx * 2 + col, cy * 4 + row);
                    n[*v as usize] += 1;
                }
            }
            let mut order: Vec<usize> = (0..16).filter(|&c| n[c] > 0).collect();
            order.sort_by_key(|&c| std::cmp::Reverse(n[c]));
            let bg = order[0];
            let Some(&fg) = order.get(1) else {
                out.push(Cell { ch: ' ', fg: pal[bg], bg: pal[bg] });
                continue;
            };
            let mut bits = 0u32;
            for (col, dcol) in d.iter().enumerate() {
                for (row, &v) in dcol.iter().enumerate() {
                    let v = v as usize;
                    let raised = v == fg || (v != bg && dist(pal[v], pal[fg]) < dist(pal[v], pal[bg]));
                    if raised {
                        bits |= BIT[col][row];
                    }
                }
            }
            let ch = char::from_u32(0x2800 + bits).unwrap_or(' ');
            out.push(Cell { ch, fg: pal[fg], bg: pal[bg] });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mosaic_draws_a_slope_with_a_wedge() {
        // colour 1 below a line from the left edge's middle to the bottom right
        let mut page = vec![0u8; W * H];
        for y in 0..H {
            for x in 0..W {
                if y as f64 > H as f64 * 0.5 + 0.5 * H as f64 * x as f64 / W as f64 { page[y * W + x] = 1; }
            }
        }
        let mut pal = [[0u8; 3]; 16];
        pal[1] = [255, 200, 100];
        // one cell for the whole page
        let cells = render_mosaic(&page, &pal, Layout { x: 0, y: 0, cols: 1, rows: 1 });
        assert!(('\u{1FB3C}'..='\u{1FB6F}').contains(&cells[0].ch), "{:?}", cells[0].ch);
    }

    /// cargo test --release -- --ignored --nocapture mosaic_speed
    #[test]
    #[ignore]
    fn mosaic_speed() {
        // a busy page: diagonal bands in all sixteen colours
        let page: Vec<u8> = (0..W * H).map(|i| (((i % W) + (i / W) * 2) / 7 % 16) as u8).collect();
        let pal: [[u8; 3]; 16] = std::array::from_fn(|c| [(c * 16) as u8, (255 - c * 16) as u8, (c * 40 % 256) as u8]);
        let lay = Layout::fit(284, 70);
        let t = std::time::Instant::now();
        for _ in 0..10 { render_mosaic(&page, &pal, lay); }
        let m = t.elapsed() / 10;
        let t = std::time::Instant::now();
        for _ in 0..10 { render_braille(&page, &pal, lay); }
        println!("{}x{} cells: mosaic {:?}, braille {:?} a frame", lay.cols, lay.rows, m, t.elapsed() / 10);
    }

    #[test]
    fn fits_four_by_three() {
        // 100x30 cells: 200x120 dots, height-bound, 160x120 dots = 80x30 cells
        assert_eq!(Layout::fit(100, 30), Layout { x: 10, y: 0, cols: 80, rows: 30 });
        // a tall terminal is width-bound
        let l = Layout::fit(40, 40);
        assert_eq!((l.cols, l.rows), (40, 15));
    }

    #[test]
    fn two_colours_make_braille() {
        let mut page = vec![0u8; W * H];
        // left half colour 1
        for y in 0..H {
            for x in 0..W / 2 {
                page[y * W + x] = 1;
            }
        }
        let mut pal = [[0u8; 3]; 16];
        pal[1] = [255, 255, 255];
        let lay = Layout { x: 0, y: 0, cols: 160, rows: 50 };
        let cells = render_braille(&page, &pal, lay);
        assert_eq!(cells[0].ch, ' ');
        assert_eq!(cells[0].bg, [255, 255, 255]);
        assert_eq!(cells[159].bg, [0, 0, 0]);
    }
}
