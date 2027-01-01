//! Keeps what has been read while the screen scrolls and changes, so that only new lines are read.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::patch::{INK, ink, is_cut, near_edges};
use crate::sight::Sight;
use crate::tint::recolor;
use crate::{Frame, Patch, Reading, Rect};

/// The readings whose text is still on the screen, at the height where they are now and in the colors of now. Lines that
/// could be in more than one place, or that also changed their colors, went `distance` down. `is_tinted` says whether a
/// place of the new frame shows what was `shift` above it in the old one but for the colors.
///
/// A side of the old frame can have cut a line of which there is more now. Its words stay, and its place is added to
/// `longer`, because it has to be read again.
pub fn follow(
    known: Vec<Reading>,
    old: Sight,
    new: Sight,
    distance: i32,
    is_tinted: impl Fn(Rect, i32) -> bool,
    longer: &mut Vec<Rect>,
) -> Vec<Reading> {
    let (was, all) = (old.frame.rect(), new.frame.rect());
    let across = Rect {
        y: 0,
        height: u32::MAX,
        ..all
    };
    let fits = |rect: Rect, shift: i32| rect.down(shift).filter(|now| all.holds(now));
    let mut last = distance;
    let follow = |reading: Reading| {
        // Where a side of the new frame cuts a line, what was read still holds for the rest. Its top and bottom can cut
        // the words themselves.
        let place = reading.rect.common(&across)?;
        let mut patches = reading.patches;
        let is_open = patches.is_empty() && !reading.is_whole;
        patches.retain(|patch| across.holds(&patch.rect));

        // How far down something went, and whether its colors changed.
        // Most lines move together. The rest stay, like a fixed header, or moved on their own.
        let near = |rect: Rect| {
            let mut shifts = [last, 0].into_iter();
            let shift = shifts.find(|&shift| fits(rect, shift).is_some() && old.is_at(rect, new, shift));
            let is_tinted = |shift: &i32| fits(rect, *shift).is_some_and(|now| is_tinted(now, *shift));
            let tinted = || Some(([distance, 0].into_iter().find(is_tinted)?, true));
            shift.map(|shift| (shift, false)).or_else(tinted)
        };
        let anywhere = || Some((old.find(place, new)?, false));
        let whole = near(place).or_else(anywhere);

        let mut shift = whole.map_or(0, |(shift, _)| shift);
        let mut is_inside = true;
        patches.retain_mut(|patch| {
            let Some((distance, is_tinted)) = whole.or_else(|| near(patch.rect)) else {
                return false;
            };
            shift = distance;
            let before = patch.rect;
            // A patch is a little larger than its word, and the edge can cut it where the line goes.
            let Some(now) = fits(before, shift) else {
                is_inside = false;
                return false;
            };
            patch.rect = now;
            if is_tinted {
                recolor(patch, before, old.frame, new.frame);
            }
            true
        });

        // The edge of the frame can cut a line that touches it, and now the rest of the line may be there. The top and the
        // bottom cut every word of it.
        let lower = |edge: u32| i64::from(edge) + i64::from(shift);
        let [is_above, is_below] = [
            lower(was.y) > i64::from(all.y),
            lower(was.bottom()) < i64::from(all.bottom()),
        ];
        let is_higher =
            reading.rect.y == was.y && is_above || reading.rect.bottom() + 1 >= was.bottom() && is_below;
        // A side can cut a character where it is blank, and the box begins after that.
        let [left, right, top, bottom] = near_edges(reading.rect, was, reading.rect.height / 4);
        let is_longer = left && was.x > all.x
            || right && was.right() < all.right()
            || top && is_above
            || bottom && is_below;
        if reading.is_whole && is_higher {
            return None;
        }
        let is_whole = reading.is_whole && whole.is_some();
        let rect = fits(place, shift).filter(|_| is_inside)?;
        if is_whole && is_longer {
            longer.push(rect);
        }
        let is_whole = is_whole && !is_longer;
        if patches.is_empty() && !is_whole && !(is_open && whole.is_some()) {
            return None;
        }
        last = shift;
        Some(Reading {
            rect,
            patches,
            is_whole,
        })
    };
    known.into_iter().filter_map(follow).collect()
}

fn shift(mut patches: Vec<Patch>, x: i32, y: i32) -> Vec<Patch> {
    for Patch { rect, .. } in &mut patches {
        rect.x = rect.x.wrapping_add_signed(x);
        rect.y = rect.y.wrapping_add_signed(y);
    }
    patches
}

/// The boxes of `found` that no reading covers.
pub fn unread(mut found: Vec<Rect>, known: &[Reading]) -> Vec<Rect> {
    found.retain(|rect| {
        // The same line gets a slightly different box in every frame.
        let slack = rect.height / 2;
        !known.iter().filter(|reading| reading.is_whole).any(|reading| {
            let known = reading.rect;
            rect.x + slack >= known.x
                && rect.y + slack >= known.y
                && rect.right() <= known.right() + slack
                && rect.bottom() <= known.bottom() + slack
        })
    });
    found
}

/// Adds `new` in place of the readings it covers, and of the words it covers in what is left of a line.
pub fn add(known: &mut Vec<Reading>, new: Vec<Reading>) {
    let is_covered = |rect: Rect| new.iter().any(|new| new.rect.covers(&rect));
    known.retain_mut(|reading| {
        let had_words = !reading.patches.is_empty();
        if !reading.is_whole {
            reading.patches.retain(|patch| !is_covered(patch.rect));
        }
        !is_covered(reading.rect) && !(had_words && reading.patches.is_empty())
    });
    known.extend(new);
}

/// What to draw over lines that were on the screen before, by what the lines look like.
#[derive(Default)]
pub struct Cache(HashMap<u64, Vec<Patch>>);

impl Cache {
    /// About 1 MB.
    const LIMIT: usize = 1000;

    pub fn get(&self, frame: &Frame, rect: Rect) -> Option<Reading> {
        let (key, ink) = key(frame, rect)?;
        let patches = shift(self.0.get(&key)?.clone(), ink.x as i32, ink.y as i32);
        let is_inside = patches.iter().all(|patch| frame.rect().holds(&patch.rect));
        is_inside.then_some(Reading {
            rect,
            patches,
            is_whole: true,
        })
    }

    pub fn put(&mut self, frame: &Frame, reading: &Reading) {
        if let Some((key, ink)) = key(frame, reading.rect) {
            // shortcut: forgets every line at once, until a screen holds more than a few hundred lines.
            if self.0.len() >= Self::LIMIT {
                self.0.clear();
            }
            let patches = reading.patches.clone();
            self.0
                .insert(key, shift(patches, -(ink.x as i32), -(ink.y as i32)));
        }
    }
}

/// A hash of the text in `rect`, and where the text is. Blank space around it does not count, because the same line gets
/// a slightly different box in every frame. None when the edge may have cut it, because what was read is not all of it then.
fn key(frame: &Frame, rect: Rect) -> Option<(u64, Rect)> {
    let ink = ink(frame, rect, frame.pixel(rect.x, rect.y), INK)?;
    if is_cut(ink, rect, frame) {
        return None;
    }
    let mut hasher = DefaultHasher::new();
    for y in ink.y..ink.bottom() {
        frame.row(ink.x..ink.right(), y).hash(&mut hasher);
    }
    Some((hasher.finish(), ink))
}
