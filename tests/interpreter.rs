use ovo_lang::{
    DEFAULT_DEPTH_LIMIT, RunError, run_source, run_source_with_args, run_source_with_io,
};

/// v0's single-file compiler (from git tag v0): a large program the
/// interpreter runs in the self-hosting tests. None without git.
fn v0_compiler() -> Option<String> {
    let output = std::process::Command::new("git")
        .args(["show", "v0:compilers/v0/compiler.ovo"])
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).to_string())
}

fn describe(error: RunError) -> String {
    match error {
        RunError::Compile(error) => format!("compile error: {}", error.message),
        RunError::Runtime(error) => format!("runtime error: {}", error.message),
    }
}

fn run(source: &str) -> String {
    let mut output = Vec::new();
    match run_source(source, &mut output) {
        Ok(_) => String::from_utf8(output).expect("output was not utf-8"),
        Err(error) => panic!("program failed: {}", describe(error)),
    }
}

fn run_with_args(source: &str, args: &[&str]) -> String {
    let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
    let mut output = Vec::new();
    match run_source_with_args(source, &mut output, &args) {
        Ok(_) => String::from_utf8(output).expect("output was not utf-8"),
        Err(error) => panic!("program failed: {}", describe(error)),
    }
}

fn failure(source: &str) -> String {
    let mut output = Vec::new();
    match run_source(source, &mut output) {
        Ok(_) => panic!(
            "expected failure, got output {:?}",
            String::from_utf8_lossy(&output)
        ),
        Err(error) => describe(error),
    }
}

#[test]
fn runs_the_sample_program() {
    let source = r#"
(fn greet ((param name string)) Unit (
    (print "hello {}" name)
))

(fn main () Unit (
    (greet "ovo-lang")
))
"#;
    assert_eq!(run(source), "hello ovo-lang");
}

#[test]
fn runs_the_repository_sample() {
    let source = include_str!("../test.ovo");
    assert_eq!(run(source), "hello ovo-lang");
}

#[test]
fn recursion_and_mutual_recursion() {
    let source = r#"
(fn fact ((param n int)) int ((if (<= n 1) 1 (* n (fact (- n 1))))))
(fn is-even ((param n int)) bool ((if (= n 0) true (is-odd (- n 1)))))
(fn is-odd ((param n int)) bool ((if (= n 0) false (is-even (- n 1)))))
(fn main () Unit (
    (println "{}" (fact 6))
    (println "{}" (is-even 10))
))
"#;
    assert_eq!(run(source), "720\ntrue\n");
}

#[test]
fn loops_and_assignment() {
    let source = r#"
(fn main () Unit (
    (let total 0)
    (let i 1)
    (while (<= i 5)
        (set total (+ total i))
        (set i (+ i 1)))
    (println "{}" total)
))
"#;
    assert_eq!(run(source), "15\n");
}

#[test]
fn parameters_are_mutable() {
    let source = r#"
(fn bump ((param x int)) int (
    (set x (+ x 1))
    x
))

(fn main () Unit (
    (println "{}" (bump 41))
))
"#;
    assert_eq!(run(source), "42\n");
}

#[test]
fn arrays_have_reference_semantics() {
    let source = r#"
(fn main () Unit (
    (let numbers (array 1 2 3))
    (push numbers 4)
    (set-at numbers 0 10)
    (let alias numbers)
    (push alias 5)
    (println "{}" (at numbers 0))
    (println "{}" (len numbers))
))
"#;
    assert_eq!(run(source), "10\n5\n");
}

#[test]
fn empty_arrays_use_expected_types() {
    let source = r#"
(fn main () Unit (
    (let numbers (array int) (array))
    (push numbers 7)
    (let nested (array (array int)) (array (array)))
    (push (at nested 0) 8)
    (println "{} {}" (at (at nested 0) 0) (at numbers 0))
))
"#;
    assert_eq!(run(source), "8 7\n");
}

#[test]
fn structs_and_fields() {
    let source = r#"
(struct Point ((field x int) (field y int)))

(fn main () Unit (
    (let point (Point 3 4))
    (set-field point x 5)
    (println "{} {}" (. point x) (. point y))
    (println "{}" (Point 1 2))
))
"#;
    assert_eq!(run(source), "5 4\nPoint(1, 2)\n");
}

#[test]
fn composite_equality_and_display() {
    let source = r#"
(struct Pair ((field a int) (field b string)))

(fn main () Unit (
    (let p (Pair 1 "x"))
    (let q (Pair 1 "x"))
    (println "{}" (= p q))
    (println "{}" (= (array "a" "b") (array "a" "b")))
    (println "{}" (array "a" "b"))
))
"#;
    assert_eq!(run(source), "true\ntrue\n[\"a\", \"b\"]\n");
}

#[test]
fn enums_and_match() {
    let source = r#"
(enum Color ((case Red) (case Green) (case Blue)))

(fn color-name ((param color Color)) string (
    (match color
        (case Red () "red")
        (case Green () "green")
        (case Blue () "blue")))
)

(fn main () Unit (
    (println "{}" (color-name (Red)))
    (println "{}" (Green))
    (println "{}" (= (Red) (Red)))
    (println "{}" (= (Red) (Blue)))
))
"#;
    assert_eq!(run(source), "red\nColor.Green\ntrue\nfalse\n");
}

#[test]
fn enum_payloads_and_display() {
    let source = r#"
(enum Shape ((case Circle int) (case Rectangle int int)))

(fn area ((param shape Shape)) int (
    (match shape
        (case Circle (radius) (* 3 radius radius))
        (case Rectangle (width height) (* width height)))
))

(fn main () Unit (
    (println "{}" (area (Circle 2)))
    (println "{}" (area (Rectangle 3 4)))
    (println "{}" (Rectangle 3 4))
    (println "{}" (= (Circle 2) (Circle 2)))
))
"#;
    assert_eq!(run(source), "12\n12\nShape.Rectangle(3, 4)\ntrue\n");
}

#[test]
fn recursive_enums() {
    let source = r#"
(enum List ((case Nil) (case Cons int List)))

(fn sum ((param items List)) int (
    (match items
        (case Nil () 0)
        (case Cons (head tail) (+ head (sum tail)))
    )
))

(fn main () Unit (
    (println "{}" (sum (Cons 1 (Cons 2 (Nil)))))
    (println "{}" (Cons 1 (Nil)))
))
"#;
    assert_eq!(run(source), "3\nList.Cons(1, List.Nil)\n");
}

#[test]
fn enum_else_arm_and_nested_values() {
    let source = r#"
(enum Sign ((case Negative) (case Zero) (case Positive)))
(struct Pixel ((field color Sign) (field x int)))

(fn label ((param sign Sign)) int (
    (match sign
        (case Negative () -1)
        (case Zero () 0)
        (else 1)))
)

(fn main () Unit (
    (println "{}" (label (Positive)))
    (println "{}" (label (Negative)))
    (let pixel (Pixel (Zero) 3))
    (println "{}" pixel)
    (let signs (array (Negative) (Positive)))
    (println "{}" signs)
))
"#;
    assert_eq!(
        run(source),
        "1\n-1\nPixel(Sign.Zero, 3)\n[Sign.Negative, Sign.Positive]\n"
    );
}

#[test]
fn literal_match_on_primitives() {
    let source = r#"
(fn classify ((param ch string)) string (
    (match ch
        (case "(" "open")
        (case ")" "close")
        (case "" "empty")
        (else () "other")))
)

(fn bucket ((param n int)) string (
    (match n
        (case 0 "zero")
        (case 1 "one")
        (else () "many")))
)

(fn flag ((param value bool)) string (
    (match value
        (case true "yes")
        (case false "no")
        (else () "unknown")))
)

(fn zero-or ((param n int)) int (
    (match n
        (case 0 (return 10))
        (else () 20)))
)

(fn main () Unit (
    (println "{}" (classify "("))
    (println "{}" (classify ")"))
    (println "{}" (classify ""))
    (println "{}" (classify "x"))
    (println "{}" (bucket 0))
    (println "{}" (bucket 1))
    (println "{}" (bucket 9))
    (println "{}" (flag true))
    (println "{}" (zero-or 0))
    (println "{}" (zero-or 7))
))
"#;
    assert_eq!(
        run(source),
        "open\nclose\nempty\nother\nzero\none\nmany\nyes\n10\n20\n"
    );
}

#[test]
fn literal_match_errors_are_reported() {
    let error = failure(r#"(fn main () Unit ((println "{}" (match 1 (case 1 2)))))"#);
    assert!(error.contains("else arm"), "{}", error);

    let error = failure(r#"(fn main () Unit ((println "{}" (match 1 (case "x" 2) (else () 3)))))"#);
    assert!(error.contains("literal type mismatch"), "{}", error);

    let error = failure(
        r#"(fn main () Unit ((println "{}" (match 1 (case 1 2) (case 1 3) (else () 4)))))"#,
    );
    assert!(error.contains("more than once"), "{}", error);

    let error = failure(
        r#"
(enum E ((case A)))
(fn main () Unit ((println "{}" (match (A) (case 1 2) (else () 3)))))
"#,
    );
    assert!(error.contains("cannot match a literal"), "{}", error);

    let error = failure(
        r#"
(enum E ((case A)))
(fn main () Unit ((match 1 (case A ()) (else () unit))))
"#,
    );
    assert!(error.contains("cannot match enum variant"), "{}", error);

    let error = failure(r#"(fn main () Unit ((println "{}" (match (array 1) (else () 2)))))"#);
    assert!(error.contains("enum or primitive"), "{}", error);
}

#[test]
fn enum_errors_are_reported() {
    let error = failure(
        r#"
(enum E ((case A) (case B)))
(fn main () Unit ((match (A) (case A () unit))))
"#,
    );
    assert!(error.contains("not exhaustive"), "{}", error);
    assert!(error.contains("B"), "{}", error);

    let error = failure(
        r#"
(enum E ((case A)))
(fn main () Unit ((match (A) (case Missing () unit))))
"#,
    );
    assert!(error.contains("has no variant"), "{}", error);

    let error = failure(
        r#"
(enum E ((case A)))
(fn main () Unit ((match (A) (case A () 1) (case A () 2))))
"#,
    );
    assert!(error.contains("more than once"), "{}", error);

    let error = failure(
        r#"
(enum E ((case A)))
(fn main () Unit ((match (A) (case A (x y) unit))))
"#,
    );
    assert!(error.contains("binding"), "{}", error);

    let error = failure(
        r#"
(enum E ((case A)))
(fn main () Unit ((println "{}" (A 1))))
"#,
    );
    assert!(error.contains("payload"), "{}", error);

    let error = failure(
        r#"
(enum E ((case A) (case B)))
(fn main () Unit ((println "{}" (match (A) (case A () 1) (case B () "x")))))
"#,
    );
    assert!(error.contains("type mismatch"), "{}", error);
}

#[test]
fn enum_definitions_are_unique() {
    let error = failure(
        r#"
(enum A ((case X)))
(enum B ((case X)))
(fn main () Unit ())
"#,
    );
    assert!(error.contains("more than once"), "{}", error);

    let error = failure(
        r#"
(enum A ((case pick)))
(fn pick () Unit ())
(fn main () Unit ())
"#,
    );
    assert!(error.contains("conflict"), "{}", error);

    let error = failure(
        r#"
(enum A ((case min)))
(fn main () Unit ())
"#,
    );
    assert!(error.contains("reserved"), "{}", error);
}

#[test]
fn and_or_short_circuit() {
    let source = r#"
(fn side () bool (
    (do (print "side") true)
))

(fn main () Unit (
    (println "{}" (and false (side)))
    (println "{}" (or true (side)))
))
"#;
    assert_eq!(run(source), "false\ntrue\n");
}

#[test]
fn radix_and_separator_literals() {
    let source = r#"
(fn main () Unit (
    (println "{}" 0xFF)
    (println "{}" 0XFF)
    (println "{}" 0b1010)
    (println "{}" 0o17)
    (println "{}" -0x10)
    (println "{}" +0b11)
    (println "{}" 1_000_000)
    (println "{}" 0xFF_FF)
    (println "{}" 0b1010_1010)
    (println "{}" 1_000.5)
    (println "{}" 1e1_0)
))
"#;
    assert_eq!(
        run(source),
        "255\n255\n10\n15\n-16\n3\n1000000\n65535\n170\n1000.5\n10000000000\n"
    );
}

#[test]
fn integer_literal_bounds() {
    let source = r#"
(fn main () Unit (
    (println "{}" 9223372036854775807)
    (println "{}" -9223372036854775808)
    (println "{}" 0x7FFF_FFFF_FFFF_FFFF)
    (println "{}" -0x8000_0000_0000_0000)
))
"#;
    assert_eq!(
        run(source),
        "9223372036854775807\n-9223372036854775808\n9223372036854775807\n-9223372036854775808\n"
    );
}

#[test]
fn rejects_invalid_number_literals() {
    for literal in [
        "0xGG",
        "1_",
        "1__0",
        "0b102",
        "0o8",
        "1e",
        "1..2",
        "0x",
        "0x8000_0000_0000_0000",
        "9223372036854775808",
    ] {
        let source = format!(r#"(fn main () Unit ((println "{{}}" {})))"#, literal);
        let error = failure(&source);
        assert!(error.contains(literal), "{}", error);
        assert!(error.contains("literal"), "{}", error);
    }
}

#[test]
fn string_escapes_and_format_braces() {
    let source = r#"
(fn main () Unit (
    (println "a\tb\nc")
    (println "{{}} {}" 42)
    (println "{}" true)
    (println "{}" 1.5)
    (println "{}" unit)
))
"#;
    assert_eq!(run(source), "a\tb\nc\n{} 42\ntrue\n1.5\n()\n");
}

#[test]
fn numbers_logic_and_strings() {
    let source = r#"
(fn main () Unit (
    (println "{}" (+ 1.5 2.25))
    (println "{}" (+ "a" "b" "c"))
    (println "{}" (not (= 1 2)))
    (println "{}" (if (< 3 0) "negative" (if (= 3 0) "zero" "positive")))
    (println "{}" (- 5))
    (println "{}" (* 2 3 4))
))
"#;
    assert_eq!(run(source), "3.75\nabc\ntrue\npositive\n-5\n24\n");
}

#[test]
fn math_builtins() {
    let source = r#"
(fn main () Unit (
    (println "{}" (abs -5))
    (println "{}" (abs -2.5))
    (println "{} {}" (min 3 1 2) (max 3 1 2))
    (println "{} {}" (min 1.5 2.5) (max 1.5 2.5))
    (println "{}" (sqrt 16))
    (println "{}" (sqrt 2.25))
))
"#;
    assert_eq!(run(source), "5\n2.5\n1 3\n1.5 2.5\n4\n1.5\n");
}

#[test]
fn string_builtins() {
    let source = r#"
(fn main () Unit (
    (println "{}" (upper "ovo"))
    (println "{}" (lower "OVO"))
    (println "{}" (trim "  hi  "))
    (println "{}" (contains "hello world" "lo w"))
    (println "{}" (contains (array 1 2 3) 2))
    (println "{}" (starts-with "hello" "he"))
    (println "{}" (ends-with "hello" "lo"))
    (println "{}" (split "a,b,c" ","))
    (println "{}" (join (array "a" "b") "-"))
    (println "{}" (replace "aaa" "a" "b"))
    (println "{}" (chars "abc"))
    (println "{}" (whitespace? " \t\n"))
    (println "{}" (whitespace? "x"))
    (println "{}" (whitespace? ""))
))
"#;
    assert_eq!(
        run(source),
        "OVO\novo\nhi\ntrue\ntrue\ntrue\ntrue\n[\"a\", \"b\", \"c\"]\na-b\nbbb\n[\"a\", \"b\", \"c\"]\ntrue\nfalse\nfalse\n"
    );
}

#[test]
fn array_builtins() {
    let source = r#"
(fn main () Unit (
    (let numbers (array 1 2 3))
    (insert numbers 1 9)
    (println "{}" numbers)
    (remove numbers 0)
    (println "{}" numbers)
    (let sliced (slice numbers 0 1))
    (println "{}" sliced)
    (push numbers 7)
    (println "{}" sliced)
    (println "{}" (slice numbers 1 3))
))
"#;
    assert_eq!(run(source), "[1, 9, 2, 3]\n[9, 2, 3]\n[9]\n[9]\n[2, 3]\n");
}

#[test]
fn conversion_builtins() {
    let source = r#"
(fn main () Unit (
    (println "{}" (parse-int "42"))
    (println "{}" (parse-int "-7"))
    (println "{}" (parse-float "2.5"))
    (println "{}" (to-int 7.9))
    (println "{}" (to-int -7.9))
    (println "{}" (to-float 3))
))
"#;
    assert_eq!(run(source), "42\n-7\n2.5\n7\n-7\n3\n");
}

#[test]
fn file_builtins_round_trip() {
    let path = format!("target/ovo-file-roundtrip-{}.txt", std::process::id());
    let _ = std::fs::remove_file(&path);
    let source = format!(
        r#"
(fn main () Unit (
    (println "{{}}" (file-exists? "{path}"))
    (write-file "{path}" "hello")
    (println "{{}}" (file-exists? "{path}"))
    (println "{{}}" (read-file "{path}"))
    (append-file "{path}" " world")
    (println "{{}}" (read-file "{path}"))
    (remove-file "{path}")
    (println "{{}}" (file-exists? "{path}"))
))
"#,
        path = path
    );
    assert_eq!(run(&source), "false\ntrue\nhello\nhello world\nfalse\n");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn read_lines_splits_newlines() {
    let path = format!("target/ovo-file-lines-{}.txt", std::process::id());
    let _ = std::fs::remove_file(&path);
    let source = format!(
        r#"
(fn main () Unit (
    (write-file "{path}" "a\nb\nc\n")
    (println "{{}}" (read-lines "{path}"))
    (remove-file "{path}")
))
"#,
        path = path
    );
    assert_eq!(run(&source), "[\"a\", \"b\", \"c\"]\n");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn reading_missing_file_is_runtime_error() {
    let path = format!("target/ovo-file-missing-{}.txt", std::process::id());
    let _ = std::fs::remove_file(&path);
    let source = format!(r#"(fn main () Unit ((println "{{}}" (read-file "{path}"))))"#);
    let error = failure(&source);
    assert!(error.contains("cannot read file"), "{}", error);
}

#[test]
fn selfhost_lexer_prints_usage_without_arguments() {
    let Some(compiler) = v0_compiler() else {
        return;
    };
    let compiler = compiler.as_str();
    assert_eq!(
        run(compiler),
        "usage: compiler.ovo <file.ovo>\n       compiler.ovo check <file.ovo>\n       compiler.ovo build <file.ovo> -o <output> [--emit-llvm] [--runtime <dir>] [--cc <clang>]\n"
    );
}

#[test]
fn selfhost_lexer_tokenizes_source() {
    let path = format!("target/ovo-selfhost-lex-{}.txt", std::process::id());
    let sample = "(hello \"world\")\n; comment\n42\n";
    std::fs::write(&path, sample).expect("failed to write lexer sample");
    let Some(compiler) = v0_compiler() else {
        return;
    };
    let compiler = compiler.as_str();
    let output = run_with_args(compiler, &[path.as_str()]);
    let expected = concat!(
        "Node(NodeKind.NodeList([Node(NodeKind.NodeAtom(\"hello\"), Span(1, 2)), Node(NodeKind.NodeStr(\"world\"), Span(1, 8))]), Span(1, 1))\n",
        "Node(NodeKind.NodeAtom(\"42\"), Span(3, 1))\n",
    );
    assert_eq!(output, expected);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn selfhost_lexer_decodes_escapes() {
    let path = format!("target/ovo-selfhost-escape-{}.txt", std::process::id());
    let sample = r#""x\t\"\\"
"#;
    std::fs::write(&path, sample).expect("failed to write lexer sample");
    let Some(compiler) = v0_compiler() else {
        return;
    };
    let compiler = compiler.as_str();
    let output = run_with_args(compiler, &[path.as_str()]);
    let expected = concat!(r#"Node(NodeKind.NodeStr("x\t\"\\"), Span(1, 1))"#, "\n");
    assert_eq!(output, expected);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn selfhost_lexer_reports_string_errors() {
    let unterminated = format!("target/ovo-selfhost-bad-{}.txt", std::process::id());
    std::fs::write(&unterminated, "(foo \"bar").expect("failed to write lexer sample");
    let Some(compiler) = v0_compiler() else {
        return;
    };
    let compiler = compiler.as_str();
    let output = run_with_args(compiler, &[unterminated.as_str()]);
    assert_eq!(output, "lex error at 1:6: unterminated string literal\n");
    let _ = std::fs::remove_file(&unterminated);

    let bad_escape = format!("target/ovo-selfhost-esc-{}.txt", std::process::id());
    std::fs::write(&bad_escape, "\"\\q\"").expect("failed to write lexer sample");
    let output = run_with_args(compiler, &[bad_escape.as_str()]);
    assert_eq!(output, "lex error at 1:1: unknown string escape '\\q'\n");
    let _ = std::fs::remove_file(&bad_escape);
}

fn reference_node(node: &ovo_lang::parser::Node) -> String {
    use ovo_lang::parser::NodeKind;
    let kind = match &node.kind {
        NodeKind::Atom(text) => format!("NodeKind.NodeAtom({:?})", text),
        NodeKind::Str(text) => format!("NodeKind.NodeStr({:?})", text),
        NodeKind::List(items) => {
            let parts: Vec<String> = items.iter().map(reference_node).collect();
            format!("NodeKind.NodeList([{}])", parts.join(", "))
        }
    };
    format!(
        "Node({}, Span({}, {}))",
        kind, node.span.line, node.span.col
    )
}

fn reference_parser_output(source: &str) -> String {
    let tokens = match ovo_lang::lexer::tokenize(source) {
        Ok(tokens) => tokens,
        Err(error) => {
            let span = error.span.expect("lexer error without a span");
            return format!(
                "lex error at {}:{}: {}\n",
                span.line, span.col, error.message
            );
        }
    };
    match ovo_lang::parser::parse(&tokens) {
        Ok(nodes) => {
            let lines: Vec<String> = nodes.iter().map(reference_node).collect();
            if lines.is_empty() {
                String::new()
            } else {
                format!("{}\n", lines.join("\n"))
            }
        }
        Err(error) => {
            let span = error.span.expect("parser error without a span");
            format!(
                "parse error at {}:{}: {}\n",
                span.line, span.col, error.message
            )
        }
    }
}

#[test]
fn selfhost_parser_matches_reference_parser() {
    let Some(compiler) = v0_compiler() else {
        return;
    };
    let compiler = compiler.as_str();
    let path = format!("target/ovo-selfhost-parse-{}.txt", std::process::id());
    let mut samples: Vec<String> = vec![
        String::new(),
        "()".to_string(),
        "(a b)".to_string(),
        "(a (b c) \"d\")".to_string(),
        "42".to_string(),
        "\"str\"".to_string(),
        "; c\n(a)".to_string(),
        ")".to_string(),
        "(a".to_string(),
        "(a))".to_string(),
        "((a)".to_string(),
        "(a b".to_string(),
        "\"unterminated".to_string(),
        "(hello \"world\")".to_string(),
        "\"\"".to_string(),
        "\"a\\tb\\n\\\\\\\"\"".to_string(),
        "\"a\\\nb\"".to_string(),
        "\"\\q\"".to_string(),
        "(é λ)".to_string(),
        "a\\b".to_string(),
        "a\r\nb".to_string(),
        " \t\n\r ".to_string(),
        "\u{00A0}x".to_string(),
        "; only a comment".to_string(),
        " ; comment\nx".to_string(),
    ];
    samples.push(format!("{}{}", "(".repeat(1002), ")".repeat(1002)));
    for sample in &samples {
        std::fs::write(&path, sample).expect("failed to write parser sample");
        let actual = run_with_args(compiler, &[path.as_str()]);
        assert_eq!(
            actual,
            reference_parser_output(sample),
            "sample: {:?}",
            sample
        );
    }
    let _ = std::fs::remove_file(&path);
}

#[test]
fn selfhost_parser_builds_nodes() {
    let Some(compiler) = v0_compiler() else {
        return;
    };
    let compiler = compiler.as_str();
    let path = format!("target/ovo-selfhost-nodes-{}.txt", std::process::id());
    std::fs::write(&path, "(a \"b\")").expect("failed to write parser sample");
    let output = run_with_args(compiler, &[path.as_str()]);
    assert_eq!(
        output,
        "Node(NodeKind.NodeList([Node(NodeKind.NodeAtom(\"a\"), Span(1, 2)), Node(NodeKind.NodeStr(\"b\"), Span(1, 4))]), Span(1, 1))\n"
    );

    std::fs::write(&path, "(a").expect("failed to write parser sample");
    let output = run_with_args(compiler, &[path.as_str()]);
    assert_eq!(output, "parse error at 1:1: unclosed '('\n");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn builtin_arity_and_types_are_checked() {
    let error = failure(r#"(fn main () Unit ((println "{}" (min 1))))"#);
    assert!(error.contains("at least 2"), "{}", error);
    let error = failure(r#"(fn main () Unit ((println "{}" (sqrt "x"))))"#);
    assert!(error.contains("expects int or float"), "{}", error);
    let error = failure(r#"(fn main () Unit ((println "{}" (join (array 1 2) ","))))"#);
    assert!(error.contains("array of strings"), "{}", error);
    let error = failure(r#"(fn main () Unit ((println "{}" (upper 1))))"#);
    assert!(error.contains("expected string"), "{}", error);
    let error = failure(r#"(fn main () Unit ((println "{}" (read-file 1))))"#);
    assert!(error.contains("expected string"), "{}", error);
    let error = failure(r#"(fn main () Unit ((write-file "target/ovo.txt")))"#);
    assert!(error.contains("expects 2 argument"), "{}", error);
}

#[test]
fn builtin_names_are_reserved() {
    let error = failure("(fn min () Unit ())");
    assert!(error.contains("reserved"), "{}", error);
}

#[test]
fn builtin_runtime_errors_are_reported() {
    let error = failure(r#"(fn main () Unit ((println "{}" (slice (array 1 2) 0 3))))"#);
    assert!(error.contains("slice range"), "{}", error);
    let error = failure(r#"(fn main () Unit ((remove (array 1) 1)))"#);
    assert!(error.contains("remove index"), "{}", error);
    let error = failure(r#"(fn main () Unit ((println "{}" (parse-int "x"))))"#);
    assert!(error.contains("cannot parse"), "{}", error);
    let error = failure(r#"(fn main () Unit ((println "{}" (split "a" ""))))"#);
    assert!(error.contains("separator"), "{}", error);
    let error = failure(r#"(fn main () Unit ((println "{}" (replace "a" "" "b"))))"#);
    assert!(error.contains("replace source"), "{}", error);
    let error = failure(r#"(fn main () Unit ((println "{}" (abs -9223372036854775808))))"#);
    assert!(error.contains("integer overflow"), "{}", error);
    let error = failure(r#"(fn main () Unit ((println "{}" (to-int 1e309))))"#);
    assert!(error.contains("not a finite float"), "{}", error);
}

#[test]
fn return_exits_function_early() {
    let source = r#"
(fn classify ((param n int)) string (
    (if (< n 0) (return "negative") unit)
    (if (= n 0) (return "zero") unit)
    "positive"
))

(fn main () Unit (
    (println "{}" (classify -3))
    (println "{}" (classify 0))
    (println "{}" (classify 7))
))
"#;
    assert_eq!(run(source), "negative\nzero\npositive\n");
}

#[test]
fn return_from_unit_functions_loops_and_matches() {
    let source = r#"
(enum Flag ((case Stop) (case Go)))

(fn find ((param target int)) int (
    (let index 0)
    (while (< index 10)
        (if (= index target) (return (* index 2)) unit)
        (set index (+ index 1))
    )
    -1
))

(fn stop ((param value int)) Unit (
    (if (> value 0) (return) unit)
    (println "kept {}" value)
))

(fn select ((param flag Flag)) int (
    (match flag
        (case Stop () (return 10))
        (case Go () 20))
))

(fn main () Unit (
    (println "{}" (find 4))
    (println "{}" (find 20))
    (stop 5)
    (stop 0)
    (println "{}" (select (Stop)))
    (println "{}" (select (Go)))
))
"#;
    assert_eq!(run(source), "8\n-1\nkept 0\n10\n20\n");
}

#[test]
fn return_stops_later_evaluation() {
    let source = r#"
(fn side ((param tag string)) int (
    (println "side {}" tag)
    1
))

(fn early () int (
    (return 5)
    (side "after-return")
    9
))

(fn early-arg () int (
    (+ (return 7) (side "no"))
))

(fn main () Unit (
    (println "{}" (early))
    (println "{}" (early-arg))
))
"#;
    assert_eq!(run(source), "5\n7\n");
}

#[test]
fn return_types_are_checked() {
    let error = failure("(fn f () int ((return))) (fn main () Unit ())");
    assert!(error.contains("type mismatch"), "{}", error);
    let error = failure("(fn f () Unit ((return 5))) (fn main () Unit ())");
    assert!(error.contains("type mismatch"), "{}", error);
    let error = failure("(fn f () int ((return \"x\"))) (fn main () Unit ())");
    assert!(error.contains("type mismatch"), "{}", error);
    let error = failure("(fn f () int ((return 1 2))) (fn main () Unit ())");
    assert!(error.contains("return expects"), "{}", error);
}

#[test]
fn comments_are_ignored() {
    let source = r#"
(fn main () Unit (
    ; leading comment
    (println "ok") ; trailing comment
))
"#;
    assert_eq!(run(source), "ok\n");
}

#[test]
fn empty_main_body_is_valid() {
    let source = "(fn main () Unit ())";
    assert_eq!(run(source), "");
}

#[test]
fn main_receives_arguments() {
    let source = r#"
(fn main ((param args (array string))) Unit (
    (println "{}" (len args))
    (println "{}" args)
    (println "{}" (at args 0))
))
"#;
    assert_eq!(
        run_with_args(source, &["alpha", "beta"]),
        "2\n[\"alpha\", \"beta\"]\nalpha\n"
    );
}

#[test]
fn main_parameter_receives_empty_array_without_arguments() {
    let source = r#"
(fn main ((param args (array string))) Unit (
    (println "{}" (len args))
    (println "{}" args)
))
"#;
    assert_eq!(run(source), "0\n[]\n");
}

#[test]
fn rejects_invalid_main_signatures() {
    let error = failure("(fn main ((param args int)) Unit ())");
    assert!(error.contains("entry function 'main'"), "{}", error);
    let error = failure("(fn main ((param a (array string)) (param b (array string))) Unit ())");
    assert!(error.contains("entry function 'main'"), "{}", error);
    let error = failure("(fn main ((param args (array int))) Unit ())");
    assert!(error.contains("entry function 'main'"), "{}", error);
}

#[test]
fn reports_operator_type_mismatch() {
    let error = failure(r#"(fn main () Unit ((println "{}" (+ 1 "x"))))"#);
    assert!(error.contains("operand type mismatch"), "{}", error);
}

#[test]
fn reports_argument_type_mismatch() {
    let error = failure(
        r#"
(fn greet ((param name string)) Unit ((println "{}" name)))
(fn main () Unit ((greet 42)))
"#,
    );
    assert!(error.contains("type mismatch"), "{}", error);
}

#[test]
fn reports_undefined_variable() {
    let error = failure(r#"(fn main () Unit ((println "{}" missing)))"#);
    assert!(error.contains("undefined variable"), "{}", error);
}

#[test]
fn reports_missing_main() {
    let error = failure("(fn helper () Unit ())");
    assert!(error.contains("missing entry function"), "{}", error);
}

#[test]
fn reports_uninferrable_empty_array() {
    let error = failure(
        r#"
(fn main () Unit (
    (let values (array))
))
"#,
    );
    assert!(error.contains("cannot infer"), "{}", error);
}

#[test]
fn rejects_recursive_struct_types() {
    let error = failure(
        r#"
(struct Node ((field next Node)))
(fn main () Unit ())
"#,
    );
    assert!(error.contains("recursively defined"), "{}", error);
}

#[test]
fn rejects_wrong_struct_arity() {
    let error = failure(
        r#"
(struct Point ((field x int) (field y int)))
(fn main () Unit ((println "{}" (Point 1))))
"#,
    );
    assert!(error.contains("expects 2 field"), "{}", error);
}

#[test]
fn reports_runtime_out_of_bounds() {
    let error = failure(r#"(fn main () Unit ((println "{}" (at (array 1 2) 2))))"#);
    assert!(error.contains("out of bounds"), "{}", error);
    let error = failure(r#"(fn main () Unit ((println "{}" (at (array 1 2) -1))))"#);
    assert!(error.contains("out of bounds"), "{}", error);
}

#[test]
fn reports_division_by_zero() {
    let error = failure(r#"(fn main () Unit ((println "{}" (/ 1 0))))"#);
    assert!(error.contains("division by zero"), "{}", error);
}

#[test]
fn reports_missing_format_arguments() {
    let error = failure(r#"(fn main () Unit ((println "{} {}" 1)))"#);
    assert!(error.contains("not enough arguments"), "{}", error);
}

#[test]
fn reports_unmatched_format_brace() {
    let error = failure(r#"(fn main () Unit ((println "{" 1)))"#);
    assert!(error.contains("unmatched"), "{}", error);
}

#[test]
fn reports_integer_overflow() {
    let error = failure(r#"(fn main () Unit ((println "{}" (+ 9223372036854775807 1))))"#);
    assert!(error.contains("integer overflow"), "{}", error);
}

#[test]
fn reports_call_depth_limit() {
    let source = r#"
(fn down ((param n int)) int ((if (= n 0) 0 (down (- n 1)))))
(fn main () Unit ((println "{}" (down 25000))))
"#;
    let error = failure(source);
    assert!(error.contains("call stack limit exceeded"), "{}", error);
}

#[test]
fn rejects_deeply_nested_expressions() {
    let mut source = String::from("(fn main () Unit (");
    for _ in 0..1200 {
        source.push_str("(do ");
    }
    source.push_str("unit");
    for _ in 0..1200 {
        source.push(')');
    }
    source.push_str("))");
    let error = failure(&source);
    assert!(error.contains("nesting is too deep"), "{}", error);
}

#[test]
fn examples_run_as_documented() {
    let cases: [(&str, &str); 9] = [
        (include_str!("../examples/hello.ovo"), "hello ovo-lang"),
        (include_str!("../examples/factorial.ovo"), "3628800\n"),
        (
            include_str!("../examples/arrays.ovo"),
            "4 10\n[10, 2, 3, 4]\n",
        ),
        (include_str!("../examples/structs.ovo"), "52\nPoint(6, 4)\n"),
        (
            include_str!("../examples/fizzbuzz.ovo"),
            "1\n2\nFizz\n4\nBuzz\nFizz\n7\n8\nFizz\nBuzz\n11\nFizz\n13\n14\nFizzBuzz\n",
        ),
        (
            include_str!("../examples/enums.ovo"),
            "area: 12\narea: 12\nShape.Rectangle(3, 4)\n",
        ),
        (include_str!("../examples/args.ovo"), "arguments: 0\n"),
        (
            include_str!("../examples/numbers.ovo"),
            "255\n10\n15\n1000000\n1000.5\n",
        ),
        (
            include_str!("../examples/return.ovo"),
            "negative\nzero\npositive\n",
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(run(source), expected);
    }
}

/// Runs a program capturing stdout, stderr and the exit status.
fn run_io(source: &str) -> (String, String, i32) {
    let mut out = Vec::new();
    let mut err = Vec::new();
    match run_source_with_io(source, &mut out, &mut err, DEFAULT_DEPTH_LIMIT, &[]) {
        Ok(status) => (
            String::from_utf8(out).expect("stdout was not utf-8"),
            String::from_utf8(err).expect("stderr was not utf-8"),
            status,
        ),
        Err(error) => panic!("program failed: {}", describe(error)),
    }
}

#[test]
fn eprint_writes_to_stderr() {
    let source = r#"
(fn main () Unit (
    (print "a")
    (eprint "b{}" 1)
    (println "c")
    (eprintln "d {{}}")
))
"#;
    assert_eq!(
        run_io(source),
        ("ac\n".to_string(), "b1d {}\n".to_string(), 0)
    );
}

#[test]
fn eprint_checks_its_template() {
    assert_eq!(
        failure("(fn main () Unit ((eprintln)))"),
        "compile error: eprintln expects a format string"
    );
    assert_eq!(
        failure("(fn main () Unit ((eprint \"{}\")))"),
        "runtime error: not enough arguments for format string: placeholder 1 has no argument"
    );
}

#[test]
fn exit_stops_the_program_with_a_status() {
    let source = r#"
(fn check ((param n int)) int (
    (if (< n 0) (exit 3) n)
))

(fn main () Unit (
    (println "{}" (check 1))
    (eprintln "bad input")
    (check -1)
    (println "unreachable")
))
"#;
    assert_eq!(
        run_io(source),
        ("1\n".to_string(), "bad input\n".to_string(), 3)
    );
    assert_eq!(run_io("(fn main () Unit ((exit 0) (println \"x\")))").2, 0);
    assert_eq!(run_io("(fn main () Unit ((println \"x\")))").2, 0);
}

#[test]
fn exit_status_is_checked() {
    assert_eq!(
        failure("(fn main () Unit ((exit 256)))"),
        "runtime error: exit status must be between 0 and 255, found 256"
    );
    assert_eq!(
        failure("(fn main () Unit ((exit -1)))"),
        "runtime error: exit status must be between 0 and 255, found -1"
    );
    assert!(failure("(fn main () Unit ((exit \"1\")))").starts_with("compile error:"));
    assert_eq!(
        failure("(fn exit () Unit ()) (fn main () Unit ())"),
        "compile error: 'exit' is reserved and cannot be used as a function name"
    );
}

#[test]
fn bytes_ord_and_chr() {
    let source = r#"
(fn main () Unit (
    (println "{}" (bytes "aé"))
    (println "{}" (bytes ""))
    (println "{} {} {}" (ord "A") (ord "é") (ord "😀"))
    (println "{}{}{}" (chr 104) (chr 233) (chr 128512))
    (println "{}" (= (chr (ord "\n")) "\n"))
))
"#;
    assert_eq!(
        run(source),
        "[97, 195, 169]\n[]\n65 233 128512\nhé😀\ntrue\n"
    );
}

#[test]
fn ord_and_chr_report_invalid_input() {
    assert_eq!(
        failure("(fn main () Unit ((ord \"ab\")))"),
        "runtime error: ord expects a single-character string, found 2 character(s)"
    );
    assert_eq!(
        failure("(fn main () Unit ((ord \"\")))"),
        "runtime error: ord expects a single-character string, found 0 character(s)"
    );
    assert_eq!(
        failure("(fn main () Unit ((chr 55296)))"),
        "runtime error: chr expects a Unicode scalar value, found 55296"
    );
    assert_eq!(
        failure("(fn main () Unit ((chr -1)))"),
        "runtime error: chr expects a Unicode scalar value, found -1"
    );
    assert!(failure("(fn main () Unit ((chr \"a\")))").starts_with("compile error:"));
}

#[test]
fn identifiers_are_ascii_only() {
    assert_eq!(
        failure("(fn main () Unit ((let café 1)))"),
        "compile error: variable name 'café' contains an invalid character 'é'"
    );
    assert_eq!(
        failure("(fn main () Unit ((let 变量 1)))"),
        "compile error: variable name '变量' must start with an ASCII letter or underscore"
    );
    assert_eq!(
        run("(fn main () Unit ((let _a-1?! \"变量 café\") (println \"{}\" _a-1?!)))"),
        "变量 café\n"
    );
}
