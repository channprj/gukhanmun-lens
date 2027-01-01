//! Finds the place and the colors of the hanja in a line.

use std::ops::Range;

use crate::{Frame, Line, Patch, Rect, Span};

/// The least that text differs from its background in some color channel.
pub const INK: u8 = 24;

/// What to draw over the hanja of `line`. Hangul and everything else stays uncovered.
pub fn patches(frame: &Frame, line: &Line, spans: &[Span]) -> Vec<Patch> {
    // A single character is read upright, and its center tells how far right it is, also in a tall box.
    if !line.rect.is_column() || line.text.chars().count() == 1 {
        return row_patches(frame, line, spans, false);
    }
    // A column is a row when it lies on its side, except that its characters do too. The blank around it tells whether
    // the edge of the frame cuts it.
    let (rect, around) = (line.rect, line.rect.width / 2 + 2);
    let (x, y) = (rect.x.saturating_sub(around), rect.y.saturating_sub(around));
    let part = Rect {
        x,
        y,
        width: rect.right() + around - x,
        height: rect.bottom() + around - y,
    };
    let Some(part) = part.common(&frame.rect()) else {
        return Vec::new();
    };
    let row = Line {
        rect: Rect {
            x: rect.y - part.y,
            y: part.right() - rect.right(),
            width: rect.height,
            height: rect.width,
        },
        text: line.text.clone(),
        centers: line.centers.iter().map(|y| y - part.y as f32).collect(),
    };
    let mut patches = row_patches(&frame.turned(part), &row, spans, true);
    for Patch { rect, is_column, .. } in &mut patches {
        *is_column = true;
        *rect = Rect {
            x: part.right() - rect.bottom(),
            y: part.y + rect.x,
            width: rect.height,
            height: rect.width,
        };
    }
    patches
}

/// `is_turned` says whether the characters lie on their side.
fn row_patches(frame: &Frame, line: &Line, spans: &[Span], is_turned: bool) -> Vec<Patch> {
    let text: Vec<char> = line.text.chars().collect();
    if is_japanese(&text) {
        return Vec::new();
    }
    // A Korean line can quote Japanese. One katakana alone can be a hangul that was not read well, such as 기 as フ.
    let is_quote = |at: usize| {
        let kana = |at: usize| text.get(at).is_some_and(|c| is_kana(*c));
        kana(at) && (matches!(text[at], 'ぁ'..='ゖ') || kana(at + 1) || at > 0 && kana(at - 1))
    };
    let touches_quote = |span: &Span| {
        let Range { start, end } = span.chars;
        start > 0 && is_quote(start - 1) || is_quote(end)
    };
    let glosses = glosses(&text, spans);
    let pitch = pitch(&text, line);
    let paper = usual(frame, line.rect);
    let mut patches: Vec<Patch> = spans
        .iter()
        .filter(|span| !glosses.iter().any(|gloss| gloss.contains(&span.chars.start)) && !touches_quote(span))
        .filter_map(|span| patch(frame, line, &text, pitch, paper, span, is_turned))
        .collect();

    // 一 is not as tall as 國, but its hangul is, and all words of a line stand at one height.
    let top = patches.iter().map(|patch| patch.rect.y).min().unwrap_or(0);
    let bottom = patches.iter().map(|patch| patch.rect.bottom()).max().unwrap_or(0);
    let missing = (pitch as u32 * 4 / 5).saturating_sub(bottom - top);
    for Patch { rect, .. } in &mut patches {
        rect.y = top.saturating_sub(missing / 2).max(frame.y);
        rect.height = (bottom + missing / 2).min(frame.rect().bottom()) - rect.y;
    }
    patches
}

/// The middle dot between kana is used in Korean too, and what reads as へ can be the 〈 of a column.
fn is_kana(c: char) -> bool {
    matches!(c, 'ぁ'..='ゖ' | 'ァ'..='ヺ') && !matches!(c, 'へ' | 'ヘ')
}

/// Whether the line has kana, and hardly any hangul that a kana could have been read as.
fn is_japanese(text: &[char]) -> bool {
    let kana = text.iter().filter(|c| is_kana(**c)).count();
    let hangul = text.iter().filter(|c| matches!(c, '가'..='힣')).count();
    kana > hangul * 4
}

/// Whether the word is likely a picture on a button, alone or before its name. A menu button reads as 三 and a folder as
/// 日, as surely as text does.
fn is_icon(text: &[char], chars: &Range<usize>, width: u32, height: u32) -> bool {
    *chars == (0..1)
        && text.get(1).is_none_or(|c| c.is_whitespace())
        && match text[0] {
            // Items of a document in hanja are numbered so.
            '一' | '二' | '三' => !text[1..].iter().any(|c| ('㐀'..='鿿').contains(c)),
            '口' | '曰' | '田' | '回' | '呂' | '品' | '全' | '曲' => true,
            // As text these are narrow, and stand alone where a table asks for a date.
            '日' | '目' => width >= height,
            _ => false,
        }
}

/// The usual distance between two characters of the line, without spaces. Punctuation can be half as wide.
pub fn pitch(text: &[char], line: &Line) -> f32 {
    let mut distances: Vec<f32> = (1..text.len())
        .filter(|&at| {
            text[at - 1..=at]
                .iter()
                .all(|c| *c >= '\u{2e80}' && c.is_alphanumeric())
        })
        .map(|at| line.centers[at] - line.centers[at - 1])
        .collect();
    distances.sort_by(f32::total_cmp);
    let middle = distances.get(distances.len() / 2);
    let height = line.rect.height as f32;
    middle.map_or(height * 0.7, |middle| middle.min(height))
}

/// The insides of parentheses that only repeat the hangul before them, as in 이종근(李琮根). One of the two parentheses can
/// be missing, and one character in three can be another one, because reading is not always right.
fn glosses(text: &[char], spans: &[Span]) -> Vec<Range<usize>> {
    let is_hanja = |c: &char| matches!(c, '㐀'..='鿿');
    let is_open = |c: &char| matches!(c, '(' | '（');
    let is_close = |c: &char| matches!(c, ')' | '）');
    let inside = |at: usize| {
        let (before, after) = (&text[..at], &text[at + 1..]);
        if is_open(&text[at]) {
            let end = after.iter().position(is_close);
            let end = end.or_else(|| after.iter().position(|c| !is_hanja(c)));
            Some(at + 1..at + 1 + end.unwrap_or(after.len()))
        } else if is_close(&text[at]) {
            let start = before.iter().rposition(|c| !is_hanja(c))?;
            (!is_open(&text[start])).then_some(start + 1..at)
        } else {
            None
        }
    };
    let is_gloss = |inside: &Range<usize>| {
        let mut hangul: Vec<char> = Vec::new();
        let mut at = inside.start;
        for span in spans.iter().filter(|span| inside.contains(&span.chars.start)) {
            hangul.extend(&text[at.min(span.chars.start)..span.chars.start]);
            hangul.extend(span.hangul.chars());
            at = span.chars.end;
        }
        hangul.extend(&text[at.min(inside.end)..inside.end]);
        let before = text[..inside.start].iter().rev();
        let before = before.skip_while(|c| is_open(c) || c.is_whitespace());
        let same = before
            .zip(hangul.iter().rev())
            .filter(|(a, b)| sounds_same(**a, **b));
        !hangul.is_empty() && same.count() * 3 >= hangul.len() * 2
    };
    (0..text.len()).filter_map(inside).filter(is_gloss).collect()
}

/// Whether two hangul are the same, or can be for one hanja: 李 is 리, and 이 where a word begins.
pub fn sounds_same(a: char, b: char) -> bool {
    // ㄴ, ㄹ and ㅇ. There are 588 hangul for each initial.
    let can_change =
        |c: char| ('가'..='힣').contains(&c) && matches!((c as u32 - '가' as u32) / 588, 2 | 5 | 11);
    a == b || can_change(a) && can_change(b) && (a as u32).abs_diff(b as u32).is_multiple_of(588)
}

/// The blank column next to the word at `chars`: before it when `side` is -1, after it when `side` is 1.
fn gap(frame: &Frame, line: &Line, text: &[char], pitch: f32, chars: &Range<usize>, side: i32) -> u32 {
    let rect = line.rect;
    let (center, neighbor) = match side {
        -1 => (chars.start, chars.start.checked_sub(1)),
        _ => (chars.end - 1, Some(chars.end)),
    };
    let center = line.centers[center];
    let neighbor = neighbor.filter(|&at| text.get(at).is_some_and(|c| !c.is_whitespace()));
    let half = pitch / 2.0;
    // The centers are a few pixels off, so the blank column can be a bit further in or out.
    let near = |guess: f32| guess - half / 2.0..guess + half / 2.0;
    let (guess, range) = match neighbor.map(|at| line.centers[at]) {
        // Beyond the center of a narrow mark such as “ is its other side, but only the center of a slash is sure enough to
        // rule that out. Others can lie inside the word.
        Some(neighbor) if side < 0 => {
            let guess = center - pitch * 0.45;
            let is_slash = text[chars.start - 1] == '/';
            let start = if is_slash {
                neighbor
            } else {
                neighbor.min(center - pitch * 0.6)
            };
            (guess.max(start), start.max(near(guess).start)..near(guess).end)
        }
        // Not in the middle when that is further away, because there can be a mark between the two that was not read.
        Some(neighbor) => {
            let guess = ((center + neighbor) / 2.0).min(center + half);
            (guess, near(guess))
        }
        None if side < 0 => (center - half, center - pitch..center - half / 2.0),
        None => (center + half, center + half / 2.0..center + pitch),
    };
    (range.start as u32..=range.end as u32)
        .map(|x| x.clamp(rect.x, rect.right() - 1))
        .min_by_key(|&x| {
            (
                change(frame, rect, x) / INK as u32,
                (x as f32 - guess).abs() as u32,
            )
        })
        .unwrap_or(rect.x)
}

/// How much the pixels change down the column `x`. An underline adds the same to every column.
fn change(frame: &Frame, rect: Rect, x: u32) -> u32 {
    let pairs = (rect.y..rect.bottom() - 1).map(|y| [y, y + 1].map(|y| frame.pixel(x, y)));
    pairs.map(|[a, b]| u32::from(contrast(a, b))).sum()
}

/// Covers the word of `span` from its top to its bottom, and between the blank columns at its sides.
fn patch(
    frame: &Frame,
    line: &Line,
    text: &[char],
    pitch: f32,
    paper: [u8; 4],
    span: &Span,
    is_turned: bool,
) -> Option<Patch> {
    let rect = line.rect;
    let [left, right] = [-1, 1].map(|side| gap(frame, line, text, pitch, &span.chars, side));
    let inside = Rect {
        x: left,
        width: (right + 1).checked_sub(left)?,
        ..rect
    };
    // Bold hanja can hold more ink than paper, so the paper of the line counts where there is some of it. Where there is
    // none, the word stands on a color of its own.
    let bare = pixels(frame, inside).filter(|pixel| contrast(**pixel, paper) <= INK / 2);
    let background = if bare.count() > (inside.width * inside.height / 10) as usize {
        paper
    } else {
        usual(frame, inside)
    };

    // The box of a line can cut the ends of its characters, or hold some of the next line.
    let center = (rect.y + rect.height / 2) as f32;
    let (first, end) = (frame.y, frame.rect().bottom());
    let rows = ((center - pitch * 0.65) as u32).max(first)..((center + pitch * 0.65) as u32).min(end);
    let row = |y: u32| frame.row(left..right + 1, y).iter();
    let foreground = *rows
        .clone()
        .flat_map(row)
        .max_by_key(|pixel| distance(**pixel, background))?;
    // On a picture the most common color can be that of the text, and the columns beside the word are blank. But they can
    // also be the borders of a table. Then there is paper between them and the word.
    let edges = [left, right].map(|x| usual(frame, Rect { x, width: 1, ..rect }));
    let is_paper = |x: u32| {
        let column = pixels(frame, Rect { x, width: 1, ..rect });
        let paper = column.filter(|pixel| contrast(**pixel, background) <= INK / 2);
        paper.count() as u32 * 10 > rect.height * 9
    };
    let reach = (pitch / 4.0) as u32;
    let is_ink = edges.map(|edge| distance(edge, foreground) < distance(edge, background));
    let inner = [
        (left..(left + reach).min(right)).find(|x| is_paper(*x)),
        ((right - reach.min(right - left)..right + 1).rev()).find(|x| is_paper(*x)),
    ];
    let is_swapped = is_ink == [true; 2] && inner == [None; 2];
    let left = inner[0].filter(|_| is_ink[0]).unwrap_or(left);
    let right = inner[1].filter(|_| is_ink[1]).unwrap_or(right).max(left);
    let inside = Rect {
        x: left,
        width: right + 1 - left,
        ..rect
    };
    let row = |y: u32| frame.row(left..right + 1, y).iter();
    let (foreground, background) = if is_swapped {
        (background, edges[0])
    } else {
        (foreground, background)
    };
    // On old paper the stains are not text.
    let ink = INK.max(contrast(foreground, background) / 4);

    // A row that goes on through the blank columns is an underline or the edge of a colored box.
    let is_ink = |pixel: [u8; 4]| contrast(pixel, background) > ink;
    let has_text = |y: &u32| {
        !(is_ink(frame.pixel(left, *y)) && is_ink(frame.pixel(right, *y)))
            && row(*y).any(|pixel| is_ink(*pixel))
    };
    let (mut top, mut bottom) = (rows.clone().find(has_text)?, rows.clone().rfind(has_text)? + 1);
    // `pitch` is a few pixels off on a line with few characters, and the rows can end in the middle of a stroke.
    let more = (pitch / 4.0) as u32;
    if top == rows.start {
        top -= (top.saturating_sub(more).max(first)..top)
            .rev()
            .take_while(has_text)
            .count() as u32;
    }
    if bottom == rows.end {
        bottom += (bottom..(bottom + more).min(end)).take_while(has_text).count() as u32;
    }
    let inside = Rect {
        y: top,
        height: bottom - top,
        ..inside
    };
    let ink = self::ink(frame, inside, background, ink)?;
    let (width, height) = if is_turned {
        (ink.height, ink.width)
    } else {
        (ink.width, ink.height)
    };
    if is_icon(text, &span.chars, width, height) {
        return None;
    }
    // The edge of the frame cuts this text, so what was read is not what it says.
    if is_cut(ink, line.rect, frame) {
        return None;
    }

    // One pixel more than the ink for its faint edge, and a full place for a narrow character such as 人.
    let full = (pitch * 0.9 * span.chars.len() as f32) as u32;
    let more = 1 + full.saturating_sub(ink.width) / 2;
    let x = ink.x.saturating_sub(more).max(left);
    let end = (ink.right() + more).min(right + 1);
    Some(Patch {
        rect: Rect {
            x,
            y: ink.y - 1,
            width: end - x,
            height: ink.height + 2,
        },
        hangul: span.hangul.clone(),
        is_column: false,
        foreground: rgb(foreground),
        background: rgb(background),
    })
}

/// Whether the edge of `frame` may have cut the `ink` of a line in `rect`.
pub fn is_cut(ink: Rect, rect: Rect, frame: &Frame) -> bool {
    let all = frame.rect();
    let [left, right, top, bottom] = near_edges(rect, all, NEAR, NEAR);
    let is_end_cut = if rect.is_column() {
        top && ink.y <= rect.y || bottom && ink.bottom() >= rect.bottom()
    } else {
        left && ink.x <= rect.x || right && ink.right() >= rect.right()
    };
    is_end_cut || near_edges(ink, all, 0, 0).contains(&true)
}

/// How far the box of a line that an edge cuts can end before that edge.
pub const NEAR: u32 = 2;

/// Whether `rect` is at most `beside` away from the left and the right edge of `all`, and `above` from the top and the
/// bottom.
pub fn near_edges(rect: Rect, all: Rect, beside: u32, above: u32) -> [bool; 4] {
    [
        rect.x <= all.x + beside,
        rect.right() + beside >= all.right(),
        rect.y <= all.y + above,
        rect.bottom() + above >= all.bottom(),
    ]
}

/// The box around everything in `rect` that differs by more than `limit` from `background`.
pub fn ink(frame: &Frame, rect: Rect, background: [u8; 4], limit: u8) -> Option<Rect> {
    let (mut left, mut right) = (rect.right(), rect.x);
    let (mut top, mut bottom) = (None, rect.y);
    for y in rect.y..rect.bottom() {
        let row = frame.row(rect.x..rect.right(), y);
        let is_ink = |pixel: &[u8; 4]| contrast(*pixel, background) > limit;
        if let Some(first) = row.iter().position(is_ink) {
            let last = row.iter().rposition(is_ink).unwrap_or(first);
            left = left.min(rect.x + first as u32);
            right = right.max(rect.x + last as u32 + 1);
            top = top.or(Some(y));
            bottom = y + 1;
        }
    }
    let y = top?;
    Some(Rect {
        x: left,
        y,
        width: right - left,
        height: bottom - y,
    })
}

/// The difference in the channel that differs most.
fn contrast(a: [u8; 4], b: [u8; 4]) -> u8 {
    (0..3)
        .map(|channel| a[channel].abs_diff(b[channel]))
        .max()
        .unwrap_or(0)
}

pub fn distance<const N: usize>(a: [u8; N], b: [u8; N]) -> u32 {
    (0..3)
        .map(|channel| u32::from(a[channel].abs_diff(b[channel])))
        .sum()
}

/// The most common color in `rect`, where close colors count as one.
fn usual(frame: &Frame, rect: Rect) -> [u8; 4] {
    let rough = |pixel: &[u8; 4]| (0..3).fold(0, |bits, channel| bits << 5 | usize::from(pixel[channel] / 8));
    let mut counts = vec![0; 1 << 15];
    for pixel in pixels(frame, rect) {
        counts[rough(pixel)] += 1;
    }
    let most = (0..counts.len()).max_by_key(|&color| counts[color]).unwrap_or(0);
    let mut sums = [0; 4];
    for pixel in pixels(frame, rect).filter(|pixel| rough(pixel) == most) {
        for (sum, value) in sums.iter_mut().zip(pixel) {
            *sum += u32::from(*value);
        }
    }
    sums.map(|sum| (sum / counts[most].max(1)) as u8)
}

fn pixels(frame: &Frame, rect: Rect) -> impl Iterator<Item = &[u8; 4]> {
    (rect.y..rect.bottom()).flat_map(move |y| frame.row(rect.x..rect.right(), y))
}

pub fn rgb([blue, green, red, _]: [u8; 4]) -> [u8; 3] {
    [red, green, blue]
}
