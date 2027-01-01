use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use lens_core::{Cache, Frame, Line, Reading, add, follow, patches, unread};
use lens_gukhanmun::Converter;
use lens_ocr::{Error, Ocr};

/// Lines read before they are shown. Each of the two readers of `Ocr` gets two.
const STEP: usize = 4;

/// Reads what is under the lens. One thread follows the screen while another reads it.
pub struct Lens {
    screen: Mutex<Screen>,
    engine: Mutex<Engine>,
}

struct Screen {
    frame: Arc<Frame>,
    /// Pixels per point.
    scale: u32,
    /// The lines of `frame` that have been read.
    known: Vec<Reading>,
    is_read: bool,
}

struct Engine {
    ocr: Ocr,
    converter: Converter,
    cache: Cache,
}

impl Lens {
    pub fn new(program: &Path, readings: &Path) -> Result<Lens, Error> {
        // First, because the models can be loaded only once in a process.
        let converter = Converter::new(program, readings)?;
        let frame = Frame {
            width: 0,
            height: 0,
            bgra: Vec::new(),
        };
        Ok(Lens {
            screen: Mutex::new(Screen {
                frame: Arc::new(frame),
                scale: 1,
                known: Vec::new(),
                is_read: true,
            }),
            engine: Mutex::new(Engine {
                ocr: Ocr::new()?,
                converter,
                cache: Cache::default(),
            }),
        })
    }

    /// `bgra` holds rows of `stride` bytes, of which the first `width` pixels count.
    pub fn follow(&self, bgra: &[u8], stride: usize, width: u32, scale: u32, show: &dyn Fn(&[Reading])) {
        let rows = || bgra.chunks_exact(stride).map(|row| &row[..width as usize * 4]);
        let height = rows().len() as u32;
        let mut screen = lock(&self.screen);
        let old = &screen.frame;
        // The system sends the same frame again when something else on the display changes.
        let is_same = (old.width, old.height) == (width, height)
            && rows().eq(old.bgra.chunks_exact(width as usize * 4));
        if !is_same {
            let frame = Frame {
                width,
                height,
                bgra: rows().collect::<Vec<_>>().concat(),
            };
            let known = std::mem::take(&mut screen.known);
            *screen = Screen {
                known: follow(known, &screen.frame, &frame),
                frame: Arc::new(frame),
                scale,
                is_read: false,
            };
        }
        show(&screen.known);
    }

    /// Reads until nothing on the newest frame is unknown.
    pub fn read(&self, show: &dyn Fn(&[Reading])) -> Result<(), Error> {
        let mut engine = lock(&self.engine);
        loop {
            let (frame, scale, known) = {
                let screen = lock(&self.screen);
                if screen.is_read {
                    return Ok(());
                }
                (screen.frame.clone(), screen.scale, screen.known.clone())
            };
            let result = engine.read(&frame, scale, &known, &|new| {
                let mut screen = lock(&self.screen);
                let new = follow(new, &frame, &screen.frame);
                add(&mut screen.known, new);
                show(&screen.known);
                Arc::ptr_eq(&frame, &screen.frame)
            });
            let mut screen = lock(&self.screen);
            if Arc::ptr_eq(&frame, &screen.frame) {
                screen.is_read = true;
            }
            result?;
        }
    }
}

impl Engine {
    /// Hands over the lines of `frame` that are not in `known` a few at a time, until `take` says that the frame is old.
    fn read(
        &mut self,
        frame: &Frame,
        scale: u32,
        known: &[Reading],
        take: &dyn Fn(Vec<Reading>) -> bool,
    ) -> Result<(), Error> {
        let small = frame.at_1x(scale);
        let found = self.ocr.find(&small)?;
        let found = found.into_iter().map(|rect| rect.scaled(scale)).collect();
        let (mut seen, mut new) = (Vec::new(), Vec::new());
        for rect in unread(found, known) {
            match self.cache.get(frame, rect) {
                Some(reading) => seen.push(reading),
                None => new.push(rect),
            }
        }
        if !seen.is_empty() && !take(seen) {
            return Ok(());
        }
        for step in new.chunks(STEP) {
            let boxes = step.iter().map(|rect| rect.at_1x(scale)).collect();
            let mut readings = Vec::new();
            for line in self.ocr.read_lines(&small, boxes)? {
                let spans = self.converter.spans(&line.text)?;
                let line = Line {
                    rect: line.rect.scaled(scale),
                    centers: line.centers.iter().map(|x| x * scale as f32).collect(),
                    ..line
                };
                let reading = Reading {
                    rect: line.rect,
                    patches: patches(frame, &line, &spans),
                };
                self.cache.put(frame, &reading);
                readings.push(reading);
            }
            if !take(readings) {
                break;
            }
        }
        Ok(())
    }
}

/// A reader that panicked left nothing half done that matters, so its lock stays usable.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
