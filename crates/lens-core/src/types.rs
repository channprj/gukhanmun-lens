use std::borrow::Cow;
use std::ops::Range;

use serde::Serialize;

/// A box in frame pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn right(&self) -> u32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> u32 {
        self.y + self.height
    }

    pub fn touches(&self, other: &Rect) -> bool {
        self.x < other.right() && other.x < self.right() && self.y < other.bottom() && other.y < self.bottom()
    }

    pub fn scaled(self, scale: u32) -> Rect {
        Rect {
            x: self.x * scale,
            y: self.y * scale,
            width: self.width * scale,
            height: self.height * scale,
        }
    }

    /// Undoes `scaled`.
    pub fn at_1x(self, scale: u32) -> Rect {
        Rect {
            x: self.x / scale,
            y: self.y / scale,
            width: self.width / scale,
            height: self.height / scale,
        }
    }
}

/// One capture of the area under the lens.
#[derive(Clone, Debug)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Rows of BGRA pixels without padding, `width * height * 4` bytes.
    pub bgra: Vec<u8>,
}

impl Frame {
    /// The pixels of `columns` in the row `y`.
    pub fn row(&self, columns: Range<u32>, y: u32) -> &[[u8; 4]] {
        let start = (y * self.width) as usize;
        &self.bgra.as_chunks().0[start + columns.start as usize..start + columns.end as usize]
    }

    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        self.row(x..x + 1, y)[0]
    }

    /// The part of the frame in `rows`.
    pub fn part(&self, rows: Range<u32>) -> Frame {
        let row = self.width as usize * 4;
        Frame {
            width: self.width,
            height: rows.end - rows.start,
            bgra: self.bgra[rows.start as usize * row..rows.end as usize * row].to_vec(),
        }
    }

    /// The frame at one pixel per point, where `scale` is the pixels per point it has now.
    pub fn at_1x(&self, scale: u32) -> Cow<'_, Frame> {
        if scale == 1 {
            return Cow::Borrowed(self);
        }
        let (width, height) = (self.width / scale, self.height / scale);
        let mut bgra = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let mut sums = [scale * scale / 2; 4];
                for row in y * scale..(y + 1) * scale {
                    for pixel in self.row(x * scale..(x + 1) * scale, row) {
                        for (sum, value) in sums.iter_mut().zip(pixel) {
                            *sum += u32::from(*value);
                        }
                    }
                }
                bgra.extend(sums.map(|sum| (sum / (scale * scale)) as u8));
            }
        }
        Cow::Owned(Frame { width, height, bgra })
    }
}

/// One line of text read from a frame.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Line {
    pub rect: Rect,
    pub text: String,
    /// Horizontal center of each `char` of `text`, in frame pixels.
    pub centers: Vec<f32>,
}

/// A run of hanja in a line and its hangul reading.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Span {
    /// Range of `char` indexes in `Line::text`.
    pub chars: Range<usize>,
    pub hangul: String,
}

/// A box to paint over the screen and the hangul to draw in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Patch {
    pub rect: Rect,
    pub hangul: String,
    /// Text and background colors as RGB.
    pub foreground: [u8; 3],
    pub background: [u8; 3],
}

/// A line that has been read: where it is and what to draw over it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub rect: Rect,
    pub patches: Vec<Patch>,
}
