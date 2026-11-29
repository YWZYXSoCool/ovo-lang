//! Multi-file programs, which only the ovo compilers support (the Rust
//! seed has neither `include` nor modules).
//!
//! Each directory in `tests/include/` (v0 onwards), `tests/modules/`,
//! `tests/std/` (v1 onwards), `tests/macros/` (v2 onwards) and
//! `tests/closures/` (v3 onwards; only active versions run) is a program whose entry point is `main.ovo`;
//! an optional `build.args` adds build arguments, one per line (`check`
//! gets the `--pkg`/`--std` pairs among them). It is built
//! with each version's native compiler (the chain from tests/common) and
//! run; the result must match `expected.stdout`, `expected.stderr` and
//! `expected.status` (missing: empty, empty, 0); a version whose behavior
//! intentionally differs has `expected.<version>.<ext>` instead, which later
//! versions inherit until they override it again. When the
//! program does not compile, the build's diagnostics are the result, and
//! `check` must report exactly the same. Since the seed cannot serve as the
//! reference, expectations are written by `OVO_BLESS=1` (from the newest
//! version) and reviewed by hand. Skipped when clang-18 is unavailable (set
//! OVO_CLANG to use another clang).

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn observed(output: &Output) -> (String, String, i32) {
    (
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
        output.status.code().unwrap_or(-1),
    )
}

fn read_or(path: &Path, default: &str) -> String {
    fs::read_to_string(path).unwrap_or_else(|_| default.to_string())
}

/// The expectation for `version`: the nearest `expected.<v>.<ext>` with `v`
/// at or before `version` in the chain (a behavior change carries over to
/// later versions), else the shared `expected.<ext>`.
fn expectation(case: &Path, version: &str, ext: &str) -> PathBuf {
    let versions = common::version_names();
    let position = versions
        .iter()
        .position(|v| *v == version)
        .expect("known version");
    for earlier in versions[..=position].iter().rev() {
        let specific = case.join(format!("expected.{}.{}", earlier, ext));
        if specific.exists() {
            return specific;
        }
    }
    case.join(format!("expected.{}", ext))
}

/// Whether `case` has no expectation files yet.
fn fresh(case: &Path) -> bool {
    fs::read_dir(case).expect("case directory").all(|entry| {
        !entry
            .expect("case entry")
            .file_name()
            .to_string_lossy()
            .starts_with("expected.")
    })
}

/// Blesses `content` for `version`: a fresh case gets shared files; an
/// existing one keeps what it inherits when that still matches, and records
/// a differing result in a version-specific file.
fn bless(case: &Path, fresh: bool, version: &str, ext: &str, content: &str, default: &str) {
    let specific = case.join(format!("expected.{}.{}", version, ext));
    if fresh {
        write_or_remove(&case.join(format!("expected.{}", ext)), content, default);
        return;
    }
    let _ = fs::remove_file(&specific);
    if read_or(&expectation(case, version, ext), default) != content {
        fs::write(&specific, content).expect("cannot write expectation");
    }
}

fn write_or_remove(path: &Path, content: &str, default: &str) {
    if content == default {
        let _ = fs::remove_file(path);
    } else {
        fs::write(path, content).expect("cannot write expectation");
    }
}

#[test]
fn include_programs_match_their_expectations() {
    run_program_cases("tests/include", "v0");
}

#[test]
fn module_programs_match_their_expectations() {
    run_program_cases("tests/modules", "v1");
}

#[test]
fn standard_library_programs_match_their_expectations() {
    run_program_cases("tests/std", "v1");
}

#[test]
fn macro_programs_match_their_expectations() {
    run_program_cases("tests/macros", "v2");
}

#[test]
fn closure_programs_match_their_expectations() {
    run_program_cases("tests/closures", "v3");
}

/// Runs every case under `root` with the versions from `first` onwards.
fn run_program_cases(root: &str, first: &str) {
    let Some(clang) = common::clang() else {
        eprintln!("skipping: clang-18 not found");
        return;
    };
    // Active versions from `first` on in the chain.
    let all = common::version_names();
    let skip = all
        .iter()
        .position(|version| *version == first)
        .expect("known version");
    let versions: Vec<&str> = common::active_versions()
        .into_iter()
        .filter(|version| all.iter().position(|v| v == version).unwrap() >= skip)
        .collect();
    let compilers: Vec<PathBuf> = versions
        .iter()
        .map(|version| common::native_compiler(&clang, version))
        .collect();
    // Expectations are blessed from the newest version only.
    let blessing = std::env::var_os("OVO_BLESS").is_some();
    let mut cases: Vec<PathBuf> = fs::read_dir(root)
        .expect("case directory")
        .map(|entry| entry.expect("case entry").path())
        .filter(|path| path.is_dir())
        .collect();
    cases.sort();
    assert!(!cases.is_empty(), "no cases in {}", root);
    let mut failures = Vec::new();
    for (position, (version, compiler)) in versions.iter().zip(&compilers).enumerate() {
        let dir = common::work_dir(&format!("{}-{}", version, root.replace('/', "-")));
        let runtime = common::runtime(version);
        let blessing = blessing && position + 1 == versions.len();
        for case in &cases {
            let name = case.file_name().unwrap().to_string_lossy().to_string();
            let main = case.join("main.ovo");
            let binary = dir.join(&name);
            // Optional extra build arguments, one per line (e.g. --link files).
            let extra: Vec<String> = fs::read_to_string(case.join("build.args"))
                .map(|text| text.lines().map(str::to_string).collect())
                .unwrap_or_default();
            let build = Command::new(compiler)
                .arg("build")
                .arg(&main)
                .arg("-o")
                .arg(&binary)
                .args(["--runtime", &runtime, "--cc", &clang])
                .args(&extra)
                .output()
                .expect("cannot run the compiler");
            // check gets the package options among them
            let packages: Vec<&String> = extra
                .chunks(2)
                .filter(|pair| pair.len() == 2 && (pair[0] == "--pkg" || pair[0] == "--std"))
                .flatten()
                .collect();
            let check = observed(
                &Command::new(compiler)
                    .arg("check")
                    .arg(&main)
                    .args(&packages)
                    .output()
                    .expect("cannot run the compiler"),
            );
            let result = if build.status.success() {
                if check != (String::new(), String::new(), 0) {
                    failures.push(format!(
                        "[{}] {}: builds but check reports {:?}",
                        version, name, check
                    ));
                }
                observed(&Command::new(&binary).output().expect("cannot run program"))
            } else {
                let built = observed(&build);
                if built != check {
                    failures.push(format!(
                        "[{}] {}: check and build disagree:\n  check {:?}\n  build {:?}",
                        version, name, check, built
                    ));
                }
                built
            };
            let (stdout, stderr, status) = result;
            if blessing {
                let fresh = fresh(case);
                bless(case, fresh, version, "stdout", &stdout, "");
                bless(case, fresh, version, "stderr", &stderr, "");
                bless(
                    case,
                    fresh,
                    version,
                    "status",
                    &format!("{}\n", status),
                    "0\n",
                );
                continue;
            }
            let expected = (
                read_or(&expectation(case, version, "stdout"), ""),
                read_or(&expectation(case, version, "stderr"), ""),
                read_or(&expectation(case, version, "status"), "0")
                    .trim()
                    .parse::<i32>()
                    .unwrap(),
            );
            if (stdout.clone(), stderr.clone(), status) != expected {
                failures.push(format!(
                    "[{}] {}:\n  expected {:?}\n  got      {:?}",
                    version,
                    name,
                    expected,
                    (stdout, stderr, status)
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} include case(s) failed (rerun with OVO_BLESS=1 after reviewing an intended change):\n{}",
        failures.len(),
        failures.join("\n")
    );
}
