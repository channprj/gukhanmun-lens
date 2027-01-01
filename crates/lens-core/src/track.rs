//! Keeps what has been read while the screen scrolls and changes, so that only new lines are read.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::patch::{INK, ink};
use crate::tint::{looks_same, recolor, tiles};
use crate::{Frame, Patch, Reading, Rect};

/// The readings whose text is still on the screen, at the height where they are now and in the colors of now.
pub fn follow(known: Vec<Reading>, old: &Frame, new: &Frame) -> Vec<Reading> {
    follow_where(known, old, new, 0, |rect| {
        let is_same = |tile: Rect| looks_same(tile, |y| old.row(tile.x..tile.right(), y), new);
        rect.bottom() <= new.height && tiles(rect).all(is_same)
    })
}

/// Like `follow`, where `is_still` says whether a place shows the same but for its colors. Lines that could be in more
/// than one place went `distance` down.
pub fn follow_where(
    known: Vec<Reading>,
    old: &Frame,
    new: &Frame,
    distance: i32,
    is_still: impl Fn(Rect) -> bool,
) -> Vec<Reading> {
    if old.width != new.width {
        return Vec::new();
    }
    let mut last = distance;
    known
        .into_iter()
        .filter_map(|reading| {
            let is_at = |shift: i32| is_at(reading.rect, old, new, shift);
            // Most lines move together. The rest stay, like a fixed header, or moved on their own.
            let near = [last, 0].into_iter().find(|&shift| is_at(shift));
            let is_tinted = near.is_none() && is_still(reading.rect);
            last = if is_tinted {
                0
            } else {
                near.or_else(|| shifts(new).find(|&shift| is_at(shift)))?
            };
            // The edge of the frame can cut a line that touches it, and now the rest of the line may be there.
            let touches_edge = reading.rect.y == 0 || reading.rect.bottom() + 1 >= old.height;
            if last != 0 && touches_edge {
                return None;
            }
            let rect = Rect {
                y: reading.rect.y.checked_add_signed(last)?,
                ..reading.rect
            };
            let mut patches = shift(reading.patches, 0, last);
            if is_tinted {
                patches.iter_mut().for_each(|patch| recolor(patch, old, new));
            }
            Some(Reading { rect, patches })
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
        !known.iter().any(|reading| {
            let known = reading.rect;
            rect.x + slack >= known.x
                && rect.y + slack >= known.y
                && rect.right() <= known.right() + slack
                && rect.bottom() <= known.bottom() + slack
        })
    });
    found
}

/// Adds `new` in place of the readings it covers.
pub fn add(known: &mut Vec<Reading>, new: Vec<Reading>) {
    known.retain(|reading| {
        let (x, y) = (
            reading.rect.x + reading.rect.width / 2,
            reading.rect.y + reading.rect.height / 2,
        );
        !new.iter().any(|new| {
            (new.rect.x..new.rect.right()).contains(&x) && (new.rect.y..new.rect.bottom()).contains(&y)
        })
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
        let patches = self.0.get(&key)?.clone();
        Some(Reading {
            rect,
            patches: shift(patches, ink.x as i32, ink.y as i32),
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
/// a slightly different box in every frame.
fn key(frame: &Frame, rect: Rect) -> Option<(u64, Rect)> {
    let ink = ink(frame, rect, frame.pixel(rect.x, rect.y), INK)?;
    let mut hasher = DefaultHasher::new();
    for y in ink.y..ink.bottom() {
        frame.row(ink.x..ink.right(), y).hash(&mut hasher);
    }
    Some((hasher.finish(), ink))
}
