//! Says where the newest frame has to be read, so that what keeps moving is not read again and again.

use std::cmp::Reverse;
use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::sight::{Sight, View};
use crate::tint::{TILE, Tint, is_tinted, looks_same, tiles};
use crate::track::{add, follow};
use crate::{Frame, Picture, Reading, Rect, Shift};

/// What changes twice within this time moves, and is read once it has been still for as long. Longer than a step of a
/// spinner made of characters (80 to 130 ms), and shorter than the blink of a cursor (500 ms).
const REST: Duration = Duration::from_millis(200);
/// How long what moves is taken to do so without a look, which takes much of the time that a frame does.
const LOOK: Duration = Duration::from_millis(50);
/// What moved this many tiles around something that still moves does not rest yet. Most of a ring of 24 points is still
/// while its colored part is elsewhere.
const REACH: usize = 3;
/// The least time between two readings of what moved. A bar that runs along a track leaves something at rest in every
/// frame.
const PAUSE: Duration = Duration::from_millis(500);
/// The least time between any two readings. A page that scrolls shows a little more of its next line in every frame.
const GAP: Duration = Duration::from_millis(100);
/// Places of the old frame that are looked for in the new one. Some hold what moves by itself or is gone.
const STRIPS: usize = 32;
/// So many of them do not go the same way by accident.
const ENOUGH: usize = 6;
/// Wide enough for a few characters, so that text is found only where it is.
const STRIP_WIDTH: u32 = 128;
/// Frames kept for their memory: one that is being read, and the last one.
const SPARES: usize = 2;

/// The newest frame, what has been read of it, and where it has yet to be read.
pub struct Screen {
    view: View,
    spares: Vec<View>,
    known: Vec<Reading>,
    grid: Grid,
    /// Those of the grid, row by row.
    tiles: Vec<Tile>,
    /// How far the screen went since the places to read were taken.
    scrolled: Shift,
    /// When anything may be read again, and when what moved may.
    turn: Instant,
    moving_turn: Instant,
}

/// The tiles of a frame. They stand on the display, so those of a frame elsewhere are the same.
#[derive(Clone, Copy)]
struct Grid {
    all: Rect,
    columns: usize,
}

struct Tile {
    /// Cut to the frame.
    rect: Rect,
    is_unread: bool,
    /// What it looked like when it last changed, if its colors are others now. Compared with that, small steps add up.
    look: Option<Frame>,
    changed: Instant,
    is_moving: bool,
}

/// What happened to a tile of the newest frame.
#[derive(Clone, Copy, PartialEq)]
enum Change {
    Nothing,
    /// Only its colors changed.
    Color,
    /// What it shows now was not there, or is not known to have been.
    Other,
}

impl Screen {
    pub fn new(now: Instant) -> Screen {
        let view = View::new();
        Screen {
            grid: Grid::new(view.frame.rect()),
            view,
            spares: Vec::new(),
            known: Vec::new(),
            tiles: Vec::new(),
            scrolled: Shift::default(),
            turn: now,
            moving_turn: now,
        }
    }

    pub fn frame(&self) -> &Arc<Frame> {
        &self.view.frame
    }

    /// The lines of the newest frame that have been read.
    pub fn known(&self) -> &[Reading] {
        &self.known
    }

    /// Takes a new frame and keeps what has been read of the last one where it still shows. False when it is the same.
    pub fn follow(&mut self, picture: Picture, now: Instant) -> bool {
        let changed = &self.view.changes(picture);
        if changed.is_empty() {
            return false;
        }
        let picture = Picture { changed, ..picture };
        for view in self.spares.iter_mut().chain([&mut self.view]) {
            view.outdate(picture);
        }
        let view = self.view_of(picture);
        let last = std::mem::replace(&mut self.view, View::new());
        let (old, new) = (last.sight(), view.sight());
        let (was, all) = (old.frame.rect(), new.frame.rect());
        let (grid, was_unread) = (
            self.grid,
            self.tiles.iter().map(|tile| tile.is_unread).collect::<Vec<_>>(),
        );
        if was != all {
            self.move_tiles(all, now);
        }

        let changed = (0..self.tiles.len()).filter(|&at| {
            let rect = self.tiles[at].rect;
            let can_differ = was != all || picture.changed.iter().any(|place| place.touches(&rect));
            can_differ && !(was.holds(&rect) && old.is_at(rect, new, Shift::default()))
        });
        let changed: Vec<usize> = changed.collect();
        let distance = self.distance(old, new, &changed);
        self.scrolled += distance;
        // What scrolled did not move by itself, and can be read at once. So can what came in over the edge.
        let (mut scrolled, mut moved) = (Vec::new(), Vec::new());
        let mut changes = vec![Change::Nothing; self.tiles.len()];
        let mut tint = None;
        for at in changed {
            let tile = &mut self.tiles[at];
            let from = tile.rect.moved(-distance).filter(|from| was.holds(from));
            changes[at] = Change::Other;
            match from {
                Some(from) if distance != Shift::default() && old.is_at(from, new, distance) => {
                    scrolled.push((at, Some(from)))
                }
                // A video is not looked at in every frame. It cannot rest before the next look anyway.
                Some(_) if was.holds(&tile.rect) && tile.is_moving && now < tile.changed + LOOK => {}
                Some(_) if was.holds(&tile.rect) => {
                    if tile.is_tinted(old, new, &mut tint) {
                        changes[at] = Change::Color;
                    } else {
                        moved.push(at);
                    }
                }
                _ => scrolled.push((at, None)),
            }
        }

        let known = std::mem::take(&mut self.known);
        let lines: Vec<Rect> = known.iter().map(|reading| reading.rect).collect();
        let is_tinted = |rect: Rect, shift: Shift| {
            // Only what is in the line counts where a tile holds more.
            shift == Shift::default()
                && self.grid.touching(rect).all(|at| {
                    let part = self.tiles[at].rect.common(&rect);
                    changes[at] != Change::Other
                        || part.is_none_or(|part| {
                            self.tiles[at].looks_same(part, old.frame, new.frame, &mut None)
                        })
                })
        };
        let mut again = Vec::new();
        self.known = follow(known, old, new, distance, is_tinted, &mut again);
        // A line can come to where another stayed that says the same, or that says what the line begins with.
        let rank = |reading: &Reading, at: usize| (reading.rect.length(), reading.is_whole, Reverse(at));
        let whole = self
            .known
            .iter()
            .enumerate()
            .filter(|(_, reading)| reading.is_whole);
        let whole: Vec<_> = whole
            .map(|(at, reading)| (reading.rect, rank(reading, at)))
            .collect();
        let (mut at, mut places) = (0.., HashSet::new());
        self.known.retain(|reading| {
            let rank = at.next().map(|at| rank(reading, at));
            let is_part = |(line, above): &(Rect, _)| line.covers(&reading.rect) && Some(*above) > rank;
            !whole.iter().any(is_part) && places.insert(reading.rect)
        });

        for (at, from) in scrolled {
            let tile = &mut self.tiles[at];
            (tile.look, tile.is_moving) = (None, false);
            // What was read before it scrolled does not have to be searched again.
            tile.is_unread = from.is_none_or(|from| grid.touching(from).any(|at| was_unread[at]));
        }
        for &at in &moved {
            let tile = &mut self.tiles[at];
            (tile.is_unread, tile.look) = (true, None);
        }
        again.extend(self.lost(&lines, old, new, distance));
        self.look_again(&again);
        self.note(&moved, now);

        self.view = view;
        self.spares.push(last);
        if self.spares.len() > SPARES {
            self.spares.remove(0);
        }
        true
    }

    /// The picture, in the memory of an older frame where there is one that nobody holds.
    fn view_of(&mut self, picture: Picture) -> View {
        let is_taken = |spare: &mut View| spare.copy(picture).is_some();
        match self.spares.iter_mut().position(is_taken) {
            Some(at) => self.spares.remove(at),
            None => {
                let mut view = View::new();
                view.copy(picture);
                view
            }
        }
    }

    /// Makes the tiles those of a frame in `all`. One that shows nothing more than before stays what it was.
    fn move_tiles(&mut self, all: Rect, now: Instant) {
        let grid = Grid::new(all);
        let tile = |rect: Rect| {
            let last = self.grid.touching(rect).next();
            let last = last
                .map(|at| &mut self.tiles[at])
                .filter(|last| last.rect.holds(&rect));
            last.map_or(
                Tile {
                    rect,
                    is_unread: true,
                    look: None,
                    changed: now,
                    is_moving: false,
                },
                |last| Tile {
                    rect,
                    look: last.look.take(),
                    ..*last
                },
            )
        };
        self.tiles = tiles(all).map(tile).collect();
        self.grid = grid;
    }

    /// The places in `new` of the `lines` of `old` that still show, where they were or where they went by `distance`, but are
    /// not known there any more. The edge may have cut one, and another may have left its place to one that says the same.
    /// Where the edge cuts a line along half of its thickness, it cuts its text too.
    fn lost(&self, lines: &[Rect], old: Sight, new: Sight, distance: Shift) -> Vec<Rect> {
        let (was, all) = (old.frame.rect(), new.frame.rect());
        let places = lines.iter().flat_map(|line| {
            [Shift::default(), distance].into_iter().filter_map(move |shift| {
                let from = line.staying(shift, &all)?;
                let now = from.moved(shift)?;
                let is_half = if line.is_column() {
                    from.width * 2 > line.width
                } else {
                    from.height * 2 > line.height
                };
                let is_lost = is_half
                    && was.holds(&from)
                    && !self.known.iter().any(|reading| reading.rect == now)
                    && old.is_at(from, new, shift);
                is_lost.then_some(now)
            })
        });
        places.collect()
    }

    fn look_again(&mut self, places: &[Rect]) {
        for at in places.iter().flat_map(|place| self.grid.touching(*place)) {
            self.tiles[at].is_unread = true;
        }
    }

    /// How far the screen scrolled what was in the tiles `changed` of `old`.
    fn distance(&self, old: Sight, new: Sight, changed: &[usize]) -> Shift {
        let (was, all) = (old.frame.rect(), new.frame.rect());
        let tiles = changed.iter().map(|&at| self.tiles[at].rect);
        // A blank strip is everywhere.
        let inked: Vec<Rect> = tiles
            .filter(|tile| was.holds(tile) && !old.is_plain(*tile))
            .collect();
        let strips = inked.iter().step_by(inked.len() / STRIPS + 1);
        let strip = |tile: &Rect| {
            let width = STRIP_WIDTH;
            let strip = Rect { width, ..*tile }.common(&was)?;
            strip.staying_across(Shift::default(), &all)
        };
        let strips: Vec<Rect> = strips.filter_map(strip).collect();
        let count = |distance: Shift| {
            let is_there = |strip: &&Rect| {
                let now = strip.moved(distance);
                now.is_some_and(|now| all.holds(&now)) && old.is_at(**strip, new, distance)
            };
            strips.iter().filter(is_there).count()
        };
        let mut distances: Vec<Shift> = strips.iter().filter_map(|strip| old.find(*strip, new)).collect();
        distances.sort_unstable_by_key(|distance| (distance.y, distance.x));
        distances.dedup();
        // What moves by itself can look like something that scrolled, but not in most places. A line that grows at its start
        // pushes the rest aside, and that is no scrolling either.
        let counts = distances.into_iter().map(|distance| (count(distance), distance));
        let most = counts.max_by_key(|(count, _)| *count);
        most.filter(|(count, distance)| *count >= ENOUGH || distance.x == 0 && count * 2 > strips.len())
            .map_or(Shift::default(), |(_, distance)| distance)
    }

    /// Notes that the tiles `changed` did so now, and which of them move.
    fn note(&mut self, changed: &[usize], now: Instant) {
        let (columns, count) = (self.grid.columns, self.tiles.len());
        let around = |at: usize, reach: usize| around(at, reach, columns, count);
        let recent: Vec<bool> = self.tiles.iter().map(|tile| now < tile.changed + REST).collect();
        let is_again = |&at: &usize| around(at, 1).any(|near| recent[near].contains(&true));
        let mut moving: Vec<usize> = changed.iter().copied().filter(is_again).collect();

        let mut is_new = vec![false; count];
        for &at in changed {
            is_new[at] = true;
            (self.tiles[at].changed, self.tiles[at].is_moving) = (now, false);
        }
        let is_changed = is_new.clone();
        // All that changed in one piece moves when a part of it does.
        while let Some(at) = moving.pop() {
            if std::mem::take(&mut is_new[at]) {
                self.tiles[at].is_moving = true;
                moving.extend(around(at, 1).flatten().filter(|near| is_new[*near]));
                // Only from the rim of the piece is anything else in reach.
                if around(at, 1).all(|near| !is_changed[near].contains(&false)) {
                    continue;
                }
                for near in around(at, REACH) {
                    let moving = self.tiles[near].iter_mut().filter(|tile| tile.is_moving);
                    moving.for_each(|tile| tile.changed = now);
                }
            }
        }
    }

    /// What the newest frame still shows of `readings`, which come from `frame`.
    fn now(&self, readings: Vec<Reading>, frame: &Frame, longer: &mut Vec<Rect>) -> Vec<Reading> {
        let (old, new) = (Sight::bare(frame), self.view.sight());
        let is_tinted = |rect: Rect, shift: Shift| is_tinted(rect, frame, new.frame, shift);
        follow(readings, old, new, self.scrolled, is_tinted, longer)
    }

    /// Notes the `lines` of `frame` that are going to be read, to know where they are by then.
    pub fn expect(&mut self, lines: &[Rect], frame: &Frame) {
        let open = lines.iter().map(|&rect| Reading {
            rect,
            patches: Vec::new(),
            is_whole: false,
        });
        let mut open = self.now(open.collect(), frame, &mut Vec::new());
        // One that left the screen can look like what another begins with, which needs no reading.
        let all = self.view.frame.rect();
        let stays = |open: &Reading| {
            let places = lines.iter().flat_map(|line| {
                [Shift::default(), self.scrolled].map(|shift| line.staying(shift, &all)?.moved(shift))
            });
            places.flatten().any(|place| place == open.rect)
        };
        open.retain(|open| {
            let is_part = |known: &Reading| {
                known.is_whole && known.rect.covers(&open.rect) && known.rect.length() > open.rect.length()
            };
            stays(open) || !self.known.iter().any(is_part)
        });
        // What was read of a part of these lines only stays until they are read.
        for known in &mut self.known {
            known.is_whole &= !open.iter().any(|line| line.rect.covers(&known.rect));
        }
        self.known.extend(open);
        let lost = self.lost(lines, Sight::bare(frame), self.view.sight(), self.scrolled);
        self.look_again(&lost);
    }

    /// Has the lines read again that were expected and are still on the screen, but whose reading was not for what they
    /// look like now.
    pub fn finish(&mut self) {
        let open = self.known.extract_if(.., |reading| reading.is_open());
        let open: Vec<Rect> = open.map(|reading| reading.rect).collect();
        self.look_again(&open);
    }

    /// Adds lines read from `frame`, which may be older than the newest one.
    pub fn add(&mut self, readings: Vec<Reading>, frame: &Frame) {
        let mut longer = Vec::new();
        let mut readings = self.now(readings, frame, &mut longer);
        // A line that left the screen can look like another, or like what another begins with, but is not expected there.
        let mut places = HashSet::new();
        readings.retain(|new| {
            let is_expected = |known: &Reading| known.is_open() && known.rect == new.rect;
            let is_part = |known: &Reading| {
                (known.is_whole || known.is_open())
                    && known.rect.covers(&new.rect)
                    && known.rect.length() >= new.rect.length()
            };
            (self.known.iter().any(is_expected) || !self.known.iter().any(is_part)) && places.insert(new.rect)
        });
        add(&mut self.known, readings);
        self.look_again(&longer);
    }

    /// Whether some of what `line` holds in `frame` is still on the newest one. Only one end of it may move, as with a
    /// spinner in front of text.
    pub fn shows(&self, line: Rect, frame: &Frame) -> bool {
        let (x, y) = (line.right() - line.width / 2, line.bottom() - line.height / 2);
        let halves = if line.is_column() {
            let height = line.height / 2;
            [line.y, y].map(|y| Rect { y, height, ..line })
        } else {
            let width = line.width / 2;
            [line.x, x].map(|x| Rect { x, width, ..line })
        };
        let halves = halves.map(|rect| Reading {
            rect,
            patches: Vec::new(),
            is_whole: true,
        });
        !self.now(halves.into(), frame, &mut Vec::new()).is_empty()
    }

    /// Has `places` read again, after a while.
    pub fn put_back(&mut self, places: &[Rect], now: Instant) {
        for tile in &mut self.tiles {
            if !tile.is_unread && places.iter().any(|place| place.touches(&tile.rect)) {
                (tile.is_unread, tile.is_moving, tile.changed) = (true, true, now);
            }
        }
    }

    /// The places to read now, from the top down. They count as read from here on.
    pub fn take(&mut self, now: Instant) -> Vec<Rect> {
        self.scrolled = Shift::default();
        let (turn, moving_turn) = (self.turn, self.moving_turn);
        let mut places: Vec<Rect> = Vec::new();
        for tile in &mut self.tiles {
            if tile.due(turn, moving_turn).is_none_or(|due| due > now) {
                continue;
            }
            tile.is_unread = false;
            self.turn = now + GAP;
            if std::mem::take(&mut tile.is_moving) {
                self.moving_turn = now + PAUSE;
            }
            // Tiles side by side are one place, since there can be tens of thousands.
            match places.last_mut() {
                Some(last) if (last.y, last.right()) == (tile.rect.y, tile.rect.x) => {
                    last.width += tile.rect.width
                }
                _ => places.push(tile.rect),
            }
        }
        places
    }

    /// When there is a place to read, if nothing changes until then.
    pub fn next(&self) -> Option<Instant> {
        let due = |tile: &Tile| tile.due(self.turn, self.moving_turn);
        self.tiles.iter().filter_map(due).min()
    }
}

impl Grid {
    fn new(all: Rect) -> Grid {
        let columns = all.right().div_ceil(TILE) - all.x / TILE;
        Grid {
            all,
            columns: columns as usize,
        }
    }

    /// The tiles that hold some of `place`.
    fn touching(self, place: Rect) -> impl Iterator<Item = usize> {
        let (left, top) = (self.all.x / TILE, self.all.y / TILE);
        let near = |from: u32, to: u32, start: u32| {
            (from / TILE - start) as usize..(to.div_ceil(TILE) - start) as usize
        };
        place.common(&self.all).into_iter().flat_map(move |place| {
            let columns = near(place.x, place.right(), left);
            near(place.y, place.bottom(), top)
                .flat_map(move |row| columns.clone().map(move |column| row * self.columns + column))
        })
    }
}

impl Tile {
    /// Whether only the colors of the tile changed.
    fn is_tinted(&mut self, old: Sight, new: Sight, last: &mut Option<Tint>) -> bool {
        // One color turns into another, and there is nothing else to see.
        if self.look.is_none() && old.is_plain(self.rect) && new.is_plain(self.rect) {
            return true;
        }
        let is_tinted = self.looks_same(self.rect, old.frame, new.frame, last);
        if is_tinted && self.look.is_none() {
            self.look = Some(old.frame.part(self.rect));
        }
        is_tinted
    }

    /// Whether `part` of the tile shows in `new` what it did when the tile last changed, where `old` is the last frame.
    fn looks_same(&self, part: Rect, old: &Frame, new: &Frame, last: &mut Option<Tint>) -> bool {
        let old = self.look.as_ref().unwrap_or(old);
        looks_same(part, old, new, Shift::default(), last)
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

/// The tiles at most `reach` away from `at`, row by row, where `count` tiles stand in rows of `columns`.
fn around(at: usize, reach: usize, columns: usize, count: usize) -> impl Iterator<Item = Range<usize>> {
    let near = move |at: usize, end: usize| at.saturating_sub(reach)..(at + reach + 1).min(end);
    let Range { start, end } = near(at % columns, columns);
    near(at / columns, count / columns).map(move |row| row * columns + start..row * columns + end)
}
