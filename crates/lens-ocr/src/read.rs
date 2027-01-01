//! Reads the characters in one line of text.

use lens_core::{Frame, Line, Rect, pitch};
use ort::environment::Environment;
use ort::session::Session;
use ort::value::TensorRef;

use crate::{Error, session};

const HEIGHT: usize = 48;
const MIN_WIDTH: usize = 320;
/// Memory grows with the width the model sees at once, so a longer line is read in pieces.
const MAX_WIDTH: usize = 960;
/// Text positions scored at a time. Each takes a few buffers of 30,246 numbers.
const POSITIONS: usize = 16;

pub struct Reader {
    body: Session,
    head: Session,
}

impl Reader {
    pub fn new(env: &Environment) -> Result<Reader, Error> {
        Ok(Reader {
            body: session(env, include_bytes!(env!("BODY")), 1)?,
            head: session(env, include_bytes!(env!("HEAD")), 1)?,
        })
    }

    pub fn read(&mut self, frame: &Frame, rect: Rect, charset: &[String]) -> Result<Line, Error> {
        let mut line = Line {
            rect,
            text: String::new(),
            centers: Vec::new(),
        };
        let mut add = |text: &str, center: f32| {
            line.text.push_str(text);
            line.centers.extend(text.chars().map(|_| center));
        };
        for (piece, space_after) in pieces(frame, rect) {
            let width = (piece.width as usize * HEIGHT).div_ceil(piece.height as usize);
            let stride = width.max(MIN_WIDTH);
            let best = self.best_characters(&resample(frame, piece, width, stride), stride)?;
            let step = stride as f32 / best.len() as f32 * piece.width as f32 / width as f32;
            let mut start = 0;
            // Equal neighbors are one character, and 0 separates characters.
            for run in best.chunk_by(|a, b| a == b) {
                if run[0] != 0 {
                    let center = piece.x as f32 + (start as f32 + run.len() as f32 / 2.0) * step;
                    add(&charset[run[0]], center);
                }
                start += run.len();
            }
            if space_after {
                add(" ", (piece.x + piece.width) as f32);
            }
        }
        join_hanja(&mut line);
        Ok(line)
    }

    fn best_characters(&mut self, input: &[f32], width: usize) -> Result<Vec<usize>, Error> {
        let input = TensorRef::from_array_view(([1, 3, HEIGHT, width], input))?;
        let output = self.body.run(ort::inputs![input])?;
        let (shape, features) = output[0].try_extract_tensor::<f32>()?;
        let depth = shape[2] as usize;
        let mut best = Vec::with_capacity(features.len() / depth);
        for part in features.chunks(POSITIONS * depth) {
            let input = TensorRef::from_array_view(([1, part.len() / depth, depth], part))?;
            let output = self.head.run(ort::inputs![input])?;
            let (shape, scores) = output[0].try_extract_tensor::<f32>()?;
            best.extend(scores.chunks_exact(shape[2] as usize).map(argmax));
        }
        Ok(best)
    }
}

/// Drops the spaces that the model sees between hanja that stand as close as any others. They would split words, and
/// 學 年 reads as 학 연.
fn join_hanja(line: &mut Line) {
    let text: Vec<char> = line.text.chars().collect();
    let is_hanja = |at: usize| matches!(text.get(at), Some('\u{4e00}'..='\u{9fff}'));
    // On the sample screens this leaves 1 of 11 such spaces and takes 2 of 107 real ones. At 1.25 it would take 14.
    let least = 1.15 * pitch(&text, line);
    let keep = |at: usize| {
        let is_between = text[at] == ' ' && at > 0 && is_hanja(at - 1) && is_hanja(at + 1);
        !is_between || line.centers[at + 1] - line.centers[at - 1] >= least
    };
    let kept: Vec<usize> = (0..text.len()).filter(|&at| keep(at)).collect();
    line.centers = kept.iter().map(|&at| line.centers[at]).collect();
    line.text = kept.into_iter().map(|at| text[at]).collect();
}

fn argmax(scores: &[f32]) -> usize {
    let mut best = 0;
    for (i, score) in scores.iter().enumerate() {
        if *score > scores[best] {
            best = i;
        }
    }
    best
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

/// Scales `rect` to `width` x `HEIGHT` as planar BGR from -1 to 1, with the bilinear rule OpenCV uses by default.
/// Columns from `width` to `stride` stay 0.
fn resample(frame: &Frame, rect: Rect, width: usize, stride: usize) -> Vec<f32> {
    let columns = axis(rect.width as usize, width);
    let rows = axis(rect.height as usize, HEIGHT);
    let mut out = vec![0.0; 3 * HEIGHT * stride];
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
    }
    out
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_hanja_that_stand_together() {
        // What the model gave for 金氏의 學校 第三學年.
        let mut line = Line {
            rect: Rect {
                x: 8,
                y: 14,
                width: 136,
                height: 19,
            },
            text: "金 氏의 學校 第三 學 年".into(),
            centers: [19, 25, 32, 44, 54, 63, 76, 87, 95, 108, 114, 123, 130, 136]
                .map(|x| x as f32)
                .into(),
        };
        join_hanja(&mut line);
        // The one before 學年 is as wide as some real ones.
        assert_eq!(line.text, "金氏의 學校 第三 學年");
        assert_eq!(line.centers[..3], [19.0, 32.0, 44.0]);
        assert_eq!(line.centers.len(), line.text.chars().count());
    }
}
