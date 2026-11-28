//! `include` (supported by the ovo compilers, not by the Rust seed).
//!
//! Each directory in `tests/include/` is a program whose entry point is
//! `main.ovo`. It is built with the native v0 compiler (itself built by the
//! seed) and run; the result must match `expected.stdout`, `expected.stderr`
//! and `expected.status` (missing: empty, empty, 0). When the program does
//! not compile, the build's diagnostics are the result, and `check` must
//! report exactly the same. Since the seed cannot serve as the reference
//! here, expectations are written by `OVO_BLESS=1` and reviewed by hand.
//! Skipped when clang-18 is unavailable (set OVO_CLANG to use another).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const VERSION: &str = "v0";

fn clang() -> Option<String> {
    let clang = std::env::var("OVO_CLANG").unwrap_or_else(|_| "clang-18".to_string());
    Command::new(&clang).arg("--version").output().ok()?;
    Some(clang)
}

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

fn write_or_remove(path: &Path, content: &str, default: &str) {
    if content == default {
        let _ = fs::remove_file(path);
    } else {
        fs::write(path, content).expect("cannot write expectation");
    }
}

#[test]
fn include_programs_match_their_expectations() {
    let Some(clang) = clang() else {
        eprintln!("skipping: clang-18 not found");
        return;
    };
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("include");
    fs::create_dir_all(&dir).expect("cannot create work directory");
    let source = format!("compilers/{}/compiler.ovo", VERSION);
    let runtime = format!("compilers/{}/runtime", VERSION);
    let compiler = dir.join(format!("ovoc-{}", VERSION));
    let status = Command::new(env!("CARGO_BIN_EXE_ovo"))
        .args(["run", &source, "build", &source, "-o"])
        .arg(&compiler)
        .args(["--runtime", &runtime, "--cc", &clang])
        .status()
        .expect("cannot run the seed");
    assert!(status.success(), "the seed failed to build {}", VERSION);

    let blessing = std::env::var_os("OVO_BLESS").is_some();
    let mut cases: Vec<PathBuf> = fs::read_dir("tests/include")
        .expect("tests/include directory")
        .map(|entry| entry.expect("case entry").path())
        .filter(|path| path.is_dir())
        .collect();
    cases.sort();
    assert!(!cases.is_empty(), "no include cases");
    let mut failures = Vec::new();
    for case in &cases {
        let name = case.file_name().unwrap().to_string_lossy().to_string();
        let main = case.join("main.ovo");
        let binary = dir.join(&name);
        let build = Command::new(&compiler)
            .arg("build")
            .arg(&main)
            .arg("-o")
            .arg(&binary)
            .args(["--runtime", &runtime, "--cc", &clang])
            .output()
            .expect("cannot run the compiler");
        let check = observed(
            &Command::new(&compiler)
                .arg("check")
                .arg(&main)
                .output()
                .expect("cannot run the compiler"),
        );
        let result = if build.status.success() {
            if check != (String::new(), String::new(), 0) {
                failures.push(format!("{}: builds but check reports {:?}", name, check));
            }
            observed(&Command::new(&binary).output().expect("cannot run program"))
        } else {
            let built = observed(&build);
            if built != check {
                failures.push(format!(
                    "{}: check and build disagree:\n  check {:?}\n  build {:?}",
                    name, check, built
                ));
            }
            built
        };
        let (stdout, stderr, status) = result;
        if blessing {
            write_or_remove(&case.join("expected.stdout"), &stdout, "");
            write_or_remove(&case.join("expected.stderr"), &stderr, "");
            write_or_remove(
                &case.join("expected.status"),
                &format!("{}\n", status),
                "0\n",
            );
            continue;
        }
        let expected = (
            read_or(&case.join("expected.stdout"), ""),
            read_or(&case.join("expected.stderr"), ""),
            read_or(&case.join("expected.status"), "0")
                .trim()
                .parse::<i32>()
                .unwrap(),
        );
        if (stdout.clone(), stderr.clone(), status) != expected {
            failures.push(format!(
                "{}:\n  expected {:?}\n  got      {:?}",
                name,
                expected,
                (stdout, stderr, status)
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} include case(s) failed (rerun with OVO_BLESS=1 after reviewing an intended change):\n{}",
        failures.len(),
        failures.join("\n")
    );
}
