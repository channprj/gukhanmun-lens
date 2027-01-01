fn main() {
    println!("cargo:rustc-env=GUKHANMUN={}", lens_assets::gukhanmun().display());
}
