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
        "(export-package (fn bang ((param s string)) string ((+ s \"!\"))))\n(export (fn shout ((param s string)) string ((bang s))))\n",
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

/// `ovos fmt` normalizes indentation and spacing but keeps line breaks,
/// comments and multi-line strings; `--check` only lists files; unreadable
/// files are reported and left alone.
#[test]
fn fmt_formats_the_package() {
    let Some((tool, base)) = setup() else {
        return;
    };
    let ws = fresh(&base, "fmt");
    assert!(ovos(&tool, &ws, &["new", "pretty"]).status.success());
    let pkg = ws.join("pretty");
    write(
        &pkg.join("ovos.ovo"),
        "(package  (name \"pretty\") (version \"0.1.0\") (main \"src/main.ovo\"))\n(dependencies)\n",
    );
    let messy = "\n\n; header   \n(import \"util/twice.ovo\" u)\n(fn  main ()  Unit (\n  (let x 1)   ; trailing\n\t(if ( = x 1)\n            (println \"a  b\")\n     (println \"multi\n   line   \nstring\"   (u.twice x)))\n\n\n\n        ; inside\n  (println\"{}\"(+ x 1))\n          ))\n\n";
    let pretty = "; header\n(import \"util/twice.ovo\" u)\n(fn main () Unit (\n    (let x 1)   ; trailing\n    (if (= x 1)\n        (println \"a  b\")\n        (println \"multi\n   line   \nstring\" (u.twice x)))\n\n    ; inside\n    (println \"{}\" (+ x 1))\n))\n";
    write(&pkg.join("src/main.ovo"), messy);
    let twice = "(export (fn twice ((param n int)) int ((* n 2))))\n";
    write(&pkg.join("src/util/twice.ovo"), &format!("{}\n\n", twice));
    let before = ovos(&tool, &pkg, &["run"]);
    assert!(before.status.success(), "{}", text(&before.stderr));

    let check = ovos(&tool, &pkg, &["fmt", "--check"]);
    assert_eq!(check.status.code(), Some(1));
    assert_eq!(
        text(&check.stdout),
        "ovos.ovo\nsrc/main.ovo\nsrc/util/twice.ovo\n"
    );
    assert_eq!(fs::read_to_string(pkg.join("src/main.ovo")).unwrap(), messy);

    let formatted = ovos(&tool, &pkg, &["fmt"]);
    assert!(formatted.status.success(), "{}", text(&formatted.stderr));
    assert_eq!(fs::read_to_string(pkg.join("src/main.ovo")).unwrap(), pretty);
    assert_eq!(
        fs::read_to_string(pkg.join("src/util/twice.ovo")).unwrap(),
        twice
    );
    assert_eq!(
        fs::read_to_string(pkg.join("ovos.ovo")).unwrap(),
        "(package (name \"pretty\") (version \"0.1.0\") (main \"src/main.ovo\"))\n(dependencies)\n"
    );
    let again = ovos(&tool, &pkg, &["fmt", "--check"]);
    assert!(again.status.success(), "formatting is idempotent");
    assert_eq!(text(&again.stdout), "");
    let after = ovos(&tool, &pkg, &["run"]);
    assert_eq!(text(&after.stdout), text(&before.stdout));

    // named files; a file that does not read is reported and left alone
    let broken = "(fn main () Unit (\n  (println \"x\")\n";
    write(&ws.join("broken.ovo"), broken);
    write(&ws.join("loose.ovo"), "(fn  f () int (1))\n");
    let named = ovos(&tool, &ws, &["fmt", "broken.ovo", "loose.ovo"]);
    assert_eq!(named.status.code(), Some(1));
    assert_eq!(
        text(&named.stderr),
        "error: broken.ovo:1:18: unclosed '('\n"
    );
    assert_eq!(fs::read_to_string(ws.join("broken.ovo")).unwrap(), broken);
    assert_eq!(
        fs::read_to_string(ws.join("loose.ovo")).unwrap(),
        "(fn f () int (1))\n"
    );
    let outside = ovos(&tool, &ws, &["fmt"]);
    assert_eq!(outside.status.code(), Some(1));
    assert!(text(&outside.stderr).contains("could not find ovos.ovo"));
}

/// ovos's own sources are kept formatted.
#[test]
fn ovos_sources_are_formatted() {
    let Some((tool, _)) = setup() else {
        return;
    };
    let check = ovos(&tool, Path::new("ovos"), &["fmt", "--check"]);
    assert!(
        check.status.success(),
        "run `ovos fmt` in ovos/: {}{}",
        text(&check.stdout),
        text(&check.stderr)
    );
}

/// A package with C code: (native ...) compiles and links it into programs
/// that depend on the package, and `ovos bindgen` writes its decls from the
/// header; the app also links libm directly.
#[test]
fn native_code_and_bindgen() {
    let Some((tool, base)) = setup() else {
        return;
    };
    let ws = fresh(&base, "native");
    let lib = ws.join("cmath");
    write(
        &lib.join("ovos.ovo"),
        "(package (name \"cmath\") (version \"0.1.0\"))\n(native (sources \"c/cmath.c\") (include \"c\"))\n",
    );
    write(
        &lib.join("c/cmath.h"),
        "#include <stdint.h>\n#include <stddef.h>\nint64_t gcd(int64_t a, int64_t b);\nsize_t count_vowels(const char *text);\nconst char *cmath_version(void);\nvoid scratch(char *buffer);\ntypedef struct acc acc;\nacc *acc_new(void);\nvoid acc_add(acc *a, int64_t n);\nint64_t acc_total(const acc *a);\n",
    );
    write(
        &lib.join("c/cmath.c"),
        "#include \"cmath.h\"\n#include \"ovort.h\"\nint64_t gcd(int64_t a, int64_t b) { while (b) { int64_t t = a % b; a = b; b = t; } return a; }\nsize_t count_vowels(const char *t) { size_t n = 0; for (; *t; t++) n += *t == 'a' || *t == 'e' || *t == 'i' || *t == 'o' || *t == 'u'; return n; }\nconst char *cmath_version(void) { return \"1.0\"; }\nvoid scratch(char *b) { b[0] = 0; }\n#include <stdlib.h>\nstruct acc { int64_t total; };\nacc *acc_new(void) { acc *a = calloc(1, sizeof *a); return a; }\nvoid acc_add(acc *a, int64_t n) { a->total += n; }\nint64_t acc_total(const acc *a) { return a->total; }\n",
    );
    let generated = ovos(&tool, &lib, &["bindgen", "c/cmath.h", "-o", "src/cmath.ovo"]);
    assert!(generated.status.success(), "{}", text(&generated.stderr));
    let bindings = fs::read_to_string(lib.join("src/cmath.ovo")).unwrap();
    assert!(
        bindings.contains("(decl gcd ((param a c-int64) (param b c-int64)) c-int64)"),
        "{}",
        bindings
    );
    assert!(bindings.contains("(decl count-vowels ((param text c-string)) c-size)"));
    assert!(bindings.contains("(decl cmath-version () c-string)"));
    assert!(bindings.contains("; skipped scratch: parameter 1 has type 'char *'"));
    // a pointer to a struct the header only names becomes an opaque type
    assert!(bindings.contains("(opaque acc)"), "{}", bindings);
    assert!(bindings.contains("(decl acc-add ((param a acc) (param n c-int64)) Unit)"));
    assert!(!bindings.contains("uint64_t"), "only the header's own functions");

    let app = ws.join("app");
    write(
        &app.join("ovos.ovo"),
        "(package (name \"app\") (version \"0.1.0\") (main \"src/main.ovo\"))\n(dependencies (cmath (path \"../cmath\")))\n(native (libs \"m\"))\n",
    );
    write(
        &app.join("src/main.ovo"),
        "(import \"@cmath/cmath.ovo\" c)\n(decl cbrt ((param x c-double)) c-double)\n(fn main () Unit (\n    (println \"{} {} {} {}\" (c.gcd 84 36) (c.count-vowels \"education\") (c.cmath-version) (cbrt 64.0))\n    (let a (c.acc-new))\n    (c.acc-add a 40)\n    (c.acc-add a 2)\n    (println \"{} {}\" (c.acc-total a) a)\n))\n",
    );
    let run = ovos(&tool, &app, &["run"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), "12 5 1.0 4\n42 <acc>\n");

    // manifest errors
    write(
        &app.join("ovos.ovo"),
        "(package (name \"app\") (version \"0.1.0\") (main \"src/main.ovo\"))\n(native (sources \"missing.c\"))\n",
    );
    let missing = ovos(&tool, &app, &["build"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(
        text(&missing.stderr).contains("ovos.ovo:2:18: error: native source 'missing.c' not found"),
        "{}",
        text(&missing.stderr)
    );
    write(
        &app.join("ovos.ovo"),
        "(package (name \"app\") (version \"0.1.0\") (main \"src/main.ovo\"))\n(native (flags \"-O3\"))\n",
    );
    let unknown = ovos(&tool, &app, &["build"]);
    assert!(text(&unknown.stderr).contains("native entries are (sources"));
}
