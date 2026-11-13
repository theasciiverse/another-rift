//! The 320x200 page into Braille.
//!
//! A Braille character is a 2x4 grid of dots, and a terminal cell is about
//! twice as tall as it is wide, so the dots come out nearly square. The
//! page is shown at the 4:3 shape the game was made for. Each dot takes the
//! colour most of its source pixels have; each cell then shows its two
//! commonest dot colours, the commonest as the cell's background and the
//! other as the raised dots, so edges keep their sub-cell detail.

use crate::video::{H, W};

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

/// Render a page (palette indices) into `lay.cols * lay.rows` cells.
pub fn render(page: &[u8], pal: &[[u8; 3]; 16], lay: Layout) -> Vec<Cell> {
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
        let cells = render(&page, &pal, lay);
        assert_eq!(cells[0].ch, ' ');
        assert_eq!(cells[0].bg, [255, 255, 255]);
        assert_eq!(cells[159].bg, [0, 0, 0]);
    }
}
