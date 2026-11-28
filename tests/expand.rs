//! `ovoc expand` prints source the compiler reads back as the same program:
//! for every single-module case in tests/cases, expanding the expanded text
//! again gives the same text, and checking it gives the same verdict as
//! checking the original. Also: macros disappear from expanded output.
//! Skipped when clang-18 is unavailable.

mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

const CURRENT: &str = "v2";

fn run(ovoc: &Path, args: &[&str]) -> Output {
    Command::new(ovoc)
        .args(args)
        .output()
        .expect("cannot run ovoc")
}

/// The expanded text without the per-module header comments.
fn body(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| !line.starts_with(";; module"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn expanded_source_reads_back_unchanged() {
    let Some(clang) = common::clang() else {
        eprintln!("skipping: clang-18 not found");
        return;
    };
    let ovoc = common::native_compiler(&clang, CURRENT);
    let dir = common::work_dir("expand");
    let mut cases: Vec<_> = fs::read_dir("tests/cases")
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "ovo"))
        .collect();
    cases.sort();
    let mut checked = 0;
    for case in &cases {
        let first = run(&ovoc, &["expand", case.to_str().unwrap()]);
        if !first.status.success() {
            continue; // does not even parse
        }
        let copy = dir.join(case.file_name().unwrap());
        fs::write(&copy, body(&first)).unwrap();
        let second = run(&ovoc, &["expand", copy.to_str().unwrap()]);
        assert!(
            second.status.success(),
            "{}: expanded text does not parse",
            case.display()
        );
        assert_eq!(
            body(&first),
            body(&second),
            "{}: expand is not stable",
            case.display()
        );
        let original = run(&ovoc, &["check", case.to_str().unwrap()]).status.code();
        let reread = run(&ovoc, &["check", copy.to_str().unwrap()]).status.code();
        assert_eq!(
            original,
            reread,
            "{}: check verdict changed",
            case.display()
        );
        checked += 1;
    }
    assert!(checked > 100, "only {} cases expanded", checked);
}

#[test]
fn macro_calls_are_gone_after_expansion() {
    let Some(clang) = common::clang() else {
        return;
    };
    let ovoc = common::native_compiler(&clang, CURRENT);
    let output = run(&ovoc, &["expand", "tests/macros/basic/main.ovo"]);
    let text = String::from_utf8_lossy(&output.stdout).to_string();
    let root = text
        .split(";; module tests/macros/basic/macros.ovo")
        .next()
        .unwrap();
    assert!(root.contains("(fn answer () int (42))"), "{}", root);
    assert!(root.contains("(let tmp__1 x)"), "{}", root);
    for call in ["(m.swap! ", "(unless (", "(m.all-of", "(m.define-getter "] {
        assert!(
            !root.contains(call),
            "{} survived expansion:\n{}",
            call,
            root
        );
    }
}
