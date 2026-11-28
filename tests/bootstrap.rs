//! The bootstrap chain: seed -> v0 -> v1 -> ...
//!
//! The seed is the Rust interpreter (`ovo run`). Each version lives in
//! `compilers/<version>/` with its own `compiler.ovo` and C runtime, and is
//! built by the previous link of the chain (v0 by the seed). For every
//! version this checks that:
//!
//! - the previous link builds it into a native compiler;
//! - the native compiler emits byte-identical LLVM IR for its own source as
//!   the previous link did (the self-hosting fixed point);
//! - the native compiler builds and links a working program on its own.
//!
//! Frozen versions must also match their git tag (`git diff <tag> --
//! compilers/<version>` is empty). Skipped when clang-18 is unavailable (set
//! OVO_CLANG to use another clang).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Every version in chain order; `frozen` ones may no longer change.
const VERSIONS: &[(&str, bool)] = &[("v0", true)];

fn clang() -> Option<String> {
    let clang = std::env::var("OVO_CLANG").unwrap_or_else(|_| "clang-18".to_string());
    Command::new(&clang).arg("--version").output().ok()?;
    Some(clang)
}

/// A compiler in the chain: the seed running a source file, or a binary.
enum Compiler {
    Seed(String),
    Native(PathBuf),
}

impl Compiler {
    fn command(&self) -> Command {
        match self {
            Compiler::Seed(source) => {
                let mut command = Command::new(env!("CARGO_BIN_EXE_ovo"));
                command.args(["run", source]);
                command
            }
            Compiler::Native(binary) => Command::new(binary),
        }
    }

    fn build(&self, input: &str, output: &Path, extra: &[&str]) {
        let status = self
            .command()
            .args(["build", input, "-o"])
            .arg(output)
            .args(extra)
            .status()
            .expect("cannot run compiler");
        assert!(
            status.success(),
            "building {} into {} failed",
            input,
            output.display()
        );
    }
}

#[test]
fn every_version_reaches_a_fixed_point() {
    let Some(clang) = clang() else {
        eprintln!("skipping: clang-18 not found");
        return;
    };
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bootstrap");
    fs::create_dir_all(&dir).expect("cannot create work directory");
    let mut previous: Option<Compiler> = None;
    for (version, _) in VERSIONS {
        let source = format!("compilers/{}/compiler.ovo", version);
        let runtime = format!("compilers/{}/runtime", version);
        let builder = previous.unwrap_or_else(|| Compiler::Seed(source.clone()));
        let native = dir.join(format!("ovoc-{}", version));
        let link_flags = ["--runtime", runtime.as_str(), "--cc", clang.as_str()];
        builder.build(&source, &native, &link_flags);

        let by_builder = dir.join(format!("{}-by-builder.ll", version));
        let by_itself = dir.join(format!("{}-by-itself.ll", version));
        builder.build(&source, &by_builder, &["--emit-llvm"]);
        let current = Compiler::Native(native);
        current.build(&source, &by_itself, &["--emit-llvm"]);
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
        current.build("examples/hello.ovo", &hello, &link_flags);
        let output = Command::new(&hello).output().expect("cannot run hello");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "hello ovo-lang",
            "{}: hello built by the native compiler misbehaves",
            version
        );
        previous = Some(current);
    }
}

#[test]
fn frozen_versions_match_their_tags() {
    for (version, frozen) in VERSIONS {
        if !frozen {
            continue;
        }
        let tag_exists = Command::new("git")
            .args(["rev-parse", "--verify", "--quiet"])
            .arg(format!("refs/tags/{}", version))
            .output()
            .is_ok_and(|output| output.status.success());
        if !tag_exists {
            eprintln!("skipping {}: no git tag (or no git)", version);
            continue;
        }
        let diff = Command::new("git")
            .args(["diff", "--stat", version, "--"])
            .arg(format!("compilers/{}", version))
            .output()
            .expect("cannot run git");
        let untracked = Command::new("git")
            .args(["ls-files", "--others", "--exclude-standard", "--"])
            .arg(format!("compilers/{}", version))
            .output()
            .expect("cannot run git");
        let changes = format!(
            "{}{}",
            String::from_utf8_lossy(&diff.stdout),
            String::from_utf8_lossy(&untracked.stdout)
        );
        assert!(
            changes.trim().is_empty(),
            "frozen compiler {} differs from tag {}; start a new version instead:\n{}",
            version,
            version,
            changes
        );
    }
}
