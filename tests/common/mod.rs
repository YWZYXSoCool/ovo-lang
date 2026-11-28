//! Shared by the tests that exercise every compiler version.
//!
//! The bootstrap chain is seed -> v0 -> v1 -> ...: the Rust interpreter
//! runs v0's source to build ovoc-v0, and each later version is built by the
//! previous version's native compiler (only the ovo compilers understand
//! `include`, which v1 onwards use).

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};

/// Every version in chain order, and whether it is frozen (must match its
/// git tag). Add new versions here.
pub const VERSIONS: &[(&str, bool)] = &[("v0", true), ("v1", true)];

pub fn version_names() -> Vec<&'static str> {
    VERSIONS.iter().map(|(name, _)| *name).collect()
}

pub fn source(version: &str) -> String {
    format!("compilers/{}/compiler.ovo", version)
}

pub fn runtime(version: &str) -> String {
    format!("compilers/{}/runtime", version)
}

pub const RUNTIME_SOURCES: &[&str] = &[
    "ovort.c",
    "ovo_float.c",
    "ovo_string.c",
    "ovo_unicode_data.c",
];

/// The runtime's C sources of `version`.
pub fn runtime_sources(version: &str) -> Vec<String> {
    RUNTIME_SOURCES
        .iter()
        .map(|file| format!("{}/{}", runtime(version), file))
        .collect()
}

/// clang-18, or OVO_CLANG; None when unavailable.
pub fn clang() -> Option<String> {
    let clang = std::env::var("OVO_CLANG").unwrap_or_else(|_| "clang-18".to_string());
    Command::new(&clang).arg("--version").output().ok()?;
    Some(clang)
}

/// A per-test-binary scratch directory.
pub fn work_dir(name: &str) -> PathBuf {
    let binary = std::env::current_exe()
        .ok()
        .and_then(|path| {
            path.file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
        })
        .unwrap_or_else(|| "tests".to_string());
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(binary)
        .join(name);
    fs::create_dir_all(&dir).expect("cannot create work directory");
    dir
}

/// Native compilers for every version, built once per test binary along the
/// chain. Index matches VERSIONS.
pub fn native_compilers(clang: &str) -> &'static [PathBuf] {
    static BUILT: OnceLock<Vec<PathBuf>> = OnceLock::new();
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|poison| poison.into_inner());
    BUILT.get_or_init(|| {
        let dir = work_dir("chain");
        let mut built: Vec<PathBuf> = Vec::new();
        for version in version_names() {
            let output = dir.join(format!("ovoc-{}", version));
            let mut command = match built.last() {
                None => {
                    let mut seed = Command::new(env!("CARGO_BIN_EXE_ovo"));
                    seed.args(["run", &source(version)]);
                    seed
                }
                Some(previous) => Command::new(previous),
            };
            let status = command
                .args(["build", &source(version), "-o"])
                .arg(&output)
                .args(["--runtime", &runtime(version), "--cc", clang])
                .status()
                .expect("cannot run compiler");
            assert!(status.success(), "building ovoc-{} failed", version);
            built.push(output);
        }
        built
    })
}

/// Compiles `version`'s runtime sources to objects in `dir`.
pub fn runtime_objects(clang: &str, version: &str, dir: &Path) -> Vec<PathBuf> {
    runtime_sources(version)
        .iter()
        .map(|source| {
            let name = Path::new(source).with_extension("o");
            let object = dir.join(name.file_name().unwrap());
            let status = Command::new(clang)
                .args(["-std=c11", "-O2", "-Wall", "-Wextra", "-Werror", "-c"])
                .arg(format!("-I{}", runtime(version)))
                .arg(source)
                .arg("-o")
                .arg(&object)
                .status()
                .expect("cannot run clang");
            assert!(status.success(), "cannot compile {}", source);
            object
        })
        .collect()
}
