//! Keeps what has been read while the screen scrolls and changes, so that only new lines are read.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::patch::{INK, NEAR, ink, is_cut, near_edges};
use crate::sight::Sight;
use crate::tint::recolor;
use crate::{Frame, Patch, Reading, Rect, Shift};

/// The readings whose text is still on the screen, at the place where they are now and in the colors of now. Lines that
/// could be in more than one place, or that also changed their colors, went by `scrolled`. `is_tinted` says whether a place
/// of the new frame shows what went there by some shift from the old one but for the colors.
///
/// A side of the old frame can have cut a line of which there is more now. Its words stay, and its place is added to
/// `longer`, because it has to be read again.
pub fn follow(
    known: Vec<Reading>,
    old: Sight,
    new: Sight,
    scrolled: Shift,
    is_tinted: impl Fn(Rect, Shift) -> bool,
    longer: &mut Vec<Rect>,
) -> Vec<Reading> {
    let (was, all) = (old.frame.rect(), new.frame.rect());
    let fits = |rect: Rect, shift: Shift| rect.moved(shift).filter(|now| all.holds(now));
    let mut last = scrolled;
    let follow = |reading: Reading| {
        let is_column = reading.is_column();
        // Where the new frame cuts an end off a line, what was read still holds for the rest. Where it cuts the line along
        // its length, it cuts the words themselves.
        let rest = |rect: Rect, shift: Shift| {
            if is_column {
                rect.staying_down(shift, &all)
            } else {
                rect.staying_across(shift, &all)
            }
        };
        let is_open = reading.is_open();
        let mut patches = reading.patches;

        // How far something went, and whether its colors changed.
        // Most lines move together. The rest stay, like a fixed header, or moved on their own.
        let near = |rect: Rect| {
            let now = |shift: Shift| rest(rect, shift).and_then(|part| Some((part, fits(part, shift)?)));
            let is_at = |shift: &Shift| now(*shift).is_some_and(|(part, _)| old.is_at(part, new, *shift));
            let is_tinted = |shift: &Shift| now(*shift).is_some_and(|(_, now)| is_tinted(now, *shift));
            let tinted = || Some(([scrolled, Shift::default()].into_iter().find(is_tinted)?, true));
            let shift = [last, scrolled, Shift::default()].into_iter().find(is_at);
            shift.map(|shift| (shift, false)).or_else(tinted)
        };
        let anywhere = || Some((old.find(rest(reading.rect, Shift::default())?, new)?, false));
        let whole = near(reading.rect).or_else(anywhere);

        let mut shift = whole.map_or(Shift::default(), |(shift, _)| shift);
        let mut is_inside = true;
        patches.retain_mut(|patch| {
            let Some((distance, is_tinted)) = whole.or_else(|| near(patch.rect)) else {
                return false;
            };
            shift = distance;
            let before = patch.rect;
            if rest(before, shift) != Some(before) {
                return false;
            }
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

        // The edge of the frame can cut a line that touches it, and now the rest of the line may be there. The edges along
        // the line cut every word of it. One across it can cut a character where it is blank, and the box begins after that.
        let rect = reading.rect;
        let now = |edge: u32, shift: i32| i64::from(edge) + i64::from(shift);
        let is_more = [
            now(was.x, shift.x) > i64::from(all.x),
            now(was.right(), shift.x) < i64::from(all.right()),
            now(was.y, shift.y) > i64::from(all.y),
            now(was.bottom(), shift.y) < i64::from(all.bottom()),
        ];
        let was_cut = |edges: [bool; 4]| {
            edges
                .into_iter()
                .zip(is_more)
                .any(|(is_near, is_more)| is_near && is_more)
        };
        let (is_longer, is_thicker) = if is_column {
            let sides = [rect.x == was.x, rect.right() + 1 >= was.right(), false, false];
            (near_edges(rect, was, NEAR, rect.width / 4), sides)
        } else {
            let sides = [false, false, rect.y == was.y, rect.bottom() + 1 >= was.bottom()];
            (near_edges(rect, was, rect.height / 4, NEAR), sides)
        };
        let (is_longer, is_thicker) = (was_cut(is_longer), was_cut(is_thicker));
        if reading.is_whole && is_thicker {
            return None;
        }
        let is_whole = reading.is_whole && whole.is_some();
        let rect = fits(rest(rect, shift)?, shift).filter(|_| is_inside)?;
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
        // The same line gets a slightly different box in every frame. More than that is what something lay on before.
        let slack = (rect.width.min(rect.height) / 8).max(3);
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
    // The box of what is left of a line can reach over what the line went under.
    let covers = |new: &Reading, rect: Rect| {
        new.is_whole && new.rect.covers(&rect) || new.patches.iter().any(|patch| patch.rect.covers(&rect))
    };
    let is_covered = |rect: Rect| new.iter().any(|new| covers(new, rect));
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
