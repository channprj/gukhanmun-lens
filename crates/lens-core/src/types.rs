use std::borrow::Cow;
use std::ops::Range;

use serde::Serialize;

/// A box in frame pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    /// All of `frame`, in its own places.
    pub fn of(frame: &Frame) -> Rect {
        Rect {
            x: 0,
            y: 0,
            width: frame.width,
            height: frame.height,
        }
    }

    pub fn right(&self) -> u32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> u32 {
        self.y + self.height
    }

    /// Whether a line in here runs from the top down.
    pub fn is_column(&self) -> bool {
        self.height * 2 > self.width * 3
    }

    pub fn touches(&self, other: &Rect) -> bool {
        self.common(other).is_some()
    }

    /// Whether the middle of `other` is in here.
    pub fn covers(&self, other: &Rect) -> bool {
        let (x, y) = (other.x + other.width / 2, other.y + other.height / 2);
        (self.x..self.right()).contains(&x) && (self.y..self.bottom()).contains(&y)
    }

    /// What is in both.
    pub fn common(&self, other: &Rect) -> Option<Rect> {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let (right, bottom) = (self.right().min(other.right()), self.bottom().min(other.bottom()));
        (x < right && y < bottom).then(|| Rect {
            x,
            y,
            width: right - x,
            height: bottom - y,
        })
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

    /// The part of the frame in `rect`.
    pub fn part(&self, rect: Rect) -> Frame {
        let rows = (rect.y..rect.bottom()).map(|y| self.row(rect.x..rect.right(), y).as_flattened());
        Frame {
            width: rect.width,
            height: rect.height,
            bgra: rows.collect::<Vec<_>>().concat(),
        }
    }

    /// The part of the frame in `rect` with its right side up, so that a column of text runs from left to right.
    pub fn turned(&self, rect: Rect) -> Frame {
        let columns = (rect.x..rect.right()).rev();
        let bgra = columns.flat_map(|x| (rect.y..rect.bottom()).flat_map(move |y| self.pixel(x, y)));
        Frame {
            width: rect.height,
            height: rect.width,
            bgra: bgra.collect(),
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
    /// Center of each `char` of `text`, in frame pixels: how far right it is in a row, and how far down in a column.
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
    /// False when the line changed after it was read, and only the words in `patches` still show. Also when it is still
    /// being read, and there are none.
    pub is_whole: bool,
}

impl Reading {
    /// Whether the line is still being read.
    pub fn is_open(&self) -> bool {
        !self.is_whole && self.patches.is_empty()
    }
}
