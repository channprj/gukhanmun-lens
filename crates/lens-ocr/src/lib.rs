//! Reads the lines of text in a frame. Nothing uses the network.

mod column;
mod detect;
#[cfg_attr(target_os = "macos", path = "coreml.rs")]
#[cfg_attr(not(target_os = "macos"), path = "onnx.rs")]
mod engine;
mod marks;
mod read;

use std::path::Path;
use std::sync::Mutex;
use std::thread;

use lens_core::{Frame, Line, Rect};

use detect::Detector;
pub use engine::MODELS;
use read::Reader;

pub type Error = Box<dyn std::error::Error + Send + Sync>;

pub struct Ocr {
    detector: Detector,
    /// One prepares a line while the other waits for the model. On a CPU, two lines on one thread each finish sooner and
    /// take less time than one line on two.
    readers: [Reader; 2],
    charset: Vec<String>,
}

impl Ocr {
    /// `models` is the folder of the models, as in `MODELS`.
    pub fn new(models: &Path) -> Result<Ocr, Error> {
        let (finder, scorers) = engine::load(models)?;
        let mut config: serde_json::Value = serde_json::from_slice(include_bytes!(env!("CHARSET")))?;
        Ok(Ocr {
            detector: Detector(finder),
            readers: scorers.map(Reader),
            charset: serde_json::from_value(config["character_list"].take())?,
        })
    }

    /// Lines of `frame`, top to bottom and left to right. Columns of text side by side come out row by row.
    pub fn read(&mut self, frame: &Frame) -> Result<Vec<Line>, Error> {
        let boxes = self.find(frame)?;
        self.read_lines(frame, boxes)
    }

    /// Boxes around the lines of `frame`, in the order of `read`.
    pub fn find(&mut self, frame: &Frame) -> Result<Vec<Rect>, Error> {
        self.detector.find(frame)
    }

    /// The text in each of `boxes`.
    pub fn read_lines(&mut self, frame: &Frame, boxes: Vec<Rect>) -> Result<Vec<Line>, Error> {
        let mut lines = vec![None; boxes.len()];
        let queue = Mutex::new(lines.iter_mut().zip(boxes));
        let charset = &self.charset;
        thread::scope(|scope| {
            let workers = self.readers.each_mut().map(|reader| {
                scope.spawn(|| -> Result<(), Error> {
                    loop {
                        let Some((line, rect)) = queue.lock().unwrap().next() else {
                            return Ok(());
                        };
                        *line = Some(reader.read(frame, rect, charset)?);
                    }
                })
            });
            workers
                .into_iter()
                .try_for_each(|worker| worker.join().expect("a reader panicked"))
        })?;
        Ok(lines.into_iter().flatten().collect())
    }
}
