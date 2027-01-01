//! `lens-cli read image.png...` prints the lines of text in each image as a JSON array.

use std::fs::File;
use std::io::BufReader;
use std::time::Duration;

use lens_core::Frame;
use lens_ocr::{Error, Ocr};

fn main() -> Result<(), Error> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let paths = match args.as_slice() {
        [command, paths @ ..] if command == "read" && !paths.is_empty() => paths,
        _ => return Err("usage: lens-cli read image.png...".into()),
    };
    let mut ocr = Ocr::new()?;
    for path in paths {
        let frame = open(path).map_err(|error| format!("{path}: {error}"))?;
        println!("{}", serde_json::to_string_pretty(&ocr.read(&frame)?)?);
    }
    Ok(())
}

fn open(path: &str) -> Result<Frame, Error> {
    let mut decoder = png::Decoder::new(BufReader::new(File::open(path)?));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let mut data = vec![0; reader.output_buffer_size().ok_or("the image is too large")?];
    let info = reader.next_frame(&mut data)?;
    let bgra = data[..info.buffer_size()]
        .chunks_exact(info.color_type.samples())
        .flat_map(|pixel| match *pixel {
            [red, green, blue, ..] => [blue, green, red, 255],
            [gray, ..] => [gray, gray, gray, 255],
            [] => unreachable!("a pixel has samples"),
        })
        .collect();
    Ok(Frame {
        width: info.width,
        height: info.height,
        bgra,
        origin: (0, 0),
        time: Duration::ZERO,
    })
}
