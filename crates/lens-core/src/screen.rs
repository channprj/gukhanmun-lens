//! Says where the newest frame has to be read, so that what keeps moving is not read again and again.

use std::collections::HashSet;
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
/// The least time between any two readings. A page that scrolls shows a little more of its next line in every frame.
const GAP: Duration = Duration::from_millis(100);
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
    /// How far down the screen went since the places to read were taken.
    scrolled: i32,
    /// When anything may be read again, and when what moved may.
    turn: Instant,
    moving_turn: Instant,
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
            scrolled: 0,
            turn: now,
            moving_turn: now,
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
            self.known = follow(known, &old, &new, 0);
            self.tiles = tiles(&new, now);
            self.columns = new.width.div_ceil(TILE) as usize;
            return;
        }

        let changed = self.changed(&old);
        let distance = self.distance(&old, &changed);
        self.scrolled += distance;
        // What scrolled did not move by itself, and can be read at once.
        let (mut scrolled, mut moved) = (Vec::new(), Vec::new());
        for at in changed {
            match came_from(self.tiles[at].rect, &old, &new, distance) {
                Some(top) => scrolled.push((at, top)),
                None if self.tiles[at].is_tinted(&old, &new) => {}
                None => moved.push(at),
            }
        }

        let lines: Vec<Rect> = known.iter().map(|reading| reading.rect).collect();
        self.known = follow_where(known, &old, &new, distance, |rect| {
            // Only what is in the line counts where a tile holds more.
            let changed = scrolled.iter().map(|(at, _)| at).chain(&moved);
            let tiles = changed.map(|&at| &self.tiles[at]);
            let mut parts = tiles.filter_map(|tile| Some((tile, tile.rect.common(&rect)?)));
            parts
                .all(|(tile, part)| tile.looks_same(part, &old, &new))
                .then_some(0)
        });
        // A line can come to where another stayed that says the same, or that says what the line begins with.
        let whole = self.known.iter().filter(|reading| reading.is_whole);
        let whole: Vec<Rect> = whole.map(|reading| reading.rect).collect();
        let mut places = HashSet::new();
        self.known.retain(|reading| {
            let rank = (reading.rect.width, reading.is_whole);
            let is_part = |line: &Rect| line.covers(&reading.rect) && (line.width, true) > rank;
            !whole.iter().any(is_part) && places.insert(reading.rect)
        });

        let was_unread: Vec<bool> = self.tiles.iter().map(|tile| tile.is_unread).collect();
        for (at, top) in scrolled {
            let tile = &mut self.tiles[at];
            (tile.look, tile.is_moving) = (None, false);
            // What was read before it scrolled does not have to be searched again.
            tile.is_unread = top.is_none_or(|top| {
                let rows = top / TILE..(top + tile.rect.height).div_ceil(TILE);
                let mut from = rows.map(|row| row as usize * self.columns + at % self.columns);
                from.any(|at| was_unread[at])
            });
        }
        for &at in &moved {
            let tile = &mut self.tiles[at];
            (tile.is_unread, tile.look) = (true, None);
        }
        self.look_for_lost(lines, &old, distance);
        self.note(&moved, now);
    }

    /// Has the `lines` of `old` read again that are still on the screen, in place or `distance` lower, but not known there
    /// any more. The edge may have cut one, and another may have left its place to one that says the same. Where the edge
    /// cuts half of a line, it cuts its text too.
    fn look_for_lost(&mut self, lines: Vec<Rect>, old: &Frame, distance: i32) {
        let new = self.frame.clone();
        for line in lines {
            for shift in [0, distance] {
                let y = line.y.saturating_add_signed(shift);
                let bottom = line.bottom().saturating_add_signed(shift).min(new.height);
                let Some(height) = bottom.checked_sub(y).filter(|height| height * 2 > line.height) else {
                    continue;
                };
                let now = Rect { y, height, ..line };
                let y = y.wrapping_add_signed(-shift);
                let is_known = self.known.iter().any(|reading| reading.rect == now);
                if !is_known && is_same(Rect { y, ..now }, old, &new, now.y) {
                    self.look_again(now);
                }
            }
        }
    }

    fn look_again(&mut self, place: Rect) {
        let tiles = self.tiles.iter_mut();
        tiles
            .filter(|tile| tile.rect.touches(&place))
            .for_each(|tile| tile.is_unread = true);
    }

    /// The tiles that differ from `old`.
    fn changed(&self, old: &Frame) -> Vec<usize> {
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
        (0..changed.len()).filter(|&at| changed[at]).collect()
    }

    /// How far down the screen scrolled what was in the tiles `changed` of `old`, or 0.
    fn distance(&self, old: &Frame, changed: &[usize]) -> i32 {
        let strips = changed.iter().step_by(changed.len() / STRIPS + 1).map(|&at| {
            let rect = self.tiles[at].rect;
            let width = STRIP_WIDTH.min(old.width - rect.x);
            Rect { width, ..rect }
        });
        // A blank strip is everywhere.
        let strips = strips.filter(|strip| ink(old, *strip, old.pixel(strip.x, strip.y), INK).is_some());
        let mut distances: Vec<Option<i32>> = strips
            .map(|strip| shifts(old).find(|&shift| is_at(strip, old, &self.frame, shift)))
            .collect();
        distances.sort_unstable();
        // What moves by itself can look like something that scrolled, but not in most places.
        let most = distances.get(distances.len() / 2).copied().flatten();
        let count = distances.iter().filter(|&&distance| distance == most).count();
        most.filter(|_| count * 2 > distances.len()).unwrap_or(0)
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

    /// Notes the `lines` of `frame` that are going to be read, to know where they are by then.
    pub fn expect(&mut self, lines: &[Rect], frame: &Frame) {
        let open = lines.iter().map(|&rect| Reading {
            rect,
            patches: Vec::new(),
            is_whole: false,
        });
        let open = follow(open.collect(), frame, &self.frame, self.scrolled);
        self.known.extend(open);
        self.look_for_lost(lines.to_vec(), frame, self.scrolled);
    }

    /// Has the lines read again that were expected and are still on the screen, but whose reading was not for what they
    /// look like now.
    pub fn finish(&mut self) {
        let open: Vec<Reading> = self.known.extract_if(.., |reading| reading.is_open()).collect();
        open.iter().for_each(|reading| self.look_again(reading.rect));
    }

    /// Adds lines read from `frame`, which may be older than the newest one.
    pub fn add(&mut self, readings: Vec<Reading>, frame: &Frame) {
        let mut readings = follow(readings, frame, &self.frame, self.scrolled);
        // A line that left the screen can look like what another one begins with, but is not expected there.
        readings.retain(|new| {
            let is_expected = |known: &Reading| known.is_open() && known.rect == new.rect;
            let is_part = |known: &Reading| {
                (known.is_whole || known.is_open())
                    && known.rect.covers(&new.rect)
                    && known.rect.width >= new.rect.width
            };
            self.known.iter().any(is_expected) || !self.known.iter().any(is_part)
        });
        add(&mut self.known, readings);
    }

    /// Whether some of what `line` holds in `frame` is still on the newest one. Only one end of it may move, as with a
    /// spinner in front of text.
    pub fn shows(&self, line: Rect, frame: &Frame) -> bool {
        let width = line.width / 2;
        let halves = [line.x, line.right() - width].map(|x| Reading {
            rect: Rect { x, width, ..line },
            patches: Vec::new(),
            is_whole: true,
        });
        !follow(halves.into(), frame, &self.frame, self.scrolled).is_empty()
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
        self.scrolled = 0;
        let (turn, moving_turn) = (self.turn, self.moving_turn);
        let tiles = self.tiles.iter_mut();
        let due = tiles.filter(|tile| tile.due(turn, moving_turn).is_some_and(|due| due <= now));
        due.map(|tile| {
            tile.is_unread = false;
            self.turn = now + GAP;
            if std::mem::take(&mut tile.is_moving) {
                self.moving_turn = now + PAUSE;
            }
            tile.rect
        })
        .collect()
    }

    /// When there is a place to read, if nothing changes until then.
    pub fn next(&self) -> Option<Instant> {
        let due = |tile: &Tile| tile.due(self.turn, self.moving_turn);
        self.tiles.iter().filter_map(due).min()
    }
}

impl Tile {
    /// Whether only the colors of the tile changed.
    fn is_tinted(&mut self, old: &Frame, new: &Frame) -> bool {
        let is_tinted = self.looks_same(self.rect, old, new);
        if is_tinted && self.look.is_none() {
            self.look = Some(old.part(self.rect));
        }
        is_tinted
    }

    /// Whether `part` of the tile shows in `new` what it did when the tile last changed, where `old` is the last frame.
    fn looks_same(&self, part: Rect, old: &Frame, new: &Frame) -> bool {
        let (x, y) = (self.rect.x, self.rect.y);
        let row = |at: u32| match &self.look {
            Some(look) => look.row(part.x - x..part.right() - x, at - y),
            None => old.row(part.x..part.right(), at),
        };
        looks_same(part, row, new)
    }

    fn due(&self, turn: Instant, moving_turn: Instant) -> Option<Instant> {
        let due = if self.is_moving {
            moving_turn.max(self.changed + REST)
        } else {
            self.changed
        };
        self.is_unread.then_some(due.max(turn))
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

/// The top in `old` of what `rect` shows, when it scrolled by `distance`. `Some(None)` when it came in over the edge.
fn came_from(rect: Rect, old: &Frame, new: &Frame, distance: i32) -> Option<Option<u32>> {
    let top = rect.y.checked_add_signed(-distance);
    match top.filter(|top| top + rect.height <= old.height) {
        Some(top) => is_same(rect, new, old, top).then_some(Some(top)),
        None => Some(None),
    }
}
