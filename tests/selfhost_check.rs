//! Differential tests: `check` in the self-hosted front ends must produce
//! exactly the diagnostics and exit status of the Rust front end. Every
//! source is checked by v0 (from its git tag) run by the reference
//! interpreter and, when clang is available, by each active version's native
//! compiler (built by tests/common).

mod common;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use ovo_lang::{DEFAULT_DEPTH_LIMIT, compile_source, error, run_source_with_io};

/// v0's single-file source (from its git tag), which the seed can run.
fn v0_source() -> Option<&'static str> {
    static SOURCE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    SOURCE
        .get_or_init(|| common::file_at("v0", "compilers/v0/compiler.ovo"))
        .as_deref()
}

static NEXT_FILE: AtomicUsize = AtomicUsize::new(0);

fn temp_path() -> PathBuf {
    let id = NEXT_FILE.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!(
        "ovo-selfhost-check-{}-{}.ovo",
        std::process::id(),
        id
    ))
}

/// What the Rust front end reports: (stderr, exit status).
fn reference(path: &str, source: &str) -> (String, i32) {
    match compile_source(source) {
        Ok(_) => (String::new(), 0),
        Err(error) => (error::render_compile_error(path, source, &error), 1),
    }
}

/// What `compiler.ovo check <path>` reports: (stderr, exit status).
fn selfhost(path: &str) -> (String, i32) {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let args = vec!["check".to_string(), path.to_string()];
    let compiler = v0_source().expect("v0 source");
    let status = match run_source_with_io(compiler, &mut out, &mut err, DEFAULT_DEPTH_LIMIT, &args)
    {
        Ok(status) => status,
        Err(failure) => panic!("compiler.ovo failed on {}: {:?}", path, failure),
    };
    assert!(
        out.is_empty(),
        "check wrote to stdout: {:?}",
        String::from_utf8_lossy(&out)
    );
    (
        String::from_utf8(err).expect("stderr was not utf-8"),
        status,
    )
}

/// Native compilers of every version (empty without clang).
fn natives() -> &'static [PathBuf] {
    static NONE: [PathBuf; 0] = [];
    match common::clang() {
        Some(clang) => {
            static ACTIVE: std::sync::OnceLock<Vec<PathBuf>> = std::sync::OnceLock::new();
            ACTIVE.get_or_init(|| {
                common::active_versions()
                    .into_iter()
                    .map(|version| common::native_compiler(&clang, version))
                    .collect()
            })
        }
        None => &NONE,
    }
}

/// What every self-hosted `check` reports for `path`, labeled.
fn all_selfhost(path: &str) -> Vec<(String, (String, i32))> {
    let mut results = Vec::new();
    if v0_source().is_some() {
        results.push(("v0 (interpreted)".to_string(), selfhost(path)));
    }
    for (version, compiler) in common::active_versions().into_iter().zip(natives()) {
        let output = std::process::Command::new(compiler)
            .args(["check", path])
            .output()
            .expect("cannot run native compiler");
        assert!(
            output.stdout.is_empty(),
            "{} check wrote to stdout",
            version
        );
        results.push((
            format!("{} (native)", version),
            (
                String::from_utf8_lossy(&output.stderr).to_string(),
                output.status.code().unwrap_or(-1),
            ),
        ));
    }
    results
}

fn assert_same(source: &str) {
    let path = temp_path();
    fs::write(&path, source).expect("cannot write temp file");
    let display = path.to_string_lossy().to_string();
    let expected = reference(&display, source);
    let results = all_selfhost(&display);
    let _ = fs::remove_file(&path);
    for (label, actual) in results {
        assert_eq!(
            actual, expected,
            "{}: diagnostics differ for source:\n{}",
            label, source
        );
    }
}

fn assert_all(sources: &[&str]) {
    for source in sources {
        assert_same(source);
    }
}

const MAIN: &str = "(fn main () Unit ())\n";

/// Wraps `body` as the body of `main`.
fn in_main(body: &str) -> String {
    format!("(fn main () Unit (\n    {}\n))\n", body)
}

#[test]
fn accepts_valid_programs() {
    let mut sources: Vec<String> = Vec::new();
    for entry in fs::read_dir("examples").expect("examples directory") {
        let path = entry.expect("example entry").path();
        sources.push(fs::read_to_string(path).expect("example source"));
    }
    sources.push(include_str!("../test.ovo").to_string());
    for source in &sources {
        assert_same(source);
    }
}

#[test]
fn checks_itself() {
    if let Some(source) = v0_source() {
        assert_same(source);
    }
}

#[test]
fn lexer_and_parser_errors() {
    assert_all(&[
        "",
        "(fn main () Unit ((println \"unterminated)))",
        "(fn main () Unit ((println \"bad \\q escape\")))",
        "(fn main () Unit ()",
        "(fn main () Unit ()))",
        "\n\n   )",
        "(fn main () Unit ())\r\n(\r\n",
        "\t(fn main () Unit ((let x\t)))",
    ]);
}

#[test]
fn top_level_errors() {
    assert_all(&[
        "x",
        "()",
        "(\"fn\")",
        "(let x 1)",
        "(fn main () Unit)",
        "(fn \"main\" () Unit ())",
        "(fn main x Unit ())",
        "(fn main (x) Unit ())",
        "(fn main ((param x)) Unit ())",
        "(fn main ((arg x int)) Unit ())",
        "(fn main ((param \"x\" int)) Unit ())",
        "(fn main ((param if int)) Unit ())",
        "(fn main () Unit x)",
        "(struct P)",
        "(struct P x)",
        "(struct P (x))",
        "(struct P ((field x)))",
        "(struct P ((member x int)))",
        "(struct P ((field 1x int)))",
        "(enum E)",
        "(enum E x)",
        "(enum E ())",
        "(enum E (x))",
        "(enum E ((case)))",
        "(enum E ((variant A)))",
        "(enum E ((case A) (case A)))",
        "(enum E ((case true)))",
        "(fn café () Unit ())",
        "(fn 变量 () Unit ())",
        "(fn a-b?! () Unit ()) (fn main () Unit ())",
        "(fn print () Unit ())",
        "(fn exit () Unit ())",
        "(fn <> () Unit ())",
        "(fn unit () Unit ())",
    ]);
}

#[test]
fn type_syntax_errors() {
    assert_all(&[
        "(fn f ((param x ())) Unit ()) (fn main () Unit ())",
        "(fn f ((param x (list int))) Unit ()) (fn main () Unit ())",
        "(fn f ((param x (array))) Unit ()) (fn main () Unit ())",
        "(fn f ((param x (array int int))) Unit ()) (fn main () Unit ())",
        "(fn f ((param x \"int\")) Unit ()) (fn main () Unit ())",
        "(fn f ((param x array)) Unit ()) (fn main () Unit ())",
        "(fn f ((param x Missing)) Unit ()) (fn main () Unit ())",
        "(fn f ((param x ((array int)))) Unit ()) (fn main () Unit ())",
    ]);
}

#[test]
fn number_literals() {
    let cases = [
        "0x7FFF_FFFF_FFFF_FFFF",
        "0x8000000000000000",
        "-0x8000000000000000",
        "-0x8000000000000001",
        "9223372036854775807",
        "9223372036854775808",
        "-9223372036854775808",
        "-9223372036854775809",
        "000000000000000000000000001",
        "99999999999999999999999999999999999999999",
        "0b1010",
        "0B12",
        "0o777",
        "0o8",
        "0xGG",
        "0x",
        "1_000",
        "1__000",
        "_1",
        "1_",
        "1.5",
        "1.",
        ".5",
        "-.5",
        "1e10",
        "1E-3",
        "1e",
        "1e+",
        "1.5e3_0",
        "1..2",
        "1.2.3",
        "+5",
        "-0",
        "1e400",
        "1x",
        "12abc",
    ];
    for case in cases {
        assert_same(&in_main(&format!("(println \"{{}}\" {})", case)));
        assert_same(&in_main(&format!(
            "(match 1 (case {} unit) (else unit))",
            case
        )));
    }
    assert_same(&in_main("(0xGG)"));
    assert_same(&in_main("(12 1 2)"));
    assert_same(&in_main("(true)"));
}

#[test]
fn expression_form_errors() {
    let bodies = [
        "(\"f\" 1)",
        "((f) 1)",
        "(let)",
        "(let x)",
        "(let 1 2)",
        "(let x int 1 2)",
        "(let x (bad) 1)",
        "(set x)",
        "(set \"x\" 1)",
        "(if true 1)",
        "(while true)",
        "(and true)",
        "(or)",
        "(not)",
        "(. x)",
        "(. x 1)",
        "(set-field x y)",
        "(at x)",
        "(set-at x 1)",
        "(push x)",
        "(len)",
        "(str 1 2)",
        "(print)",
        "(eprintln)",
        "(return 1 2)",
        "(fn f () Unit ())",
        "(struct S ())",
        "(enum E ())",
        "(case 1)",
        "(else 1)",
        "(param x int)",
        "(field x int)",
        "(abs)",
        "(min 1)",
        "(replace \"a\" \"b\")",
        "(exit)",
        "(match 1)",
        "(match 1 x)",
        "(match 1 ())",
        "(match 1 (\"case\" 1))",
        "(match 1 (else) (case 1))",
        "(match 1 (else) (else))",
        "(match 1 (case))",
        "(match 1 (default 1))",
        "(match 1 (case (x) 1))",
        "(match x (case A))",
        "(match x (case A y))",
        "(match x (case A (1)))",
        "(match x (case A (y y)))",
        "(match x (case A (if)))",
    ];
    for body in bodies {
        assert_same(&in_main(body));
    }
}

#[test]
fn definition_errors() {
    assert_all(&[
        "(fn f () Unit ()) (fn f () Unit ())",
        "(struct int ((field x int)))",
        "(struct S ((field x int))) (struct S ((field y int)))",
        "(fn S () Unit ()) (struct S ((field x int)))",
        "(enum Bool ((case A)))",
        "(enum E ((case A))) (enum E ((case B)))",
        "(fn E () Unit ()) (enum E ((case A)))",
        "(struct E ((field x int))) (enum E ((case A)))",
        "(struct S ((field x int))) (fn S () Unit ())",
        "(enum E ((case A))) (fn E () Unit ())",
        "(struct S ((field x int) (field x int)))",
        "(struct S ((field x Nope)))",
        "(struct S ((field s S))) (fn main () Unit ())",
        "(struct A ((field b (array B)))) (struct B ((field a A))) (fn main () Unit ())",
        "(struct A ((field e E))) (enum E ((case C A))) (fn main () Unit ())",
        "(enum E ((case A) (case B E))) (fn main () Unit ())",
        "(fn A () Unit ()) (enum E ((case A)))",
        "(struct A ((field x int))) (enum E ((case A)))",
        "(enum E ((case E)))",
        "(enum E ((case A))) (enum F ((case A)))",
        "(enum E ((case A Nope)))",
        "(fn f ((param x int) (param x int)) Unit ()) (fn main () Unit ())",
        "(fn f () Nope ()) (fn main () Unit ())",
        "(fn helper () Unit ())",
        "(fn main ((param x int)) Unit ())",
        "(fn main ((param x (array int))) Unit ())",
        "(fn main ((param a (array string)) (param b int)) Unit ())",
        "(fn main () int (1))",
        "(fn main ((param args (array string))) Unit ())",
        "(fn main ((param args (array String))) unit ())",
    ]);
}

#[test]
fn expression_type_errors() {
    let prelude = "(struct P ((field x int) (field y float)))\n\
                   (enum Shape ((case Circle int) (case Dot)))\n\
                   (fn two ((param a int) (param b string)) int (a))\n\
                   (fn nothing () Unit ())\n";
    let bodies = [
        "y",
        "(let x int \"s\")",
        "(let x (array) (array))",
        "(set y 1)",
        "(let x 1) (set x \"s\")",
        "(let x (return)) (set x 5)",
        "(if 1 2 3)",
        "(let v int (if true 1 \"s\"))",
        "(println \"{}\" (if true 1 \"s\"))",
        "(println \"{}\" (if true (return) 1))",
        "(println \"{}\" (if true 1 (return)))",
        "(while 1 unit)",
        "(while true (+ 1 \"a\"))",
        "(let x int (do))",
        "(let x int (do 1 \"s\"))",
        "(two 1)",
        "(two 1 2)",
        "(P 1)",
        "(P 1 2)",
        "(Circle)",
        "(Circle \"r\")",
        "(nope 1)",
        "(. 1 x)",
        "(. (P 1 2.0) z)",
        "(let p (P 1 2.0)) (set-field p z 1)",
        "(let p (P 1 2.0)) (set-field p x 1.0)",
        "(set-field 1 x 1)",
        "(array 1 \"a\")",
        "(let a (array string) (array 1))",
        "(array)",
        "(println \"{}\" (array (return) 1))",
        "(println \"{}\" (array (return)))",
        "(at 1 0)",
        "(at (array 1) \"0\")",
        "(set-at 1 0 0)",
        "(set-at (array 1) 0 \"x\")",
        "(push 1 1)",
        "(push (array 1) \"x\")",
        "(len 1)",
        "(len (return))",
        "(str (nope))",
        "(print 1)",
        "(println \"{}\" (nope))",
        "(eprint \"{}\" (nope))",
        "(and 1 true)",
        "(or true 1)",
        "(not 1)",
        "(return 1)",
        "(let x int (return))",
        "(nothing 1)",
    ];
    for body in bodies {
        assert_same(&format!("{}{}", prelude, in_main(body)));
    }
    assert_same("(fn f () int ()) (fn main () Unit ())");
    assert_same("(fn f () int (\"s\")) (fn main () Unit ())");
    assert_same("(fn f () int ((return \"s\"))) (fn main () Unit ())");
    assert_same("(fn f () int ((return))) (fn main () Unit ())");
    assert_same("(fn f () int ((return 1) \"s\")) (fn main () Unit ())");
}

#[test]
fn operator_errors() {
    let bodies = [
        "(+ 1)",
        "(+ 1 \"a\")",
        "(+ true false)",
        "(+ (return) (return))",
        "(+ (return) \"a\" 1)",
        "(* 1)",
        "(* \"a\" \"b\")",
        "(* 1 2.0)",
        "(-)",
        "(- \"a\")",
        "(- 1 2 3)",
        "(- \"a\" \"b\")",
        "(- 1 2.0)",
        "(- (return) \"a\")",
        "(/ 1)",
        "(% 1 2 3)",
        "(/ \"a\" \"b\")",
        "(% 1.0 2)",
        "(= 1)",
        "(= 1 \"a\")",
        "(<> 1 \"a\")",
        "(!= 1 2 3)",
        "(= (return) 1)",
        "(< 1)",
        "(< 1 \"a\")",
        "(<= true false)",
        "(> 1.0 2)",
        "(>= \"a\" \"b\")",
        "(< (return) \"a\")",
        "(let x int (+ (return) (return)))",
    ];
    for body in bodies {
        assert_same(&in_main(body));
    }
}

#[test]
fn builtin_errors() {
    let bodies = [
        "(abs \"a\")",
        "(min \"a\" \"b\")",
        "(max 1 2.0)",
        "(max 1 2 \"c\")",
        "(sqrt true)",
        "(upper 1)",
        "(chars 1)",
        "(whitespace? 1)",
        "(contains 1 1)",
        "(contains \"a\" 1)",
        "(contains (array 1) \"a\")",
        "(starts-with 1 \"a\")",
        "(ends-with \"a\" 1)",
        "(split \"a\" 1)",
        "(join 1 \",\")",
        "(join (array 1) \",\")",
        "(join (array \"a\") 1)",
        "(replace \"a\" 1 \"b\")",
        "(insert 1 0 0)",
        "(insert (array 1) \"0\" 0)",
        "(insert (array 1) 0 \"x\")",
        "(remove 1 0)",
        "(remove (array 1) \"0\")",
        "(slice 1 0 1)",
        "(slice (array 1) 0 \"1\")",
        "(parse-int 1)",
        "(parse-float 1)",
        "(to-int 1)",
        "(to-float 1.0)",
        "(read-file 1)",
        "(write-file \"a\" 1)",
        "(append-file 1 \"a\")",
        "(read-lines 1)",
        "(file-exists? 1)",
        "(remove-file 1)",
        "(bytes 1)",
        "(ord 1)",
        "(chr \"a\")",
        "(exit \"1\")",
        "(let x int (exit 1))",
        "(let x int (sqrt 4))",
    ];
    for body in bodies {
        assert_same(&in_main(body));
    }
}

#[test]
fn match_errors() {
    let prelude = "(enum Shape ((case Circle int) (case Square int) (case Dot)))\n";
    let bodies = [
        "(match (array 1) (else 1))",
        "(match (Dot) (case 1 unit) (else unit))",
        "(match (Dot) (case Nope () unit) (else unit))",
        "(match (Dot) (case Dot () unit) (case Dot () unit))",
        "(match (Dot) (case Circle () unit) (else unit))",
        "(match (Dot) (case Circle (a b) unit) (else unit))",
        "(match (Dot) (case Dot () unit))",
        "(match (Dot) (case Circle (r) unit))",
        "(let x int (match (Dot) (case Dot () \"s\") (else 1)))",
        "(println \"{}\" (match (Dot) (case Dot () \"s\") (else 1)))",
        "(println \"{}\" (match (Dot) (case Dot () (return)) (case Circle (r) r) (else \"s\")))",
        "(println \"{}\" (match (Dot) (case Dot () (return)) (else (return))))",
        "(println \"{}\" (match (Circle 1) (case Circle (r) (+ r \"a\")) (else 1)))",
        "(match 1 (case Dot () unit) (else unit))",
        "(match 1 (case \"a\" unit) (else unit))",
        "(match 1 (case 1 unit) (case 1 unit) (else unit))",
        "(match 1.5 (case 1.5 unit) (case 1.50 unit) (else unit))",
        "(match 0.0 (case 0.0 unit) (case -0.0 unit) (else unit))",
        "(match \"a\" (case \"a\" unit))",
        "(match true (case true 1) (else \"s\"))",
        "(match unit (case unit 1) (case () 2) (else 3))",
        "(match (return) (case Nope () (nope)))",
        "(match (nope) (else unit))",
        "(println \"{}\" (match 1 (case 1 \"one\") (else 2)))",
    ];
    for body in bodies {
        assert_same(&format!("{}{}", prelude, in_main(body)));
    }
}

#[test]
fn scoping_rules() {
    let bodies = [
        "(if true (let x 1) unit) (println \"{}\" x)",
        "(while false (let y 1)) (println \"{}\" y)",
        "(do (let z 1)) (println \"{}\" z)",
        "(let a 1) (let a \"s\") (println \"{}\" (+ a 1))",
        "(let a 1) (do (let a \"s\")) (println \"{}\" (+ a 1))",
        "(match 1 (case 1 (let q 1)) (else unit)) (println \"{}\" q)",
    ];
    for body in bodies {
        assert_same(&in_main(body));
    }
    assert_same(
        "(enum E ((case A int))) (fn main () Unit ((match (A 1) (case A (v) unit)) (println \"{}\" v)))",
    );
    assert_same("(fn f ((param p int)) Unit ((set p \"s\"))) (fn main () Unit ())");
}

#[test]
fn diagnostics_render_like_the_reference() {
    assert_all(&[
        "(fn main () Unit (\n\t\t(nope)))",
        "(fn main () Unit (\r\n  (nope)))",
        "(fn main () Unit ((println \"变量 {}\" (nope))))",
        MAIN,
    ]);
}

/// Splits source into parens, string literals, comments, whitespace and atoms
/// so mutations keep most of the program intact.
fn rough_tokens(source: &str) -> Vec<String> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let start = index;
        let ch = chars[index];
        if ch == '(' || ch == ')' {
            index += 1;
        } else if ch == '"' {
            index += 1;
            while index < chars.len() && chars[index] != '"' {
                if chars[index] == '\\' {
                    index += 1;
                }
                index += 1;
            }
            index = (index + 1).min(chars.len());
        } else if ch.is_whitespace() {
            while index < chars.len() && chars[index].is_whitespace() {
                index += 1;
            }
        } else {
            while index < chars.len()
                && !chars[index].is_whitespace()
                && !matches!(chars[index], '(' | ')' | '"' | ';')
            {
                index += 1;
            }
            if index == start {
                index += 1;
            }
        }
        tokens.push(chars[start..index].iter().collect());
    }
    tokens
}

struct Lcg(u64);

impl Lcg {
    fn next(&mut self, bound: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % bound.max(1)
    }
}

const REPLACEMENTS: &[&str] = &[
    "(",
    ")",
    "x",
    "int",
    "float",
    "string",
    "Unit",
    "bool",
    "array",
    "(array int)",
    "1",
    "-1",
    "1.5",
    "\"s\"",
    "true",
    "unit",
    "()",
    "let",
    "set",
    "if",
    "while",
    "do",
    "match",
    "case",
    "else",
    "return",
    "fn",
    "struct",
    "enum",
    "param",
    "field",
    "+",
    "=",
    "<",
    "and",
    "not",
    ".",
    "push",
    "at",
    "len",
    "str",
    "println",
    "min",
    "join",
    "exit",
    "0x1G",
    "1_",
    "Point",
    "Shape",
    "Circle",
    "Dot",
    "main",
    "nope",
];

#[test]
fn mutated_programs_match_the_reference() {
    let mut seeds: Vec<String> = vec![
        r#"
(struct Point ((field x int) (field y float)))
(enum Shape ((case Circle int) (case Rect Point Point) (case Dot)))

(fn area ((param shape Shape)) int (
    (match shape
        (case Circle (r) (* r r 3))
        (case Rect (a b) (* (- (. b x) (. a x)) 2))
        (case Dot () 0))
))

(fn label ((param n int)) string (
    (if (< n 0) (return "negative") unit)
    (match n
        (case 0 "zero")
        (else (+ "n=" (str n))))
))

(fn main ((param args (array string))) Unit (
    (let shapes (array Shape) (array (Circle 2) (Dot)))
    (push shapes (Rect (Point 0 1.5) (Point 4 2.0)))
    (let total 0)
    (let i 0)
    (while (< i (len shapes))
        (set total (+ total (area (at shapes i))))
        (set i (+ i 1)))
    (println "{} {}" total (label (- total)))
    (let words (split "a,b" ","))
    (if (and (contains words "a") (not (= (len args) 3)))
        (eprintln "{}" (join words "-"))
        (exit 2))
))
"#
        .to_string(),
    ];
    for entry in fs::read_dir("examples").expect("examples directory") {
        seeds.push(fs::read_to_string(entry.expect("entry").path()).expect("source"));
    }
    // OVO_FUZZ_SEED / OVO_FUZZ_ROUNDS widen the search locally.
    let env_number = |name: &str, default: u64| {
        std::env::var(name)
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(default)
    };
    let mut rng = Lcg(env_number("OVO_FUZZ_SEED", 0x0005_eed0_f0f0));
    for round in 0..env_number("OVO_FUZZ_ROUNDS", 400) as usize {
        let seed = &seeds[round % seeds.len()];
        let mut tokens = rough_tokens(seed);
        for _ in 0..1 + rng.next(3) {
            if tokens.is_empty() {
                break;
            }
            let at = rng.next(tokens.len());
            match rng.next(4) {
                0 => {
                    tokens.remove(at);
                }
                1 => {
                    let copy = tokens[at].clone();
                    tokens.insert(at, copy);
                }
                2 => {
                    tokens[at] = REPLACEMENTS[rng.next(REPLACEMENTS.len())].to_string();
                }
                _ => {
                    let other = rng.next(tokens.len());
                    tokens.swap(at, other);
                }
            }
        }
        assert_same(&tokens.concat());
    }
}

#[test]
fn missing_file_matches_the_cli() {
    let path = temp_path();
    let display = path.to_string_lossy().to_string();
    let error = fs::read_to_string(&path).expect_err("temp file should not exist");
    let expected = format!("error: cannot read '{}': {}\n", display, error);
    for (label, actual) in all_selfhost(&display) {
        assert_eq!(actual, (expected.clone(), 1), "{}", label);
    }
}
