//! Finds the hanja of a line and its hangul with a gukhanmun process that stays running.

mod date;
mod process;
mod variant;

use std::io;
use std::path::{Path, PathBuf};

use lens_core::Span;
use process::Process;

/// The program for the platform being built for. An installed app passes its own copy.
pub const PROGRAM: &str = env!("GUKHANMUN");

/// Readings that the dictionaries of gukhanmun get wrong, made from `readings.tsv` with the `gukhanmun-mkdict` of its
/// release: `gukhanmun-mkdict -o readings.gukfst readings.tsv`. An installed app passes its own copy.
pub const READINGS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/readings.gukfst");

pub struct Converter {
    program: PathBuf,
    readings: PathBuf,
    process: Option<Process>,
}

impl Converter {
    /// Starts the program now, so that the first line does not wait for it.
    pub fn new(program: impl AsRef<Path>, readings: impl AsRef<Path>) -> io::Result<Self> {
        let (program, readings) = (program.as_ref().to_owned(), readings.as_ref().to_owned());
        let process = Some(Process::start(&program, &readings)?);
        Ok(Self {
            program,
            readings,
            process,
        })
    }

    /// The words in hanja of one line, from left to right. Starts the program again when it has died or is stuck.
    pub fn spans(&mut self, line: &str) -> io::Result<Vec<Span>> {
        // A line break would end the question early.
        let mut text: Vec<char> = line
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        variant::write_as_usual(&mut text);
        let mut dates = date::write_in_digits(&mut text);
        dates.extend(date::write_units(&mut text));

        let mut question = String::from("<p>");
        for &c in &text {
            match c {
                '&' => question.push_str("&amp;"),
                '<' => question.push_str("&lt;"),
                '>' => question.push_str("&gt;"),
                c => question.push(c),
            }
        }
        question.push_str("</p>\n");

        let answer = self.ask(&question)?;
        let mut spans = parse(&answer, text.len()).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("gukhanmun answered {answer:?}"),
            )
        })?;
        spans.extend(dates.into_iter().map(|chars| Span {
            hangul: text[chars.clone()].iter().collect(),
            chars,
        }));
        spans.sort_by_key(|span| span.chars.start);
        Ok(spans)
    }

    fn ask(&mut self, question: &str) -> io::Result<String> {
        if let Some(answer) = self.process.as_mut().and_then(|process| process.ask(question)) {
            return Ok(answer);
        }
        self.process = None;
        let mut process = Process::start(&self.program, &self.readings)?;
        let answer = process
            .ask(question)
            .ok_or_else(|| io::Error::other("gukhanmun does not answer"))?;
        self.process = Some(process);
        Ok(answer)
    }
}

/// Reads `<p>국<ruby>漢字<rp>(</rp><rt>한자</rt><rp>)</rp></ruby></p>`. The program may change the hanja, such as 国 to 國,
/// but never their number, so an answer of another length than the line is `None`.
fn parse(answer: &str, length: usize) -> Option<Vec<Span>> {
    let mut rest = answer.strip_prefix("<p>")?.strip_suffix("</p>")?;
    let mut spans = Vec::new();
    let mut at = 0;
    while let Some((before, tail)) = rest.split_once("<ruby>") {
        let (word, tail) = tail.split_once("<rp>(</rp><rt>")?;
        let (hangul, tail) = tail.split_once("</rt><rp>)</rp></ruby>")?;
        let start = at + count(before);
        at = start + count(word);
        spans.push(Span {
            chars: start..at,
            hangul: hangul.to_owned(),
        });
        rest = tail;
    }
    (at + count(rest) == length).then_some(spans)
}

/// Characters of `html`, where the three that `spans` escapes count as one.
fn count(html: &str) -> usize {
    let escaped = |entity: &str| html.matches(entity).count() * (entity.len() - 1);
    html.chars().count() - escaped("&amp;") - escaped("&lt;") - escaped("&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn converter() -> Converter {
        Converter::new(PROGRAM, READINGS).unwrap()
    }

    /// The line as the reader sees it, with every span replaced.
    fn read(converter: &mut Converter, line: &str) -> String {
        let chars: Vec<char> = line.chars().collect();
        let mut text = String::new();
        let mut at = 0;
        for span in converter.spans(line).unwrap() {
            text.extend(&chars[at..span.chars.start]);
            text.push_str(&span.hangul);
            at = span.chars.end;
        }
        text.extend(&chars[at..]);
        text
    }

    #[test]
    fn finds_hanja_and_leaves_the_rest() {
        let mut converter = converter();
        for (line, hangul) in [
            (
                "大韓民國의 主權은 國民에게 있다",
                "대한민국의 주권은 국민에게 있다",
            ),
            ("", ""),
            ("  한글만 있는 줄 ", "  한글만 있는 줄 "),
            ("<b>漢字</b> & &lt; > 國", "<b>한자</b> & &lt; > 국"),
            ("漢字(한자)와 한글(韓㐎) 國", "한자(한자)와 한글(한㐎) 국"),
            ("中华人民共和国 學校", "중화인민공화국 학교"),
            ("漢字\n韓國", "한자\n한국"),
            ("平和會義 二千萬 三一運動", "평화회의 이천만 삼일운동"),
            ("金氏의 第六條, 二十六日", "김씨의 제육조, 이십육일"),
            ("二〇二六年 一二月 二三日", "2026년 12월 23일"),
            ("一九四八年 七月 十七日, 一九年", "1948년 칠월 십칠일, 일구년"),
            (
                "十年前에 五年間, 10年間, 三十 年來, 二〇二六年末",
                "십년전에 오년간, 10년간, 삼십 년래, 2026년말",
            ),
            ("年末에 年間 計劃", "연말에 연간 계획"),
            (
                "同一年齡, 第一 年長者, 100萬 年金과 30 年金利, 1997年金融危機",
                "동일연령, 제일 연장자, 100만 연금과 30 년금리, 1997년금융위기",
            ),
            (
                "千兩과 三兩〇五分, 一兩日, 第三 兩國",
                "천냥과 삼냥공오분, 일양일, 제삼 양국",
            ),
            ("壹金參拾萬원, 拾六條", "일금삼십만원, 십육조"),
            ("全州李氏 李東林氏", "전주이씨 이동림씨"),
        ] {
            assert_eq!(read(&mut converter, line), hangul, "{line}");
        }
    }

    #[test]
    fn reads_every_date_and_number() {
        let digits = [""]
            .into_iter()
            .chain("一二三四五六七八九".split("").filter(|d| !d.is_empty()));
        let digits: Vec<_> = digits
            .zip(["", "일", "이", "삼", "사", "오", "육", "칠", "팔", "구"])
            .collect();
        let number = |n: usize| {
            let (mut hanja, mut hangul) = (String::new(), String::new());
            for (unit, name) in [
                (1000, ("千", "천")),
                (100, ("百", "백")),
                (10, ("十", "십")),
                (1, ("", "")),
            ] {
                let digit = n / unit % 10;
                if digit > 1 || unit == 1 {
                    hanja += digits[digit].0;
                    hangul += digits[digit].1;
                }
                if digit > 0 {
                    hanja += name.0;
                    hangul += name.1;
                }
            }
            (hanja, hangul)
        };
        let mut converter = converter();
        for month in 1..=12 {
            for day in 1..=31 {
                let ((m, mut month), (d, day)) = (number(month), number(day));
                month = month.replace("육", "유");
                if month == "십" {
                    month = "시".into();
                }
                assert_eq!(
                    read(&mut converter, &format!("{m}月{d}日")),
                    format!("{month}월{day}일")
                );
            }
        }
        // 六 is the only digit that sounds different after some words.
        for n in (1..1000).chain((1006..10000).step_by(10)) {
            let (hanja, hangul) = number(n);
            assert_eq!(
                read(&mut converter, &format!("第{hanja}條 {hanja}分")),
                format!("제{hangul}조 {hangul}분")
            );
        }
        assert_eq!(read(&mut converter, "四月 初八日"), "사월 초파일");
    }

    #[test]
    fn uses_every_reading_of_the_table() {
        let mut converter = converter();
        for row in include_str!("../readings.tsv").lines().skip(1) {
            let (hanja, hangul) = row.split_once('\t').unwrap();
            assert_eq!(
                read(&mut converter, hanja),
                hangul,
                "readings.gukfst is older than readings.tsv"
            );
        }
    }

    #[test]
    fn says_where_each_word_is() {
        let spans = converter().spans("& 二〇二六年 大韓民國憲法").unwrap();
        let places: Vec<_> = spans
            .iter()
            .map(|s| (s.chars.clone(), s.hangul.as_str()))
            .collect();
        assert_eq!(
            places,
            [
                (2..6, "2026"),
                (6..7, "년"),
                (8..12, "대한민국"),
                (12..14, "헌법")
            ]
        );
    }

    #[test]
    fn leaves_no_process_behind() {
        let converter = converter();
        let id = converter.process.as_ref().unwrap().id();
        assert!(is_running(id));
        drop(converter);
        assert!(!is_running(id));
    }

    #[cfg(unix)]
    #[test]
    fn starts_again_when_the_program_dies_or_hangs() {
        use std::thread;
        use std::time::{Duration, Instant};

        let mut converter = converter();
        assert_eq!(read(&mut converter, "漢字"), "한자");

        // Killed while it works on a line.
        let id = converter.process.as_ref().unwrap().id();
        signal("STOP", id);
        let killer = thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            signal("KILL", id);
        });
        let start = Instant::now();
        assert_eq!(read(&mut converter, "韓國"), "한국");
        assert!(start.elapsed() < Duration::from_secs(1), "{:?}", start.elapsed());
        killer.join().unwrap();

        // Stuck.
        let id = converter.process.as_ref().unwrap().id();
        signal("STOP", id);
        assert_eq!(read(&mut converter, "歷史"), "역사");
        assert!(!is_running(id));
        assert_eq!(read(&mut converter, "文化"), "문화");
    }

    #[cfg(unix)]
    fn signal(name: &str, id: u32) {
        let status = std::process::Command::new("kill")
            .args([&format!("-{name}"), &id.to_string()])
            .status();
        assert!(status.unwrap().success());
    }

    #[cfg(unix)]
    fn is_running(id: u32) -> bool {
        let output = std::process::Command::new("ps")
            .args(["-p", &id.to_string()])
            .output();
        output.unwrap().status.success()
    }

    #[cfg(windows)]
    fn is_running(id: u32) -> bool {
        let filter = format!("PID eq {id}");
        let output = std::process::Command::new("tasklist")
            .args(["/NH", "/FI", &filter])
            .output();
        String::from_utf8_lossy(&output.unwrap().stdout).contains("gukhanmun")
    }
}
