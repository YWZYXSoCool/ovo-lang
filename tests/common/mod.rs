//! Shared by the tests that exercise the compiler versions.
//!
//! The bootstrap chain is seed -> v0 -> v1 -> v2 -> v3 -> ...: the Rust
//! interpreter runs v0's source to build ovoc-v0, and each later version is
//! built by the previous version's native compiler (v1 needs `include`, v2
//! needs modules). From v3 on a compiler is an ovos package. Retired versions are no longer in the working tree; their
//! sources come from their git tags (extracted with `git archive`), and they
//! only serve to build the chain. The per-version test suites run on the
//! active versions, which live in `compilers/`.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Home {
    /// Retired: only in the git tag of the same name.
    Tag,
    /// Active: in `compilers/<version>/`.
    Tree,
}

/// Every version in chain order. Add new versions here.
pub const CHAIN: &[(&str, Home)] = &[
    ("v0", Home::Tag),
    ("v1", Home::Tag),
    ("v2", Home::Tag),
    ("v3", Home::Tree),
];

/// All versions in chain order (retired ones included).
pub fn version_names() -> Vec<&'static str> {
    CHAIN.iter().map(|(name, _)| *name).collect()
}

/// The versions in the working tree, which the test suites exercise.
pub fn active_versions() -> Vec<&'static str> {
    CHAIN
        .iter()
        .filter(|(_, home)| *home == Home::Tree)
        .map(|(name, _)| *name)
        .collect()
}

fn home(version: &str) -> Home {
    CHAIN
        .iter()
        .find(|(name, _)| *name == version)
        .map(|(_, home)| *home)
        .expect("unknown compiler version")
}

/// Directory containing `compilers/<version>/` for `version`: the
/// repository for active versions, an extraction of the tag otherwise.
pub fn version_root(version: &str) -> PathBuf {
    match home(version) {
        Home::Tree => PathBuf::from("."),
        Home::Tag => extracted(version),
    }
}

/// Extracts `compilers/<tag>` from git tag `tag` once per test binary.
fn extracted(tag: &str) -> PathBuf {
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|poison| poison.into_inner());
    let dir = work_dir("tags").join(tag);
    if dir
        .join("compilers")
        .join(tag)
        .join("compiler.ovo")
        .exists()
    {
        return dir;
    }
    fs::create_dir_all(&dir).expect("cannot create tag directory");
    let status = Command::new("sh")
        .arg("-c")
        .arg("git archive --format=tar \"$0\" \"compilers/$0\" | tar -x -C \"$1\"")
        .arg(tag)
        .arg(&dir)
        .status()
        .expect("cannot run git");
    assert!(
        status.success(),
        "cannot extract compilers/{} from git tag {} (needs git and the tag)",
        tag,
        tag
    );
    dir
}

/// Contents of `path` at git revision `revision`, if git and it are there.
pub fn file_at(revision: &str, path: &str) -> Option<String> {
    let output = Command::new("git")
        .args(["show", &format!("{}:{}", revision, path)])
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).to_string())
}

/// The compiler's entry file: `src/main.ovo` of an ovos package (v3 on),
/// `compiler.ovo` before.
pub fn source(version: &str) -> String {
    let dir = version_root(version).join(format!("compilers/{}", version));
    let entry = if dir.join("ovos.ovo").exists() {
        dir.join("src/main.ovo")
    } else {
        dir.join("compiler.ovo")
    };
    entry.to_string_lossy().to_string()
}

pub fn runtime(version: &str) -> String {
    version_root(version)
        .join(format!("compilers/{}/runtime", version))
        .to_string_lossy()
        .to_string()
}

/// `version`'s standard library, if it has one (v1 on).
pub fn std_dir(version: &str) -> Option<String> {
    let dir = version_root(version).join(format!("compilers/{}/std", version));
    dir.exists().then(|| dir.to_string_lossy().to_string())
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

/// Builds `version`'s source into `output` with `builder` (None: the seed),
/// optionally adding arguments such as --emit-llvm.
pub fn build_with(builder: Option<&Path>, version: &str, output: &Path, extra: &[&str]) {
    let mut command = match builder {
        None => {
            let mut seed = Command::new(env!("CARGO_BIN_EXE_ovo"));
            seed.args(["run", &source(version)]);
            seed
        }
        Some(compiler) => Command::new(compiler),
    };
    // A package compiler (v3 on) imports @std, so it is built against its
    // own standard library; older builders don't accept --std.
    let is_package = version_root(version)
        .join(format!("compilers/{}/ovos.ovo", version))
        .exists();
    let std = std_dir(version)
        .filter(|_| is_package)
        .map(|dir| vec!["--std".to_string(), dir])
        .unwrap_or_default();
    let status = command
        .args(["build", &source(version), "-o"])
        .arg(output)
        .args(extra)
        .args(&std)
        .status()
        .expect("cannot run compiler");
    assert!(
        status.success(),
        "building {} into {} failed",
        version,
        output.display()
    );
}

/// Native compilers for every version in the chain, built once per test
/// binary. Index matches CHAIN.
pub fn native_compilers(clang: &str) -> &'static [PathBuf] {
    static BUILT: OnceLock<Vec<PathBuf>> = OnceLock::new();
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|poison| poison.into_inner());
    BUILT.get_or_init(|| {
        let dir = work_dir("chain");
        let mut built: Vec<PathBuf> = Vec::new();
        for version in version_names() {
            let output = dir.join(format!("ovoc-{}", version));
            let runtime = runtime(version);
            build_with(
                built.last().map(PathBuf::as_path),
                version,
                &output,
                &["--runtime", &runtime, "--cc", clang],
            );
            built.push(output);
        }
        built
    })
}

/// The native compiler of `version`.
pub fn native_compiler(clang: &str, version: &str) -> PathBuf {
    let index = version_names()
        .iter()
        .position(|name| *name == version)
        .expect("unknown compiler version");
    native_compilers(clang)[index].clone()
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
