//! Runs the models with Core ML, on the Neural Engine. `experiments/coreml.py` makes them.

use std::ops::Range;
use std::path::Path;
use std::slice;

use objc2::AnyThread;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_core_ml::{
    MLComputeUnits, MLDictionaryFeatureProvider, MLFeatureProvider, MLFeatureValue, MLModel,
    MLModelConfiguration, MLMultiArray, MLMultiArrayDataType,
};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSURL};

use crate::Error;
use crate::detect::{CHANNELS, MARGIN};
use crate::read::HEIGHT;

/// The folder that `Ocr::new` needs, where this crate was built.
pub const MODELS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/coreml");

/// Rows and columns that the detector sees at once.
const STRIP: [usize; 2] = [512, 1536];
/// Columns that the recognizer sees at once.
const WIDTH: usize = 960;
/// Characters in each half of the recognizer's charset, and in a row of the grid in which it says where the best one is.
const HALF: usize = 15_123;
const COLUMNS: usize = 128;

pub fn load(models: &Path) -> Result<(Finder, [Scorer; 2]), Error> {
    let model = |name, [rows, columns]: [usize; 2]| {
        Model::new(&models.join(name), &[1, CHANNELS.len(), rows, columns])
    };
    let scorer = || model("read.mlmodelc", [HEIGHT, WIDTH]).map(Scorer);
    Ok((Finder(model("find.mlmodelc", STRIP)?), [scorer()?, scorer()?]))
}

pub struct Finder(Model);

impl Finder {
    /// The rows and the columns of the strips that cover a frame of this size. Each shares two margins with the next.
    pub fn strips(height: usize, width: usize) -> [Vec<Range<usize>>; 2] {
        [(height, STRIP[0]), (width, STRIP[1])].map(|(length, size)| {
            let step = size - 2 * MARGIN;
            let count = length.saturating_sub(2 * MARGIN).div_ceil(step).max(1);
            (0..count).map(|at| at * step..at * step + size).collect()
        })
    }

    pub fn run(
        &mut self,
        _rows: usize,
        _columns: usize,
        fill: impl FnOnce(&mut [f32]),
    ) -> Result<Vec<f32>, Error> {
        self.0.run(fill)
    }
}

pub struct Scorer(Model);

impl Scorer {
    /// The columns of the input for a line that is `width` wide.
    pub fn stride(_width: usize) -> usize {
        WIDTH
    }

    /// The best character at each position, and its score.
    pub fn run(&mut self, _stride: usize, fill: impl FnOnce(&mut [f32])) -> Result<Vec<(usize, f32)>, Error> {
        let output = self.0.run(fill)?;
        let positions = output.len() / 6;
        let at = |row: usize, position: usize| output[row * positions + position];
        let best = |position| {
            let half = if at(0, position) >= at(3, position) { 0 } else { 1 };
            let [row, column] = [1, 2].map(|part| at(half * 3 + part, position) as usize);
            (half * HALF + row * COLUMNS + column, at(half * 3, position))
        };
        Ok((0..positions).map(best).collect())
    }
}

/// The numbers of an array. What replaces `dataPointer` hands them to a block instead, which nothing here needs.
#[expect(deprecated)]
fn numbers(array: &MLMultiArray) -> *mut f32 {
    // SAFETY: it only says where they are.
    unsafe { array.dataPointer() }.cast().as_ptr()
}

struct Model {
    model: Retained<MLModel>,
    /// Holds the rows of `array`, which the model reads.
    input: Retained<ProtocolObject<dyn MLFeatureProvider>>,
    array: Retained<MLMultiArray>,
}

// SAFETY: one thread at a time has a model, and Core ML does not ask for the same one every time.
unsafe impl Send for Model {}

impl Model {
    fn new(path: &Path, shape: &[usize]) -> Result<Model, Error> {
        let path = NSString::from_str(path.to_str().ok_or("the path of a model is not text")?);
        let url = NSURL::fileURLWithPath(&path);
        // SAFETY: the calls get what their headers ask for, and the value is of the type that the key names.
        unsafe {
            let configuration = MLModelConfiguration::new();
            // The GPU is as fast, but draws the screen that is scrolling.
            configuration.setComputeUnits(MLComputeUnits::CPUAndNeuralEngine);
            let model = MLModel::modelWithContentsOfURL_configuration_error(&url, &configuration)?;
            let shape: Vec<_> = shape.iter().map(|size| NSNumber::new_usize(*size)).collect();
            let array = MLMultiArray::initWithShape_dataType_error(
                MLMultiArray::alloc(),
                &NSArray::from_retained_slice(&shape),
                MLMultiArrayDataType::Float32,
            )?;
            let value = MLFeatureValue::featureValueWithMultiArray(&array);
            let values = NSDictionary::from_slices(&[&*NSString::from_str("x")], &[value.as_ref()]);
            let input = MLDictionaryFeatureProvider::initWithDictionary_error(
                MLDictionaryFeatureProvider::alloc(),
                &values,
            )?;
            Ok(Model {
                model,
                input: ProtocolObject::from_retained(input),
                array,
            })
        }
    }

    /// The output for the input that `fill` writes, both as rows without gaps.
    fn run(&mut self, fill: impl FnOnce(&mut [f32])) -> Result<Vec<f32>, Error> {
        autoreleasepool(|_| {
            // SAFETY: an array that Core ML made from a shape has no gaps, and nobody else has this one.
            let input =
                unsafe { slice::from_raw_parts_mut(numbers(&self.array), self.array.count() as usize) };
            fill(input);
            // SAFETY: the model has an input `x` of this shape and an output `y` of 32-bit numbers.
            unsafe {
                let output = self.model.predictionFromFeatures_error(&self.input)?;
                let value = output.featureValueForName(&NSString::from_str("y"));
                let output = value
                    .and_then(|value| value.multiArrayValue())
                    .ok_or("a model gave nothing")?;
                Ok(rows(&output))
            }
        })
    }
}

/// The numbers in `array`, which can have gaps after its rows.
///
/// # Safety
/// They are 32-bit numbers, and those of a row stand side by side.
unsafe fn rows(array: &MLMultiArray) -> Vec<f32> {
    // SAFETY: the caller promises it, and the strides are those of the array.
    unsafe {
        let sizes =
            |list: Retained<NSArray<NSNumber>>| -> Vec<usize> { list.iter().map(|n| n.as_usize()).collect() };
        let (shape, strides) = (sizes(array.shape()), sizes(array.strides()));
        let start = numbers(array);
        let [count, width] = [shape.len() - 2, shape.len() - 1].map(|at| shape[at]);
        let row = |at: usize| slice::from_raw_parts(start.add(at * strides[strides.len() - 2]), width);
        (0..count).flat_map(row).copied().collect()
    }
}
