//! Reads the characters in one line of text.

use lens_core::{Frame, Line, Rect};

use crate::Error;
use crate::engine::Scorer;
use crate::marks::Marks;

pub const HEIGHT: usize = 48;
/// Memory grows with the width the model sees at once, so a longer line is read in pieces.
const MAX_WIDTH: usize = 960;

pub struct Reader(pub Scorer);

/// A character that the model sees in a line.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub char: char,
    /// How far right its center is.
    pub center: f32,
    pub score: f32,
}

impl Reader {
    pub fn read(&mut self, frame: &Frame, rect: Rect, charset: &[String]) -> Result<Line, Error> {
        if rect.is_column() {
            // The model knows columns that lie on their side.
            let turned = frame.turned(rect);
            let all = Rect::of(&turned);
            let seen = self.read_row(&turned, all, charset)?;
            // A single one is a narrow character such as 1, which looks like 一 on its side.
            if seen.len() > 1 {
                let marks = Marks::new(&turned, all, true);
                let seen = self.read_upright(&turned, &marks, seen, charset)?;
                return Ok(line(rect, marks.space(seen), rect.y as f32));
            }
        }
        let mut seen = self.read_row(frame, rect, charset)?;
        let marks = Marks::new(frame, rect, false);
        marks.find_ones(&mut seen);
        Ok(line(rect, marks.space(seen), 0.0))
    }

    /// What the model sees in a line that runs from left to right.
    pub fn read_row(&mut self, frame: &Frame, rect: Rect, charset: &[String]) -> Result<Vec<Seen>, Error> {
        let mut seen = Vec::new();
        for (piece, space_after) in pieces(frame, rect) {
            let width = (piece.width as usize * HEIGHT).div_ceil(piece.height as usize);
            let stride = Scorer::stride(width);
            let best = self.0.run(stride, |input| resample(frame, piece, width, input))?;
            let step = stride as f32 / best.len() as f32 * piece.width as f32 / width as f32;
            let mut start = 0;
            // Equal neighbors are one character, and 0 separates characters.
            for run in best.chunk_by(|a, b| a.0 == b.0) {
                if run[0].0 != 0 {
                    let center = piece.x as f32 + (start as f32 + run.len() as f32 / 2.0) * step;
                    let score = run.iter().map(|(_, score)| *score).fold(f32::MIN, f32::max);
                    let chars = charset[run[0].0].chars();
                    seen.extend(chars.map(|char| Seen { char, center, score }));
                }
                start += run.len();
            }
            if space_after {
                seen.push(Seen {
                    char: ' ',
                    center: piece.right() as f32,
                    score: 0.0,
                });
            }
        }
        Ok(seen)
    }
}

/// `seen` as a line in `rect`, with its centers `offset` further on.
fn line(rect: Rect, seen: Vec<Seen>, offset: f32) -> Line {
    Line {
        rect,
        text: seen.iter().map(|seen| seen.char).collect(),
        centers: seen.iter().map(|seen| seen.center + offset).collect(),
    }
}

/// Cuts a long line at the widest gap in the second half of each piece. True means the gap is as wide as a space.
fn pieces(frame: &Frame, line: Rect) -> Vec<(Rect, bool)> {
    let limit = MAX_WIDTH as u32 * line.height / HEIGHT as u32;
    let contrast = |x: u32| {
        let green =
            (line.y..line.y + line.height).map(|y| frame.bgra[((y * frame.width + x) * 4 + 1) as usize]);
        green.clone().max().unwrap_or(0) - green.min().unwrap_or(0)
    };
    let mut pieces = Vec::new();
    let (mut x, end) = (line.x, line.x + line.width);
    while end - x > limit {
        let columns: Vec<u8> = (x + limit / 2..x + limit).map(contrast).collect();
        let blank = columns.iter().min().unwrap_or(&0).saturating_add(16);
        let (mut start, mut gap) = (0, 0..0);
        for run in columns.chunk_by(|a, b| (*a <= blank) == (*b <= blank)) {
            if run[0] <= blank && run.len() > gap.len() {
                gap = start..start + run.len();
            }
            start += run.len();
        }
        let width = limit / 2 + (gap.start + gap.len() / 2) as u32;
        pieces.push((Rect { x, width, ..line }, gap.len() as u32 * 5 > line.height));
        x += width;
    }
    pieces.push((
        Rect {
            x,
            width: end - x,
            ..line
        },
        false,
    ));
    pieces
}

/// Scales `rect` to `width` x `HEIGHT` as planar BGR from -1 to 1, with the bilinear rule OpenCV uses by default. The
/// columns of `out` after `width` are 0.
fn resample(frame: &Frame, rect: Rect, width: usize, out: &mut [f32]) {
    let columns = axis(rect.width as usize, width);
    let rows = axis(rect.height as usize, HEIGHT);
    let stride = out.len() / (3 * HEIGHT);
    for (i, row) in out.chunks_exact_mut(stride).enumerate() {
        let (channel, (y0, y1, fy)) = (i / HEIGHT, rows[i % HEIGHT]);
        let at = |x: usize, y: usize| {
            let pixel = (rect.y as usize + y) * frame.width as usize + rect.x as usize + x;
            f32::from(frame.bgra[pixel * 4 + channel])
        };
        for (value, &(x0, x1, fx)) in row.iter_mut().zip(&columns) {
            let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
            let bottom = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
            *value = (top * (1.0 - fy) + bottom * fy) / 127.5 - 1.0;
        }
        row[width..].fill(0.0);
    }
}

/// For each output position, the two source positions around it and the weight of the second.
fn axis(from: usize, to: usize) -> Vec<(usize, usize, f32)> {
    let scale = from as f32 / to as f32;
    (0..to)
        .map(|i| {
            let position = ((i as f32 + 0.5) * scale - 0.5).clamp(0.0, (from - 1) as f32);
            let first = position as usize;
            (first, (first + 1).min(from - 1), position - first as f32)
        })
        .collect()
}
