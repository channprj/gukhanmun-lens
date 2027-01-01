//! The C interface of the lens. `lens.h` says what each function promises.

mod lens;

use std::ffi::{CStr, CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::{ptr, slice};

use lens_core::{Picture, Reading, Rect};

use lens::Lens;

#[repr(C)]
pub struct LensPatch {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    hangul: *const c_char,
    foreground: [u8; 3],
    background: [u8; 3],
    is_column: bool,
}

/// The fields of a `Rect`, in the order that C knows.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LensRect {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

type LensShow = unsafe extern "C" fn(*mut c_void, *const LensPatch, usize);

/// # Safety
/// The three paths are C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lens_new(
    program: *const c_char,
    readings: *const c_char,
    models: *const c_char,
) -> *mut Lens {
    // SAFETY: the caller promises it.
    let paths = [program, readings, models].map(|path| unsafe { CStr::from_ptr(path) }.to_str());
    guard(|| {
        let [program, readings, models] = paths;
        let lens = Lens::new(Path::new(program?), Path::new(readings?), Path::new(models?))?;
        Ok(Box::into_raw(Box::new(lens)))
    })
    .unwrap_or(ptr::null_mut())
}

/// # Safety
/// `lens` comes from `lens_new`, `bgra` holds the pixels of `place` in rows that are `stride` bytes apart, `changed` holds
/// `changed_count` places, and `show` takes `context`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lens_follow(
    lens: &Lens,
    bgra: *const u8,
    stride: usize,
    place: LensRect,
    scale: u32,
    changed: *const LensRect,
    changed_count: usize,
    again: bool,
    show: LensShow,
    context: *mut c_void,
) {
    // The last row ends where the picture can end too.
    let size = stride * (place.height as usize).saturating_sub(1) + place.width as usize * 4;
    // SAFETY: the caller promises it.
    let (bgra, changed) = unsafe {
        (
            slice::from_raw_parts(bgra, size),
            slice::from_raw_parts(changed, changed_count),
        )
    };
    let rect = |LensRect { x, y, width, height }: &LensRect| Rect {
        x: *x,
        y: *y,
        width: *width,
        height: *height,
    };
    guard(|| {
        let changed: Vec<Rect> = changed.iter().map(rect).collect();
        let picture = Picture {
            bgra,
            stride,
            rect: rect(&place),
            changed: &changed,
        };
        lens.follow(picture, scale, again, &|readings| {
            // SAFETY: the caller promises it.
            unsafe { hand_over(readings, show, context) }
        });
        Ok(())
    });
}

/// # Safety
/// `lens` comes from `lens_new`, and `show` takes `context`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lens_read(lens: &Lens, show: LensShow, context: *mut c_void) -> bool {
    guard(|| {
        lens.read(&|readings| {
            // SAFETY: the caller promises it.
            unsafe { hand_over(readings, show, context) }
        })
    })
    .is_some()
}

/// # Safety
/// `show` takes `context`.
unsafe fn hand_over(readings: &[Reading], show: LensShow, context: *mut c_void) {
    let patches = || readings.iter().flat_map(|reading| &reading.patches);
    let hangul: Vec<CString> = patches()
        .map(|patch| CString::new(patch.hangul.as_str()).unwrap_or_default())
        .collect();
    let patches: Vec<LensPatch> = patches()
        .zip(&hangul)
        .map(|(patch, hangul)| LensPatch {
            x: patch.rect.x,
            y: patch.rect.y,
            width: patch.rect.width,
            height: patch.rect.height,
            hangul: hangul.as_ptr(),
            foreground: patch.foreground,
            background: patch.background,
            is_column: patch.is_column,
        })
        .collect();
    // SAFETY: the caller promises it, and the patches live through the call.
    unsafe { show(context, patches.as_ptr(), patches.len()) };
}

/// The result of `work`, or `None` when it fails. A panic ends here too: it must not take the app with it.
fn guard<T>(work: impl FnOnce() -> Result<T, lens_ocr::Error>) -> Option<T> {
    match catch_unwind(AssertUnwindSafe(work)) {
        Ok(Ok(value)) => Some(value),
        Ok(Err(error)) => {
            eprintln!("lens: {error}");
            None
        }
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::BufReader;

    use super::*;

    type Shown = Vec<Vec<(u32, String)>>;

    /// Keeps the top and the hangul of every patch of each call.
    unsafe extern "C" fn keep(context: *mut c_void, patches: *const LensPatch, count: usize) {
        // SAFETY: `calls` passes a `Shown`, and the library passes `count` patches.
        let (shown, patches) = unsafe {
            (
                &mut *context.cast::<Shown>(),
                slice::from_raw_parts(patches, count),
            )
        };
        let text = |patch: &LensPatch| {
            unsafe { CStr::from_ptr(patch.hangul) }
                .to_str()
                .unwrap()
                .to_owned()
        };
        shown.push(patches.iter().map(|patch| (patch.y, text(patch))).collect());
    }

    /// What following and then reading `bgra` shows.
    fn calls(lens: *mut Lens, bgra: &[u8], width: u32) -> [Shown; 2] {
        let (mut followed, mut read) = (Shown::new(), Shown::new());
        let stride = width as usize * 4;
        // SAFETY: `lens` is not null, `bgra` holds whole rows, and `keep` takes a `Shown`.
        unsafe {
            let height = (bgra.len() / stride) as u32;
            let context = (&raw mut followed).cast();
            let place = LensRect {
                x: 0,
                y: 0,
                width,
                height,
            };
            lens_follow(
                &*lens,
                bgra.as_ptr(),
                stride,
                place,
                1,
                &place,
                1,
                true,
                keep,
                context,
            );
            assert!(lens_read(&*lens, keep, (&raw mut read).cast()));
        }
        [followed, read]
    }

    #[test]
    fn reads_a_screen_once() {
        let path = |path: &str| CString::new(path).unwrap();
        let (program, readings) = (path(lens_gukhanmun::PROGRAM), path(lens_gukhanmun::READINGS));
        let models = path(lens_ocr::MODELS);
        // SAFETY: all are C strings.
        let lens = unsafe {
            assert!(lens_new(path("/nowhere").as_ptr(), readings.as_ptr(), models.as_ptr()).is_null());
            lens_new(program.as_ptr(), readings.as_ptr(), models.as_ptr())
        };
        assert!(!lens.is_null());

        let screen = "../../fixtures/screens/05-textview-reconstruction-essay-myungjo.png";
        let mut png = png::Decoder::new(BufReader::new(File::open(screen).unwrap()))
            .read_info()
            .unwrap();
        let mut rgb = vec![0; png.output_buffer_size().unwrap()];
        let width = png.next_frame(&mut rgb).unwrap().width;
        let bgra: Vec<u8> = rgb
            .as_chunks()
            .0
            .iter()
            .flat_map(|&[r, g, b]| [b, g, r, 255])
            .collect();

        // Lines appear as they are read, and nothing is read twice.
        let [followed, read] = calls(lens, &bgra, width);
        assert_eq!(followed, [[]]);
        assert!(read.len() > 1 && read[0].len() < read[read.len() - 1].len());
        let all = read.last().unwrap();
        assert!(all.iter().any(|(_, hangul)| hangul == "희망"), "{all:?}");
        let [followed, read] = calls(lens, &bgra, width);
        assert_eq!((followed.last(), read.len()), (Some(all), 0));

        // The first line also replaces the last one, which has no hanja. Only the rows around it are searched.
        let row = width as usize * 4;
        let mut changed = bgra.clone();
        changed.copy_within(8 * row..30 * row, 197 * row);
        let [followed, read] = calls(lens, &changed, width);
        assert_eq!(followed.last(), Some(all));
        let copied = all
            .iter()
            .filter(|(y, _)| *y < 30)
            .map(|(y, hangul)| (y + 189, hangul.clone()));
        let (mut now, mut expected) = (read.concat(), all.clone());
        expected.extend(copied);
        now.sort();
        expected.sort();
        assert!(expected.len() > all.len());
        assert_eq!(now, expected);
        calls(lens, &bgra, width);

        // Scrolled, the words that are still whole move at once.
        let scrolled = &bgra[5 * width as usize * 4..];
        let [followed, _] = calls(lens, scrolled, width);
        let moved: Vec<_> = all.iter().map(|(y, hangul)| (y - 5, hangul.clone())).collect();
        assert!(followed[0].len() > moved.len() / 2);
        assert!(followed[0].iter().all(|patch| moved.contains(patch)));

        // Another area, and back: known lines do not need the models.
        calls(lens, &vec![255; 64 * 64 * 4], 64);
        let [followed, read] = calls(lens, &bgra, width);
        assert_eq!((followed, read.len()), (vec![vec![]], 1));
        let mut again = read[0].clone();
        again.sort();
        let mut all = all.clone();
        all.sort();
        assert_eq!(again, all);
    }
}
