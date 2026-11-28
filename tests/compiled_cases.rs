//! Execution differential test for the LLVM backend: every case in
//! `tests/cases/` is compiled by each version's native compiler (`build
//! --emit-llvm`; the seed -> v0 -> v1 chain is built by tests/common),
//! linked with that version's C runtime by clang, run, and compared with the
//! same expectation files `tests/cases.rs` checks the interpreter against.
//! Programs with compile errors must report them exactly like `ovo run`.
//!
//! `build` exits with status 2 for features the backend does not support
//! yet; those cases are listed as skipped rather than failed. Skipped
//! entirely when clang-18 is unavailable (set OVO_CLANG to use another).

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn read_optional(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

enum Outcome {
    Pass,
    Skip(String),
    Fail(String),
}

fn compare(path: &Path, stdout: &str, stderr: &str, status: i32) -> Outcome {
    let expected_stdout = read_optional(&path.with_extension("stdout")).unwrap_or_default();
    let expected_stderr = read_optional(&path.with_extension("stderr")).unwrap_or_default();
    let expected_status: i32 = read_optional(&path.with_extension("status"))
        .map(|text| text.trim().parse().unwrap())
        .unwrap_or(0);
    let mut problems = Vec::new();
    if stdout != expected_stdout {
        problems.push(format!(
            "stdout: expected {:?}, got {:?}",
            expected_stdout, stdout
        ));
    }
    if stderr != expected_stderr {
        problems.push(format!(
            "stderr: expected {:?}, got {:?}",
            expected_stderr, stderr
        ));
    }
    if status != expected_status {
        problems.push(format!(
            "status: expected {}, got {}",
            expected_status, status
        ));
    }
    if problems.is_empty() {
        Outcome::Pass
    } else {
        Outcome::Fail(problems.join("\n  "))
    }
}

fn run_case(clang: &str, compiler: &Path, runtime: &[PathBuf], dir: &Path, path: &Path) -> Outcome {
    let name = path.file_stem().unwrap().to_string_lossy().to_string();
    let ir = dir.join(format!("{}.ll", name));
    let build = Command::new(compiler)
        .arg("build")
        .arg(path)
        .arg("-o")
        .arg(&ir)
        .arg("--emit-llvm")
        .output()
        .expect("cannot run the compiler");
    let build_stdout = String::from_utf8_lossy(&build.stdout).to_string();
    let build_stderr = String::from_utf8_lossy(&build.stderr).to_string();
    match build.status.code() {
        Some(0) => {}
        Some(1) => return compare(path, &build_stdout, &build_stderr, 1),
        Some(2) => return Outcome::Skip(build_stderr.trim().to_string()),
        other => {
            return Outcome::Fail(format!("build exited with {:?}: {}", other, build_stderr));
        }
    }
    let binary = dir.join(&name);
    let link = Command::new(clang)
        .arg("-O2")
        .arg(&ir)
        .args(runtime)
        .args(["-lgc", "-lm", "-lpthread", "-o"])
        .arg(&binary)
        .output()
        .expect("cannot run clang");
    if !link.status.success() {
        return Outcome::Fail(format!(
            "clang rejected {}:\n{}",
            ir.display(),
            String::from_utf8_lossy(&link.stderr)
        ));
    }
    let args: Vec<String> = read_optional(&path.with_extension("args"))
        .map(|text| text.lines().map(str::to_string).collect())
        .unwrap_or_default();
    let run = Command::new(&binary)
        .args(&args)
        .output()
        .expect("cannot run compiled program");
    let status = match run.status.code() {
        Some(code) => code,
        None => return Outcome::Fail("compiled program was killed by a signal".to_string()),
    };
    compare(
        path,
        &String::from_utf8_lossy(&run.stdout),
        &String::from_utf8_lossy(&run.stderr),
        status,
    )
}

#[test]
fn compiled_cases_match_the_interpreter() {
    let Some(clang) = common::clang() else {
        eprintln!("skipping: clang-18 not found");
        return;
    };
    let compilers = common::native_compilers(&clang);
    let mut paths: Vec<PathBuf> = fs::read_dir("tests/cases")
        .expect("tests/cases directory")
        .map(|entry| entry.expect("case entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "ovo"))
        .collect();
    paths.sort();
    if let Ok(filter) = std::env::var("OVO_CASE") {
        paths.retain(|path| path.to_string_lossy().contains(filter.as_str()));
    }
    let mut failed = Vec::new();
    for (version, compiler) in common::version_names().into_iter().zip(compilers) {
        let dir = common::work_dir(version);
        let runtime = common::runtime_objects(&clang, version, &dir);
        let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
        let outcomes: Vec<(PathBuf, Outcome)> = std::thread::scope(|scope| {
            let chunks: Vec<&[PathBuf]> =
                paths.chunks(paths.len().div_ceil(workers).max(1)).collect();
            let handles: Vec<_> = chunks
                .into_iter()
                .map(|chunk| {
                    let (clang, runtime, dir) = (&clang, &runtime, &dir);
                    scope.spawn(move || {
                        chunk
                            .iter()
                            .map(|path| {
                                (path.clone(), run_case(clang, compiler, runtime, dir, path))
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|handle| handle.join().unwrap())
                .collect()
        });
        let mut passed = 0;
        let mut skipped = Vec::new();
        for (path, outcome) in outcomes {
            match outcome {
                Outcome::Pass => passed += 1,
                Outcome::Skip(reason) => skipped.push(format!("{}: {}", path.display(), reason)),
                Outcome::Fail(reason) => {
                    failed.push(format!("[{}] {}:\n  {}", version, path.display(), reason))
                }
            }
        }
        eprintln!(
            "compiled cases ({}): {} passed, {} skipped",
            version,
            passed,
            skipped.len()
        );
        for line in &skipped {
            eprintln!("  skipped {}", line);
        }
    }
    assert!(
        failed.is_empty(),
        "{} compiled cases failed:\n{}",
        failed.len(),
        failed.join("\n")
    );
}
