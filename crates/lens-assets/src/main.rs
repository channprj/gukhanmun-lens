//! Puts the WebAssembly converter and its dictionary where the Chrome extension loads them.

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
    println!("{}", vendor.canonicalize().expect("vendor").display());
}
