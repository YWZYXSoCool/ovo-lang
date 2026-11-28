//! End-to-end cases: every `tests/cases/<name>.ovo` is run through the `ovo`
//! command line and its stdout, stderr and exit status are compared with
//! `<name>.stdout`, `<name>.stderr` and `<name>.status`. Arguments come from
//! `<name>.args`, one per line.
//!
//! A missing `.stderr` means empty stderr and a missing `.status` means 0.
//! Run with `OVO_BLESS=1` to (re)write the expectation files from the
//! reference interpreter after an intended behavior change.
//!
//! The same cases will check compiled programs once the LLVM backend exists.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Observed {
    stdout: String,
    stderr: String,
    status: i32,
}

fn case_paths() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir("tests/cases")
        .expect("tests/cases directory")
        .map(|entry| entry.expect("case entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "ovo"))
        .collect();
    paths.sort();
    paths
}

fn sibling(path: &Path, extension: &str) -> PathBuf {
    path.with_extension(extension)
}

fn read_optional(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn run_case(path: &Path) -> Observed {
    let args: Vec<String> = read_optional(&sibling(path, "args"))
        .map(|text| text.lines().map(str::to_string).collect())
        .unwrap_or_default();
    let output = Command::new(env!("CARGO_BIN_EXE_ovo"))
        .arg("run")
        .arg(path)
        .args(&args)
        .output()
        .expect("cannot run ovo");
    Observed {
        stdout: String::from_utf8(output.stdout).expect("stdout is utf-8"),
        stderr: String::from_utf8(output.stderr).expect("stderr is utf-8"),
        status: output.status.code().expect("ovo exited by signal"),
    }
}

fn write_or_remove(path: &Path, content: Option<String>) {
    match content {
        Some(text) => fs::write(path, text).expect("cannot write expectation"),
        None => {
            let _ = fs::remove_file(path);
        }
    }
}

fn bless(path: &Path, observed: &Observed) {
    fs::write(sibling(path, "stdout"), &observed.stdout).expect("cannot write stdout");
    write_or_remove(
        &sibling(path, "stderr"),
        (!observed.stderr.is_empty()).then(|| observed.stderr.clone()),
    );
    write_or_remove(
        &sibling(path, "status"),
        (observed.status != 0).then(|| format!("{}\n", observed.status)),
    );
}

#[test]
fn cases_match_their_expectations() {
    let blessing = std::env::var_os("OVO_BLESS").is_some();
    let paths = case_paths();
    assert!(!paths.is_empty(), "no cases found");
    let mut failures = Vec::new();
    for path in &paths {
        let observed = run_case(path);
        if blessing {
            bless(path, &observed);
            continue;
        }
        let expected_stdout = read_optional(&sibling(path, "stdout"))
            .unwrap_or_else(|| panic!("{} has no .stdout file", path.display()));
        let expected_stderr = read_optional(&sibling(path, "stderr")).unwrap_or_default();
        let expected_status: i32 = read_optional(&sibling(path, "status"))
            .map(|text| text.trim().parse().expect("status is an integer"))
            .unwrap_or(0);
        let mut problems = Vec::new();
        if observed.stdout != expected_stdout {
            problems.push(format!(
                "stdout: expected {:?}, got {:?}",
                expected_stdout, observed.stdout
            ));
        }
        if observed.stderr != expected_stderr {
            problems.push(format!(
                "stderr: expected {:?}, got {:?}",
                expected_stderr, observed.stderr
            ));
        }
        if observed.status != expected_status {
            problems.push(format!(
                "status: expected {}, got {}",
                expected_status, observed.status
            ));
        }
        if !problems.is_empty() {
            failures.push(format!("{}:\n  {}", path.display(), problems.join("\n  ")));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} cases failed (rerun with OVO_BLESS=1 if the change is intended):\n{}",
        failures.len(),
        paths.len(),
        failures.join("\n")
    );
}
