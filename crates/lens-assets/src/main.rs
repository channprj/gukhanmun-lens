//! Puts the WebAssembly converter and its dictionaries where the Chrome extension loads them.

use std::fs;
use std::path::Path;

fn main() {
    let vendor = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/chrome/vendor");
    for (archive, files) in [
        (
            "gukhanmun-wasm.tgz",
            [
                "dist/wasm/web/gukhanmun_wasm.js",
                "dist/wasm/web/gukhanmun_wasm_bg.wasm",
            ]
            .as_slice(),
        ),
        ("gukhanmun-stdict-fst.tgz", &["dist/stdict.fst"]),
    ] {
        for file in files {
            lens_assets::unpack(&lens_assets::locked(archive), &format!("package/{file}"), &vendor);
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let readings = "crates/lens-gukhanmun/readings.gukfst";
    fs::copy(root.join(readings), vendor.join("readings.gukfst")).expect(readings);
    println!("{}", vendor.canonicalize().expect("vendor").display());
}
