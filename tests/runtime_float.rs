//! The C runtime's float display must match how the reference interpreter
//! shows floats (Rust's `f64` Display), bit pattern for bit pattern, for
//! every compiler version's runtime.

mod common;

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn build_driver(version: &str) -> PathBuf {
    let out = common::work_dir(version).join("ovo_float_driver");
    let runtime = common::runtime(version);
    let cc = std::env::var("OVO_CC").unwrap_or_else(|_| "cc".to_string());
    let status = Command::new(&cc)
        .args(["-std=c11", "-O2", "-Wall", "-Wextra", "-Werror"])
        .arg(format!("{}/ovo_float.c", runtime))
        .arg(format!("{}/tests/float_driver.c", runtime))
        .args(["-lm", "-o"])
        .arg(&out)
        .status()
        .unwrap_or_else(|error| panic!("cannot run C compiler '{}': {}", cc, error));
    assert!(status.success(), "C compiler failed");
    out
}

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let high = self.0 >> 32;
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (high << 32) | (self.0 >> 32)
    }
}

fn inputs() -> Vec<f64> {
    let mut values = vec![
        0.0,
        -0.0,
        1.0,
        -1.0,
        0.1,
        0.2 + 0.1,
        1.5,
        100.0,
        1e15,
        1e16,
        1e21,
        1e22,
        1e-7,
        123456789.125,
        f64::MAX,
        f64::MIN,
        f64::MIN_POSITIVE,
        f64::EPSILON,
        5e-324,
        -5e-324,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        9007199254740992.0,
        9007199254740993.0,
        2.0f64.sqrt(),
        std::f64::consts::PI,
    ];
    // Every power of two, plus the doubles on either side of it: the
    // round-trip interval is asymmetric exactly there.
    // Subnormal powers are single mantissa bits; normal ones have an empty
    // mantissa under each exponent.
    let powers = (0..52)
        .map(|bit| 1u64 << bit)
        .chain((1..2047u64).map(|exponent| exponent << 52));
    for bits in powers {
        values.push(f64::from_bits(bits));
        values.push(f64::from_bits(bits + 1));
        values.push(f64::from_bits(bits - 1));
    }
    for exponent in -325..=309 {
        values.push(format!("1e{}", exponent).parse().unwrap());
        values.push(format!("9.999999999999999e{}", exponent).parse().unwrap());
    }
    for integer in 0..2000 {
        values.push(integer as f64);
        values.push(integer as f64 / 100.0);
        values.push(integer as f64 * 0.1);
    }
    let mut rng = Lcg(0x0f10_a7ed_15b1_7505);
    for _ in 0..200_000 {
        values.push(f64::from_bits(rng.next()));
    }
    for _ in 0..50_000 {
        // Short decimals, the values programs actually print.
        let digits = rng.next() % 1_000_000;
        let scale = (rng.next() % 12) as i32 - 6;
        values.push(format!("{}e{}", digits, scale).parse().unwrap());
    }
    values
}

#[test]
fn float_display_matches_the_interpreter() {
    for version in common::active_versions() {
        check_runtime(version);
    }
}

fn check_runtime(version: &str) {
    let driver = build_driver(version);
    let values = inputs();
    let mut input = String::new();
    for value in &values {
        input.push_str(&format!("{:016x}\n", value.to_bits()));
    }
    let mut child = Command::new(&driver)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("cannot start float driver");
    let mut stdin = child.stdin.take().expect("driver stdin");
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let output = child.wait_with_output().expect("float driver failed");
    writer
        .join()
        .unwrap()
        .expect("cannot write to float driver");
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).expect("driver output is utf-8");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), values.len());
    let mut mismatches = Vec::new();
    for (value, actual) in values.iter().zip(&lines) {
        let expected = value.to_string();
        if *actual != expected {
            mismatches.push(format!(
                "{:016x}: runtime {:?}, interpreter {:?}",
                value.to_bits(),
                actual,
                expected
            ));
        }
    }
    assert!(
        mismatches.is_empty(),
        "{}: {} of {} values differ, first ones:\n{}",
        version,
        mismatches.len(),
        values.len(),
        mismatches[..mismatches.len().min(20)].join("\n")
    );
}
