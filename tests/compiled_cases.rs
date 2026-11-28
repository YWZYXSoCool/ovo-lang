//! Execution differential test for the LLVM backend: every case in
//! `tests/cases/` is compiled by `compilers/v0/compiler.ovo build --emit-llvm` (run by the reference
//! interpreter), linked with the C runtime by clang, run, and compared with
//! the same expectation files `tests/cases.rs` checks the interpreter
//! against. Programs with compile errors must report them exactly like
//! `ovo run`.
//!
//! `build` exits with status 2 for features the backend does not support
//! yet; those cases are listed as skipped rather than failed. Skipped
//! entirely when clang-18 is unavailable (set OVO_CLANG to use another).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const RUNTIME_SOURCES: &[&str] = &[
    "compilers/v0/runtime/ovort.c",
    "compilers/v0/runtime/ovo_float.c",
    "compilers/v0/runtime/ovo_string.c",
    "compilers/v0/runtime/ovo_unicode_data.c",
];

fn clang() -> Option<String> {
    let clang = std::env::var("OVO_CLANG").unwrap_or_else(|_| "clang-18".to_string());
    Command::new(&clang).arg("--version").output().ok()?;
    Some(clang)
}

fn work_dir() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("compiled_cases");
    fs::create_dir_all(&dir).expect("cannot create work directory");
    dir
}

fn build_runtime(clang: &str, dir: &Path) -> Vec<PathBuf> {
    RUNTIME_SOURCES
        .iter()
        .map(|source| {
            let object = dir.join(Path::new(source).with_extension("o").file_name().unwrap());
            let status = Command::new(clang)
                .args([
                    "-std=c11",
                    "-O2",
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                    "-Icompilers/v0/runtime",
                    "-c",
                ])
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

fn run_case(clang: &str, runtime: &[PathBuf], dir: &Path, path: &Path) -> Outcome {
    let name = path.file_stem().unwrap().to_string_lossy().to_string();
    let ir = dir.join(format!("{}.ll", name));
    let build = Command::new(env!("CARGO_BIN_EXE_ovo"))
        .args(["run", "compilers/v0/compiler.ovo", "build"])
        .arg(path)
        .arg("-o")
        .arg(&ir)
        .arg("--emit-llvm")
        .output()
        .expect("cannot run compiler.ovo");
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
    let Some(clang) = clang() else {
        eprintln!("skipping: clang-18 not found");
        return;
    };
    let dir = work_dir();
    let runtime = build_runtime(&clang, &dir);
    let mut paths: Vec<PathBuf> = fs::read_dir("tests/cases")
        .expect("tests/cases directory")
        .map(|entry| entry.expect("case entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "ovo"))
        .collect();
    paths.sort();
    let filter = std::env::var("OVO_CASE").ok();
    if let Some(filter) = &filter {
        paths.retain(|path| path.to_string_lossy().contains(filter.as_str()));
    }
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    let outcomes: Vec<(PathBuf, Outcome)> = std::thread::scope(|scope| {
        let chunks: Vec<&[PathBuf]> = paths.chunks(paths.len().div_ceil(workers).max(1)).collect();
        let handles: Vec<_> = chunks
            .into_iter()
            .map(|chunk| {
                let (clang, runtime, dir) = (&clang, &runtime, &dir);
                scope.spawn(move || {
                    chunk
                        .iter()
                        .map(|path| (path.clone(), run_case(clang, runtime, dir, path)))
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
    let mut failed = Vec::new();
    for (path, outcome) in outcomes {
        match outcome {
            Outcome::Pass => passed += 1,
            Outcome::Skip(reason) => skipped.push(format!("{}: {}", path.display(), reason)),
            Outcome::Fail(reason) => failed.push(format!("{}:\n  {}", path.display(), reason)),
        }
    }
    eprintln!(
        "compiled cases: {} passed, {} skipped, {} failed",
        passed,
        skipped.len(),
        failed.len()
    );
    for line in &skipped {
        eprintln!("  skipped {}", line);
    }
    assert!(
        failed.is_empty(),
        "{} compiled cases failed:\n{}",
        failed.len(),
        failed.join("\n")
    );
}
