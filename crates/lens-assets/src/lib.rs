//! Build-script helper: files pinned by hash in `assets.lock`, downloaded once into `.cache/`.

use std::env;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

/// `locked` for build scripts: they run again when the lock or the file changes.
pub fn asset(name: &str) -> PathBuf {
    let path = locked(name);
    println!("cargo:rerun-if-changed={}", root().join("assets.lock").display());
    println!("cargo:rerun-if-changed={}", path.display());
    path
}

/// Path of the asset called `name`. Panics, which fails the build, unless its content matches the lock.
pub fn locked(name: &str) -> PathBuf {
    fetch(&root(), name)
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Path of the gukhanmun program for the platform being built for. Call it from a build script.
pub fn gukhanmun() -> PathBuf {
    // Its Linux builds are static, so they run on glibc systems too.
    let target = env::var("TARGET").expect("TARGET").replace("-gnu", "-musl");
    let (extension, program) = if target.contains("windows") {
        ("zip", "gukhanmun.exe")
    } else {
        ("tar.bz2", "gukhanmun")
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    unpack(&asset(&format!("gukhanmun-{target}.{extension}")), program, &out)
}

/// Takes `file` out of an archive, puts it in `to` without its folders, and returns its path.
pub fn unpack(archive: &Path, file: &str, to: &Path) -> PathBuf {
    fs::create_dir_all(to).expect("create the target folder");
    // The tar that comes with Windows reads zip. The GNU tar that Git puts first in PATH does not.
    let tar = if cfg!(windows) {
        r"C:\Windows\System32\tar.exe"
    } else {
        "tar"
    };
    let folders = file.matches('/').count().to_string();
    let status = Command::new(tar)
        .args([OsStr::new("-xf"), archive.as_ref(), OsStr::new("-C"), to.as_ref()])
        .args(["--strip-components", &folders, file])
        .status()
        .expect("run tar");
    assert!(
        status.success(),
        "unpacking {} failed: {status}",
        archive.display()
    );
    to.join(Path::new(file).file_name().expect("file name"))
}

fn fetch(root: &Path, name: &str) -> PathBuf {
    let lock = fs::read_to_string(root.join("assets.lock")).expect("read assets.lock");
    let (sha256, url) = lock
        .lines()
        .find_map(|line| match *line.split_whitespace().collect::<Vec<_>>() {
            [entry, sha256, url] if entry == name => Some((sha256, url)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{name} is not in assets.lock"));

    let path = root.join(".cache").join(name);
    if fs::read(&path).is_ok_and(|data| hash(&data) == sha256) {
        return path;
    }
    fs::create_dir_all(root.join(".cache")).expect("create .cache");
    // Parallel build scripts may fetch the same file, so each writes its own and renames it.
    let partial = path.with_extension(format!("{}.partial", std::process::id()));
    let status = Command::new("curl")
        .args(["-fsSL", "--retry", "3", "-o"])
        .args([partial.as_os_str(), url.as_ref()])
        .status()
        .expect("run curl");
    assert!(status.success(), "download of {url} failed: {status}");
    let got = hash(&fs::read(&partial).expect("read the download"));
    if got != sha256 {
        fs::remove_file(&partial).expect("remove the download");
        panic!("{name}: sha256 is {got}, but assets.lock says {sha256}");
    }
    fs::rename(&partial, &path).expect("move the download into .cache");
    path
}

fn hash(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_a_file_when_one_digit_of_its_hash_differs() {
        let root = env::temp_dir().join(format!("lens-assets-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("source"), "hello").unwrap();
        let url = root.join("source").display().to_string().replace('\\', "/");
        let url = format!("file:///{}", url.trim_start_matches('/'));
        let good = hash(b"hello");
        let bad = good.replacen('2', "3", 1);
        fs::write(
            root.join("assets.lock"),
            format!("good {good} {url}\nbad {bad} {url}\n"),
        )
        .unwrap();

        assert_eq!(fs::read(fetch(&root, "good")).unwrap(), b"hello");
        assert!(std::panic::catch_unwind(|| fetch(&root, "bad")).is_err());
        assert!(!root.join(".cache/bad").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
