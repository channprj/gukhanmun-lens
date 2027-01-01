//! Reads every screen in `fixtures/screens/` and compares the result with the text that is really on it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

use lens_gukhanmun::{Converter, PROGRAM, READINGS};
use serde_json::{Value, json};

/// Errors per character once the hanja is read as hangul, over all screens together.
const MAX_ERROR: f64 = 0.02;

#[test]
fn reads_captured_screens() {
    let screens = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/screens");
    let mut images: Vec<_> = fs::read_dir(screens)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "png"))
        .collect();
    images.sort();
    assert!(images.len() >= 10, "only {} screens", images.len());

    // A program reads two lines at a time, so three of them finish sooner.
    let results: Vec<Vec<Value>> = thread::scope(|scope| {
        let parts = images.chunks(images.len().div_ceil(3));
        let parts: Vec<_> = parts.map(|part| scope.spawn(|| read(part))).collect();
        parts.into_iter().flat_map(|part| part.join().unwrap()).collect()
    });
    assert_eq!(results.len(), images.len());

    let mut converter = Converter::new(PROGRAM, READINGS).unwrap();
    let (mut errors, mut total) = (0, 0);
    for (image, lines) in images.iter().zip(results) {
        let truth = fs::read_to_string(image.with_extension("txt")).unwrap();
        let text: Vec<&str> = lines.iter().map(|line| line["text"].as_str().unwrap()).collect();
        for (line, text) in lines.iter().zip(&text) {
            let centers = line["centers"].as_array().unwrap().len();
            assert_eq!(text.chars().count(), centers, "one center per character");
            assert_eq!(line["spans"], json!(converter.spans(text).unwrap()));
        }

        let truth = to_hangul(&mut converter, truth.lines());
        let text = to_hangul(&mut converter, text);
        let wrong = distance(&truth, &text);
        let percent = 100.0 * wrong as f64 / truth.len() as f64;
        println!("{percent:5.2}%  {}", image.file_name().unwrap().display());
        errors += wrong;
        total += truth.len();
    }
    let error = errors as f64 / total as f64;
    println!("{:5.2}%  of {total} characters", 100.0 * error);
    assert!(
        error <= MAX_ERROR,
        "{:.2}% of characters are wrong",
        100.0 * error
    );
}

/// The lines on each of `images`.
fn read(images: &[PathBuf]) -> Vec<Vec<Value>> {
    let output = Command::new(env!("CARGO_BIN_EXE_lens-cli"))
        .arg("read")
        .args(images)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::Deserializer::from_slice(&output.stdout)
        .into_iter()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// The characters, without spaces, that a reader would see.
fn to_hangul<'a>(converter: &mut Converter, lines: impl IntoIterator<Item = &'a str>) -> Vec<char> {
    let mut seen = Vec::new();
    for line in lines {
        let chars: Vec<char> = line.chars().collect();
        let mut at = 0;
        for span in converter.spans(line).unwrap() {
            seen.extend(&chars[at..span.chars.start]);
            seen.extend(span.hangul.chars());
            at = span.chars.end;
        }
        seen.extend(&chars[at..]);
    }
    seen.retain(|c| !c.is_whitespace());
    seen
}

/// Levenshtein distance.
fn distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let replaced = diagonal + usize::from(x != y);
            diagonal = row[j + 1];
            row[j + 1] = replaced.min(diagonal + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}
