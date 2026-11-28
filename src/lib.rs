pub mod ast;
pub mod error;
pub mod interp;
pub mod lexer;
pub mod parser;
pub mod span;
pub mod surface;
pub mod typeck;
pub mod value;

use std::io::Write;

pub const DEFAULT_DEPTH_LIMIT: usize = 20_000;

const EVAL_STACK_SIZE: usize = 256 * 1024 * 1024;

#[derive(Debug)]
pub enum RunError {
    Compile(error::Error),
    Runtime(error::RuntimeError),
}

pub fn compile_source(source: &str) -> Result<ast::Program, error::Error> {
    let tokens = lexer::tokenize(source)?;
    let nodes = parser::parse(&tokens)?;
    let program = surface::build_program(&nodes)?;
    typeck::check(&program)?;
    Ok(program)
}

pub fn check_source(source: &str) -> Result<(), error::Error> {
    compile_source(source).map(|_| ())
}

/// Every `run_source*` function returns the program's exit status: 0 when
/// `main` returns normally, or the code passed to `exit`.
pub fn run_source(source: &str, out: &mut (dyn Write + Send)) -> Result<i32, RunError> {
    run_source_with_limit(source, out, DEFAULT_DEPTH_LIMIT)
}

pub fn run_source_with_args(
    source: &str,
    out: &mut (dyn Write + Send),
    args: &[String],
) -> Result<i32, RunError> {
    run_source_with_limit_and_args(source, out, DEFAULT_DEPTH_LIMIT, args)
}

pub fn run_source_with_limit(
    source: &str,
    out: &mut (dyn Write + Send),
    depth_limit: usize,
) -> Result<i32, RunError> {
    run_source_with_limit_and_args(source, out, depth_limit, &[])
}

/// Like `run_source_with_io`, writing `eprint`/`eprintln` output to the
/// process's standard error.
pub fn run_source_with_limit_and_args(
    source: &str,
    out: &mut (dyn Write + Send),
    depth_limit: usize,
    args: &[String],
) -> Result<i32, RunError> {
    run_source_with_io(source, out, &mut std::io::stderr(), depth_limit, args)
}

pub fn run_source_with_io(
    source: &str,
    out: &mut (dyn Write + Send),
    err: &mut (dyn Write + Send),
    depth_limit: usize,
    args: &[String],
) -> Result<i32, RunError> {
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .stack_size(EVAL_STACK_SIZE)
            .spawn_scoped(scope, || {
                let program = compile_source(source).map_err(RunError::Compile)?;
                interp::run(&program, out, err, depth_limit, args).map_err(RunError::Runtime)
            });
        match handle {
            Ok(handle) => match handle.join() {
                Ok(result) => result,
                Err(_) => Err(RunError::Runtime(error::RuntimeError::anywhere(
                    "interpreter panicked",
                ))),
            },
            Err(start_error) => Err(RunError::Runtime(error::RuntimeError::anywhere(format!(
                "cannot start interpreter thread: {}",
                start_error
            )))),
        }
    })
}
