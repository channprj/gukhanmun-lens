//! Runs the models with ONNX Runtime, on the CPU.

use std::ops::Range;
use std::path::Path;
use std::ptr;

use ort::environment::Environment;
use ort::session::Session;
use ort::session::builder::AutoDevicePolicy;
use ort::value::TensorRef;
use ort::{AsPointer, ep, sys};

use crate::Error;
use crate::detect::{CHANNELS, MARGIN};
use crate::read::HEIGHT;

/// The folder that `Ocr::new` needs, where this crate was built.
pub const MODELS: &str = env!("MODELS");

/// Memory grows with the area the detector sees at once, so it sees the frame in strips of about this many pixels.
const STRIP_PIXELS: usize = 240_000;
const MIN_STRIP_HEIGHT: usize = 192;
/// The detector halves its input five times.
const ALIGN: usize = 32;
const MIN_WIDTH: usize = 320;
/// Text positions scored at a time. Each takes a few buffers of 30,246 numbers.
const POSITIONS: usize = 16;

/// The models can be loaded only once in a process.
pub fn load(models: &Path) -> Result<(Finder, [Scorer; 2]), Error> {
    let env = ort::init().with_telemetry(false).build()?;
    share_memory(&env)?;
    let session = |model, threads| session(&env, &models.join(model), threads);
    let scorer = || -> Result<Scorer, Error> {
        Ok(Scorer {
            body: session("body.onnx", 1)?,
            head: session("head.onnx", 1)?,
        })
    };
    Ok((Finder(session("det.onnx", 2)?), [scorer()?, scorer()?]))
}

pub struct Finder(Session);

impl Finder {
    /// The rows and the columns of the strips that cover a frame of this size. Each shares two margins with the next.
    pub fn strips(height: usize, width: usize) -> [Vec<Range<usize>>; 2] {
        let columns = 0..width.next_multiple_of(ALIGN);
        let strip = (STRIP_PIXELS / columns.len() / ALIGN * ALIGN).max(MIN_STRIP_HEIGHT);
        let step = strip - 2 * MARGIN;
        let count = height.saturating_sub(2 * MARGIN).div_ceil(step).max(1);
        let rows = |at: usize| at * step..at * step + strip.min((height - at * step).next_multiple_of(ALIGN));
        [(0..count).map(rows).collect(), vec![columns]]
    }

    pub fn run(
        &mut self,
        rows: usize,
        columns: usize,
        fill: impl FnOnce(&mut [f32]),
    ) -> Result<Vec<f32>, Error> {
        let mut input = vec![0.0; CHANNELS.len() * rows * columns];
        fill(&mut input);
        let input = TensorRef::from_array_view(([1, CHANNELS.len(), rows, columns], &*input))?;
        let output = self.0.run(ort::inputs![input])?;
        Ok(output[0].try_extract_tensor::<f32>()?.1.to_vec())
    }
}

pub struct Scorer {
    body: Session,
    head: Session,
}

impl Scorer {
    /// The columns of the input for a line that is `width` wide.
    pub fn stride(width: usize) -> usize {
        width.max(MIN_WIDTH)
    }

    /// The best character at each position, and its score.
    pub fn run(&mut self, stride: usize, fill: impl FnOnce(&mut [f32])) -> Result<Vec<(usize, f32)>, Error> {
        let mut input = vec![0.0; CHANNELS.len() * HEIGHT * stride];
        fill(&mut input);
        let input = TensorRef::from_array_view(([1, CHANNELS.len(), HEIGHT, stride], &*input))?;
        let output = self.body.run(ort::inputs![input])?;
        let (shape, features) = output[0].try_extract_tensor::<f32>()?;
        let depth = shape[2] as usize;
        let mut best = Vec::with_capacity(features.len() / depth);
        for part in features.chunks(POSITIONS * depth) {
            let input = TensorRef::from_array_view(([1, part.len() / depth, depth], part))?;
            let output = self.head.run(ort::inputs![input])?;
            let (shape, scores) = output[0].try_extract_tensor::<f32>()?;
            best.extend(scores.chunks_exact(shape[2] as usize).map(argmax));
        }
        Ok(best)
    }
}

fn argmax(scores: &[f32]) -> (usize, f32) {
    let mut best = 0;
    for (i, score) in scores.iter().enumerate() {
        if *score > scores[best] {
            best = i;
        }
    }
    (best, scores[best])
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

fn session(env: &Environment, model: &Path, threads: usize) -> ort::Result<Session> {
    Session::builder(env)?
        // The default policy always adds CoreML on macOS, which is slower here and takes over 600 MiB.
        .with_auto_device(AutoDevicePolicy::PreferCPU)?
        .with_execution_providers([ep::CPU::default().with_arena_allocator(true).build()])?
        .with_env_allocators()?
        // Patterns reserve one large block per input size, which no other size can use: 50 MiB more after a few screens.
        .with_memory_pattern(false)?
        .with_intra_threads(threads)?
        .commit_from_file(model)
}
