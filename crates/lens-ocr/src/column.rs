//! Reads characters of a column once more, upright and side by side. On its side 二 looks like 11, and 氣 like 氮.

use std::ops::Range;

use lens_core::Frame;

use crate::Error;
use crate::marks::{Marks, is_bar, is_hanja};
use crate::read::{Reader, Seen};

/// Hanja on their side that the model gives less than this are often others.
const SURE: f32 = 8.0;

/// The place of one character in the turned column.
struct Cell {
    columns: Range<u32>,
    /// Those with something of it.
    ink: Range<u32>,
}

impl Reader {
    /// `seen` is what the model sees in `turned`, which is a column on its side.
    pub fn read_upright(
        &mut self,
        turned: &Frame,
        marks: &Marks,
        seen: Vec<Seen>,
        charset: &[String],
    ) -> Result<Vec<Seen>, Error> {
        let mut cells = Vec::new();
        let runs = seen.chunk_by(|a, b| is_bar(a.char) && is_bar(b.char));
        // Each run with its cells. Most need none.
        let mut start = 0;
        let runs: Vec<(&[Seen], Range<usize>)> = runs
            .map(|run| {
                let chars = start..start + run.len();
                start = chars.end;
                let first = cells.len();
                if is_unsure(&seen, chars.clone()) {
                    let found = find(turned, marks, &seen, chars);
                    cells.extend(found.into_iter().map(|columns| Cell {
                        ink: marks.ink(columns.clone()),
                        columns,
                    }));
                }
                (run, first..cells.len())
            })
            .collect();
        if cells.is_empty() {
            return Ok(seen);
        }

        let strip = upright(turned, &cells, marks.size.ceil() as u32);
        let mut again = vec![Vec::new(); cells.len()];
        for seen in self.read_row(&strip, strip.rect(), charset)? {
            if seen.char != ' ' {
                again[((seen.center / strip.height as f32) as usize).min(cells.len() - 1)].push(seen);
            }
        }
        let mut all = Vec::new();
        for (run, cells_of_run) in runs {
            if cells_of_run.is_empty() {
                all.extend(run);
            }
            for at in cells_of_run {
                let Cell { columns, ink } = &cells[at];
                match again[at][..] {
                    [one] if is_bar(run[0].char) || one.score > run[0].score => all.push(Seen {
                        center: (ink.start + ink.end) as f32 / 2.0,
                        ..one
                    }),
                    _ => all.extend(run.iter().filter(|seen| columns.contains(&(seen.center as u32)))),
                }
            }
        }
        Ok(all)
    }
}

/// Whether the run `chars` of `seen` has to be read again. Hangul never does, and is often cut wrong: 들 would become 드.
fn is_unsure(seen: &[Seen], chars: Range<usize>) -> bool {
    let run = &seen[chars.clone()];
    if !is_bar(run[0].char) {
        return is_hanja(run[0].char) && run[0].score < SURE;
    }
    let before = chars.start.checked_sub(1).and_then(|at| seen.get(at));
    let near = || {
        before
            .into_iter()
            .chain(seen.get(chars.end))
            .map(|seen| seen.char)
    };
    // A year in large type can read as 110110, without its 年.
    if run.len() == seen.len() {
        return true;
    }
    // Otherwise these are digits or letters, which do lie on their side.
    near().chain(run.iter().map(|seen| seen.char)).any(is_hanja) && !near().any(|c| c.is_ascii_alphanumeric())
}

/// Where the characters of the run `chars` of `seen` are.
fn find(turned: &Frame, marks: &Marks, seen: &[Seen], chars: Range<usize>) -> Vec<Range<u32>> {
    let cut = |left: Seen, right: Seen| {
        // Hanja are as tall as they are wide, so they tell where they end. Hangul can be less tall, and bars tell nothing.
        let is_known = |seen: Seen| is_hanja(seen.char) && !is_bar(seen.char);
        let guess = match [left, right].map(is_known) {
            [true, false] => left.center + marks.size / 2.0,
            [false, true] => right.center - marks.size / 2.0,
            _ => (left.center + right.center) / 2.0,
        };
        marks.cut(left.center, right.center, guess)
    };
    let start = chars
        .start
        .checked_sub(1)
        .map_or(0, |before| cut(seen[before], seen[chars.start]));
    let end = seen
        .get(chars.end)
        .map_or(turned.width, |after| cut(seen[chars.end - 1], *after));
    let columns = start..end;
    if is_bar(seen[chars.start].char) {
        marks.cells(columns)
    } else {
        vec![columns]
    }
}

/// The `cells` of a column that lies on its side, each upright in a square of `side`, in one row.
fn upright(turned: &Frame, cells: &[Cell], side: u32) -> Frame {
    let mut bgra = Vec::with_capacity((side * side * 4) as usize * cells.len());
    for row in 0..side {
        for Cell { columns, ink } in cells {
            // Above and below its own place a cell goes on with the blank there.
            let x = (ink.start + ink.end + 2 * row).saturating_sub(side) / 2;
            let x = x.clamp(columns.start, columns.end - 1);
            for column in 0..side {
                let y = (turned.height + side).saturating_sub(2 * column + 1) / 2;
                bgra.extend(turned.pixel(x, y.min(turned.height - 1)));
            }
        }
    }
    Frame {
        x: 0,
        y: 0,
        width: side * cells.len() as u32,
        height: side,
        bgra,
    }
}
