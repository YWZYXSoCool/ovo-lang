//! `compilers/<version>/runtime/tests/prototype/sample.ll` is hand-written
//! LLVM IR (checked for every version's runtime) standing in
//! for what the backend will emit for `sample.ovo`: value layouts, checked
//! arithmetic, the shadow call stack, display and print. Linked with the C
//! runtime it must behave exactly like `ovo run sample.ovo`, including the
//! runtime error and its call trace. Skipped when clang-18 is unavailable
//! (set OVO_CLANG to use another clang).

use std::process::Command;

mod common;

#[test]
fn prototype_matches_the_interpreter() {
    let Some(clang) = common::clang() else {
        eprintln!("skipping: clang-18 not found");
        return;
    };
    for version in common::active_versions() {
        check_runtime(&clang, version);
    }
}

fn check_runtime(clang: &str, version: &str) {
    let runtime = common::runtime(version);
    let dir = format!("{}/tests/prototype", runtime);
    let binary = common::work_dir(version).join("ovo_prototype_sample");
    let status = Command::new(clang)
        .args(["-O2", "-std=c11", "-Wall", "-Wextra", "-Werror"])
        .arg(format!("-I{}", runtime))
        .arg(format!("{}/sample.ll", dir))
        .args(common::runtime_sources(version))
        .args(["-lgc", "-lm", "-lpthread", "-o"])
        .arg(&binary)
        .status()
        .expect("cannot run clang");
    assert!(status.success(), "clang failed");

    // The program embeds the path "sample.ovo", so run both from its folder.
    let compiled = Command::new(&binary)
        .current_dir(&dir)
        .output()
        .expect("cannot run compiled sample");
    let interpreted = Command::new(env!("CARGO_BIN_EXE_ovo"))
        .args(["run", "sample.ovo"])
        .current_dir(&dir)
        .output()
        .expect("cannot run ovo");
    assert_eq!(
        String::from_utf8_lossy(&compiled.stdout),
        String::from_utf8_lossy(&interpreted.stdout)
    );
    assert_eq!(
        String::from_utf8_lossy(&compiled.stderr),
        String::from_utf8_lossy(&interpreted.stderr)
    );
    assert_eq!(compiled.status.code(), interpreted.status.code());
    assert_eq!(
        compiled.status.code(),
        Some(1),
        "sample ends in a runtime error"
    );
}
