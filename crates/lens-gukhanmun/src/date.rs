use std::ops::Range;

/// Writes the digits of each year given digit by digit, and of the month and day after it, as 0 to 9 and returns where
/// they are: 二〇二六年 一二月 becomes 2026年 12月. The program would read it as 이공이륙년 일이월, and its options that
/// write digits also turn 三一運動 into 31운동.
pub fn write_in_digits(text: &mut [char]) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let year = digits(text, at);
        if year.len() == 4 && text.get(year.end) == Some(&'年') {
            found.push(year.clone());
            let month = digits(text, skip_spaces(text, year.end + 1));
            let day = digits(text, skip_spaces(text, month.end + 1));
            // 七月 stays when 十七日 follows, so that one date is not written in two ways.
            if is_part(text, &month, '月') && text.get(day.end) != Some(&'十') {
                found.push(month);
                if is_part(text, &day, '日') {
                    found.push(day);
                }
            }
        }
        at = year.end.max(at + 1);
    }
    for range in &found {
        for c in &mut text[range.clone()] {
            *c = digit(*c).expect("a digit");
        }
    }
    found
}

/// Writes 年 and 兩 after a number as 년 and 냥 and returns where. The program would read 十年前 as 십연전.
pub fn write_units(text: &mut [char]) -> Vec<Range<usize>> {
    let is_number = |c: char| {
        c.is_ascii_digit() || "０１２３４５６７８９〇○零一二三四五六七八九十百千萬万億兆".contains(c)
    };
    let mut found = Vec::new();
    for at in 1..text.len() {
        let space = usize::from(at > 1 && text[at - 1].is_whitespace());
        let next = &text[at + 1..];
        let hangul = match text[at] {
            '年' if is_number(text[at - 1 - space]) && counts_years(next, space > 0) => '년',
            '兩' if is_number(text[at - 1]) && !next.first().is_some_and(|&c| is_hanja(c)) => '냥',
            _ => continue,
        };
        text[at] = hangul;
        found.push(at..at + 1);
    }
    found
}

/// Whether the 年 before `next` is a unit. It begins another word in 同一年齡 and 100萬 年金, but not in 1997年金融危機 and
/// 30 年金利.
fn counts_years(next: &[char], spaced: bool) -> bool {
    match next {
        ['齡' | '輩' | '俸' | '鑑' | '譜', ..] | ['長' | '少', '者', ..] => false,
        ['金', rest @ ..] => !spaced || matches!(rest, ['利' | '庫' | '婚', ..]),
        _ => true,
    }
}

fn is_hanja(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}

fn digit(c: char) -> Option<char> {
    let value = match c {
        '○' | '零' => 0,
        c => "〇一二三四五六七八九".chars().position(|digit| digit == c)?,
    };
    char::from_digit(value as u32, 10)
}

fn digits(text: &[char], start: usize) -> Range<usize> {
    let rest = text.get(start..).unwrap_or_default();
    start..start + rest.iter().take_while(|&&c| digit(c).is_some()).count()
}

fn skip_spaces(text: &[char], start: usize) -> usize {
    let rest = text.get(start..).unwrap_or_default();
    start + rest.iter().take_while(|c| c.is_whitespace()).count()
}

fn is_part(text: &[char], number: &Range<usize>, unit: char) -> bool {
    (1..=2).contains(&number.len()) && text.get(number.end) == Some(&unit)
}
