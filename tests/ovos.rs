//! ovos, the package manager: built with the current compiler and run on
//! packages created in temporary directories (new, build, run, check,
//! expand, clean; path and git dependencies, the lock file and update;
//! manifest and resolution errors). Skipped when clang-18 is unavailable;
//! the git scenario also needs git.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CURRENT: &str = "v3";

/// ovos built once (tests run in parallel) and its scratch directory.
fn setup() -> Option<(PathBuf, PathBuf)> {
    static BUILT: std::sync::OnceLock<Option<(PathBuf, PathBuf)>> = std::sync::OnceLock::new();
    BUILT.get_or_init(build_ovos).clone()
}

fn build_ovos() -> Option<(PathBuf, PathBuf)> {
    let clang = common::clang()?;
    let dir = common::work_dir("ovos");
    let ovoc = common::native_compiler(&clang, CURRENT);
    let root = std::env::current_dir().unwrap();
    let toolchain = dir.join("toolchain");
    fs::create_dir_all(&toolchain).unwrap();
    fs::write(
        toolchain.join("toolchain.ovo"),
        format!(
            "(export\n    (fn ovoc () string (\"{}\"))\n    (fn runtime () string (\"{}\"))\n    (fn std () string (\"{}\")))\n",
            ovoc.display(),
            root.join(common::runtime(CURRENT)).display(),
            root.join(format!("compilers/{}/std", CURRENT)).display()
        ),
    )
    .unwrap();
    let ovos = dir.join("ovos");
    let status = Command::new(&ovoc)
        .args(["build", "ovos/src/main.ovo", "-o"])
        .arg(&ovos)
        .arg("--pkg")
        .arg(format!("toolchain={}", toolchain.display()))
        .args(["--runtime", &common::runtime(CURRENT), "--cc", &clang])
        .status()
        .expect("cannot run ovoc");
    assert!(status.success(), "building ovos failed");
    Some((ovos, dir))
}

fn ovos(ovos: &Path, dir: &Path, args: &[&str]) -> Output {
    Command::new(ovos)
        .args(args)
        .current_dir(dir)
        .output()
        .expect("cannot run ovos")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).to_string()
}

fn fresh(base: &Path, name: &str) -> PathBuf {
    let dir = base.join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(dir)
        .status()
        .expect("cannot run git");
    assert!(status.success(), "git {:?} failed", args);
}

#[test]
fn package_lifecycle() {
    let Some((tool, base)) = setup() else {
        eprintln!("skipping: clang-18 not found");
        return;
    };
    let ws = fresh(&base, "lifecycle");
    let created = ovos(&tool, &ws, &["new", "hello"]);
    assert!(created.status.success(), "{}", text(&created.stderr));
    let pkg = ws.join("hello");
    assert_eq!(
        fs::read_to_string(pkg.join("ovos.ovo")).unwrap(),
        "(package (name \"hello\") (version \"0.1.0\") (main \"src/main.ovo\"))\n(dependencies)\n"
    );
    let run = ovos(&tool, &pkg, &["run"]);
    assert_eq!(text(&run.stdout), "hello from hello\n");
    assert!(text(&run.stderr).contains("Compiling hello v0.1.0"));
    assert!(pkg.join("target/hello").exists());
    assert!(ovos(&tool, &pkg, &["check"]).status.success());
    let expanded = ovos(&tool, &pkg, &["expand"]);
    assert_eq!(
        text(&expanded.stdout),
        ";; module src/main.ovo (root)\n\n(fn main () Unit ((println \"hello from hello\")))\n"
    );
    assert!(ovos(&tool, &pkg, &["clean"]).status.success());
    assert!(!pkg.join("target").exists());
    let again = ovos(&tool, &ws, &["new", "hello"]);
    assert_eq!(again.status.code(), Some(1));
    assert!(text(&again.stderr).contains("hello/ovos.ovo already exists"));
}

#[test]
fn path_dependencies_and_arguments() {
    let Some((tool, base)) = setup() else {
        return;
    };
    let ws = fresh(&base, "paths");
    write(
        &ws.join("util/ovos.ovo"),
        "(package (name \"util\") (version \"0.1.0\"))\n",
    );
    write(
        &ws.join("util/src/text.ovo"),
        "(export (fn shout ((param s string)) string ((+ s \"!\"))))\n",
    );
    write(
        &ws.join("lib/ovos.ovo"),
        "(package (name \"lib\") (version \"0.2.0\"))\n(dependencies (util (path \"../util\")))\n",
    );
    write(
        &ws.join("lib/src/greet.ovo"),
        "(import \"@util/text.ovo\" t)\n(export (fn greet ((param n string)) string ((t.shout (+ \"hi \" n)))))\n",
    );
    write(
        &ws.join("app/ovos.ovo"),
        "(package (name \"app\") (version \"0.1.0\") (main \"src/main.ovo\"))\n(dependencies (lib (path \"../lib\")))\n",
    );
    write(
        &ws.join("app/src/main.ovo"),
        "(import \"@lib/greet.ovo\" g)\n(fn main ((param args (array string))) Unit (\n    (println \"{} {}\" (g.greet \"ovo\") args)\n    (exit (len args))\n))\n",
    );
    let app = ws.join("app");
    let run = ovos(&tool, &app, &["run", "--", "a", "b"]);
    assert_eq!(text(&run.stdout), "hi ovo! [\"a\", \"b\"]\n");
    assert_eq!(run.status.code(), Some(2), "run passes the exit status on");
    assert!(
        !app.join("ovos.lock").exists(),
        "no git dependencies, no lock"
    );

    // a library cannot be run
    let library = ovos(&tool, &ws.join("lib"), &["run"]);
    assert_eq!(library.status.code(), Some(1));
    assert!(text(&library.stderr).contains("package 'lib' is a library"));
}

#[test]
fn git_dependencies_are_locked() {
    let Some((tool, base)) = setup() else {
        return;
    };
    if Command::new("git").arg("--version").output().is_err() {
        eprintln!("skipping: git not found");
        return;
    }
    let ws = fresh(&base, "git");
    let repo = ws.join("remote");
    write(
        &repo.join("ovos.ovo"),
        "(package (name \"remote\") (version \"1.0.0\"))\n",
    );
    write(
        &repo.join("src/info.ovo"),
        "(export (fn version () string (\"v1\")))\n",
    );
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "v1"]);
    git(&repo, &["tag", "v1"]);
    let app = ws.join("app");
    write(
        &app.join("ovos.ovo"),
        &format!(
            "(package (name \"app\") (version \"0.1.0\") (main \"src/main.ovo\"))\n(dependencies (remote (git \"file://{}\")))\n",
            repo.display()
        ),
    );
    write(
        &app.join("src/main.ovo"),
        "(import \"@remote/info.ovo\" info)\n(fn main () Unit ((println \"{}\" (info.version))))\n",
    );
    let first = ovos(&tool, &app, &["run"]);
    assert_eq!(text(&first.stdout), "v1\n", "{}", text(&first.stderr));
    let lock = fs::read_to_string(app.join("ovos.lock")).unwrap();
    assert!(
        lock.contains("(package \"remote\" (git \"file://"),
        "{}",
        lock
    );

    // a new upstream commit does not change the build until `update`
    write(
        &repo.join("src/info.ovo"),
        "(export (fn version () string (\"v2\")))\n",
    );
    git(&repo, &["commit", "-qam", "v2"]);
    assert_eq!(text(&ovos(&tool, &app, &["run"]).stdout), "v1\n");
    assert!(ovos(&tool, &app, &["update"]).status.success());
    assert_eq!(text(&ovos(&tool, &app, &["run"]).stdout), "v2\n");
    assert_ne!(fs::read_to_string(app.join("ovos.lock")).unwrap(), lock);

    // a rev pins a tag
    write(
        &app.join("ovos.ovo"),
        &format!(
            "(package (name \"app\") (version \"0.1.0\") (main \"src/main.ovo\"))\n(dependencies (remote (git \"file://{}\" (rev \"v1\"))))\n",
            repo.display()
        ),
    );
    assert!(ovos(&tool, &app, &["update"]).status.success());
    assert_eq!(text(&ovos(&tool, &app, &["run"]).stdout), "v1\n");
}

#[test]
fn manifest_and_resolution_errors() {
    let Some((tool, base)) = setup() else {
        return;
    };
    let ws = fresh(&base, "errors");
    let missing = ovos(&tool, &ws, &["build"]);
    assert_eq!(missing.status.code(), Some(1));
    assert_eq!(text(&missing.stderr), "error: could not find ./ovos.ovo\n");

    let bad = fresh(&base, "errors-field");
    write(
        &bad.join("ovos.ovo"),
        "(package (name \"x\") (version \"1\")\n    (colour \"red\"))\n",
    );
    assert_eq!(
        text(&ovos(&tool, &bad, &["build"]).stderr),
        "error: ./ovos.ovo:2:5: error: unknown package field 'colour'\n"
    );

    let syntax = fresh(&base, "errors-syntax");
    write(&syntax.join("ovos.ovo"), "(package (name \"x\"\n");
    assert!(
        text(&ovos(&tool, &syntax, &["build"]).stderr)
            .contains("./ovos.ovo:1:10: error: unclosed '('")
    );

    let renamed = fresh(&base, "errors-name");
    write(
        &renamed.join("dep/ovos.ovo"),
        "(package (name \"other\") (version \"1\"))\n",
    );
    write(
        &renamed.join("app/ovos.ovo"),
        "(package (name \"app\") (version \"1\") (main \"m.ovo\"))\n(dependencies (dep (path \"../dep\")))\n",
    );
    assert!(
        text(&ovos(&tool, &renamed.join("app"), &["build"]).stderr)
            .contains("dependency 'dep' points at package 'other'")
    );

    // an import of a package the build does not have is a compile error
    let unknown = fresh(&base, "errors-import");
    write(
        &unknown.join("ovos.ovo"),
        "(package (name \"app\") (version \"1\") (main \"src/main.ovo\"))\n",
    );
    write(
        &unknown.join("src/main.ovo"),
        "(import \"@nowhere/x.ovo\" x)\n(fn main () Unit ())\n",
    );
    let output = ovos(&tool, &unknown, &["check"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        text(&output.stderr)
            .contains("unknown package '@nowhere' (known: std, app; pass --pkg nowhere=<dir>)"),
        "{}",
        text(&output.stderr)
    );
}

/// The compiler is an ovos package: `ovos build` in compilers/v3 produces a
/// compiler emitting exactly the IR the chain's compiler does.
#[test]
fn ovos_builds_the_compiler_package() {
    let Some((tool, base)) = setup() else {
        return;
    };
    let package = PathBuf::from(format!("compilers/{}", CURRENT));
    let built = ovos(&tool, &package, &["build"]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let ovoc = package.join("target/ovoc");
    let clang = common::clang().unwrap();
    let chain = common::native_compiler(&clang, CURRENT);
    let source = common::source(CURRENT);
    let from_package = base.join("compiler-from-package.ll");
    let from_chain = base.join("compiler-from-chain.ll");
    for (compiler, out) in [(&ovoc, &from_package), (&chain, &from_chain)] {
        let status = Command::new(compiler)
            .args(["build", &source, "-o"])
            .arg(out)
            .arg("--emit-llvm")
            .status()
            .expect("cannot run compiler");
        assert!(status.success());
    }
    assert!(
        fs::read(&from_package).unwrap() == fs::read(&from_chain).unwrap(),
        "the compiler built by ovos differs from the chain's"
    );
}

/// ovos builds itself, given its toolchain package with --pkg.
#[test]
fn ovos_builds_itself() {
    let Some((tool, base)) = setup() else {
        return;
    };
    let toolchain = base.join("toolchain");
    let built = ovos(
        &tool,
        Path::new("ovos"),
        &[
            "--pkg",
            &format!("toolchain={}", toolchain.display()),
            "build",
        ],
    );
    assert!(built.status.success(), "{}", text(&built.stderr));
    let usage = Command::new("ovos/target/ovos")
        .output()
        .expect("cannot run built ovos");
    assert!(text(&usage.stdout).starts_with("usage: ovos"));
}
