use std::sync::LazyLock;
use std::time::{Duration, Instant};

use crate::patch::sounds_same;
use crate::sight::{Sight, View};
use crate::tint::is_tinted;
use crate::*;

const PAPER: [u8; 4] = [248, 250, 252, 255];
const BLACK: [u8; 4] = [20, 10, 30, 255];
const SIZE: u32 = 20;

fn frame(width: u32, height: u32) -> Frame {
    Frame {
        x: 0,
        y: 0,
        width,
        height,
        bgra: PAPER.repeat((width * height) as usize),
    }
}

/// What a lens that stands still shows of `page`, scrolled `y` pixels.
fn sight(page: &Frame, y: u32, height: u32) -> Frame {
    let (x, width) = (0, page.width);
    let part = page.part(Rect { x, y, width, height });
    Frame { y: 0, ..part }
}

fn set(frame: &mut Frame, x: u32, y: u32, pixel: [u8; 4]) {
    let at = ((y * frame.width + x) * 4) as usize;
    frame.bgra[at..at + 4].copy_from_slice(&pixel);
}

fn is_hanja(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c)
}

/// Draws each character as a box with dots that differ by character, one blank column apart, and returns the line with
/// the box and the centers that reading it gives.
fn write(frame: &mut Frame, text: &str, x: u32, y: u32) -> Line {
    let mut centers = Vec::new();
    let mut left = x;
    for (at, c) in text.chars().enumerate() {
        // Hangul is narrower than hanja.
        let width = if is_hanja(c) { SIZE - 1 } else { SIZE - 3 };
        for dy in 0..SIZE {
            for dx in 0..width {
                let edge = dx == 0 || dy == 0 || dx == width - 1 || dy == SIZE - 1;
                if c != ' ' && (edge || (dx * 7 + dy * 5 + dx * dy) % 13 < c as u32 % 11) {
                    set(frame, left + dx, y + dy, BLACK);
                }
            }
        }
        let error = [-2.0, 1.5, 0.0, 2.0][at % 4];
        centers.push(left as f32 + width as f32 / 2.0 + error);
        left += width + 1;
    }
    let rect = Rect {
        x: x - 4,
        y: y.saturating_sub(4),
        width: left - x + 8,
        height: SIZE + 8,
    };
    Line {
        rect,
        text: text.into(),
        centers,
    }
}

/// Draws each character below the last one.
fn stack(frame: &mut Frame, text: &str, x: u32, y: u32) -> Line {
    let tops = (0..).map(|at| y + at * (SIZE + 2));
    let lines: Vec<Line> = tops
        .zip(text.chars())
        .map(|(top, c)| write(frame, &c.to_string(), x, top))
        .collect();
    Line {
        rect: Rect {
            x: x - 4,
            y: y - 4,
            width: SIZE + 8,
            height: lines.len() as u32 * (SIZE + 2) + 6,
        },
        text: text.into(),
        centers: lines
            .iter()
            .map(|line| (line.rect.y + line.rect.height / 2) as f32)
            .collect(),
    }
}

/// One span for every run of hanja, read as as many 한.
fn spans(text: &str) -> Vec<Span> {
    let chars: Vec<char> = text.chars().collect();
    let mut at = 0;
    let runs = chars.chunk_by(|a, b| is_hanja(*a) == is_hanja(*b));
    runs.filter_map(|run| {
        at += run.len();
        is_hanja(run[0]).then(|| Span {
            chars: at - run.len()..at,
            hangul: "한".repeat(run.len()),
        })
    })
    .collect()
}

fn reading(frame: &Frame, line: &Line) -> Reading {
    Reading {
        rect: line.rect,
        patches: patches(frame, line, &spans(&line.text)),
        is_whole: true,
    }
}

/// What is left of `known` when `new` follows `old`.
fn follow(known: Vec<Reading>, old: &Frame, new: &Frame, down: i32) -> Vec<Reading> {
    let mut view = View::new();
    view.copy(new.picture()).unwrap();
    let is_tinted = |rect: Rect, shift: Shift| is_tinted(rect, old, new, shift);
    track::follow(
        known,
        Sight::bare(old),
        view.sight(),
        Shift { x: 0, y: down },
        is_tinted,
        &mut Vec::new(),
    )
}

/// A screen of `lines`, 40 pixels apart from `top`, and what reading it gives.
fn screen(lines: &[&str], top: u32) -> (Frame, Vec<Reading>) {
    let mut frame = frame(400, 300);
    let lines: Vec<Line> = (0..)
        .zip(lines)
        .map(|(row, text)| write(&mut frame, text, 20, top + 40 * row))
        .collect();
    let readings = lines.iter().map(|line| reading(&frame, line)).collect();
    (frame, readings)
}

fn boxes(readings: &[Reading]) -> Vec<Rect> {
    readings.iter().map(|reading| reading.rect).collect()
}

#[test]
fn reads_nothing_on_a_screen_it_has_seen() {
    let (frame, known) = screen(&["國文의 글", "한글만", "大韓民國"], 20);
    let after = follow(known.clone(), &frame, &frame.clone(), 0);
    assert_eq!(after, known);
    // The detector gives the same lines slightly different boxes.
    let found = boxes(&known).into_iter().map(|rect| Rect {
        x: rect.x - 2,
        y: rect.y + 1,
        width: rect.width + 5,
        height: rect.height - 1,
    });
    assert_eq!(unread(found.collect(), &after), []);
}

#[test]
fn reads_only_the_line_that_changed() {
    let (old, known) = screen(&["國文의 글", "歷史가 길다", "大韓民國"], 20);
    let (new, now) = screen(&["國文의 글", "文化가 길다", "大韓民國"], 20);
    let mut known = follow(known, &old, &new, 0);
    assert_eq!(unread(boxes(&now), &known), [now[1].rect]);
    add(&mut known, vec![now[1].clone()]);
    assert_eq!(unread(boxes(&now), &known), []);
    assert_eq!(known.len(), 3);
}

#[test]
fn reads_a_line_again_when_it_grows() {
    let (old, known) = screen(&["國文의 글"], 20);
    let (new, now) = screen(&["國文의 글  大韓民國"], 20);
    let mut known = follow(known, &old, &new, 0);
    assert_eq!(unread(boxes(&now), &known), boxes(&now));
    add(&mut known, now.clone());
    assert_eq!(known, now);
}

#[test]
fn moves_what_it_read_with_the_screen() {
    let lines = ["國文의 글", "歷史가 길다", "大韓民國"];
    let (mut old, mut known) = screen(&lines, 60);
    let (mut new, now) = screen(&lines, 47);
    let header = write(&mut old, "文化", 300, 20);
    write(&mut new, "文化", 300, 20);
    known.push(reading(&old, &header));
    let after = follow(known.clone(), &old, &new, 0);
    assert_eq!(after[..3], now);
    assert_eq!(after[3], known[3]);

    // The first line has left the screen.
    let (new, _) = screen(&lines[1..], 20);
    let after = follow(now, &screen(&lines, 47).0, &new, 0);
    assert_eq!(after.len(), 2);

    // Another area.
    assert_eq!(follow(after, &new, &frame(300, 300), 0), []);
}

#[test]
fn reads_a_cut_line_again_when_the_rest_appears() {
    let lines = ["國文의 글", "歷史가 길다"];
    let (mut old, mut known) = screen(&lines, 60);
    let last = &mut known[1].rect;
    last.height -= SIZE / 3;
    old.height = last.bottom();
    old.bgra.truncate((old.width * old.height * 4) as usize);

    // A word that the edge cuts has no patch.
    known[1].patches.clear();

    assert_eq!(follow(known.clone(), &old, &old.clone(), 0), known);
    // The page scrolled, or the area grew.
    for top in [40, 60] {
        let (new, now) = screen(&lines, top);
        let known = follow(known.clone(), &old, &new, 0);
        assert_eq!(unread(boxes(&now), &known), [now[1].rect]);
    }
}

#[test]
fn remembers_lines_that_come_back() {
    let (first, readings) = screen(&["國文의 글"], 20);
    let mut cache = Cache::default();
    cache.put(&first, &readings[0]);

    // At the top of the screen there is less blank space above the line than before.
    let (again, now) = screen(&["國文의 글", "歷史"], 1);
    let found = Rect {
        y: 0,
        height: SIZE + 2,
        ..now[0].rect
    };
    assert_eq!(cache.get(&again, now[1].rect), None);
    let read = cache.get(&again, found).unwrap();
    assert_eq!(read.rect, found);
    assert_eq!(read.patches, now[0].patches);
    assert_eq!(cache.get(&frame(400, 300), found), None);
}

#[test]
fn covers_the_hanja_and_no_hangul() {
    let mut frame = frame(600, 60);
    let text = "大韓民國의 主權은國民에게 있다一";
    let line = write(&mut frame, text, 20, 20);
    // An underline does not make the text taller.
    for x in 10..500 {
        set(&mut frame, x, 20 + SIZE + 1, BLACK);
    }
    let patches = patches(&frame, &line, &spans(text));

    let mut covered = vec![false; text.chars().count()];
    let mut left = 20;
    for (at, c) in text.chars().enumerate() {
        let width = if is_hanja(c) { SIZE - 1 } else { SIZE - 3 };
        let (columns, rows) = (left..left + width, 20..20 + SIZE);
        for patch in &patches {
            let rect = patch.rect;
            assert_eq!((rect.y, rect.bottom()), (rows.start - 1, rows.end + 1));
            let overlap = rect.x < columns.end && columns.start < rect.right();
            assert!(!overlap || is_hanja(c), "{c} is under {rect:?}");
            covered[at] |= rect.x <= columns.start && columns.end <= rect.right();
        }
        assert_eq!(covered[at], is_hanja(c), "{c}");
        left += width + 1;
    }
    assert_eq!(patches[0].hangul, "한한한한");
    assert_eq!(patches[0].foreground, [BLACK[2], BLACK[1], BLACK[0]]);
    assert_eq!(patches[0].background, [PAPER[2], PAPER[1], PAPER[0]]);
}

#[test]
fn covers_the_hanja_of_a_column() {
    let mut frame = frame(120, 300);
    let line = stack(&mut frame, "대韓民國의 글", 50, 30);
    stack(&mut frame, "大統領이", 20, 30);
    let patches = patches(&frame, &line, &spans(&line.text));
    let [patch] = &patches[..] else {
        panic!("{patches:?}")
    };
    assert!(patch.is_column);
    let (top, bottom) = (30 + SIZE + 2, 30 + 4 * (SIZE + 2) - 2);
    let Rect { x, y, width, height } = patch.rect;
    assert!(x <= 50 && x + width >= 50 + SIZE - 1, "{patch:?}");
    assert!(x > 20 + SIZE && width < SIZE + 8, "{patch:?}");
    assert!(
        y <= top && y + 3 > top && y + height >= bottom && y + height < bottom + 3,
        "{patch:?}"
    );
    assert_eq!(patch.background, [PAPER[2], PAPER[1], PAPER[0]]);
    assert_eq!(patch.foreground, [BLACK[2], BLACK[1], BLACK[0]]);
}

#[test]
fn covers_a_character_that_stands_alone_in_a_column() {
    let mut frame = frame(120, 300);
    // 日 and 目 are narrow as text, and wide as a picture of a button.
    let line = stack(&mut frame, "目 次", 50, 30);
    assert_eq!(patches(&frame, &line, &spans(&line.text)).len(), 2);

    // The box of a character far from the next one can be tall, but it was read upright.
    let mut line = write(&mut frame, "國", 50, 200);
    (line.rect.y, line.rect.height) = (180, 60);
    let [patch] = &patches(&frame, &line, &spans(&line.text))[..] else {
        panic!("the character is bare")
    };
    let (rect, glyph) = (
        patch.rect,
        Rect {
            x: 50,
            y: 200,
            width: SIZE - 1,
            height: SIZE,
        },
    );
    assert!(rect.holds(&glyph) && !patch.is_column, "{patch:?}");
}

#[test]
fn leaves_what_the_edge_cuts_of_a_column() {
    let mut page = frame(120, 300);
    let line = stack(&mut page, "國文의大學", 50, 30);
    let cut = page.part(Rect {
        x: 0,
        y: 36,
        width: 120,
        height: 200,
    });
    let line = Line {
        rect: line.rect.common(&cut.rect()).unwrap(),
        ..line
    };
    let patches = patches(&cut, &line, &spans(&line.text));
    assert_eq!(patches.len(), 1, "{patches:?}");
    assert!(patches[0].rect.y > 90, "{patches:?}");
}

#[test]
fn covers_the_ends_of_strokes_on_a_short_line() {
    let mut frame = frame(200, 60);
    let line = Line {
        // Too close, as they can be read.
        centers: vec![32.0, 46.0],
        ..write(&mut frame, "國文", 20, 20)
    };
    let patches = patches(&frame, &line, &spans("國文"));
    let all = Rect {
        x: 19,
        y: 19,
        width: 2 * SIZE + 1,
        height: SIZE + 2,
    };
    assert_eq!(patches[0].rect, all);
}

#[test]
fn keeps_the_color_behind_each_word() {
    let mut frame = frame(400, 60);
    let text = "國文과 文化";
    let line = write(&mut frame, text, 20, 20);
    // Marked from the third character on.
    let marker = [90, 230, 250, 255];
    for y in 14..46 {
        for x in 20 + 2 * SIZE..400 {
            if frame.pixel(x, y) == PAPER {
                set(&mut frame, x, y, marker);
            }
        }
    }
    let colors: Vec<_> = patches(&frame, &line, &spans(text))
        .iter()
        .map(|patch| (patch.background, patch.foreground))
        .collect();
    let black = [30, 10, 20];
    assert_eq!(colors, [([252, 250, 248], black), ([250, 230, 90], black)]);
}

#[test]
fn finds_the_colors_of_text_on_a_picture() {
    let mut frame = frame(400, 60);
    let text = "國文과 文化";
    let line = write(&mut frame, text, 20, 20);
    // No color of the picture is as common as that of the text.
    for (x, y) in (0..60).flat_map(|y| (0..400).map(move |x| (x, y))) {
        if frame.pixel(x, y) == PAPER {
            set(&mut frame, x, y, [(x / 2) as u8, 255 - 3 * y as u8, 250, 255]);
        }
    }
    let patches = patches(&frame, &line, &spans(text));
    assert_eq!(patches.len(), 2);
    for patch in patches {
        assert_eq!(patch.foreground, [BLACK[2], BLACK[1], BLACK[0]]);
        assert!(patch.background[0] > 200);
    }
}

#[test]
fn takes_no_border_of_a_table_for_the_paper() {
    for gap in 1..6 {
        let mut frame = frame(400, 60);
        let line = write(&mut frame, "人民", 20, 20);
        for (at, y) in (0..3).flat_map(|at| (0..60).map(move |y| (at, y))) {
            set(&mut frame, 20 - gap - at, y, BLACK);
            set(&mut frame, 20 + 2 * SIZE - 1 + gap + at, y, BLACK);
        }
        let patches = patches(&frame, &line, &spans("人民"));
        let colors: Vec<_> = patches.iter().map(|patch| patch.background).collect();
        assert_eq!(colors, [[PAPER[2], PAPER[1], PAPER[0]]], "{gap}");
    }
}

#[test]
fn keeps_the_colors_of_a_badge_in_a_line() {
    for padding in 6..9 {
        let mut frame = frame(400, 60);
        let text = "人民 한한한한한";
        let line = write(&mut frame, text, 20, 20);
        let blue = [232, 115, 26, 255];
        for (x, y) in (16..44).flat_map(|y| (20 - padding..20 + 2 * SIZE - 1 + padding).map(move |x| (x, y)))
        {
            let is_text = frame.pixel(x, y) == BLACK;
            set(&mut frame, x, y, if is_text { PAPER } else { blue });
        }
        let patches = patches(&frame, &line, &spans(text));
        let colors: Vec<_> = patches.iter().map(|patch| patch.background).collect();
        assert_eq!(colors, [[26, 115, 232]], "{padding}");
    }
}

#[test]
fn covers_all_of_a_word_behind_a_mark() {
    for error in 0..8 {
        let mut frame = frame(400, 60);
        let mut line = write(&mut frame, "國·文", 20, 20);
        let (mark, word) = (20 + SIZE, 20 + 2 * SIZE);
        for (x, y) in (0..SIZE).flat_map(|y| (mark..word).map(move |x| (x, 20 + y))) {
            let is_dot = (mark + 7..mark + 10).contains(&x) && (28..31).contains(&y);
            set(&mut frame, x, y, if is_dot { BLACK } else { PAPER });
        }
        // Reading gives a center of the mark that is too close to the word, or in it.
        line.centers[1] = (word - 4 + error) as f32;
        let patches = patches(&frame, &line, &spans("國·文"));
        assert!(
            (mark + 10..word).contains(&patches[1].rect.x),
            "{error}: {:?}",
            patches[1].rect
        );
    }
}

#[test]
fn leaves_the_slash_before_a_word() {
    for width in 4..12 {
        let mut frame = frame(400, 60);
        let mut line = write(&mut frame, "國/文", 20, 20);
        let (slash, next) = (20 + SIZE, 20 + 2 * SIZE);
        for (x, y) in (0..SIZE).flat_map(|y| (slash..next).map(move |x| (x, y))) {
            set(&mut frame, x, 20 + y, PAPER);
        }
        for y in 0..SIZE {
            set(
                &mut frame,
                slash + 1 + (SIZE - 1 - y) * width / SIZE,
                20 + y,
                BLACK,
            );
        }
        // The word follows right behind it, and reading gives a center too far to the left.
        let word = write(&mut frame, "文", slash + width + 2, 20);
        line.centers = vec![
            line.centers[0],
            (slash + 1 + width / 2) as f32,
            word.centers[0] - 4.0,
        ];
        line.rect.width = word.rect.right() - line.rect.x;
        let patches = patches(&frame, &line, &spans("國/文"));
        assert!(
            patches[1].rect.x > slash + width,
            "{width}: {:?}",
            patches[1].rect
        );
    }
}

#[test]
fn takes_no_half_wide_bracket_for_a_character() {
    let text: Vec<char> = "「國文」『文化』".chars().collect();
    let line = Line {
        rect: Rect {
            x: 0,
            y: 0,
            width: 140,
            height: 30,
        },
        text: text.iter().collect(),
        centers: vec![5.0, 20.0, 40.0, 55.0, 65.0, 80.0, 100.0, 115.0],
    };
    assert_eq!(pitch(&text, &line), 20.0);
}

#[test]
fn leaves_a_mark_that_was_not_read() {
    // 한(國文化民)의 without the parentheses.
    let mut frame = frame(400, 60);
    let left = write(&mut frame, "한", 20, 20);
    let word = write(&mut frame, "國文化民", 20 + SIZE + 6, 20);
    let right = write(&mut frame, "의", word.rect.right() + 3, 20);
    let marks = [word.rect.x - 1, word.rect.right()];
    for (x, y) in marks.iter().flat_map(|x| (17..SIZE + 23).map(move |y| (*x, y))) {
        set(&mut frame, x, y, BLACK);
    }
    let line = Line {
        rect: Rect {
            width: right.rect.right() - left.rect.x,
            ..left.rect
        },
        text: "한國文化民의".into(),
        centers: [&left, &word, &right]
            .iter()
            .flat_map(|line| line.centers.clone())
            .collect(),
    };
    let patches = patches(&frame, &line, &spans(&line.text));
    let Rect { x, y, height, .. } = patches[0].rect;
    assert!(
        marks[0] < x && patches[0].rect.right() <= marks[1],
        "{patches:?} {marks:?}"
    );
    assert_eq!((y, height), (19, SIZE + 2));
}

#[test]
fn leaves_what_it_should_not_change() {
    let count = |text: &str, x, y| {
        let mut frame = frame(400, 60);
        let line = write(&mut frame, text, x, y);
        patches(&frame, &line, &spans(text)).len()
    };
    assert_eq!(count("國文과 文化", 20, 20), 2);
    // Japanese.
    assert_eq!(count("國文の文化", 20, 20), 0);
    assert_eq!(count("우리 文化와 國文の文化는", 20, 20), 1);
    assert_eq!(count("マイク開発과 國文", 20, 20), 1);
    // Not read well.
    assert_eq!(count("監査하フ爲하여", 20, 20), 2);
    assert_eq!(count("國文・文化", 20, 20), 2);
    // A bracket that lies on its side.
    assert_eq!(count("へ國文〉", 20, 20), 1);
    // The hangul before the parentheses is what the hanja say.
    assert_eq!(count("한한한(李琮根)과 國文", 20, 20), 1);
    assert_eq!(count("한한 한한（國文 文化）", 20, 20), 0);
    assert_eq!(count("우리말(國文)", 20, 20), 1);
    // A parenthesis that was not read, and a hanja that was read as another one.
    assert_eq!(count("한한한李琮根)과 國文", 20, 20), 1);
    assert_eq!(count("한한한(李琮根", 20, 20), 0);
    assert_eq!(count("한국한(李琮根)", 20, 20), 0);
    assert_eq!(count("한국(李琮)", 20, 20), 1);
    assert!(
        sounds_same('리', '이')
            && sounds_same('로', '노')
            && !sounds_same('리', '기')
            && !sounds_same('리', '노')
    );
    // A menu button, and text that looks like one.
    assert_eq!(count("三", 20, 20), 0);
    assert_eq!(count("三 차림표", 20, 20), 0);
    assert_eq!(count("品 財務", 20, 20), 1);
    // Items of a document in hanja are numbered so.
    assert_eq!(count("三 財政", 20, 20), 2);
    assert_eq!(count("第三", 20, 20), 1);
    assert_eq!(count("우리 三", 20, 20), 1);
    assert_eq!(count("日", 20, 20), 1);
}

#[test]
fn leaves_text_that_the_edge_cuts() {
    let mut whole = frame(400, 60);
    let text = "大韓民國의 主權";
    let line = write(&mut whole, text, 20, 20);
    let cut = |from: u32| {
        let rows = from..whole.height;
        let frame = Frame {
            x: 0,
            y: 0,
            width: whole.width,
            height: rows.len() as u32,
            bgra: rows.flat_map(|y| whole.row(0..whole.width, y).concat()).collect(),
        };
        let y = line.rect.y.saturating_sub(from);
        let rect = Rect {
            y,
            height: line.rect.bottom() - from - y,
            ..line.rect
        };
        patches(&frame, &Line { rect, ..line.clone() }, &spans(text)).len()
    };
    assert_eq!(cut(18), 2);
    assert_eq!(cut(25), 0);
}

#[test]
fn halves_a_frame() {
    let mut frame = frame(4, 4);
    for (x, y) in [(0, 2), (1, 2), (0, 3), (1, 3), (2, 2)] {
        set(&mut frame, x, y, [0, 0, 0, 255]);
    }
    (frame.x, frame.y) = (10, 20);
    let half = frame.at_1x(2, 1..2);
    assert_eq!((half.x, half.y, half.width, half.height), (0, 1, 2, 1));
    assert_eq!(half.pixel(0, 1), [0, 0, 0, 255]);
    assert_eq!(half.pixel(1, 1), [186, 188, 189, 255]);
}

/// Fills a square of 24 pixels with something that looks different for every `step`.
fn spin(frame: &mut Frame, x: u32, y: u32, step: u32) -> Rect {
    for (dx, dy) in (0..24).flat_map(|dy| (0..24).map(move |dx| (dx, dy))) {
        let is_ink = (dx * 5 + dy * 3 + step * 7) % 11 < 5;
        set(frame, x + dx, y + dy, if is_ink { BLACK } else { PAPER });
    }
    let (width, height) = (24, 24);
    Rect { x, y, width, height }
}

/// The time of frame `n` at 30 frames a second.
fn at(n: u32) -> Instant {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    *START + Duration::from_secs(1) * n / 30
}

/// Whether some of `places` is in `rect`.
fn is_in(places: &[Rect], rect: Rect) -> bool {
    places.iter().any(|place| place.touches(&rect))
}

#[test]
fn reads_what_keeps_moving_once_it_rests() {
    let (still, lines) = screen(&["國文의 글", "歷史가 길다"], 60);
    // Also at the edges, where it could pass for something that scrolls in.
    for top in (0..still.height - 24).step_by(5) {
        let mut frame = still.clone();
        let mut screen = Screen::new(at(0));
        screen.follow(frame.picture(), at(0));
        let places = screen.take(at(0));
        assert!(lines.iter().all(|line| is_in(&places, line.rect)));
        assert_eq!(screen.next(), None);

        let square = spin(&mut frame, 360, top, 0);
        for n in 1..90 {
            spin(&mut frame, square.x, square.y, n);
            screen.follow(frame.picture(), at(n));
            assert!(screen.take(at(n)).is_empty(), "frame {n}, {top} down");
        }
        let rested = screen.next().unwrap();
        assert!(rested < at(89) + Duration::from_millis(300));
        let places = screen.take(rested);
        assert!(is_in(&places, square));
        assert_eq!(screen.next(), None);
    }
}

#[test]
fn reads_a_change_at_once_while_something_else_moves() {
    let texts = [["國文의 글", "歷史가 길다"], ["國文의 글", "文化가 길다"]];
    let mut screen = Screen::new(at(0));
    for n in 0..90 {
        let (mut frame, lines) = self::screen(&texts[n as usize / 30 % 2], 60);
        let square = spin(&mut frame, 360, 90, n);
        screen.follow(frame.picture(), at(n));
        let places = screen.take(at(n));
        assert_eq!(is_in(&places, lines[1].rect), n % 30 == 0, "frame {n}");
        assert_eq!(
            is_in(&places, lines[0].rect) || is_in(&places, square),
            n == 0,
            "frame {n}"
        );
    }
}

#[test]
fn reads_only_what_scrolls_in() {
    let mut page = frame(400, 1500);
    let hanja = ["國", "文", "歷", "史", "化", "大", "韓", "民"];
    for row in 0..36 {
        let text: String = (0..8)
            .map(|at| hanja[(row * 3 + at * (row / 8 + 1)) % 8])
            .collect();
        write(&mut page, &text, 20, 20 + 40 * row as u32);
    }
    let mut screen = Screen::new(at(0));
    for n in 0..60 {
        let mut frame = sight(&page, n * 13, 300);
        let square = spin(&mut frame, 360, 10, n);
        screen.follow(frame.picture(), at(n));
        let places = screen.take(at(n));
        let text = |y: u32, height: u32| Rect {
            x: 0,
            y,
            width: 300,
            height,
        };
        // Every tenth of a second, so that a line is not read anew in every frame.
        assert_eq!(is_in(&places, text(290, 10)), n % 3 == 0, "frame {n}");
        assert_eq!(is_in(&places, text(0, 200)), n == 0, "frame {n}");
        assert_eq!(is_in(&places, square), n == 0, "frame {n}");
    }
}

#[test]
fn reads_only_what_comes_in_when_columns_go_sideways() {
    let mut page = frame(1500, 300);
    let hanja = ["國", "文", "歷", "史", "化", "大", "韓", "民"];
    let columns: Vec<Line> = (0..36)
        .map(|column| {
            let text: String = (0..8)
                .map(|at| hanja[(column * 3 + at * (column / 8 + 1)) % 8])
                .collect();
            stack(&mut page, &text, 20 + 40 * column as u32, 20)
        })
        .collect();
    let sight = |x: u32| {
        let part = page.part(Rect {
            x,
            y: 0,
            width: 400,
            height: 300,
        });
        Frame { x: 0, ..part }
    };
    // The columns that are all in sight, where they are by then.
    let inside = |x: u32, frame: &Frame| -> Vec<Reading> {
        let inside = columns
            .iter()
            .filter(|line| line.rect.x > x && line.rect.right() < x + 400);
        let now = |line: &Line| {
            let rect = Rect {
                x: line.rect.x - x,
                ..line.rect
            };
            reading(frame, &Line { rect, ..line.clone() })
        };
        inside.map(now).collect()
    };
    let mut screen = Screen::new(at(0));
    let first = sight(1100);
    screen.follow(first.picture(), at(0));
    screen.take(at(0));
    screen.add(inside(1100, &first), &first);
    for n in 1..20 {
        let x = 1100 - n * 13;
        let frame = sight(x);
        screen.follow(frame.picture(), at(n));
        let known = screen.known();
        let expected = inside(x, &frame);
        assert!(
            !known.is_empty() && known.iter().all(|known| expected.contains(known)),
            "frame {n}"
        );
        let places = screen.take(at(n));
        assert_eq!(places.is_empty(), n % 3 != 0, "frame {n}");
        for place in places {
            // What the edge now cuts on the other side says something else.
            let is_at_edge = place.right() <= n * 13 + 16 || place.x >= 400 - SIZE - 16;
            assert!(is_at_edge, "frame {n} at {place:?}");
        }
    }
    assert_eq!(screen.known().len(), 4);
}

#[test]
fn reads_a_line_again_when_it_leaves_the_edge() {
    let mut page = frame(400, 400);
    let line = write(&mut page, "國文의 글", 20, 276);
    let part = |y: u32| sight(&page, y, 300);
    for distance in 1..=60 {
        // It may also scroll while lines are looked for, and while they are read.
        for scrolls_at in 0..3 {
            let mut screen = Screen::new(at(0));
            screen.follow(part(0).picture(), at(0));
            screen.take(at(0));
            for step in 0..3 {
                if step == scrolls_at {
                    screen.follow(part(distance).picture(), at(9));
                }
                match step {
                    0 => screen.expect(&[line.rect], &part(0)),
                    1 => screen.add(vec![reading(&part(0), &line)], &part(0)),
                    _ => {}
                }
            }
            screen.finish();
            assert!(screen.known().is_empty());
            let y = line.rect.y - distance;
            let now = Rect { y, ..line.rect };
            assert!(is_in(&screen.take(at(9)), now), "{distance} at {scrolls_at}");
        }
    }
}

#[test]
fn keeps_what_it_read_when_the_lens_moves() {
    let texts = ["國文의 글", "歷史가 길다", "大韓民國"];
    let page = |down: u32| {
        let mut page = frame(700, 500);
        let rows = (0..3).map(|row| write(&mut page, texts[row], 200, 150 + down + 60 * row as u32));
        let lines: Vec<Line> = rows.collect();
        (page, lines)
    };
    let lens = |x: u32, y: u32, width: u32| Rect {
        x,
        y,
        width,
        height: 300,
    };
    let (first, lines) = page(0);
    // It goes any way, grows and shrinks, and the page can scroll in the same frame.
    for (to, down) in [
        (lens(117, 60, 400), 0),
        (lens(93, 121, 400), 0),
        (lens(60, 90, 600), 0),
        (lens(140, 130, 250), 9),
    ] {
        // It can also do so while lines are looked for, and while they are read.
        for moves_at in 0..3 {
            let old = first.part(lens(100, 100, 400));
            let (new, expected) = page(down);
            let mut screen = Screen::new(at(0));
            screen.follow(old.picture(), at(0));
            screen.take(at(0));
            let rects: Vec<Rect> = lines.iter().map(|line| line.rect).collect();
            for step in (0..3).rev() {
                if step == moves_at {
                    screen.follow(new.part(to).picture(), at(9));
                }
                match step {
                    2 => screen.expect(&rects, &old),
                    1 => screen.add(lines.iter().map(|line| reading(&old, line)).collect(), &old),
                    _ => screen.finish(),
                }
            }
            let expected: Vec<Reading> = expected.iter().map(|line| reading(&new, line)).collect();
            assert_eq!(screen.known(), expected, "{to:?} at {moves_at}");
            let places = screen.take(at(9));
            assert!(!places.iter().any(|place| expected[1].rect.touches(place)));
        }
    }
}

#[test]
fn reads_a_line_again_when_more_of_it_comes_in() {
    let mut page = frame(700, 200);
    write(&mut page, "國文의 글과 歷史의 글", 100, 80);
    let lens = |x: u32, width: u32| {
        let (y, height) = (0, 200);
        page.part(Rect { x, y, width, height })
    };
    // The box of what a side cuts begins at that side, or a little after it.
    for (inset, more) in (0..3).flat_map(|inset| [(inset, lens(90, 194)), (inset, lens(114, 286))]) {
        // The left side cuts 國 in half, and the right one is behind 歷.
        let old = lens(110, 174);
        let mut line = write(&mut page.clone(), "文의 글과 歷", 120, 80);
        line.rect.x = 110 + inset;
        line.rect.width = 174 - inset;
        let mut screen = Screen::new(at(0));
        screen.follow(old.picture(), at(0));
        screen.take(at(0));
        screen.add(vec![reading(&old, &line)], &old);
        let words = screen.known()[0].patches.clone();
        assert!(!words.is_empty());

        // Less of it is no reason to read it.
        screen.follow(lens(114, 170).picture(), at(9));
        assert!(screen.known()[0].is_whole && screen.take(at(9)).is_empty());
        screen.follow(more.picture(), at(18));
        assert_eq!(screen.known()[0].patches, words);
        assert!(unread(vec![line.rect], screen.known()) == [line.rect]);
        assert!(is_in(&screen.take(at(18)), line.rect));
    }
}

#[test]
fn reads_a_line_again_when_it_grows_at_its_start() {
    let page = |text: &str| {
        let mut page = frame(400, 200);
        let line = write(&mut page, text, 100, 80);
        (page, line)
    };
    let ((old, line), (new, longer)) = (page("國文"), page("國國文"));
    let mut screen = Screen::new(at(0));
    screen.follow(old.picture(), at(0));
    screen.take(at(0));
    screen.add(vec![reading(&old, &line)], &old);
    screen.follow(new.picture(), at(999));
    assert!(is_in(&screen.take(at(999)), longer.rect));
    assert_eq!(unread(vec![longer.rect], screen.known()), [longer.rect]);
}

#[test]
fn reads_a_line_again_when_it_comes_out_from_under_a_header() {
    const HEADER: u32 = 40;
    let mut page = frame(400, 400);
    let whole = write(&mut page, "國家와 歷史", 30, 104);
    // What is read of the line where the page went `down`.
    let sight = |down: u32| {
        let mut sight = sight(&page, down, 200);
        for (x, y) in (0..HEADER).flat_map(|y| (0..400).map(move |x| (x, y))) {
            set(&mut sight, x, y, [90, 60, 40, 255]);
        }
        let mut line = whole.clone();
        line.rect.y = (whole.rect.y - down).max(HEADER);
        line.rect.height = whole.rect.bottom() - down - line.rect.y;
        (sight, line)
    };
    // The page can go on while the line is read.
    for more in [0, 3] {
        let mut screen = Screen::new(at(0));
        for (n, down) in [(0, 70), (100, 60)] {
            let ((now, line), (later, _)) = (sight(down), sight(down - more));
            screen.follow(now.picture(), at(n));
            assert!(is_in(&screen.take(at(n)), line.rect));
            assert_eq!(unread(vec![line.rect], screen.known()), [line.rect]);
            screen.expect(&[line.rect], &now);
            screen.follow(later.picture(), at(n));
            screen.add(vec![reading(&now, &line)], &now);
            screen.finish();
        }
        let (sight, line) = sight(60 - more);
        assert_eq!(screen.known(), [reading(&sight, &line)]);
    }
}

#[test]
fn compares_only_the_places_that_changed() {
    let mut page = frame(400, 300);
    let mut screen = Screen::new(at(0));
    screen.follow(page.picture(), at(0));
    screen.take(at(0));
    // More frames than are kept, so that each takes over the memory of an older one.
    for n in 1..9 {
        let line = write(&mut page, "國家", 30 * n, 30 * n);
        let now = at(n * 999);
        let changed = &[line.rect];
        let picture = Picture {
            changed,
            ..page.picture()
        };
        assert!(screen.follow(picture, now));
        assert!(screen.frame().bgra == page.bgra, "frame {n}");
        let places = screen.take(now);
        assert!(is_in(&places, line.rect) && !places.iter().any(|place| place.height > 32));
    }
    set(&mut page, 200, 290, BLACK);
    let changed = &[Rect {
        x: 0,
        y: 0,
        width: 400,
        height: 280,
    }];
    let picture = Picture {
        changed,
        ..page.picture()
    };
    assert!(!screen.follow(picture, at(9999)));
}

#[test]
fn finds_what_changed_in_what_the_system_names() {
    let mut page = frame(400, 300);
    let mut view = View::new();
    view.copy(page.picture()).unwrap();
    assert!(view.changes(page.picture()).is_empty());
    // Two places with much between them. A band of rows holds the first and the last change in it.
    for (x, y) in [(33, 40), (70, 41), (390, 200), (399, 299)] {
        set(&mut page, x, y, BLACK);
    }
    let changes = view.changes(page.picture());
    let sides: Vec<[u32; 4]> = changes
        .iter()
        .map(|place| [place.x, place.y, place.right(), place.bottom()])
        .collect();
    assert_eq!(
        sides,
        [[32, 32, 80, 48], [384, 192, 400, 208], [384, 288, 400, 300]]
    );
}

#[test]
fn reads_a_line_in_the_box_of_another_once() {
    let (frame, known) = screen(&["國文의 글과 歷史의 글"], 60);
    let inner = Rect {
        x: 60,
        width: 40,
        ..known[0].rect
    };
    let mut screen = Screen::new(at(0));
    screen.follow(frame.picture(), at(0));
    screen.take(at(0));
    screen.add(known, &frame);
    screen.expect(&[inner], &frame);
    screen.add(
        vec![Reading {
            rect: inner,
            patches: Vec::new(),
            is_whole: true,
        }],
        &frame,
    );
    screen.finish();
    assert_eq!(screen.next(), None);
}

#[test]
fn reads_only_what_scrolls_in_below_a_header_that_stays() {
    let mut page = frame(400, 900);
    for row in 0..20 {
        let text = ["國文의 글", "歷史가 길다", "大韓民國", "民主化"][row % 4];
        write(&mut page, text, 20, 20 + 40 * row as u32);
    }
    let sight = |n: u32| {
        let mut sight = sight(&page, n * 13, 300);
        let header = write(&mut sight, "文化", 300, 10);
        (sight, header)
    };
    let mut screen = Screen::new(at(0));
    let (first, header) = sight(0);
    screen.follow(first.picture(), at(0));
    screen.take(at(0));
    screen.add(vec![reading(&first, &header)], &first);
    for n in 1..20 {
        screen.follow(sight(n).0.picture(), at(4 * n));
        let places = screen.take(at(4 * n));
        assert!(places.iter().all(|place| place.y > 200), "{n}: {places:?}");
        assert_eq!(screen.known().len(), 1);
    }
}

#[test]
fn reads_a_word_that_comes_where_the_same_word_was() {
    let texts = [
        "國文", "歷史", "大韓", "民國", "文化", "人民", "主權", "憲法", "學校", "日本",
    ];
    let rows = |from: usize| {
        let mut frame = frame(400, 300);
        let rows = (0..7).flat_map(|row| {
            let y = 20 + 40 * row as u32;
            [("合格", 20, y), (texts[from + row], 200, y)]
        });
        let lines: Vec<Line> = rows.map(|(text, x, y)| write(&mut frame, text, x, y)).collect();
        (frame, lines)
    };
    let mut screen = Screen::new(at(0));
    for from in 0..4 {
        let (frame, lines) = rows(from);
        screen.follow(frame.picture(), at(9 * from as u32));
        let places = screen.take(at(9 * from as u32));
        let found = lines
            .iter()
            .filter(|line| places.iter().any(|place| place.touches(&line.rect)));
        let rects = unread(found.clone().map(|line| line.rect).collect(), screen.known());
        let new = found.filter(|line| rects.contains(&line.rect));
        screen.add(new.map(|line| reading(&frame, line)).collect(), &frame);
        assert_eq!(
            unread(lines.iter().map(|line| line.rect).collect(), screen.known()),
            []
        );
        assert_eq!(screen.known().len(), lines.len());
    }
}

#[test]
fn follows_what_scrolled_and_changed_its_color_while_it_was_read() {
    let texts = ["國文의 글", "歷史가 길다"];
    let [(first, lines), (later, _)] = [60, 47].map(|top| screen(&texts, top));
    // The second line gets another color behind it, as a row under the pointer does.
    let light = |frame: &Frame, top: usize| {
        paint(frame, |at, pixel| {
            let share = if at / 400 < top { 0.0 } else { 0.3 };
            mix(pixel, BLUE, share)
        })
    };
    let last = light(&later, 77);
    let now = texts.iter().zip([47, 87]).flat_map(|(text, y)| {
        let line = write(&mut frame(400, 300), text, 20, y);
        reading(&last, &line).patches
    });
    let now: Vec<Patch> = now.collect();
    for (between, found_at) in [&later, &light(&first, 90)]
        .into_iter()
        .flat_map(|frame| [(frame, 0), (frame, 2)])
    {
        let mut screen = Screen::new(at(0));
        screen.follow(first.picture(), at(0));
        screen.take(at(0));
        for (n, frame) in (0..).zip([&first, between, &last]) {
            screen.follow(frame.picture(), at(n));
            if n == found_at {
                screen.expect(&boxes(&lines), &first);
            }
        }
        assert!(lines.iter().all(|line| screen.shows(line.rect, &first)));
        screen.add(lines.clone(), &first);
        screen.finish();
        let patches = screen.known().iter().flat_map(|line| &line.patches);
        assert!(patches.eq(&now), "{found_at}");
    }
}

#[test]
fn reads_what_the_edge_cut_while_lines_were_looked_for() {
    let texts = ["國文의 글", "歷史가 길다"];
    // Afterwards the edge cuts the blank space below the second line.
    let (first, lines) = screen(&texts, 230);
    let mut later = frame(400, 300);
    for (text, y) in texts.iter().zip([238, 278]) {
        write(&mut later, text, 20, y);
    }
    let mut screen = Screen::new(at(0));
    screen.follow(first.picture(), at(0));
    screen.take(at(0));
    screen.follow(later.picture(), at(1));
    screen.expect(&boxes(&lines), &first);
    screen.add(lines.clone(), &first);
    screen.finish();
    assert_eq!(screen.known().len(), 1);
    assert!(is_in(&screen.take(at(9)), lines[1].rect));
}

#[test]
fn reads_anew_what_comes_back_at_the_edge() {
    let (page, readings) = screen(&["國文의 글"], 60);
    let height = SIZE + 40;
    // The ink of the line is at 60 - y, and its patch begins one pixel above.
    for y in 20..=60 {
        let (rows, top) = (sight(&page, y, height), 56_u32.saturating_sub(y));
        let line = readings[0].rect;
        let found = Rect {
            y: top,
            height: line.bottom().min(y + height) - y - top,
            ..line
        };

        // What the edge cut, or may have cut, does not stand for the line elsewhere.
        let mut cache = Cache::default();
        cache.put(
            &rows,
            &Reading {
                rect: found,
                patches: Vec::new(),
                is_whole: true,
            },
        );
        let is_cut = y == 60 || y == 20;
        assert_eq!(cache.get(&page, line).is_none(), is_cut, "{y}");

        cache = Cache::default();
        cache.put(&page, &readings[0]);
        let read = cache.get(&rows, found);
        assert_eq!(read.is_none(), is_cut, "{y}");
        // A patch past the edge would end this.
        let dim = paint(&rows, |_, pixel| mix(pixel, BLUE, 0.1));
        follow(read.into_iter().collect(), &rows, &dim, 0);
    }
}

#[test]
fn reads_what_something_ran_over_now_and_then() {
    let mut screen = Screen::new(at(0));
    let times = (0..150).filter(|&n| {
        let mut frame = frame(400, 300);
        spin(&mut frame, n * 24 % 376, 200, n);
        screen.follow(frame.picture(), at(n));
        !screen.take(at(n)).is_empty()
    });
    // At the start, where the square comes back every half a second, and every half a second behind it.
    assert!((2..=25).contains(&times.count()));
}

#[test]
fn keeps_the_words_of_a_line_that_goes_under_a_side() {
    // A table under a title, beside something else. The table goes sideways, and the title stays.
    let show = |x: u32| {
        let mut frame = frame(400, 120);
        let row = write(&mut frame, "國民의 權利와 義務", x, 60);
        for (x, y) in (0..96).flat_map(|x| (50..100).map(move |y| (x, y))) {
            set(&mut frame, x, y, PAPER);
        }
        let title = write(&mut frame, "大韓", 20, 20);
        (frame, title, row)
    };
    let (old, title, row) = show(110);
    let (new, ..) = show(90);
    let known = vec![reading(&old, &title), reading(&old, &row)];
    assert_eq!(known[1].patches.len(), 3);
    let mut view = View::new();
    view.copy(new.picture()).unwrap();
    let scrolled = Shift { x: -20, y: 0 };
    let left = track::follow(
        known,
        Sight::bare(&old),
        view.sight(),
        scrolled,
        |_, _| false,
        &mut Vec::new(),
    );
    let words: Vec<usize> = left.iter().map(|reading| reading.patches.len()).collect();
    assert_eq!(words, [1, 2]);
}

#[test]
fn keeps_what_a_line_went_under() {
    let mut frame = frame(400, 60);
    let word = write(&mut frame, "大", 200, 20);
    let mut known = vec![reading(&frame, &word)];
    // What was read of a line, as far as it is still in sight. It goes on below the word.
    let line = write(&mut frame, "國民의 權利", 20, 20);
    let mut rest = reading(&frame, &line);
    (rest.rect.width, rest.is_whole) = (300, false);
    add(&mut known, vec![rest]);
    assert_eq!(known.len(), 2);
}

#[test]
fn keeps_rows_apart_that_begin_with_the_same_word() {
    // The page moves by one row, and the row at one end leaves the screen.
    let moves = [
        ["憲法 大韓/憲法 歷史/憲法 人民", "憲法 歷史/憲法 人民/憲法 文化"],
        ["憲法 歷史/憲法 人民/憲法 文化", "憲法 大韓/憲法 歷史/憲法 人民"],
        // It says what the one next to it begins with.
        ["憲法/憲法 法/憲法 文化", "憲法 法/憲法 文化/憲法 人民"],
        ["憲法 人民/憲法 法/憲法", "憲法 文化/憲法 人民/憲法 法"],
    ];
    for pages in moves {
        let rows = pages.map(|page| page.split('/').collect::<Vec<_>>());
        let [(first, lines), (later, now)] = rows.map(|rows| screen(&rows, 170));
        for late in 0..=lines.len() {
            let mut screen = Screen::new(at(0));
            screen.follow(first.picture(), at(0));
            screen.take(at(0));
            screen.expect(&boxes(&lines), &first);
            for (n, line) in lines.iter().enumerate() {
                if n == late {
                    screen.follow(later.picture(), at(1));
                }
                screen.add(vec![line.clone()], &first);
            }
            screen.follow(later.picture(), at(1));
            screen.finish();
            let places = screen.take(at(9));
            for line in &now {
                let is_known = screen.known().contains(line);
                assert!(
                    is_known || is_in(&places, line.rect),
                    "{pages:?} {late}: {line:?}"
                );
            }
        }
    }
}

#[test]
fn reads_again_what_changed_while_it_was_read() {
    let (old, lines) = screen(&["國文의 글", "歷史가 길다"], 60);
    let (new, now) = screen(&["國文의 글", "文化가 길다"], 60);
    let mut screen = Screen::new(at(0));
    screen.follow(old.picture(), at(0));
    screen.take(at(0));
    screen.follow(new.picture(), at(1));
    screen.add(lines, &old);
    assert_eq!(screen.known(), &now[..1]);
    let places = screen.take(at(30));
    assert!(is_in(&places, now[1].rect) && !is_in(&places, now[0].rect));
}

/// `a` with `share` of `b` over it.
fn mix(a: [u8; 4], b: [u8; 4], share: f32) -> [u8; 4] {
    std::array::from_fn(|at| (f32::from(a[at]) * (1.0 - share) + f32::from(b[at]) * share).round() as u8)
}

/// Every pixel of `frame` changed by `change`, which gets its place in the frame too.
fn paint(frame: &Frame, change: impl Fn(usize, [u8; 4]) -> [u8; 4]) -> Frame {
    let pixels = frame.bgra.as_chunks().0.iter().enumerate();
    Frame {
        bgra: pixels.flat_map(|(at, pixel)| change(at, *pixel)).collect(),
        ..*frame
    }
}

const BLUE: [u8; 4] = [255, 200, 150, 255];

#[test]
fn keeps_what_it_read_while_the_colors_change() {
    let (plain, lines) = screen(&["國文의 글", "歷史가 길다"], 60);
    let mut screen = Screen::new(at(0));
    screen.follow(plain.picture(), at(0));
    screen.take(at(0));
    screen.add(lines.clone(), &plain);
    for n in 1..90 {
        let share = (n as f32 / 30.0).sin().abs() * 0.7;
        let frame = paint(&plain, |_, pixel| mix(pixel, BLUE, share));
        screen.follow(frame.picture(), at(n));
        assert!(screen.take(at(n)).is_empty(), "frame {n}");
        let [blue, green, red, _] = mix(PAPER, BLUE, share);
        let paper = [red, green, blue];
        for (now, line) in screen.known().iter().zip(&lines) {
            let colors: Vec<_> = now.patches.iter().map(|patch| patch.background).collect();
            assert_eq!(colors, vec![paper; line.patches.len()], "frame {n}");
        }
        assert_eq!(boxes(screen.known()), boxes(&lines), "frame {n}");
    }
}

#[test]
fn adds_a_line_read_before_the_colors_changed() {
    let (old, lines) = screen(&["國文의 글"], 60);
    let mut screen = Screen::new(at(0));
    screen.follow(paint(&old, |_, pixel| mix(pixel, BLUE, 0.3)).picture(), at(0));
    screen.add(lines.clone(), &old);
    assert_eq!(boxes(screen.known()), boxes(&lines));
}

#[test]
fn forgets_text_that_changed_with_the_colors() {
    let gray = |value| [value, value, value, 255];
    let draw = |text: &str| {
        let mut frame = frame(400, 60);
        let line = write(&mut frame, text, 20, 20);
        (frame, line)
    };
    let (old, line) = draw("國文의 글");
    // The edge of a stroke, which covers a quarter of its pixels.
    let faint = [9, 9, 9, 255];
    let mut stroke = old.clone();
    for x in (25..35).filter(|&x| old.pixel(x, 30) == PAPER) {
        set(&mut stroke, x, 30, faint);
    }
    let cases = [
        (&old, 1),
        (&stroke, 0),
        (&draw("文化의 글").0, 0),
        (&draw("").0, 0),
    ];

    let red_on_black = ([0, 0, 0, 255], [0, 0, 255, 255]);
    for (paper, text) in [
        (PAPER, BLACK),
        (gray(128), gray(160)),
        (gray(40), gray(15)),
        red_on_black,
    ] {
        for (at, (new, count)) in cases.iter().enumerate() {
            for share in [0.0, 0.02, 0.1] {
                let color = |pixel| match pixel {
                    PAPER => paper,
                    BLACK => text,
                    _ => mix(paper, text, 0.25),
                };
                let old = paint(&old, |_, pixel| color(pixel));
                let new = paint(new, |_, pixel| mix(color(pixel), gray(90), share));
                let known = follow(vec![reading(&old, &line)], &old, &new, 0);
                assert_eq!(known.len(), *count, "{at}: {text:?} on {paper:?}, {share}");
            }
        }
    }
}

#[test]
fn reads_text_that_slowly_turns_into_other_text() {
    let (old, lines) = screen(&["國文의 글", "歷史가 길다"], 60);
    let (new, now) = screen(&["國文의 글", "文化가 길다", "大韓民國"], 60);
    let mut screen = Screen::new(at(0));
    screen.follow(old.picture(), at(0));
    screen.take(at(0));
    screen.add(lines, &old);
    let mut unread = vec![false; now.len()];
    for n in 1..=150 {
        let share = (n as f32 / 120.0).min(1.0);
        let pixels = new.bgra.as_chunks().0;
        screen.follow(
            paint(&old, |at, pixel| mix(pixel, pixels[at], share)).picture(),
            at(n),
        );
        let places = screen.take(at(n));
        for (unread, line) in unread.iter_mut().zip(&now) {
            // Any reading before this is of a text that can hardly be seen.
            *unread |= share > 0.5 && is_in(&places, line.rect);
        }
    }
    assert_eq!(boxes(screen.known()), [now[0].rect]);
    assert_eq!(unread, [false, true, true]);
}

#[test]
fn keeps_the_words_around_something_that_moves() {
    let steps = ["ㄱ 國文의 글과 歷史", "ㄴ 國文의 글과 歷史"];
    let step = |n: u32| {
        let (frame, lines) = screen(&[steps[n as usize % 2], "文化가 길다"], 60);
        (frame, lines)
    };
    let (first, lines) = step(0);
    let mut screen = Screen::new(at(0));
    screen.follow(first.picture(), at(0));
    screen.take(at(0));
    // It has changed by the time it is read.
    screen.follow(step(1).0.picture(), at(1));
    assert!(screen.shows(lines[0].rect, &first));
    screen.add(lines.clone(), &first);
    for n in 2..90 {
        let patches: Vec<_> = screen.known().iter().map(|line| &line.patches).collect();
        assert_eq!(patches, [&lines[0].patches, &lines[1].patches], "frame {n}");
        screen.follow(step(n).0.picture(), at(n));
        assert!(screen.take(at(n)).is_empty(), "frame {n}");
    }

    // At rest it is read again, in place of the words that were left.
    let places = screen.take(screen.next().unwrap());
    assert!(is_in(&places, lines[0].rect));
    assert_eq!(unread(boxes(&lines), screen.known()), [lines[0].rect]);
    let (last, now) = step(89);
    screen.add(vec![now[0].clone()], &last);
    assert_eq!(unread(boxes(&lines), screen.known()), []);
    assert_eq!(screen.known().len(), 2);
}

#[test]
fn replaces_only_the_word_that_changed() {
    let (old, mut known) = screen(&["國文의 글과 歷史"], 60);
    let (new, now) = screen(&["國文의 글과 文化"], 60);
    known = follow(known, &old, &new, 0);
    assert_eq!(known[0].patches, now[0].patches[..1]);

    // What is read next ends before the word that is left.
    let (shorter, now) = screen(&["國文"], 60);
    let mut left = follow(known.clone(), &new, &shorter, 0);
    assert_eq!(left[0].patches, known[0].patches);
    add(&mut left, now.clone());
    assert_eq!(left, now);
}
