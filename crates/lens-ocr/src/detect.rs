//! Finds the lines of text in a frame.

use std::ops::Range;

use lens_core::{Frame, Rect};

use crate::Error;
use crate::engine::Finder;

/// Rows or columns at a strip's inner edges whose result is dropped, because a line cut by the edge is not recognized
/// well.
pub const MARGIN: usize = 48;
/// Mean and deviation of the blue, green and red channels in the model's training data.
pub const CHANNELS: [(f32, f32); 3] = [(0.485, 0.229), (0.456, 0.224), (0.406, 0.225)];

const PIXEL_THRESHOLD: f32 = 0.2;
const BOX_THRESHOLD: f32 = 0.45;
/// The model marks a shrunken core of each line. Its box grows by area / perimeter times this.
const UNCLIP: f32 = 1.4;
const MIN_SIDE: usize = 4;

pub struct Detector(pub Finder);

impl Detector {
    /// Boxes around lines, top to bottom and left to right.
    pub fn find(&mut self, frame: &Frame) -> Result<Vec<Rect>, Error> {
        let (width, height) = (frame.width as usize, frame.height as usize);
        let mut map = vec![0.0; width * height];
        let [rows, columns] = Finder::strips(height, width);
        for rows in &rows {
            for columns in &columns {
                let fill = |input: &mut [f32]| normalize(frame, rows, columns, input);
                let strip = self.0.run(rows.len(), columns.len(), fill)?;
                let inner = inner(columns, width);
                for y in self::inner(rows, height) {
                    let start = (y - rows.start) * columns.len() + inner.start - columns.start;
                    map[y * width..][inner.clone()].copy_from_slice(&strip[start..start + inner.len()]);
                }
            }
        }
        let boxes = boxes(&map, width, height).into_iter();
        Ok(boxes.map(|rect| rect.on_display(frame)).collect())
    }
}

/// What counts of a strip of a frame that is `length` long.
fn inner(strip: &Range<usize>, length: usize) -> Range<usize> {
    let start = if strip.start == 0 { 0 } else { strip.start + MARGIN };
    let end = if strip.end >= length {
        length
    } else {
        strip.end - MARGIN
    };
    start..end
}

/// Writes `rows` and `columns` as planar BGR. Places outside the frame repeat its last column and row.
fn normalize(frame: &Frame, rows: &Range<usize>, columns: &Range<usize>, out: &mut [f32]) {
    let (width, height) = (frame.width as usize, frame.height as usize);
    let inside = columns.start..columns.end.min(width);
    let planes = out.chunks_exact_mut(rows.len() * columns.len());
    for (channel, (plane, (mean, deviation))) in planes.zip(CHANNELS).enumerate() {
        let values: [f32; 256] = std::array::from_fn(|value| (value as f32 / 255.0 - mean) / deviation);
        for (out, y) in plane.chunks_exact_mut(columns.len()).zip(rows.clone()) {
            let row = &frame.bgra.as_chunks::<4>().0[y.min(height - 1) * width..][inside.clone()];
            let (out, rest) = out.split_at_mut(row.len());
            for (out, pixel) in out.iter_mut().zip(row) {
                *out = values[usize::from(pixel[channel])];
            }
            rest.fill(out[row.len() - 1]);
        }
    }
}

/// Boxes around the connected areas of a text probability map.
fn boxes(map: &[f32], width: usize, height: usize) -> Vec<Rect> {
    let mut seen = vec![false; map.len()];
    let mut stack = Vec::new();
    let mut found = Vec::new();
    for start in 0..map.len() {
        if seen[start] || map[start] <= PIXEL_THRESHOLD {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let (mut left, mut right, mut top, mut bottom) = (width, 0, height, 0);
        let mut best = 0.0f32;
        while let Some(i) = stack.pop() {
            let (x, y) = (i % width, i / width);
            (left, right) = (left.min(x), right.max(x));
            (top, bottom) = (top.min(y), bottom.max(y));
            best = best.max(map[i]);
            for ny in y.saturating_sub(1)..=(y + 1).min(height - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                    let next = ny * width + nx;
                    if !seen[next] && map[next] > PIXEL_THRESHOLD {
                        seen[next] = true;
                        stack.push(next);
                    }
                }
            }
        }
        let (w, h) = (right - left + 1, bottom - top + 1);
        if best < BOX_THRESHOLD || w.min(h) < MIN_SIDE {
            continue;
        }
        let grow = (w * h) as f32 * UNCLIP / (2 * (w + h)) as f32;
        let low = |edge: usize| (edge as f32 - grow).max(0.0) as usize;
        let high = |edge: usize, max: usize| ((edge as f32 + 1.0 + grow) as usize).min(max);
        let (x, y) = (low(left), low(top));
        let (w, h) = (
            high(right, width).saturating_sub(x),
            high(bottom, height).saturating_sub(y),
        );
        if w > 0 && h > 0 {
            found.push(Rect {
                x: x as u32,
                y: y as u32,
                width: w as u32,
                height: h as u32,
            });
        }
    }
    reading_order(found)
}

/// Rows from the top down, and what stands side by side from left to right. Columns go from right to left.
fn reading_order(mut boxes: Vec<Rect>) -> Vec<Rect> {
    let middle = |b: &Rect| b.y + b.height / 2;
    boxes.sort_by_key(middle);
    for row in boxes.chunk_by_mut(|above, next| middle(next) < above.y + above.height) {
        row.sort_by_key(|b| if b.is_column() { u32::MAX - b.x } else { b.x });
    }
    boxes
}
