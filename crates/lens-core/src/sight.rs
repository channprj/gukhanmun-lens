//! Compares what two frames show by a number for each short run of pixels, which takes a small part of the time that
//! the pixels would.

use std::sync::Arc;

use crate::tint::TILE;
use crate::{Frame, Picture, Rect, Shift};

const RUN: usize = TILE as usize;

/// Keeps a frame with its prints, in memory that the next one can take over. New memory for a large frame costs as much
/// time as filling it.
pub struct View {
    pub frame: Arc<Frame>,
    /// Column by column, because what scrolls stays in its column. The runs stand where the tiles do.
    prints: Vec<u64>,
}

/// A frame, and its prints unless it is an older one.
#[derive(Clone, Copy)]
pub struct Sight<'a> {
    pub frame: &'a Frame,
    prints: &'a [u64],
}

impl View {
    pub fn new() -> View {
        View {
            frame: Arc::new(Frame {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
                bgra: Vec::new(),
            }),
            prints: Vec::new(),
        }
    }

    pub fn sight(&self) -> Sight<'_> {
        Sight {
            frame: &self.frame,
            prints: &self.prints,
        }
    }

    /// Whether `picture` is what this holds.
    pub fn shows(&self, picture: Picture) -> bool {
        let height = picture.rect.height as usize;
        self.frame.rect() == picture.rect
            && bands(picture).all(|Band { top, rows, prints }| {
                let mut old = self.prints.chunks_exact(height);
                let mut new = prints.iter();
                new.all(|new| {
                    old.next()
                        .is_some_and(|old| old[top..][..rows.len()] == new[..rows.len()])
                })
            })
    }

    /// Takes over `picture`. Rows that are here already are not copied. None while someone still holds the frame.
    pub fn copy(&mut self, picture: Picture) -> Option<()> {
        let frame = Arc::get_mut(&mut self.frame)?;
        let Rect { x, y, width, height } = picture.rect;
        let is_new = frame.rect() != picture.rect;
        if is_new {
            (frame.x, frame.y, frame.width, frame.height) = (x, y, width, height);
            frame.bgra.resize((width * height * 4) as usize, 0);
            self.prints.resize(columns(picture.rect) * height as usize, 0);
        }
        for Band { top, rows, prints } in bands(picture) {
            let mut differs = [is_new; RUN];
            for (old, new) in self.prints.chunks_exact_mut(height as usize).zip(prints) {
                for ((old, new), differs) in old[top..].iter_mut().zip(new).zip(&mut differs) {
                    *differs |= *old != new;
                    *old = new;
                }
            }
            let old = frame.bgra[top * width as usize * 4..].chunks_exact_mut(width as usize * 4);
            for ((old, new), _) in old.zip(rows).zip(differs).filter(|(_, differs)| *differs) {
                old.copy_from_slice(new.as_flattened());
            }
        }
        Some(())
    }
}

impl<'a> Sight<'a> {
    /// A frame without prints, which takes longer to compare.
    pub fn bare(frame: &'a Frame) -> Sight<'a> {
        Sight { frame, prints: &[] }
    }

    /// The prints of the rows of `rect` in the column of tiles that holds `x`.
    fn prints(&self, x: u32, rect: Rect) -> &'a [u64] {
        let column = (x / TILE - self.frame.x / TILE) as usize;
        let start = column * self.frame.height as usize + (rect.y - self.frame.y) as usize;
        &self.prints[start..start + rect.height as usize]
    }

    /// Whether the tile `rect` has a single color.
    pub fn is_plain(&self, rect: Rect) -> bool {
        let prints = self.prints(rect.x, rect);
        prints[0] & 1 == 1 && prints.iter().all(|print| *print == prints[0])
    }

    /// Whether `new` shows what this shows in `rect` where that went by `shift`. Both hold it.
    pub fn is_at(&self, rect: Rect, new: Sight, shift: Shift) -> bool {
        let Some(now) = rect.moved(shift) else {
            return false;
        };
        // What went sideways has other pixels in its runs.
        let has_prints = !self.prints.is_empty() && shift.x == 0;
        if rect.width == TILE && rect.x.is_multiple_of(TILE) && has_prints {
            return self.prints(rect.x, rect) == new.prints(rect.x, now);
        }
        // Only runs that are all in `rect`, and that no frame cuts where the other does not, tell something about it.
        let (mut left, mut right) = (rect.x.next_multiple_of(TILE), rect.right() / TILE * TILE);
        let [old_all, new_all] = [self, &new].map(|sight| sight.frame.rect());
        if rect.x == old_all.x && rect.x == new_all.x {
            left = rect.x;
        }
        if rect.right() == old_all.right() && rect.right() == new_all.right() {
            right = rect.right();
        }
        if !has_prints || left >= right {
            (left, right) = (rect.x, rect.x);
        }
        let mut runs = (left / TILE..right.div_ceil(TILE)).map(|column| (column * TILE).max(left));
        let rest = [rect.x..left, right..rect.right()];
        (left == right || runs.all(|x| self.prints(x, rect) == new.prints(x, now)))
            && rest
                .into_iter()
                .filter(|columns| !columns.is_empty())
                .all(|columns| {
                    // Rows at the edge are blank on most lines. The middle one tells two lines apart at once.
                    let middle = rect.height / 2;
                    (middle..rect.height).chain(0..middle).all(|row| {
                        let [old, new] = [(self, rect), (&new, now)].map(|(sight, place)| {
                            let [start, end] = [columns.start, columns.end].map(|x| x - rect.x + place.x);
                            sight.frame.row(start..end, place.y + row)
                        });
                        old == new
                    })
                })
    }

    /// Where what `rect` holds went in `new`. The nearest place counts. A page that scrolls goes up and down or sideways, not
    /// both.
    pub fn find(&self, rect: Rect, new: Sight) -> Option<Shift> {
        self.find_down(rect, new).or_else(|| self.find_across(rect, new))
    }

    fn find_down(&self, rect: Rect, new: Sight) -> Option<Shift> {
        let all = new.frame.rect();
        if rect.x < all.x || rect.right() > all.right() {
            return None;
        }
        let least = all.y as i32 - rect.y as i32;
        let most = all.bottom() as i32 - rect.bottom() as i32;
        let shifts = (1..=most.max(-least)).flat_map(|distance| [-distance, distance]);
        let shifts = shifts.filter(|shift| (least..=most).contains(shift));
        let mut shifts = shifts.map(|y| Shift { x: 0, y });
        let Some((x, y, print)) = self.mark(rect) else {
            return shifts.find(|&shift| self.is_at(rect, new, shift));
        };
        let prints = new.prints(x, all);
        // Most of what is not near is nowhere.
        if !prints.contains(&print) {
            return None;
        }
        let top = y as i32 - all.y as i32;
        shifts.find(|&shift| prints[(top + shift.y) as usize] == print && self.is_at(rect, new, shift))
    }

    fn find_across(&self, rect: Rect, new: Sight) -> Option<Shift> {
        let all = new.frame.rect();
        // A few pixels that begin with a change are in few places of a row.
        let middle = rect.y + rect.height / 2;
        let (x, y, mark) = (middle..rect.bottom()).chain(rect.y..middle).find_map(|y| {
            let row = self.frame.row(rect.x..rect.right(), y);
            let at = row.windows(RUN).position(|run| run[0] != run[1])?;
            Some((rect.x + at as u32, y, &row[at..at + RUN]))
        })?;
        let row = (all.y..all.bottom())
            .contains(&y)
            .then(|| new.frame.row(all.x..all.right(), y))?;
        let places = (all.x..).zip(row.windows(RUN)).filter(|(_, run)| *run == mark);
        let mut shifts: Vec<Shift> = places
            .map(|(place, _)| Shift {
                x: place as i32 - x as i32,
                y: 0,
            })
            .collect();
        shifts.sort_by_key(|shift| shift.x.abs());
        shifts.into_iter().find(|&shift| {
            let now = rect.moved(shift);
            shift.x != 0 && now.is_some_and(|now| all.holds(&now)) && self.is_at(rect, new, shift)
        })
    }

    /// A run in `rect` that few other rows have, where it is, and its print.
    fn mark(&self, rect: Rect) -> Option<(u32, u32, u64)> {
        let middle = (rect.y + rect.height / 2).max(rect.y + 1);
        let print = |x: u32, y: u32| print(self.frame.row(x..x + TILE, y));
        (middle..rect.bottom()).chain(rect.y + 1..middle).find_map(|y| {
            let runs = (rect.x.next_multiple_of(TILE)..rect.right() / TILE * TILE).step_by(RUN);
            let mut prints = runs.map(|x| (x, y, print(x, y)));
            prints.find(|&(x, y, this)| this & 1 == 0 && this != print(x, y - 1))
        })
    }
}

fn columns(rect: Rect) -> usize {
    (rect.right().div_ceil(TILE) - rect.x / TILE) as usize
}

/// Some rows of a picture that follow each other.
struct Band<'a> {
    /// The first of them.
    top: usize,
    rows: Vec<&'a [[u8; 4]]>,
    /// Column by column.
    prints: Vec<[u64; RUN]>,
}

/// One column of prints lies far from the next in `View`, so writing them there row by row would take longer than making
/// them.
fn bands(picture: Picture) -> impl Iterator<Item = Band> {
    let mut rows = picture.rows();
    let tops = (0..picture.rect.height as usize).step_by(RUN);
    tops.map(move |top| {
        let rows: Vec<_> = rows.by_ref().take(RUN).collect();
        let mut prints = vec![[0; RUN]; columns(picture.rect)];
        for (at, row) in rows.iter().enumerate() {
            for (prints, run) in prints.iter_mut().zip(runs(row, picture.rect.x)) {
                prints[at] = print(run);
            }
        }
        Band { top, rows, prints }
    })
}

/// The parts of a row from `x` on that lie in one tile each.
fn runs(row: &[[u8; 4]], x: u32) -> impl Iterator<Item = &[[u8; 4]]> {
    let first = (x.next_multiple_of(TILE) - x) as usize;
    let (first, rest) = row.split_at(first.min(row.len()));
    let first = Some(first).filter(|first| !first.is_empty());
    first.into_iter().chain(rest.chunks(RUN))
}

/// A number that only runs with the same pixels share, as far as anyone will see. It is odd when they have one color.
fn print(run: &[[u8; 4]]) -> u64 {
    const KEYS: [u64; 8] = [
        0xa0761d6478bd642f,
        0xe7037ed1a0b428db,
        0x8ebc6af09c88c6e3,
        0x589965cc75374cc3,
        0x1d8e4e27c47d124f,
        0xeb44accab455d165,
        0x9c6e6877736c46e3,
        0x72be5d74f27b8965,
    ];
    let mut whole = [[0; 4]; RUN];
    let run: &[[u8; 4]; RUN] = match run.try_into() {
        Ok(run) => run,
        // The edge of the frame cuts it.
        Err(_) => {
            whole.fill(run[0]);
            whole[..run.len()].copy_from_slice(run);
            &whole
        }
    };
    let words: [u64; RUN / 2] =
        std::array::from_fn(|at| u64::from_le_bytes(*run.as_flattened().as_chunks().0.get(at).unwrap()));
    let first = words[0];
    if first == first.rotate_left(32) && words.iter().fold(0, |all, word| all | (word ^ first)) == 0 {
        return first << 1 | 1;
    }
    let mut sum = 0;
    for (words, keys) in words.as_chunks::<2>().0.iter().zip(KEYS.as_chunks::<2>().0) {
        let product = u128::from(words[0] ^ keys[0]) * u128::from(words[1] ^ keys[1]);
        sum ^= product as u64 ^ (product >> 64) as u64;
    }
    sum << 1
}
