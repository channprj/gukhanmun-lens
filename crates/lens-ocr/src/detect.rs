//! Finds the lines of text in a frame.

use lens_core::{Frame, Rect};
use ort::environment::Environment;
use ort::session::Session;
use ort::value::TensorRef;

use crate::{Error, session};

/// Memory grows with the area the model sees at once, so it sees the frame in strips of about this many pixels.
const STRIP_PIXELS: usize = 240_000;
const MIN_STRIP_HEIGHT: usize = 192;
/// Rows at a strip's inner edges whose result is dropped, because a line cut by the edge is not recognized well.
const MARGIN: usize = 48;
/// The model halves its input five times.
const ALIGN: usize = 32;
/// Mean and deviation of the blue, green and red channels in the model's training data.
const CHANNELS: [(f32, f32); 3] = [(0.485, 0.229), (0.456, 0.224), (0.406, 0.225)];

const PIXEL_THRESHOLD: f32 = 0.2;
const BOX_THRESHOLD: f32 = 0.45;
/// The model marks a shrunken core of each line. Its box grows by area / perimeter times this.
const UNCLIP: f32 = 1.4;
const MIN_SIDE: usize = 4;

pub struct Detector(Session);

impl Detector {
    pub fn new(env: &Environment) -> Result<Detector, Error> {
        Ok(Detector(session(env, include_bytes!(env!("DET")), 2)?))
    }

    /// Boxes around lines, top to bottom and left to right.
    pub fn find(&mut self, frame: &Frame) -> Result<Vec<Rect>, Error> {
        let (width, height) = (frame.width as usize, frame.height as usize);
        let stride = width.next_multiple_of(ALIGN);
        let strip = (STRIP_PIXELS / stride / ALIGN * ALIGN).max(MIN_STRIP_HEIGHT);
        let mut map: Vec<f32> = Vec::with_capacity(stride * height);
        let mut top = 0;
        loop {
            let rows = strip.min((height - top).next_multiple_of(ALIGN));
            let input = normalize(frame, top, stride, rows);
            let input = TensorRef::from_array_view(([1, CHANNELS.len(), rows, stride], &*input))?;
            let output = self.0.run(ort::inputs![input])?;
            let (_, strip_map) = output[0].try_extract_tensor::<f32>()?;
            let last = top + rows >= height;
            let end = if last { height } else { top + rows - MARGIN };
            map.extend(&strip_map[map.len() - top * stride..(end - top) * stride]);
            if last {
                return Ok(boxes(&map, stride, width, height));
            }
            top += strip - 2 * MARGIN;
        }
    }
}

/// Planar BGR rows from `top`. Positions outside the frame repeat its last column and row.
fn normalize(frame: &Frame, top: usize, width: usize, rows: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(CHANNELS.len() * width * rows);
    for (channel, (mean, deviation)) in CHANNELS.into_iter().enumerate() {
        for y in top..top + rows {
            let row = y.min(frame.height as usize - 1) * frame.width as usize;
            out.extend((0..width).map(|x| {
                let pixel = row + x.min(frame.width as usize - 1);
                (f32::from(frame.bgra[pixel * 4 + channel]) / 255.0 - mean) / deviation
            }));
        }
    }
    out
}

/// Boxes around the connected areas of a text probability map.
fn boxes(map: &[f32], stride: usize, width: usize, height: usize) -> Vec<Rect> {
    let mut seen = vec![false; map.len()];
    let mut stack = Vec::new();
    let mut found = Vec::new();
    for start in 0..map.len() {
        if seen[start] || map[start] <= PIXEL_THRESHOLD {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let (mut left, mut right, mut top, mut bottom) = (stride, 0, height, 0);
        let mut best = 0.0f32;
        while let Some(i) = stack.pop() {
            let (x, y) = (i % stride, i / stride);
            (left, right) = (left.min(x), right.max(x));
            (top, bottom) = (top.min(y), bottom.max(y));
            best = best.max(map[i]);
            for ny in y.saturating_sub(1)..=(y + 1).min(height - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(stride - 1) {
                    let next = ny * stride + nx;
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

fn reading_order(mut boxes: Vec<Rect>) -> Vec<Rect> {
    let middle = |b: &Rect| b.y + b.height / 2;
    boxes.sort_by_key(middle);
    for row in boxes.chunk_by_mut(|above, next| middle(next) < above.y + above.height) {
        row.sort_by_key(|b| b.x);
    }
    boxes
}
