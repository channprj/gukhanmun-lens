use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

/// A line takes milliseconds, so a program that is silent for this long is stuck.
const TIMEOUT: Duration = Duration::from_secs(2);

const OPTIONS: [&str; 14] = [
    "--format",
    "text/html",
    "--rendering",
    "ruby-on-hanja",
    // Without these two it answers only at the end of its input.
    "--disambiguation",
    "off",
    "--first-occurrence",
    "off",
    // Otherwise 漢字(한자) loses its parentheses, and the words after it no longer line up with the screen.
    "--no-collapse-parens",
    // Otherwise it reads Korean words as foreign names: 平和會義 becomes 다이라화회의.
    "--no-loanwords",
    // Otherwise 二千萬 becomes 20000000.
    "--numerals",
    "hangul-phonetic",
    // Takes half the time of the default on a line without spaces, and reads 昨年末 as 작년말 instead of 작연말.
    "--segmentation",
    "eager",
];

/// A running program. It ends when this is dropped, and by itself when the app that started it is gone.
pub struct Process {
    child: Child,
    input: ChildStdin,
    answers: Receiver<String>,
}

impl Process {
    pub fn start(program: &Path, readings: &Path) -> io::Result<Self> {
        let mut child = Command::new(program)
            .args(OPTIONS)
            .arg("--dictionary")
            .arg(readings)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let input = child.stdin.take().expect("stdin is piped");
        let output = BufReader::new(child.stdout.take().expect("stdout is piped"));
        let (sender, answers) = mpsc::channel();
        // Reading from a pipe cannot time out, but waiting for a channel can.
        thread::spawn(move || {
            for line in output.lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            input,
            answers,
        })
    }

    /// The answer to one line, or `None` when the program has died or is stuck.
    pub fn ask(&mut self, question: &str) -> Option<String> {
        self.input.write_all(question.as_bytes()).ok()?;
        self.answers.recv_timeout(TIMEOUT).ok()
    }

    #[cfg(test)]
    pub fn id(&self) -> u32 {
        self.child.id()
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
