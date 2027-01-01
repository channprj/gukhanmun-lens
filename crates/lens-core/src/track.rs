//! Keeps what has been read while the screen scrolls and changes, so that only new lines are read.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::patch::{INK, ink};
use crate::tint::{looks_same, recolor, tiles};
use crate::{Frame, Patch, Reading, Rect};

/// The readings whose text is still on the screen, at the height where they are now and in the colors of now. Lines that
/// could be in more than one place, or that also changed their colors, went `distance` down.
pub fn follow(known: Vec<Reading>, old: &Frame, new: &Frame, distance: i32) -> Vec<Reading> {
    follow_where(known, old, new, distance, |rect| {
        [distance, 0].into_iter().find(|shift| {
            let y = rect.y.checked_add_signed(*shift);
            let now = y.map(|y| Rect { y, ..rect });
            let row = |tile: Rect, y: u32| old.row(tile.x..tile.right(), y.wrapping_add_signed(-shift));
            now.filter(|now| now.bottom() <= new.height)
                .is_some_and(|now| tiles(now).all(|tile| looks_same(tile, |y| row(tile, y), new)))
        })
    })
}

/// Like `follow`, where `tinted` says how far down a place went that shows the same but for its colors.
pub fn follow_where(
    known: Vec<Reading>,
    old: &Frame,
    new: &Frame,
    distance: i32,
    tinted: impl Fn(Rect) -> Option<i32>,
) -> Vec<Reading> {
    if old.width != new.width {
        return Vec::new();
    }
    let mut last = distance;
    known
        .into_iter()
        .filter_map(|reading| {
            // How far down something went, and whether its colors changed.
            // Most lines move together. The rest stay, like a fixed header, or moved on their own.
            let near = |rect: Rect| {
                let shift = [last, 0].into_iter().find(|&shift| is_at(rect, old, new, shift));
                let tinted = || tinted(rect).map(|shift| (shift, true));
                shift.map(|shift| (shift, false)).or_else(tinted)
            };
            let anywhere = || {
                let shift = shifts(new).find(|&shift| is_at(reading.rect, old, new, shift));
                shift.map(|shift| (shift, false))
            };
            let whole = near(reading.rect).or_else(anywhere);

            let mut shift = whole.map_or(0, |(shift, _)| shift);
            let mut patches = reading.patches;
            patches.retain_mut(|patch| {
                let Some((distance, is_tinted)) = whole.or_else(|| near(patch.rect)) else {
                    return false;
                };
                let before = patch.rect;
                shift = distance;
                patch.rect.y = patch.rect.y.wrapping_add_signed(shift);
                if is_tinted && is_inside(patch.rect, new) {
                    recolor(patch, before, old, new);
                }
                true
            });
            if whole.is_none() && patches.is_empty() {
                return None;
            }
            // The edge of the frame can cut a line that touches it, and now the rest of the line may be there.
            let touches_edge = reading.rect.y == 0 || reading.rect.bottom() + 1 >= old.height;
            if reading.is_whole && touches_edge && (shift != 0 || old.height != new.height) {
                return None;
            }
            last = shift;
            let rect = Rect {
                y: reading.rect.y.checked_add_signed(shift)?,
                ..reading.rect
            };
            let is_whole = reading.is_whole && whole.is_some();
            let is_inside = is_inside(rect, new) && patches.iter().all(|patch| is_inside(patch.rect, new));
            is_inside.then_some(Reading {
                rect,
                patches,
                is_whole,
            })
        })
        .collect()
}

/// How far something can move up or down in `frame`, nearest first.
pub fn shifts(frame: &Frame) -> impl Iterator<Item = i32> {
    (1..frame.height as i32).flat_map(|distance| [-distance, distance])
}

/// Whether what `rect` holds in `old` is `shift` lower in `new`.
pub fn is_at(rect: Rect, old: &Frame, new: &Frame, shift: i32) -> bool {
    let top = rect.y.checked_add_signed(shift);
    top.is_some_and(|top| top + rect.height <= new.height && is_same(rect, old, new, top))
}

pub fn is_same(rect: Rect, old: &Frame, new: &Frame, top: u32) -> bool {
    let middle = rect.height / 2;
    // Rows at the edge are blank on most lines. The middle one tells two lines apart at once.
    (middle..rect.height).chain(0..middle).all(|row| {
        let columns = rect.x..rect.right();
        old.row(columns.clone(), rect.y + row) == new.row(columns, top + row)
    })
}

/// A patch is a little larger than its word, and the edge can cut it where the line goes.
fn is_inside(rect: Rect, frame: &Frame) -> bool {
    rect.y < frame.height && rect.bottom() <= frame.height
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
    let is_covered = |rect: Rect| {
        let (x, y) = (rect.x + rect.width / 2, rect.y + rect.height / 2);
        new.iter().any(|new| {
            (new.rect.x..new.rect.right()).contains(&x) && (new.rect.y..new.rect.bottom()).contains(&y)
        })
    };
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
        let is_inside = patches.iter().all(|patch| is_inside(patch.rect, frame));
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
    if ink.y == 0 || ink.bottom() == frame.height {
        return None;
    }
    let mut hasher = DefaultHasher::new();
    for y in ink.y..ink.bottom() {
        frame.row(ink.x..ink.right(), y).hash(&mut hasher);
    }
    Some((hasher.finish(), ink))
}
