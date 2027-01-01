//! Tells a change of colors, as on a page that dims, from a change of what is on the screen.

use crate::patch::{INK, distance, rgb};
use crate::{Frame, Patch, Rect, Shift};

/// Small, so that what moves shares few tiles with the text next to it, and a tile seldom has more than two colors.
pub const TILE: u32 = 16;
const COUNT: usize = (TILE * TILE) as usize;
/// How far a color may be from where the change of its tile takes it. Rounding and the color conversion of a screen stay
/// below 2, and the faintest stroke of text that shows is more than twice this.
const SLACK: u16 = 3;
/// Bits after the point of a value, as many as fit in 16 bits with the sign.
const POINT: u32 = 6;
/// Those of a slope, which goes up to 2. With 8 bits, a slope and a value have a product that fits in 16. It can be half a
/// value off at the ends.
const SLOPE_POINT: u32 = 7;
/// The bytes of a row of a tile.
const ROW: usize = TILE as usize * 4;

/// What one change of colors does to each byte of a row of a tile.
#[derive(Clone, Copy)]
pub struct Tint {
    /// The contrast of what it was taken from. With little of it, the lines could go in many other ways.
    seen: u8,
    slopes: [u8; ROW],
    starts: [i16; ROW],
}

/// How the values of a channel change.
#[derive(Clone, Copy)]
struct Line {
    slope: u8,
    start: i16,
}

/// The tiles that cover `rect`, cut to it.
pub fn tiles(rect: Rect) -> impl Iterator<Item = Rect> {
    let starts = |start: u32, end: u32| (start / TILE * TILE..end).step_by(TILE as usize);
    starts(rect.y, rect.bottom()).flat_map(move |y| {
        starts(rect.x, rect.right()).filter_map(move |x| {
            let (width, height) = (TILE, TILE);
            rect.common(&Rect { x, y, width, height })
        })
    })
}

/// Whether `rect` of `new` shows what went there by `shift` from `old`, but for the colors.
pub fn is_tinted(rect: Rect, old: &Frame, new: &Frame, shift: Shift) -> bool {
    let mut last = None;
    tiles(rect).all(|tile| looks_same(tile, old, new, shift, &mut last))
}

/// Whether `tile` shows in `new` what went there by `shift` from `old`, once one change of each channel is taken out:
/// brighter or darker, and more or less contrast. Anything laid over the screen evenly does that, and so does another
/// color behind the text. The tile is at most as large as its name says. Most change like the `last` one that did, and
/// that is soon seen.
pub fn looks_same(tile: Rect, old: &Frame, new: &Frame, shift: Shift, last: &mut Option<Tint>) -> bool {
    let Some(before) = tile.moved(-shift) else {
        return false;
    };
    if last.is_some_and(|last| last.holds(tile, before, old, new)) {
        return true;
    }
    let mut pixels = [[[0; 4]; COUNT]; 2];
    let add = |pixels: &mut [[[u8; 4]; COUNT]; 2], from: usize, rows: &[u32]| {
        let rows = rows.iter().filter(|row| **row < tile.height);
        rows.fold(from, |at, row| {
            for (pixels, (frame, rect)) in pixels.iter_mut().zip([(old, before), (new, tile)]) {
                let row = frame.row(rect.x..rect.right(), rect.y + row);
                // Most rows are as long as this, and copying them so takes half the time.
                match <&[[u8; 4]; TILE as usize]>::try_from(row) {
                    Ok(row) => pixels[at..at + row.len()].copy_from_slice(row),
                    Err(_) => pixels[at..at + row.len()].copy_from_slice(row),
                }
            }
            at + tile.width as usize
        })
    };
    // Some rows tell most other text and all videos apart by one channel. A few pixels can be further from their line than
    // all are from theirs, and there can be more contrast in the rest.
    let count = add(&mut pixels, 0, &[0, 4, 8, 12]);
    let [old, new] = pixels.each_ref().map(|pixels| channel(&pixels[..count], 1));
    if line(&old[..count], &new[..count], u8::MAX, 2 * SLACK).is_none() {
        return false;
    }
    let count = add(&mut pixels, count, &[1, 2, 3, 5, 6, 7, 9, 10, 11, 13, 14, 15]);
    // The fourth channel is full everywhere on a screen.
    let alpha = Line {
        slope: 0,
        start: i16::from(u8::MAX) << POINT,
    };
    let (mut seen, mut lines) = (u8::MAX, [alpha; 4]);
    let is_same = (0..3).all(|at| {
        let [old, new] = pixels.each_ref().map(|pixels| channel(&pixels[..count], at));
        let (old, new) = (&old[..count], &new[..count]);
        let Some(line) = line(old, new, 0, SLACK) else {
            return false;
        };
        (seen, lines[at as usize]) = (seen.min(contrast(old)), line);
        true
    });
    if is_same && seen >= last.map_or(INK, |last| last.seen) {
        *last = Some(Tint {
            seen,
            slopes: std::array::from_fn(|at| lines[at % 4].slope),
            starts: std::array::from_fn(|at| lines[at % 4].start),
        });
    }
    is_same
}

/// How far apart the values are.
fn contrast(values: &[u8]) -> u8 {
    values.iter().fold(0, |a: u8, b| a.max(*b)) - values.iter().fold(u8::MAX, |a, b| a.min(*b))
}

impl Tint {
    /// Whether this is what happened to `tile`, which was at `before` in `old`. Not known where the frame cuts it.
    fn holds(&self, tile: Rect, before: Rect, old: &Frame, new: &Frame) -> bool {
        let [mut low, mut high] = [[u8::MAX; ROW], [0; ROW]];
        let is_held = (0..tile.height).all(|y| {
            let old = old.row(before.x..before.right(), before.y + y).as_flattened();
            let new = new.row(tile.x..tile.right(), tile.y + y).as_flattened();
            let (Ok::<&[u8; ROW], _>(old), Ok::<&[u8; ROW], _>(new)) = (old.try_into(), new.try_into())
            else {
                return false;
            };
            // Simple loops over arrays, of which the compiler makes vectors.
            let mut errors = [0; ROW];
            for at in 0..ROW {
                let (slope, start) = (self.slopes[at], self.starts[at]);
                errors[at] = Line { slope, start }.error(old[at], new[at]);
            }
            for at in 0..ROW {
                low[at] = low[at].min(old[at]);
                high[at] = high[at].max(old[at]);
            }
            errors.into_iter().fold(0, u16::max) <= SLACK << POINT
        });
        let ends = [low, high];
        is_held
            && (0..3).all(|at| {
                let seen =
                    contrast(&channel(ends.as_flattened().as_chunks().0, at)[..ends.len() * TILE as usize]);
                seen < INK
                    || u16::from(self.slopes[at as usize]) * u16::from(seen) >= u16::from(INK) << SLOPE_POINT
            })
    }
}

impl Line {
    /// How far `new` is from where the line takes `old`.
    fn error(self, old: u8, new: u8) -> u16 {
        let line = ((u16::from(old) * u16::from(self.slope)) >> (SLOPE_POINT - POINT)) as i16;
        // What does not fit in 16 bits is far off too.
        let error = (i16::from(new) << POINT)
            .wrapping_sub(line)
            .wrapping_sub(self.start);
        error.unsigned_abs()
    }
}

/// One channel of `pixels` in one piece, so that the compiler makes vectors of what is done to it.
fn channel(pixels: &[[u8; 4]], at: u32) -> [u8; COUNT] {
    let mut values = [0; COUNT];
    for (value, pixel) in values.iter_mut().zip(pixels) {
        // The compiler makes worse vectors of `pixel[at]`.
        *value = (u32::from_le_bytes(*pixel) >> (8 * at)) as u8;
    }
    values
}

/// The straight line along which the values went from `old` to `new`, if all are at most `slack` off it. It is the one
/// with the least squares, but text that can be seen with the contrast it has, or `contrast`, must stay so.
fn line(old: &[u8], new: &[u8], contrast: u8, slack: u16) -> Option<Line> {
    let sum = |values: &[u8]| f64::from(values.iter().map(|value| u32::from(*value)).sum::<u32>());
    let product = |values: &[u8]| {
        let products = old.iter().zip(values).map(|(a, b)| u32::from(*a) * u32::from(*b));
        f64::from(products.sum::<u32>())
    };
    let (count, from, to) = (old.len() as f64, sum(old), sum(new));
    let slope = (count * product(new) - from * to) / (count * product(old) - from * from).max(1.0);
    // What could hardly be seen does not vouch for what now can.
    let seen = self::contrast(old);
    let least = if seen < INK {
        0.0
    } else {
        f64::from(INK) / f64::from(seen.max(contrast))
    };
    let slope = (slope.max(least) * f64::from(1 << SLOPE_POINT)).round() as u8;
    let start = (to - from * f64::from(slope) / f64::from(1 << SLOPE_POINT)) / count;
    let start = (start * f64::from(1 << POINT)) as i16;
    let line = Line { slope, start };
    let errors = old.iter().zip(new).map(|(old, new)| line.error(*old, *new));
    (errors.fold(0, u16::max) <= slack << POINT).then_some(line)
}

/// Gives `patch`, which was at `before` in `old`, the colors that the screen has now where it had those of the patch.
pub fn recolor(patch: &mut Patch, before: Rect, old: &Frame, new: &Frame) {
    let now = patch.rect;
    for color in [&mut patch.foreground, &mut patch.background] {
        let rows = (0..now.height).map(|y| {
            [(old, before), (new, now)].map(|(frame, rect)| frame.row(rect.x..rect.right(), rect.y + y))
        });
        // The color itself is there most of the time, and soon found.
        let mut closest = (u32::MAX, *color);
        for (old, new) in rows.flat_map(|[old, new]| old.iter().zip(new)) {
            let distance = distance(rgb(*old), *color);
            if distance < closest.0 {
                closest = (distance, rgb(*new));
            }
            if distance == 0 {
                break;
            }
        }
        *color = closest.1;
    }
}
