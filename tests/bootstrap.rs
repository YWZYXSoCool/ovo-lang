//! The bootstrap chain: seed -> v0 -> v1 -> v2 -> ...
//!
//! The seed is the Rust interpreter (`ovo run`). Each version is built by
//! the previous link of the chain (v0 by the seed); retired versions come
//! from their git tags (see tests/common). Every link must build (the chain
//! is cached between runs, see tests/common). For every active version this
//! also checks that:
//!
//! - the native compiler emits byte-identical LLVM IR for its own source as
//!   the previous link did (the self-hosting fixed point);
//! - the native compiler builds and links a working program on its own.
//!
//! Retired versions were checked the same way while they were active; their
//! sources no longer change.
//!
//! Skipped when clang-18 is unavailable (set OVO_CLANG to use another
//! clang).

mod common;

use common::{CHAIN, Home};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[test]
fn every_version_reaches_a_fixed_point() {
    let Some(clang) = common::clang() else {
        eprintln!("skipping: clang-18 not found");
        return;
    };
    let dir = common::work_dir("fixed-points");
    let natives = common::native_compilers(&clang);
    let mut builder: Option<PathBuf> = None;
    for ((version, home), native) in CHAIN.iter().zip(natives) {
        let version = *version;
        if *home == Home::Tag {
            builder = Some(native.clone());
            continue;
        }
        let by_builder = dir.join(format!("{}-by-builder.ll", version));
        let by_itself = dir.join(format!("{}-by-itself.ll", version));
        common::build_with(builder.as_deref(), version, &by_builder, &["--emit-llvm"]);
        common::build_with(Some(native), version, &by_itself, &["--emit-llvm"]);
        let first = fs::read(&by_builder).unwrap();
        let second = fs::read(&by_itself).unwrap();
        assert!(
            first == second,
            "{}: IR from its builder and from itself differ ({} vs {} bytes); compare {} and {}",
            version,
            first.len(),
            second.len(),
            by_builder.display(),
            by_itself.display()
        );

        let hello = dir.join(format!("hello-{}", version));
        let runtime = common::runtime(version);
        let status = Command::new(native)
            .args(["build", "examples/hello.ovo", "-o"])
            .arg(&hello)
            .args(["--runtime", &runtime, "--cc", &clang])
            .status()
            .expect("cannot run compiler");
        assert!(status.success(), "{}: cannot build hello", version);
        let output = Command::new(&hello).output().expect("cannot run hello");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "hello ovo-lang",
            "{}: hello built by the native compiler misbehaves",
            version
        );
        builder = Some(native.clone());
    }
}

/// Retired versions live only in their tags: the tag must exist and the
/// version must be gone from the working tree.
#[test]
fn retired_versions_are_tagged() {
    for (version, home) in CHAIN {
        if *home != Home::Tag {
            continue;
        }
        let tag = Command::new("git")
            .args(["rev-parse", "--verify", "--quiet"])
            .arg(format!("refs/tags/{}^{{commit}}", version))
            .output();
        let Ok(tag) = tag else {
            eprintln!("skipping: no git");
            return;
        };
        assert!(
            tag.status.success(),
            "retired version {} has no git tag",
            version
        );
        assert!(
            !PathBuf::from(format!("compilers/{}", version)).exists(),
            "retired version {} is still in compilers/; delete it or mark it Home::Tree",
            version
        );
    }
}
