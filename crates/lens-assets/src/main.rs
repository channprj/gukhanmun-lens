//! Puts the WebAssembly converter, its dictionaries, and its license where the Chrome extension has them.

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
    for (from, to) in [
        ("crates/lens-gukhanmun/readings.gukfst", "readings.gukfst"),
        ("LICENSE", "LICENSE"),
    ] {
        fs::copy(root.join(from), vendor.join(to)).expect(from);
    }
    println!("{}", vendor.canonicalize().expect("vendor").display());
}
