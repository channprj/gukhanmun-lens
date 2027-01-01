use std::ops::Range;
use std::time::Duration;

use serde::Serialize;

/// A box in frame pixels. At 1x capture one pixel is one screen point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// One capture of the area under the lens, at 1x.
#[derive(Clone, Debug)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Rows of BGRA pixels without padding, `width * height * 4` bytes.
    pub bgra: Vec<u8>,
    /// Screen position of the top-left pixel. Negative on a display left of or above the main one.
    pub origin: (i32, i32),
    /// Capture time on a monotonic clock that the capturing app chooses.
    pub time: Duration,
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
