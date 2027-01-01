use std::borrow::Cow;
use std::ops::{AddAssign, Neg, Range};

use serde::Serialize;

/// How far something went to the right and down, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shift {
    pub x: i32,
    pub y: i32,
}

impl Neg for Shift {
    type Output = Shift;

    fn neg(self) -> Shift {
        Shift {
            x: -self.x,
            y: -self.y,
        }
    }
}

impl AddAssign for Shift {
    fn add_assign(&mut self, other: Shift) {
        self.x += other.x;
        self.y += other.y;
    }
}

/// A box in pixels from the top left of the display, so that it stays right when the lens moves. What finds the lines has
/// the frame at one pixel per point, and counts from the top left of that.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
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

    /// Whether a line in here runs from the top down.
    pub fn is_column(&self) -> bool {
        self.height * 2 > self.width * 3
    }

    /// How long the line in here is.
    pub fn length(&self) -> u32 {
        self.width.max(self.height)
    }

    /// Whether all of `other` is in here.
    pub fn holds(&self, other: &Rect) -> bool {
        self.common(other) == Some(*other)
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

    /// The box after it went by `shift`, or nothing when that is not all on the display.
    pub fn moved(self, shift: Shift) -> Option<Rect> {
        let x = self.x.checked_add_signed(shift.x)?;
        let y = self.y.checked_add_signed(shift.y)?;
        Some(Rect { x, y, ..self })
    }

    /// The part that is in `all` after the box went by `shift`, where it was before that.
    pub fn staying(self, shift: Shift, all: &Rect) -> Option<Rect> {
        self.staying_across(shift, all)?.staying_down(shift, all)
    }

    /// As `staying`, but it can be above and below `all`.
    pub fn staying_across(self, shift: Shift, all: &Rect) -> Option<Rect> {
        let columns = staying(self.x..self.right(), shift.x, all.x..all.right())?;
        Some(Rect {
            x: columns.start,
            width: columns.end - columns.start,
            ..self
        })
    }

    /// As `staying`, but it can be beside `all`.
    pub fn staying_down(self, shift: Shift, all: &Rect) -> Option<Rect> {
        let rows = staying(self.y..self.bottom(), shift.y, all.y..all.bottom())?;
        Some(Rect {
            y: rows.start,
            height: rows.end - rows.start,
            ..self
        })
    }

    /// Takes a box that counts from the top left of `frame` to its place on the display.
    pub fn on_display(self, frame: &Frame) -> Rect {
        Rect {
            x: self.x + frame.x,
            y: self.y + frame.y,
            ..self
        }
    }

    /// Undoes `on_display`.
    pub fn in_frame(self, frame: &Frame) -> Rect {
        Rect {
            x: self.x - frame.x,
            y: self.y - frame.y,
            ..self
        }
    }

    pub fn scaled(self, scale: u32) -> Rect {
        Rect {
            x: self.x * scale,
            y: self.y * scale,
            width: self.width * scale,
            height: self.height * scale,
        }
    }
}

/// The part of `range` that is in `all` after it went by `shift`.
fn staying(range: Range<u32>, shift: i32, all: Range<u32>) -> Option<Range<u32>> {
    let before = |edge: u32| edge.saturating_add_signed(shift.saturating_neg());
    let part = range.start.max(before(all.start))..range.end.min(before(all.end));
    (!part.is_empty()).then_some(part)
}

/// A part of the display in memory that belongs to someone else.
#[derive(Clone, Copy)]
pub struct Picture<'a> {
    /// Rows of BGRA pixels that are `stride` bytes apart.
    pub bgra: &'a [u8],
    pub stride: usize,
    /// Where it is on the display.
    pub rect: Rect,
}

impl<'a> Picture<'a> {
    /// The pixels of each row.
    pub fn rows(self) -> impl Iterator<Item = &'a [[u8; 4]]> {
        let width = self.rect.width as usize;
        let rows = self
            .bgra
            .chunks(self.stride.max(1))
            .take(self.rect.height as usize);
        rows.map(move |row| &row.as_chunks().0[..width])
    }
}

/// One capture of the area under the lens.
#[derive(Clone, Debug)]
pub struct Frame {
    /// Where on the display its first pixel is.
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    /// Rows of BGRA pixels without padding, `width * height * 4` bytes.
    pub bgra: Vec<u8>,
}

impl Frame {
    /// Where it is on the display.
    pub fn rect(&self) -> Rect {
        Rect {
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
        }
    }

    pub fn picture(&self) -> Picture<'_> {
        Picture {
            bgra: &self.bgra,
            stride: self.width as usize * 4,
            rect: self.rect(),
        }
    }

    /// The pixels of `columns` in the row `y`, all counted on the display.
    pub fn row(&self, columns: Range<u32>, y: u32) -> &[[u8; 4]] {
        let start = ((y - self.y) * self.width) as usize;
        let [from, to] = [columns.start, columns.end].map(|x| start + (x - self.x) as usize);
        &self.bgra.as_chunks().0[from..to]
    }

    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        self.row(x..x + 1, y)[0]
    }

    /// The part of the frame in `rect`.
    pub fn part(&self, rect: Rect) -> Frame {
        let rows = (rect.y..rect.bottom()).map(|y| self.row(rect.x..rect.right(), y).as_flattened());
        Frame {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
            bgra: rows.collect::<Vec<_>>().concat(),
        }
    }

    /// The part of the frame in `rect` with its right side up, so that a column of text runs from left to right. Its
    /// own place is 0, 0.
    pub fn turned(&self, rect: Rect) -> Frame {
        let columns = (rect.x..rect.right()).rev();
        let bgra = columns.flat_map(|x| (rect.y..rect.bottom()).flat_map(move |y| self.pixel(x, y)));
        Frame {
            x: 0,
            y: 0,
            width: rect.height,
            height: rect.width,
            bgra: bgra.collect(),
        }
    }

    /// The frame at one pixel per point, where `scale` is the pixels per point it has now. Its own place is 0, 0.
    pub fn at_1x(&self, scale: u32) -> Cow<'_, Frame> {
        if scale == 1 && (self.x, self.y) == (0, 0) {
            return Cow::Borrowed(self);
        }
        let (width, height) = (self.width / scale, self.height / scale);
        let mut bgra = Vec::with_capacity((width * height * 4) as usize);
        for y in (0..height).map(|y| self.y + y * scale) {
            for x in (0..width).map(|x| self.x + x * scale) {
                let mut sums = [scale * scale / 2; 4];
                for row in y..y + scale {
                    for pixel in self.row(x..x + scale, row) {
                        for (sum, value) in sums.iter_mut().zip(pixel) {
                            *sum += u32::from(*value);
                        }
                    }
                }
                bgra.extend(sums.map(|sum| (sum / (scale * scale)) as u8));
            }
        }
        Cow::Owned(Frame {
            x: 0,
            y: 0,
            width,
            height,
            bgra,
        })
    }
}

/// One line of text read from a frame.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Line {
    pub rect: Rect,
    pub text: String,
    /// Center of each `char` of `text`, counted as in `rect`: how far right it is in a row, and how far down in a column.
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
    /// Whether its characters stand one below the other.
    pub is_column: bool,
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
    /// Whether the line runs from the top down. The edge of the frame can leave a part that is as tall as it is wide.
    pub fn is_column(&self) -> bool {
        self.patches
            .first()
            .map_or(self.rect.is_column(), |patch| patch.is_column)
    }

    /// Whether the line is still being read.
    pub fn is_open(&self) -> bool {
        !self.is_whole && self.patches.is_empty()
    }
}
