use std::ops::Range;
use std::path::Path;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use lens_core::{Cache, Frame, Line, Reading, Rect, Screen, patches, unread};
use lens_gukhanmun::Converter;
use lens_ocr::{Error, Ocr};

/// Lines read before they are shown. Each of the two readers of `Ocr` gets two.
const STEP: usize = 4;
/// Points above and below a changed place that are searched for its lines too. The detector does not recognize a line
/// well when the edge cuts it.
const CONTEXT: u32 = 48;

/// A part of the display.
pub struct Picture<'a> {
    /// Rows that are `stride` bytes apart, of which the first `width` pixels count.
    pub bgra: &'a [u8],
    pub stride: usize,
    /// Where on the display the first pixel is.
    pub origin: [u32; 2],
    pub width: u32,
    /// Pixels per point.
    pub scale: u32,
}

/// Gets all lines that are known, and where on the display the frame is that they are in.
type Show<'a> = &'a dyn Fn(&[Reading], [u32; 2]);

/// Reads what is under the lens. One thread follows the screen while another reads it.
pub struct Lens {
    state: Mutex<State>,
    /// Tells the reader that waits for something to rest that there is a new frame.
    followed: Condvar,
    engine: Mutex<Engine>,
}

struct State {
    screen: Screen,
    /// Where on the display the frame is.
    origin: [u32; 2],
    /// Pixels per point.
    scale: u32,
    /// Frames that differed from the one before.
    count: u64,
}

struct Engine {
    ocr: Ocr,
    converter: Converter,
    cache: Cache,
}

impl Lens {
    pub fn new(program: &Path, readings: &Path, models: &Path) -> Result<Lens, Error> {
        // First, because the models can be loaded only once in a process.
        let converter = Converter::new(program, readings)?;
        Ok(Lens {
            state: Mutex::new(State {
                screen: Screen::new(Instant::now()),
                origin: [0; 2],
                scale: 1,
                count: 0,
            }),
            followed: Condvar::new(),
            engine: Mutex::new(Engine {
                ocr: Ocr::new(models)?,
                converter,
                cache: Cache::default(),
            }),
        })
    }

    /// `again` shows also what has not changed.
    pub fn follow(&self, picture: Picture, again: bool, show: Show) {
        let Picture {
            bgra,
            stride,
            origin,
            width,
            scale,
        } = picture;
        let rows = || bgra.chunks(stride).map(|row| &row[..width as usize * 4]);
        let height = rows().len() as u32;
        let mut state = lock(&self.state);
        if state.origin != origin {
            (state.screen, state.origin) = (Screen::new(Instant::now()), origin);
        }
        let old = state.screen.frame();
        // The system sends the same frame again when something else on the display changes.
        let is_same = (old.width, old.height) == (width, height)
            && rows().eq(old.bgra.chunks_exact(width as usize * 4));
        if !is_same {
            let frame = Frame {
                width,
                height,
                bgra: rows().collect::<Vec<_>>().concat(),
            };
            state.screen.follow(frame, Instant::now());
            state.scale = scale;
            state.count += 1;
            self.followed.notify_one();
        }
        if !is_same || again {
            show(state.screen.known(), state.origin);
        }
    }

    /// Reads what is at rest on the newest frame. Waits for the rest of it, or for a newer frame.
    pub fn read(&self, show: Show) -> Result<(), Error> {
        let mut engine = lock(&self.engine);
        let mut state = lock(&self.state);
        let count = state.count;
        loop {
            let now = Instant::now();
            let places = state.screen.take(now);
            if !places.is_empty() {
                // The places are those of this frame.
                let (frame, known) = (state.screen.frame().clone(), state.screen.known().to_vec());
                let scale = state.scale;
                drop(state);
                let result = self.read_places(&mut engine, &places, &frame, scale, &known, show);
                state = lock(&self.state);
                if result.is_err() {
                    state.screen.put_back(&places, Instant::now());
                }
                state.screen.finish();
                result?;
                continue;
            }
            match state.screen.next() {
                Some(next) if state.count == count => {
                    let wait = next.saturating_duration_since(now);
                    let result = self.followed.wait_timeout(state, wait);
                    state = result.unwrap_or_else(PoisonError::into_inner).0;
                }
                _ => return Ok(()),
            }
        }
    }

    /// Reads the lines in `places` of `frame` that are not `known`, a few at a time.
    fn read_places(
        &self,
        engine: &mut Engine,
        places: &[Rect],
        frame: &Frame,
        scale: u32,
        known: &[Reading],
        show: Show,
    ) -> Result<(), Error> {
        let add = |readings| {
            let mut state = lock(&self.state);
            state.screen.add(readings, frame);
            show(state.screen.known(), state.origin);
        };
        let small = frame.at_1x(scale);
        let (mut seen, mut new) = (Vec::new(), Vec::new());
        let lines = unread(engine.find(&small, scale, places)?, known);
        lock(&self.state).screen.expect(&lines, frame);
        for rect in lines {
            match engine.cache.get(frame, rect) {
                Some(reading) => seen.push(reading),
                None => new.push(rect),
            }
        }
        if !seen.is_empty() {
            add(seen);
        }
        for step in new.chunks(STEP) {
            let mut step = step.to_vec();
            step.retain(|line| lock(&self.state).screen.shows(*line, frame));
            if !step.is_empty() {
                add(engine.read(frame, &small, scale, &step)?);
            }
        }
        Ok(())
    }
}

impl Engine {
    /// The boxes of the lines that touch `places`, which come from the top down.
    fn find(&mut self, small: &Frame, scale: u32, places: &[Rect]) -> Result<Vec<Rect>, Error> {
        // Searching the rows between places that are far apart could take longer than all the rest.
        let mut bands: Vec<Range<u32>> = Vec::new();
        for place in places {
            let (top, bottom) = (place.y / scale, place.bottom() / scale);
            let rows = top.saturating_sub(CONTEXT)..(bottom + CONTEXT).min(small.height);
            match bands.last_mut() {
                Some(last) if rows.start <= last.end => last.end = last.end.max(rows.end),
                _ => bands.push(rows),
            }
        }

        let mut lines = Vec::new();
        for rows in bands {
            let found = self.ocr.find(&small.part(Rect {
                x: 0,
                y: rows.start,
                width: small.width,
                height: rows.end - rows.start,
            }))?;
            for mut rect in found {
                rect.y += rows.start;
                let is_cut = rect.y == rows.start && rows.start > 0
                    || rect.bottom() == rows.end && rows.end < small.height;
                let line = rect.scaled(scale);
                if places.iter().any(|place| place.touches(&line)) {
                    if is_cut {
                        let whole = [Rect {
                            x: 0,
                            y: 0,
                            width: small.width,
                            height: small.height,
                        }
                        .scaled(scale)];
                        let mut all = self.find(small, scale, &whole)?;
                        all.retain(|line| places.iter().any(|place| place.touches(line)));
                        return Ok(all);
                    }
                    lines.push(line);
                }
            }
        }
        Ok(lines)
    }

    /// Reads the lines of `frame` in `boxes`, where `small` is the frame at one pixel per point.
    fn read(
        &mut self,
        frame: &Frame,
        small: &Frame,
        scale: u32,
        boxes: &[Rect],
    ) -> Result<Vec<Reading>, Error> {
        let boxes = boxes.iter().map(|rect| rect.at_1x(scale)).collect();
        let lines = self.ocr.read_lines(small, boxes)?;
        let readings = lines.into_iter().map(|line| {
            let spans = self.converter.spans(&line.text)?;
            let line = Line {
                rect: line.rect.scaled(scale),
                centers: line.centers.iter().map(|x| x * scale as f32).collect(),
                ..line
            };
            let reading = Reading {
                rect: line.rect,
                patches: patches(frame, &line, &spans),
                is_whole: true,
            };
            self.cache.put(frame, &reading);
            Ok(reading)
        });
        readings.collect()
    }
}

/// A reader that panicked left nothing half done that matters, so its lock stays usable.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
