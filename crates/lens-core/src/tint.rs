//! Tells a change of colors, as on a page that dims, from a change of what is on the screen.

use crate::patch::{INK, distance, rgb};
use crate::{Frame, Patch, Rect, Shift};

/// Small, so that what moves shares few tiles with the text next to it, and a tile seldom has more than two colors.
pub const TILE: u32 = 16;
const COUNT: usize = (TILE * TILE) as usize;
/// How far a color may be from where the change of its tile takes it. Rounding and the color conversion of a screen stay
/// below 2, and the faintest stroke of text that shows is more than twice this.
const SLACK: u16 = 3;
/// Bits after the point, as many as fit in 16 bits with the sign.
const POINT: u32 = 6;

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
    tiles(rect).all(|tile| looks_same(tile, old, new, shift))
}

/// Whether `tile` shows in `new` what went there by `shift` from `old`, once one change of each channel is taken out:
/// brighter or darker, and more or less contrast. Anything laid over the screen evenly does that, and so does another
/// color behind the text. The tile is at most as large as its name says.
pub fn looks_same(tile: Rect, old: &Frame, new: &Frame, shift: Shift) -> bool {
    let Some(before) = tile.moved(-shift) else {
        return false;
    };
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
    if !is_line(&old[..count], &new[..count], u8::MAX, 2 * SLACK) {
        return false;
    }
    let count = add(&mut pixels, count, &[1, 2, 3, 5, 6, 7, 9, 10, 11, 13, 14, 15]);
    (0..3).all(|at| {
        let [old, new] = pixels.each_ref().map(|pixels| channel(&pixels[..count], at));
        is_line(&old[..count], &new[..count], 0, SLACK)
    })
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

/// Whether the values went from `old` to `new` along a straight line, and are at most `slack` off it. It is the line with
/// the least squares, but text that can be seen with the contrast it has, or `contrast`, must stay so.
fn is_line(old: &[u8], new: &[u8], contrast: u8, slack: u16) -> bool {
    let sum = |values: &[u8]| f64::from(values.iter().map(|value| u32::from(*value)).sum::<u32>());
    let product = |values: &[u8]| {
        let products = old.iter().zip(values).map(|(a, b)| u32::from(*a) * u32::from(*b));
        f64::from(products.sum::<u32>())
    };
    let (count, from, to) = (old.len() as f64, sum(old), sum(new));
    let slope = (count * product(new) - from * to) / (count * product(old) - from * from).max(1.0);
    // What could hardly be seen does not vouch for what now can.
    let seen = old.iter().fold(0, |a: u8, b| a.max(*b)) - old.iter().fold(u8::MAX, |a, b| a.min(*b));
    let least = if seen < INK {
        0.0
    } else {
        f64::from(INK) / f64::from(seen.max(contrast))
    };
    let slope = slope.clamp(least, 2.0);
    let start = ((to - from * slope) / count * f64::from(1 << POINT)) as i16;
    // The upper half of its product with a value has as many bits after the point as the rest.
    let slope = (slope * f64::from(1 << (16 - 8 + POINT))) as u16;
    let errors = old.iter().zip(new).map(|(a, b)| {
        let line = ((u32::from(u16::from(*a) << 8) * u32::from(slope)) >> 16) as i16;
        // What does not fit in 16 bits is far off too.
        let error = (i16::from(*b) << POINT).wrapping_sub(line).wrapping_sub(start);
        error.unsigned_abs()
    });
    errors.fold(0, u16::max) <= slack << POINT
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
