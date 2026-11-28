//! `compilers/v0/runtime/tests/prototype/sample.ll` is hand-written LLVM IR standing in
//! for what the backend will emit for `sample.ovo`: value layouts, checked
//! arithmetic, the shadow call stack, display and print. Linked with the C
//! runtime it must behave exactly like `ovo run sample.ovo`, including the
//! runtime error and its call trace. Skipped when clang-18 is unavailable
//! (set OVO_CLANG to use another clang).

use std::path::PathBuf;
use std::process::Command;

const DIR: &str = "compilers/v0/runtime/tests/prototype";

fn clang() -> Option<String> {
    let clang = std::env::var("OVO_CLANG").unwrap_or_else(|_| "clang-18".to_string());
    let found = Command::new(&clang).arg("--version").output().is_ok();
    found.then_some(clang)
}

#[test]
fn prototype_matches_the_interpreter() {
    let Some(clang) = clang() else {
        eprintln!("skipping: clang-18 not found");
        return;
    };
    let binary = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("ovo_prototype_sample");
    let status = Command::new(&clang)
        .args([
            "-O2",
            "-std=c11",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-Icompilers/v0/runtime",
            "compilers/v0/runtime/tests/prototype/sample.ll",
            "compilers/v0/runtime/ovort.c",
            "compilers/v0/runtime/ovo_float.c",
            "compilers/v0/runtime/ovo_string.c",
            "compilers/v0/runtime/ovo_unicode_data.c",
            "-lgc",
            "-lm",
            "-lpthread",
            "-o",
        ])
        .arg(&binary)
        .status()
        .expect("cannot run clang");
    assert!(status.success(), "clang failed");

    // The program embeds the path "sample.ovo", so run both from its folder.
    let compiled = Command::new(&binary)
        .current_dir(DIR)
        .output()
        .expect("cannot run compiled sample");
    let interpreted = Command::new(env!("CARGO_BIN_EXE_ovo"))
        .args(["run", "sample.ovo"])
        .current_dir(DIR)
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
