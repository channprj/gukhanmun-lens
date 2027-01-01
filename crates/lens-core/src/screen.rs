//! Says where the newest frame has to be read, so that what keeps moving is not read again and again.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::patch::{INK, ink};
use crate::tint::{self, TILE, looks_same};
use crate::track::{add, follow, follow_where, is_at, is_same, shifts};
use crate::{Frame, Reading, Rect};

/// What changes twice within this time moves, and is read once it has been still for as long. Longer than a step of a
/// spinner made of characters (80 to 130 ms), and shorter than the blink of a cursor (500 ms).
const REST: Duration = Duration::from_millis(200);
/// What moved this many tiles around something that still moves does not rest yet. Most of a ring of 24 points is still
/// while its colored part is elsewhere.
const REACH: usize = 3;
/// The least time between two readings of what moved. A bar that runs along a track leaves something at rest in every
/// frame.
const PAUSE: Duration = Duration::from_millis(500);
/// Places of the old frame that are looked for in the new one. Some hold what moves by itself or is gone.
const STRIPS: usize = 8;
/// Wide enough for a few characters, so that text is found only where it is.
const STRIP_WIDTH: u32 = 128;

/// The newest frame, what has been read of it, and where it has yet to be read.
pub struct Screen {
    frame: Arc<Frame>,
    known: Vec<Reading>,
    /// Row by row.
    tiles: Vec<Tile>,
    columns: usize,
    /// When what moved may be read again.
    turn: Instant,
}

struct Tile {
    rect: Rect,
    is_unread: bool,
    /// What it looked like when it last changed, if its colors are others now. Compared with that, small steps add up.
    look: Option<Frame>,
    changed: Instant,
    is_moving: bool,
}

impl Screen {
    pub fn new(now: Instant) -> Screen {
        let frame = Frame {
            width: 0,
            height: 0,
            bgra: Vec::new(),
        };
        Screen {
            frame: Arc::new(frame),
            known: Vec::new(),
            tiles: Vec::new(),
            columns: 0,
            turn: now,
        }
    }

    pub fn frame(&self) -> &Arc<Frame> {
        &self.frame
    }

    /// The lines of the newest frame that have been read.
    pub fn known(&self) -> &[Reading] {
        &self.known
    }

    /// Takes a new frame and keeps what has been read of the last one where it still shows.
    pub fn follow(&mut self, frame: Frame, now: Instant) {
        let old = std::mem::replace(&mut self.frame, Arc::new(frame));
        let known = std::mem::take(&mut self.known);
        let new = self.frame.clone();
        if (old.width, old.height) != (new.width, new.height) {
            self.known = follow(known, &old, &new);
            self.tiles = tiles(&new, now);
            self.columns = new.width.div_ceil(TILE) as usize;
            return;
        }

        let mut changed = self.changed(&old);
        self.known = follow_where(known, &old, &new, |rect| {
            // Only what is in the line counts where a tile holds more.
            let tiles = changed.iter().map(|&at| &self.tiles[at]);
            let mut parts = tiles.filter_map(|tile| Some((tile, tile.rect.common(&rect)?)));
            parts.all(|(tile, part)| tile.looks_same(part, &old, &new))
        });
        for &at in &changed {
            let tile = &mut self.tiles[at];
            (tile.is_unread, tile.look) = (true, None);
        }
        let distance = self.scrolled(&old, &changed);
        if distance != 0 {
            // What scrolled did not move by itself, and can be read at once.
            changed.retain(|&at| {
                let has_scrolled = has_scrolled(self.tiles[at].rect, &old, &new, distance);
                self.tiles[at].is_moving &= !has_scrolled;
                !has_scrolled
            });
        }
        self.note(&changed, now);
    }

    /// The tiles that differ from `old`, except in their colors only.
    fn changed(&mut self, old: &Frame) -> Vec<usize> {
        let mut changed = vec![false; self.tiles.len()];
        for y in 0..old.height {
            let [old, new] = [old, &self.frame].map(|frame| frame.row(0..frame.width, y));
            // Most rows are the same, and a whole row takes little time.
            if old != new {
                let row = changed.iter_mut().skip((y / TILE) as usize * self.columns);
                let [old, new] = [old, new].map(|row| row.chunks(TILE as usize));
                row.zip(old.zip(new))
                    .for_each(|(changed, (old, new))| *changed |= old != new);
            }
        }
        let differ = (0..changed.len()).filter(|&at| changed[at]);
        differ
            .filter(|&at| {
                let tile = &mut self.tiles[at];
                let is_tinted = tile.looks_same(tile.rect, old, &self.frame);
                if is_tinted && tile.look.is_none() {
                    tile.look = Some(old.part(tile.rect));
                }
                !is_tinted
            })
            .collect()
    }

    /// How far down the screen scrolled what was in the tiles `changed` of `old`, or 0.
    fn scrolled(&self, old: &Frame, changed: &[usize]) -> i32 {
        let strips = changed.iter().step_by(changed.len() / STRIPS + 1).map(|&at| {
            let rect = self.tiles[at].rect;
            let width = STRIP_WIDTH.min(old.width - rect.x);
            Rect { width, ..rect }
        });
        let mut distances: Vec<i32> = strips
            // A blank strip is everywhere.
            .filter(|strip| ink(old, *strip, old.pixel(strip.x, strip.y), INK).is_some())
            .filter_map(|strip| shifts(old).find(|&shift| is_at(strip, old, &self.frame, shift)))
            .collect();
        distances.sort_unstable();
        let same = distances.chunk_by(|a, b| a == b).max_by_key(|same| same.len());
        same.map_or(0, |same| same[0])
    }

    /// Notes that the tiles `changed` did so now, and which of them move.
    fn note(&mut self, changed: &[usize], now: Instant) {
        let (columns, count) = (self.columns, self.tiles.len());
        let is_recent = |at: usize| now < self.tiles[at].changed + REST;
        let is_again = |&at: &usize| around(at, 1, columns, count).any(is_recent);
        let mut moving: Vec<usize> = changed.iter().copied().filter(is_again).collect();

        let mut is_new = vec![false; count];
        for &at in changed {
            is_new[at] = true;
            (self.tiles[at].changed, self.tiles[at].is_moving) = (now, false);
        }
        // All that changed in one piece moves when a part of it does.
        while let Some(at) = moving.pop() {
            if std::mem::take(&mut is_new[at]) {
                self.tiles[at].is_moving = true;
                moving.extend(around(at, 1, columns, count));
                for near in around(at, REACH, columns, count) {
                    if self.tiles[near].is_moving {
                        self.tiles[near].changed = now;
                    }
                }
            }
        }
    }

    /// Adds lines read from `frame`, which may be older than the newest one.
    pub fn add(&mut self, readings: Vec<Reading>, frame: &Frame, now: Instant) {
        let mut new = Vec::new();
        for reading in readings {
            let rect = reading.rect;
            match follow(vec![reading], frame, &self.frame).pop() {
                Some(reading) => new.push(reading),
                None => self.put_back(&[rect], now),
            }
        }
        add(&mut self.known, new);
    }

    /// The boxes of `found` in `frame` whose content is still on the newest one. The others are read again later.
    pub fn still(&mut self, found: &[Rect], frame: &Frame, now: Instant) -> Vec<Rect> {
        let is_still = |&rect: &Rect| {
            let patches = Vec::new();
            !follow(vec![Reading { rect, patches }], frame, &self.frame).is_empty()
        };
        let (still, gone): (Vec<Rect>, Vec<Rect>) = found.iter().partition(|rect| is_still(rect));
        self.put_back(&gone, now);
        still
    }

    /// Has `places` read again, after a while.
    pub fn put_back(&mut self, places: &[Rect], now: Instant) {
        for tile in &mut self.tiles {
            if !tile.is_unread && places.iter().any(|place| place.touches(&tile.rect)) {
                (tile.is_unread, tile.is_moving, tile.changed) = (true, true, now);
            }
        }
    }

    /// The places to read now. They count as read from here on.
    pub fn take(&mut self, now: Instant) -> Vec<Rect> {
        let turn = self.turn;
        let tiles = self.tiles.iter_mut();
        let due = tiles.filter(|tile| tile.due(turn).is_some_and(|due| due <= now));
        due.map(|tile| {
            tile.is_unread = false;
            if std::mem::take(&mut tile.is_moving) {
                self.turn = now + PAUSE;
            }
            tile.rect
        })
        .collect()
    }

    /// When there is a place to read, if nothing changes until then.
    pub fn next(&self) -> Option<Instant> {
        self.tiles.iter().filter_map(|tile| tile.due(self.turn)).min()
    }
}

impl Tile {
    /// Whether `part` of the tile shows in `new` what it did when the tile last changed, where `old` is the last frame.
    fn looks_same(&self, part: Rect, old: &Frame, new: &Frame) -> bool {
        let (x, y) = (self.rect.x, self.rect.y);
        let row = |at: u32| match &self.look {
            Some(look) => look.row(part.x - x..part.right() - x, at - y),
            None => old.row(part.x..part.right(), at),
        };
        looks_same(part, row, new)
    }

    fn due(&self, turn: Instant) -> Option<Instant> {
        let due = if self.is_moving {
            turn.max(self.changed + REST)
        } else {
            self.changed
        };
        self.is_unread.then_some(due)
    }
}

fn tiles(frame: &Frame, now: Instant) -> Vec<Tile> {
    let all = Rect {
        x: 0,
        y: 0,
        width: frame.width,
        height: frame.height,
    };
    let tile = |rect| Tile {
        rect,
        is_unread: true,
        look: None,
        changed: now,
        is_moving: false,
    };
    tint::tiles(all).map(tile).collect()
}

/// The tiles at most `reach` away from `at`, where `count` tiles stand in rows of `columns`.
fn around(at: usize, reach: usize, columns: usize, count: usize) -> impl Iterator<Item = usize> {
    let near = move |at: usize, end: usize| at.saturating_sub(reach)..(at + reach + 1).min(end);
    near(at / columns, count / columns)
        .flat_map(move |y| near(at % columns, columns).map(move |x| y * columns + x))
}

/// Whether `rect` shows what was `distance` higher in `old`, or came in over its edge.
fn has_scrolled(rect: Rect, old: &Frame, new: &Frame, distance: i32) -> bool {
    match rect.y.checked_add_signed(-distance) {
        Some(y) if y + rect.height <= old.height => is_same(rect, new, old, y),
        _ => true,
    }
}
