use std::env;
use std::fs;
use std::io;
use std::io::Write;
use std::process;

use ovo_lang::error;
use ovo_lang::{RunError, compile_source, run_source_with_args};

const USAGE: &str = "Usage:
  ovo run <file.ovo> [argument...]  interpret an ovo program
  ovo check <file.ovo>             parse and type check an ovo program
";

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let code = match args.as_slice() {
        [] => {
            eprintln!("{}", USAGE);
            2
        }
        [flag] if flag == "--help" || flag == "-h" => {
            println!("{}", USAGE);
            0
        }
        [flag] if flag == "--version" || flag == "-V" => {
            println!("ovo 0.1.0");
            0
        }
        [command, file, arguments @ ..] if command.as_str() == "run" => run_file(file, arguments),
        [command, file] if command.as_str() == "check" => check_file(file),
        _ => {
            eprintln!("error: invalid arguments\n{}", USAGE);
            2
        }
    };
    process::exit(code);
}

fn read_source(path: &str) -> Result<String, i32> {
    match fs::read_to_string(path) {
        Ok(source) => Ok(source),
        Err(error) => {
            eprintln!("error: cannot read '{}': {}", path, error);
            Err(1)
        }
    }
}

fn run_file(path: &str, arguments: &[String]) -> i32 {
    let source = match read_source(path) {
        Ok(source) => source,
        Err(code) => return code,
    };
    let mut stdout = io::stdout();
    match run_source_with_args(&source, &mut stdout, arguments) {
        Ok(status) => status,
        Err(RunError::Compile(error)) => {
            eprint!("{}", error::render_compile_error(path, &source, &error));
            1
        }
        Err(RunError::Runtime(error)) => {
            let _ = stdout.flush();
            eprint!("{}", error::render_runtime_error(path, &source, &error));
            1
        }
    }
}

fn check_file(path: &str) -> i32 {
    let source = match read_source(path) {
        Ok(source) => source,
        Err(code) => return code,
    };
    match compile_source(&source) {
        Ok(_) => 0,
        Err(error) => {
            eprint!("{}", error::render_compile_error(path, &source, &error));
            1
        }
    }
}
