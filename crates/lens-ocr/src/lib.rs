//! Reads the lines of text in a frame. The models are in the binary and nothing uses the network.

mod detect;
mod read;

use std::ptr;
use std::sync::Mutex;
use std::thread;

use lens_core::{Frame, Line, Rect};
use ort::environment::Environment;
use ort::session::Session;
use ort::session::builder::AutoDevicePolicy;
use ort::{AsPointer, ep, sys};

use detect::Detector;
use read::Reader;

pub type Error = Box<dyn std::error::Error + Send + Sync>;

pub struct Ocr {
    detector: Detector,
    /// Two lines on one thread each finish sooner and take less CPU time than one line on two threads.
    readers: [Reader; 2],
    charset: Vec<String>,
}

impl Ocr {
    pub fn new() -> Result<Ocr, Error> {
        let env = ort::init().with_telemetry(false).build()?;
        share_memory(&env)?;
        let mut config: serde_json::Value = serde_json::from_slice(include_bytes!(env!("CHARSET")))?;
        Ok(Ocr {
            detector: Detector::new(&env)?,
            readers: [Reader::new(&env)?, Reader::new(&env)?],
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

/// Registers one memory arena for every session. Lines differ in width, so without it the system allocator ends
/// up holding about 100 MiB of free blocks that fit no later line.
fn share_memory(env: &Environment) -> ort::Result<()> {
    let api = ort::api();
    // Grow by what is asked for, not to the next power of two.
    let (keys, values) = ([c"arena_extend_strategy".as_ptr()], [1]);
    let (mut info, mut arena) = (ptr::null_mut(), ptr::null_mut());
    // SAFETY: each call gets pointers that are live for the call, and the environment copies what it keeps.
    unsafe {
        let (kind, memory) = (
            sys::OrtAllocatorType::OrtArenaAllocator,
            sys::OrtMemType::OrtMemTypeDefault,
        );
        ort::Error::result_from_status((api.CreateCpuMemoryInfo)(kind, memory, &mut info))?;
        ort::Error::result_from_status((api.CreateArenaCfgV2)(
            keys.as_ptr(),
            values.as_ptr(),
            1,
            &mut arena,
        ))?;
        let status = (api.CreateAndRegisterAllocator)(env.ptr().cast_mut(), info, arena);
        (api.ReleaseArenaCfg)(arena);
        (api.ReleaseMemoryInfo)(info);
        ort::Error::result_from_status(status)
    }
}

fn session(env: &Environment, model: &[u8], threads: usize) -> ort::Result<Session> {
    Session::builder(env)?
        // The default policy always adds CoreML on macOS, which is slower here and takes over 600 MiB.
        .with_auto_device(AutoDevicePolicy::PreferCPU)?
        .with_execution_providers([ep::CPU::default().with_arena_allocator(true).build()])?
        .with_env_allocators()?
        // Patterns reserve one large block per input size, which no other size can use: 50 MiB more after a few screens.
        .with_memory_pattern(false)?
        .with_intra_threads(threads)?
        .commit_from_memory(model)
}
