//! Tells a change of colors, as on a page that dims, from a change of what is on the screen.

use crate::patch::{INK, distance, rgb};
use crate::track::is_same;
use crate::{Frame, Patch, Rect};

/// Small, so that what moves shares few tiles with the text next to it, and a tile seldom has more than two colors.
pub const TILE: u32 = 16;
/// How far a color may be from where the change of its tile takes it. Rounding and the color conversion of a screen stay
/// below 2, and the faintest stroke of text that shows is more than twice this.
const SLACK: i32 = 3;
/// Bits after the point.
const POINT: i32 = 12;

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

/// Whether `tile` shows the same in `new` as the rows that `old` gives for it, once one change of each channel is taken
/// out: brighter or darker, and more or less contrast. Anything laid over the screen evenly does that, and so does
/// another color behind the text.
pub fn looks_same<'a>(tile: Rect, old: impl Fn(u32) -> &'a [[u8; 4]], new: &Frame) -> bool {
    let rows = || (tile.y..tile.bottom()).map(|y| [old(y), new.row(tile.x..tile.right(), y)]);
    // All channels side by side, so that the compiler makes vectors of them.
    let (mut from, mut to, mut squares, mut products) = ([0; 4], [0; 4], [0; 4], [0; 4]);
    let (mut low, mut high) = ([u8::MAX; 4], [0; 4]);
    for [old, new] in rows() {
        for (old, new) in old.iter().zip(new) {
            for channel in 0..4 {
                let [a, b] = [old, new].map(|pixel| u32::from(pixel[channel]));
                from[channel] += a;
                to[channel] += b;
                squares[channel] += a * a;
                products[channel] += a * b;
                low[channel] = low[channel].min(old[channel]);
                high[channel] = high[channel].max(old[channel]);
            }
        }
    }

    let count = f64::from(tile.width * tile.height);
    // For each channel the straight line from old to new values with the least squares.
    let lines: [[i32; 2]; 4] = std::array::from_fn(|channel| {
        let [from, to, squares, products] =
            [from, to, squares, products].map(|sums| f64::from(sums[channel]));
        let slope = (count * products - from * to) / (count * squares - from * from).max(1.0);
        // Text that can be seen must stay so, and what could hardly be seen does not vouch for what now can.
        let contrast = high[channel] - low[channel];
        let least = if contrast < INK {
            0.0
        } else {
            f64::from(INK) / f64::from(contrast)
        };
        let slope = slope.clamp(least, 2.0);
        [slope, (to - from * slope) / count].map(|value| (value * f64::from(1 << POINT)) as i32)
    });
    let [slope, start] = [0, 1].map(|part| lines.map(|line| line[part]));
    rows().all(|[old, new]| {
        let mut worst = [0; 4];
        for (old, new) in old.iter().zip(new) {
            for channel in 0..4 {
                let [a, b] = [old, new].map(|pixel| i32::from(pixel[channel]));
                let error = (b << POINT) - a * slope[channel] - start[channel];
                worst[channel] = worst[channel].max(error.abs());
            }
        }
        worst.iter().all(|error| *error <= SLACK << POINT)
    })
}

/// Gives `patch` the colors that the screen has now where it had those of the patch in `old`.
pub fn recolor(patch: &mut Patch, old: &Frame, new: &Frame) {
    let rect = patch.rect;
    if is_same(rect, old, new, rect.y) {
        return;
    }
    for color in [&mut patch.foreground, &mut patch.background] {
        let rows =
            (rect.y..rect.bottom()).map(|y| [old, new].map(|frame| frame.row(rect.x..rect.right(), y)));
        let pixels = rows.flat_map(|[old, new]| old.iter().zip(new));
        let closest = pixels.min_by_key(|(old, _)| distance(rgb(**old), *color));
        *color = closest.map_or(*color, |(_, new)| rgb(*new));
    }
}
