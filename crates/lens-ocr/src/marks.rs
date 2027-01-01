//! Where a line has ink. The model says what the characters are, but not well where they are.

use std::ops::Range;

use lens_core::{Frame, Line, Rect, pitch};

use crate::read::Seen;

/// The least difference between ink and paper.
const INK: u8 = 24;

pub struct Marks {
    rect: Rect,
    /// How much the pixels of each column differ, in the color where they do most. An underline does not count.
    pub contrast: Vec<u8>,
    /// How wide a full character is, when the line is a column that lies on its side.
    pub size: f32,
    /// How far it is from one such character to the next.
    pub step: f32,
    is_column: bool,
}

/// Whether `c` is hanja, hangul or kana, which are as wide as they are tall.
fn is_full(c: char) -> bool {
    c >= '\u{2e80}' && c.is_alphanumeric() || is_hanja(c)
}

pub fn is_hanja(c: char) -> bool {
    matches!(c, '〇' | '○' | '㐀'..='鿿')
}

/// Whether `c` is one of 一, 二, 三 and 〇, or what they can look like on their side.
pub fn is_bar(c: char) -> bool {
    "一二三〇○1Il|0Oo-=".contains(c)
}

/// The difference in the color that differs most.
fn contrast(a: [u8; 4], b: [u8; 4]) -> u8 {
    (0..3).map(|at| a[at].abs_diff(b[at])).max().unwrap_or(0)
}

/// How far it is from each character that counts to the next, the least first.
fn steps(seen: &[Seen], counts: impl Fn(&Seen) -> bool) -> Vec<f32> {
    let pairs = seen.array_windows().filter(|[a, b]| counts(a) && counts(b));
    let mut steps: Vec<f32> = pairs.map(|[a, b]| b.center - a.center).collect();
    steps.sort_by(f32::total_cmp);
    steps
}

impl Marks {
    pub fn new(frame: &Frame, rect: Rect) -> Marks {
        let width = rect.width as usize;
        let (mut low, mut high) = (vec![[u8::MAX; 4]; width], vec![[0; 4]; width]);
        // One color that is longer than any stroke is the paper, or an underline when there is paper above it.
        let long = rect.height as usize * 3 / 2;
        let mut papers = vec![None; width];
        for y in rect.y..rect.bottom() {
            let row = frame.row(rect.x..rect.right(), y);
            let mut start = 0;
            for run in row.chunk_by(|a, b| a == b) {
                let columns = start..start + run.len();
                start = columns.end;
                if run.len() >= long {
                    let papers = &mut papers[columns.clone()];
                    let paper = papers[run.len() / 2].unwrap_or(run[0]);
                    papers
                        .iter_mut()
                        .for_each(|paper| *paper = paper.or(Some(run[0])));
                    if contrast(paper, run[0]) > INK {
                        continue;
                    }
                }
                for ((pixel, low), high) in run.iter().zip(&mut low[columns.clone()]).zip(&mut high[columns])
                {
                    for ((value, low), high) in pixel.iter().zip(low).zip(high) {
                        (*low, *high) = ((*low).min(*value), (*high).max(*value));
                    }
                }
            }
        }
        Marks {
            rect,
            contrast: high.into_iter().zip(low).map(|(a, b)| contrast(a, b)).collect(),
            size: 0.0,
            step: 0.0,
            is_column: false,
        }
    }

    /// Those of a column that lies on its side, where the model sees `seen`.
    pub fn of_column(turned: &Frame, seen: &[Seen]) -> Marks {
        let mut marks = Marks::new(turned, turned.rect());
        marks.is_column = true;
        marks.size = marks.measure(turned);
        // The model does not see well where bars are.
        let is_known = |seen: &Seen| is_full(seen.char) && !is_bar(seen.char);
        let steps = steps(seen, is_known);
        let step = steps.get(steps.len() / 2).unwrap_or(&marks.size);
        marks.step = step.clamp(marks.size, marks.size * 2.0);
        marks
    }

    /// The size of a full character. Most have a stroke that is nearly as tall as the line, and a few, such as 〇, can come
    /// from a larger font.
    fn measure(&self, frame: &Frame) -> f32 {
        let Rect { x, y, .. } = self.rect;
        let end = self.rect.right();
        let gaps = self.gaps(x..end);
        let starts = [x].into_iter().chain(gaps.iter().map(|gap| gap.end));
        let inks = starts.zip(gaps.iter().map(|gap| gap.start).chain([end]));
        let height = |(start, end): (u32, u32)| {
            let is_ink = |y: &u32| {
                let paper = frame.pixel(start.max(x + 1) - 1, *y);
                let row = frame.row(start..end, *y);
                row.iter().any(|pixel| contrast(*pixel, paper) > INK)
            };
            let mut rows = y..self.rect.bottom();
            let first = rows.find(is_ink)?;
            Some(rows.rfind(is_ink).unwrap_or(first) + 1 - first)
        };
        let mut heights: Vec<u32> = inks
            .filter(|(start, end)| start < end)
            .filter_map(height)
            .collect();
        heights.sort_unstable_by(|a, b| b.cmp(a));
        heights
            .get(heights.len() / 8)
            .map_or(self.rect.height, |height| *height) as f32
            * 1.08
    }

    /// The runs of blank columns in `columns`.
    fn gaps(&self, columns: Range<u32>) -> Vec<Range<u32>> {
        let mut at = columns.start.max(self.rect.x);
        let inside =
            (at - self.rect.x) as usize..(columns.end.min(self.rect.right()).max(at) - self.rect.x) as usize;
        let Some(inside) = self.contrast.get(inside) else {
            return Vec::new();
        };
        // An underline goes on through them.
        let blank = inside.iter().min().unwrap_or(&0).saturating_add(INK);
        let runs = inside.chunk_by(|a, b| (*a <= blank) == (*b <= blank));
        let gaps = runs.filter_map(|run| {
            at += run.len() as u32;
            (run[0] <= blank).then(|| at - run.len() as u32..at)
        });
        gaps.collect()
    }

    /// `columns` without the blank ones at its ends.
    pub fn ink(&self, columns: Range<u32>) -> Range<u32> {
        let gaps = self.gaps(columns.clone());
        let first = gaps.first().filter(|gap| gap.start == columns.start);
        let last = gaps.last().filter(|gap| gap.end == columns.end);
        let ink = first.map_or(columns.start, |gap| gap.end)..last.map_or(columns.end, |gap| gap.start);
        if ink.is_empty() { columns } else { ink }
    }

    /// Where the character at `left` ends and the one at `right` begins: the gap nearest to `guess`, since 는 has gaps of
    /// its own.
    pub fn cut(&self, left: f32, right: f32, guess: f32) -> u32 {
        let guess = guess.clamp(left, right) as u32;
        let gaps = self.gaps(left as u32..right as u32).into_iter();
        let cuts = gaps.map(|gap| guess.clamp(gap.start, gap.end - 1));
        cuts.min_by_key(|cut| cut.abs_diff(guess)).unwrap_or(guess)
    }

    /// Cuts `columns` of full characters between them. 三 has gaps too, so the cuts that give the best sizes count.
    pub fn cells(&self, columns: Range<u32>) -> Vec<Range<u32>> {
        let gaps = self.gaps(columns.clone()).into_iter();
        let inner = gaps
            .map(|gap| (gap.start + gap.end) / 2)
            .filter(|cut| *cut > columns.start);
        let cuts: Vec<u32> = [columns.start]
            .into_iter()
            .chain(inner)
            .chain([columns.end])
            .collect();
        // The least cost of cells up to each cut, and the cut before it.
        let mut ways = vec![(0.0f32, 0)];
        for to in 1..cuts.len() {
            let way = |from: usize| {
                let off = (cuts[to] - cuts[from]) as f32 / self.step - 1.0;
                (ways[from].0 + off * off, from)
            };
            ways.extend((0..to).map(way).min_by(|a, b| a.0.total_cmp(&b.0)));
        }
        let mut cells = Vec::new();
        let mut to = cuts.len() - 1;
        while to > 0 {
            let from = ways[to].1;
            cells.push(cuts[from]..cuts[to]);
            to = from;
        }
        cells.retain(|cell| !cell.is_empty());
        cells.reverse();
        // 〇 can touch the next one.
        let split = |cell: Range<u32>| {
            let ink = self.ink(cell.clone());
            let count = (ink.len() as f32 / self.size).round().max(1.0) as u32;
            let cut = move |at: u32| match at {
                0 => cell.start,
                at if at == count => cell.end,
                at => ink.start + ink.len() as u32 * at / count,
            };
            (0..count).map(move |at| cut(at)..cut(at + 1))
        };
        cells.into_iter().flat_map(split).collect()
    }

    fn pitch(&self, seen: &[Seen]) -> f32 {
        let text: Vec<char> = seen.iter().map(|seen| seen.char).collect();
        let centers = seen.iter().map(|seen| seen.center).collect();
        let line = Line {
            rect: self.rect,
            text: String::new(),
            centers,
        };
        pitch(&text, &line)
    }

    /// Puts spaces between full characters where there is room for one, and nowhere else. The model also sees them between
    /// characters that stand as close as any others, which splits words: 大統 領 reads as 대통 영.
    pub fn space(&self, seen: Vec<Seen>) -> Vec<Seen> {
        let pitch = self.pitch(&seen);
        let step = if self.is_column {
            Some(self.step)
        } else {
            let steps = steps(&seen, |seen| is_hanja(seen.char));
            // In a short title nearly half of them can have a space between them.
            steps.get(steps.len() / 3).copied()
        };
        // How far apart the two stand, in characters.
        let room = |left: Seen, right: Seen| {
            let gaps = self.gaps(left.center as u32..right.center as u32 + 1);
            let gap = gaps.iter().map(|gap| gap.len()).max().unwrap_or(0) as f32 / pitch;
            let Some(step) = step.filter(|_| self.is_column || is_hanja(left.char) && is_hanja(right.char))
            else {
                return gap;
            };
            // All hanja take as much of a row, and all characters of a column, whatever they fill: 日 has nearly as much
            // room beside it as there is in a space. Where they are is known to a tenth of one.
            let more = (right.center - left.center) / step - 0.93;
            if self.is_column && (is_bar(left.char) || is_bar(right.char)) {
                more
            } else {
                gap.min(more + 0.1)
            }
        };
        let mut all: Vec<Seen> = Vec::new();
        // Where a space can be, and the room there.
        let mut rooms: Vec<(usize, f32)> = Vec::new();
        for next in seen {
            if let [.., last, Seen { char: ' ', .. }] | [.., last] = all[..]
                && is_full(last.char)
                && is_full(next.char)
            {
                all.pop_if(|last| last.char == ' ');
                rooms.push((all.len(), room(last, next)));
            }
            all.push(next);
        }
        let mut usual: Vec<f32> = rooms.iter().map(|(_, room)| *room).collect();
        usual.sort_by(f32::total_cmp);
        // Text that fills its lines can stand further apart.
        let least = usual
            .get(usual.len() * 2 / 5)
            .map_or(0.0, |usual| usual + 0.16)
            .max(0.27);
        for (at, _) in rooms.into_iter().rev().filter(|(_, room)| *room >= least) {
            let center = (all[at - 1].center + all[at].center) / 2.0;
            all.insert(
                at,
                Seen {
                    char: ' ',
                    center,
                    score: 0.0,
                },
            );
        }
        // The model gives a circle for the zero of a number too. Elsewhere it is a button, or stands for a name: 金○○.
        for at in 1..all.len() {
            if all[at].char == '○' && "〇一二三四五六七八九十百千".contains(all[at - 1].char) {
                all[at].char = '〇';
            }
        }
        all
    }

    /// Turns a hyphen that is as wide as a character into 一.
    pub fn find_ones(&self, seen: &mut [Seen]) {
        let pitch = self.pitch(seen);
        for at in 0..seen.len() {
            let center = seen[at].center;
            let near = [at.checked_sub(1), Some(at + 1)].into_iter().flatten();
            let is_near = near.filter_map(|at| seen.get(at)).any(|seen| is_full(seen.char));
            if seen[at].char != '-' || !is_near {
                continue;
            }
            let gaps = self.gaps((center - pitch).max(0.0) as u32..(center + pitch) as u32);
            let left = gaps.iter().rfind(|gap| (gap.end as f32) <= center);
            let right = gaps.iter().find(|gap| gap.start as f32 > center);
            if let (Some(left), Some(right)) = (left, right)
                && (right.start - left.end) as f32 > pitch * 0.7
            {
                seen[at].char = '一';
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line 20 pixels tall with ink in the given columns.
    fn marks(width: u32, ink: &[Range<u32>]) -> Marks {
        let inside = |x: u32| ink.iter().any(|ink| ink.contains(&x));
        Marks {
            rect: Rect {
                x: 0,
                y: 0,
                width,
                height: 20,
            },
            contrast: (0..width).map(|x| if inside(x) { 200 } else { 0 }).collect(),
            size: 16.0,
            step: 16.0,
            is_column: false,
        }
    }

    fn seen(text: &str, centers: &[u32]) -> Vec<Seen> {
        let chars = text.chars().zip(centers);
        chars
            .map(|(char, center)| Seen {
                char,
                center: *center as f32,
                score: 1.0,
            })
            .collect()
    }

    fn text(seen: Vec<Seen>) -> String {
        seen.iter().map(|seen| seen.char).collect()
    }

    #[test]
    fn sees_ink_of_any_color() {
        // Dark red on a dark page differs by 26 in green.
        let (paper, ink) = ([0x1a, 0x1a, 0x1a, 255], [0, 0, 0xcc, 255]);
        let frame = Frame {
            x: 0,
            y: 0,
            width: 2,
            height: 2,
            bgra: [paper, ink, paper, paper].concat(),
        };
        assert_eq!(Marks::new(&frame, frame.rect()).contrast, [0, 0xcc - 0x1a]);
    }

    #[test]
    fn sees_no_ink_in_an_underline() {
        // Two strokes, and a line below the first and what is right of it. Below that is paper again.
        let (paper, ink) = ([255; 4], [0, 0, 0, 255]);
        let color = |x: u32, y: u32| match y {
            0 if x == 2 || x == 10 => ink,
            2 if x < 8 => ink,
            _ => paper,
        };
        let frame = Frame {
            x: 0,
            y: 0,
            width: 16,
            height: 4,
            bgra: (0..4)
                .flat_map(|y| (0..16).flat_map(move |x| color(x, y)))
                .collect(),
        };
        let contrast = Marks::new(&frame, frame.rect()).contrast;
        let ink: Vec<usize> = (0..16).filter(|x| contrast[*x] > INK).collect();
        assert_eq!(ink, [2, 10]);
    }

    #[test]
    fn puts_spaces_where_there_is_room() {
        // 大統領의 國會, with 16 pixels for each character and 5 for the space.
        let ink = [1..15, 17..31, 33..47, 49..63, 70..84, 86..100];
        let marks = marks(102, &ink);
        let centers = [8, 24, 32, 40, 56, 77, 93];
        assert_eq!(
            text(marks.space(seen("大統 領의國會", &centers))),
            "大統領의 國會"
        );
    }

    #[test]
    fn puts_no_space_around_a_narrow_hanja() {
        // 二三日 本國, where 日 fills half of its place.
        let marks = marks(86, &[1..15, 17..31, 37..43, 54..68, 70..84]);
        let centers = [8, 24, 40, 61, 77];
        assert_eq!(text(marks.space(seen("二三日本國", &centers))), "二三日 本國");
    }

    #[test]
    fn puts_no_space_around_a_short_character_of_a_column() {
        // 國日 國, where 日 fills half of its place.
        let mut marks = marks(70, &[1..15, 20..28, 39..53]);
        marks.is_column = true;
        assert_eq!(text(marks.space(seen("國日國", &[8, 24, 46]))), "國日 國");
    }

    #[test]
    fn tells_a_zero_from_a_button() {
        let marks = marks(64, &[1..15, 17..31, 33..47]);
        assert_eq!(text(marks.space(seen("二○年", &[8, 24, 40]))), "二〇年");
        assert_eq!(text(marks.space(seen("一○○", &[8, 24, 40]))), "一〇〇");
        for other in ["○자동", "○目的", "金○○"] {
            assert_eq!(text(marks.space(seen(other, &[8, 24, 40]))), other);
        }
    }

    #[test]
    fn tells_one_from_a_hyphen() {
        let marks = marks(64, &[1..15, 17..31, 37..43, 49..63]);
        let mut all = seen("國-中", &[8, 24, 40]);
        marks.find_ones(&mut all);
        assert_eq!(text(all), "國一中");
        let mut all = seen("國中-韓", &[8, 24, 40, 56]);
        marks.find_ones(&mut all);
        assert_eq!(text(all), "國中-韓");
    }

    #[test]
    fn cuts_a_number_into_its_digits() {
        // 二〇三 on its side: two strokes, a circle and three strokes.
        let marks = marks(48, &[2..4, 12..14, 17..31, 34..36, 39..41, 44..46]);
        let cells = marks.cells(0..48);
        assert_eq!(cells.len(), 3, "{cells:?}");
        assert!(
            cells[0].end.abs_diff(16) < 2 && cells[1].end.abs_diff(32) < 2,
            "{cells:?}"
        );
        // 二〇年 without a gap after the circle.
        let marks = self::marks(48, &[2..4, 12..14, 17..47]);
        let cells = marks.cells(0..48);
        assert_eq!(cells.len(), 3, "{cells:?}");
        assert!(cells[1].end.abs_diff(32) < 2, "{cells:?}");
        // 二二三 with room between them.
        let mut marks = self::marks(66, &[5..7, 15..17, 27..29, 37..39, 48..50, 53..55, 58..60]);
        marks.step = 22.0;
        let cells = marks.cells(0..66);
        assert_eq!(cells.len(), 3, "{cells:?}");
    }
}
