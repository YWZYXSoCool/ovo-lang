use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::rc::Rc;

use crate::ast::{
    BinOp, Builtin, Expr, ExprKind, FnDef, MatchCase, MatchLiteral, MatchPattern, Program,
};
use crate::error::{Frame, RuntimeError};
use crate::span::Span;
use crate::value::{EnumObj, StructObj, Value};

enum Flow {
    Value(Value),
    Return(Value),
}

macro_rules! flow_value {
    ($expression:expr) => {
        match $expression? {
            Flow::Value(value) => value,
            Flow::Return(value) => return Ok(Flow::Return(value)),
        }
    };
}

type EnvRef = Rc<RefCell<Env>>;

struct Env {
    vars: HashMap<String, Value>,
    parent: Option<EnvRef>,
}

impl Env {
    fn new(parent: Option<EnvRef>) -> EnvRef {
        Rc::new(RefCell::new(Env {
            vars: HashMap::new(),
            parent,
        }))
    }
}

fn env_get(env: &EnvRef, name: &str) -> Option<Value> {
    let mut current = Some(env.clone());
    while let Some(scope) = current {
        let parent = scope.borrow().parent.clone();
        let found = scope.borrow().vars.get(name).cloned();
        if let Some(value) = found {
            return Some(value);
        }
        current = parent;
    }
    None
}

fn env_define(env: &EnvRef, name: &str, value: Value) {
    env.borrow_mut().vars.insert(name.to_string(), value);
}

fn env_set(env: &EnvRef, name: &str, value: Value) -> bool {
    let mut current = Some(env.clone());
    while let Some(scope) = current {
        let parent = scope.borrow().parent.clone();
        {
            let mut borrowed = scope.borrow_mut();
            if let Some(slot) = borrowed.vars.get_mut(name) {
                *slot = value;
                return true;
            }
        }
        current = parent;
    }
    false
}

struct StructRuntime {
    fields: Vec<String>,
}

struct VariantRuntime {
    enum_name: String,
    payload_count: usize,
}

pub struct Interpreter<'a, 'o> {
    functions: HashMap<&'a str, &'a FnDef>,
    structs: HashMap<&'a str, StructRuntime>,
    variants: HashMap<&'a str, VariantRuntime>,
    globals: EnvRef,
    stack: Vec<Frame>,
    depth_limit: usize,
    out: &'o mut dyn Write,
    err: &'o mut dyn Write,
    exit_status: Option<i32>,
}

/// Runs `main` and returns the process exit status: 0 when `main` returns
/// normally, or the code passed to `exit`.
pub fn run(
    program: &Program,
    out: &mut dyn Write,
    err: &mut dyn Write,
    depth_limit: usize,
    args: &[String],
) -> Result<i32, RuntimeError> {
    let mut interpreter = Interpreter::new(program, out, err, depth_limit);
    let main = match interpreter.functions.get("main") {
        Some(function) => *function,
        None => return Err(RuntimeError::anywhere("missing entry function 'main'")),
    };
    let values = if main.params.is_empty() {
        Vec::new()
    } else {
        let items: Vec<Value> = args
            .iter()
            .map(|argument| Value::Str(Rc::from(argument.as_str())))
            .collect();
        vec![Value::Array(Rc::new(RefCell::new(items)))]
    };
    let result = interpreter.call(main, values, None);
    if let Some(status) = interpreter.exit_status {
        interpreter.flush_streams(None)?;
        return Ok(status);
    }
    match result {
        Ok(_) => {
            interpreter.flush_streams(None)?;
            Ok(0)
        }
        Err(mut error) => {
            let total = interpreter.stack.len();
            error.trace = interpreter.stack.iter().rev().take(32).cloned().collect();
            error.omitted_frames = total.saturating_sub(error.trace.len());
            Err(error)
        }
    }
}

impl<'a, 'o> Interpreter<'a, 'o> {
    fn new(
        program: &'a Program,
        out: &'o mut dyn Write,
        err: &'o mut dyn Write,
        depth_limit: usize,
    ) -> Self {
        let mut functions = HashMap::new();
        for function in &program.functions {
            functions.insert(function.name.as_str(), function);
        }
        let mut structs = HashMap::new();
        for structure in &program.structs {
            let fields = structure
                .fields
                .iter()
                .map(|field| field.name.clone())
                .collect();
            structs.insert(structure.name.as_str(), StructRuntime { fields });
        }
        let mut variants = HashMap::new();
        for enumeration in &program.enums {
            for variant in &enumeration.variants {
                variants.insert(
                    variant.name.as_str(),
                    VariantRuntime {
                        enum_name: enumeration.name.clone(),
                        payload_count: variant.payload.len(),
                    },
                );
            }
        }
        Interpreter {
            functions,
            structs,
            variants,
            globals: Env::new(None),
            stack: Vec::new(),
            depth_limit,
            out,
            err,
            exit_status: None,
        }
    }

    fn flush_streams(&mut self, span: Option<Span>) -> Result<(), RuntimeError> {
        let flushed = self.out.flush().and_then(|()| self.err.flush());
        flushed.map_err(|error| {
            let message = format!("cannot write output: {}", error);
            match span {
                Some(span) => RuntimeError::at(span, message),
                None => RuntimeError::anywhere(message),
            }
        })
    }

    fn field_index(&self, type_name: &str, field: &str, span: Span) -> Result<usize, RuntimeError> {
        let runtime = self
            .structs
            .get(type_name)
            .ok_or_else(|| internal_error(span, format!("unknown struct '{}'", type_name)))?;
        runtime
            .fields
            .iter()
            .position(|name| name == field)
            .ok_or_else(|| {
                internal_error(
                    span,
                    format!("struct '{}' has no field '{}'", type_name, field),
                )
            })
    }

    fn call(
        &mut self,
        function: &'a FnDef,
        args: Vec<Value>,
        callsite: Option<Span>,
    ) -> Result<Value, RuntimeError> {
        if self.stack.len() >= self.depth_limit {
            let span = callsite.unwrap_or(function.span);
            return Err(RuntimeError::at(span, "call stack limit exceeded"));
        }
        let env = Env::new(Some(self.globals.clone()));
        for (param, value) in function.params.iter().zip(args) {
            env_define(&env, &param.name, value);
        }
        self.stack.push(Frame {
            function: function.name.clone(),
            span: callsite,
        });
        let mut last = Value::Unit;
        let length = function.body.len();
        for (index, expression) in function.body.iter().enumerate() {
            match self.eval(expression, &env)? {
                Flow::Value(value) => {
                    if index + 1 == length {
                        last = value;
                    }
                }
                Flow::Return(value) => {
                    self.stack.pop();
                    return Ok(if function.ret.is_unit() {
                        Value::Unit
                    } else {
                        value
                    });
                }
            }
        }
        self.stack.pop();
        if function.ret.is_unit() {
            Ok(Value::Unit)
        } else {
            Ok(last)
        }
    }

    fn eval(&mut self, expr: &Expr, env: &EnvRef) -> Result<Flow, RuntimeError> {
        match &expr.kind {
            ExprKind::Unit => Ok(Flow::Value(Value::Unit)),
            ExprKind::Int(value) => Ok(Flow::Value(Value::Int(*value))),
            ExprKind::Float(value) => Ok(Flow::Value(Value::Float(*value))),
            ExprKind::Bool(value) => Ok(Flow::Value(Value::Bool(*value))),
            ExprKind::Str(text) => Ok(Flow::Value(Value::Str(Rc::from(text.as_str())))),
            ExprKind::Var(name) => self.eval_var(name, expr.span, env),
            ExprKind::Let { name, value, .. } => self.eval_let(name, value, env),
            ExprKind::Set { name, value } => self.eval_set(name, value, env, expr.span),
            ExprKind::If {
                cond,
                then_branch,
                else_branch,
            } => self.eval_if(cond, then_branch, else_branch, env),
            ExprKind::While { cond, body } => self.eval_while(cond, body, env),
            ExprKind::Do(expressions) => self.eval_do(expressions, env),
            ExprKind::Call { name, args } => self.eval_call(name, args, env, expr.span),
            ExprKind::Field { object, field } => self.eval_field(object, field, env, expr.span),
            ExprKind::SetField {
                object,
                field,
                value,
            } => self.eval_set_field(object, field, value, env, expr.span),
            ExprKind::Array(elements) => self.eval_array(elements, env),
            ExprKind::At { array, index } => self.eval_at(array, index, env, expr.span),
            ExprKind::SetAt {
                array,
                index,
                value,
            } => self.eval_set_at(array, index, value, env, expr.span),
            ExprKind::Push { array, value } => self.eval_push(array, value, env),
            ExprKind::Len(value) => self.eval_len(value, env, expr.span),
            ExprKind::ToStr(value) => self.eval_to_str(value, env),
            ExprKind::Print {
                newline,
                stderr,
                template,
                args,
            } => self.eval_print(*newline, *stderr, template, args, env, expr.span),
            ExprKind::Binary { op, operands } => self.eval_binary(*op, operands, env, expr.span),
            ExprKind::And(operands) => self.eval_and(operands, env),
            ExprKind::Or(operands) => self.eval_or(operands, env),
            ExprKind::Not(operand) => self.eval_not(operand, env),
            ExprKind::Builtin { builtin, args } => {
                self.eval_builtin(*builtin, args, env, expr.span)
            }
            ExprKind::Match {
                scrutinee,
                cases,
                else_branch,
            } => self.eval_match(scrutinee, cases, else_branch, env, expr.span),
            ExprKind::Return { value } => {
                let returned = match value {
                    Some(value) => flow_value!(self.eval(value, env)),
                    None => Value::Unit,
                };
                Ok(Flow::Return(returned))
            }
        }
    }

    #[inline(never)]
    fn eval_var(&self, name: &str, span: Span, env: &EnvRef) -> Result<Flow, RuntimeError> {
        match env_get(env, name) {
            Some(value) => Ok(Flow::Value(value)),
            None => Err(RuntimeError::at(
                span,
                format!("undefined variable '{}'", name),
            )),
        }
    }

    #[inline(never)]
    fn eval_let(&mut self, name: &str, value: &Expr, env: &EnvRef) -> Result<Flow, RuntimeError> {
        let evaluated = flow_value!(self.eval(value, env));
        env_define(env, name, evaluated.clone());
        Ok(Flow::Value(evaluated))
    }

    #[inline(never)]
    fn eval_set(
        &mut self,
        name: &str,
        value: &Expr,
        env: &EnvRef,
        span: Span,
    ) -> Result<Flow, RuntimeError> {
        let evaluated = flow_value!(self.eval(value, env));
        if env_set(env, name, evaluated) {
            Ok(Flow::Value(Value::Unit))
        } else {
            Err(RuntimeError::at(
                span,
                format!("undefined variable '{}'", name),
            ))
        }
    }

    #[inline(never)]
    fn eval_if(
        &mut self,
        cond: &Expr,
        then_branch: &Expr,
        else_branch: &Expr,
        env: &EnvRef,
    ) -> Result<Flow, RuntimeError> {
        let condition = flow_value!(self.eval(cond, env));
        let branch = match condition {
            Value::Bool(true) => then_branch,
            Value::Bool(false) => else_branch,
            other => {
                return Err(RuntimeError::at(
                    cond.span,
                    format!("if condition must be bool, found {}", other.display()),
                ));
            }
        };
        let branch_env = Env::new(Some(env.clone()));
        self.eval(branch, &branch_env)
    }

    #[inline(never)]
    fn eval_while(
        &mut self,
        cond: &Expr,
        body: &[Expr],
        env: &EnvRef,
    ) -> Result<Flow, RuntimeError> {
        loop {
            let condition = flow_value!(self.eval(cond, env));
            match condition {
                Value::Bool(true) => {}
                Value::Bool(false) => break,
                other => {
                    return Err(RuntimeError::at(
                        cond.span,
                        format!("while condition must be bool, found {}", other.display()),
                    ));
                }
            }
            let body_env = Env::new(Some(env.clone()));
            for expression in body {
                flow_value!(self.eval(expression, &body_env));
            }
        }
        Ok(Flow::Value(Value::Unit))
    }

    #[inline(never)]
    fn eval_do(&mut self, expressions: &[Expr], env: &EnvRef) -> Result<Flow, RuntimeError> {
        let block_env = Env::new(Some(env.clone()));
        self.eval_body(expressions, &block_env)
    }

    #[inline(never)]
    fn eval_body(&mut self, body: &[Expr], env: &EnvRef) -> Result<Flow, RuntimeError> {
        let mut last = Value::Unit;
        for expression in body {
            last = flow_value!(self.eval(expression, env));
        }
        Ok(Flow::Value(last))
    }

    #[inline(never)]
    fn eval_call(
        &mut self,
        name: &str,
        args: &[Expr],
        env: &EnvRef,
        span: Span,
    ) -> Result<Flow, RuntimeError> {
        let mut values = Vec::with_capacity(args.len());
        for arg in args {
            values.push(flow_value!(self.eval(arg, env)));
        }
        if let Some(function) = self.functions.get(name).copied() {
            self.call(function, values, Some(span)).map(Flow::Value)
        } else if let Some(runtime) = self.structs.get(name) {
            let field_count = runtime.fields.len();
            if values.len() != field_count {
                return Err(RuntimeError::at(
                    span,
                    format!(
                        "struct '{}' expects {} field value(s), found {}",
                        name,
                        field_count,
                        values.len()
                    ),
                ));
            }
            let object = StructObj {
                type_name: name.to_string(),
                fields: values,
            };
            Ok(Flow::Value(Value::Struct(Rc::new(RefCell::new(object)))))
        } else if let Some(runtime) = self.variants.get(name) {
            if values.len() != runtime.payload_count {
                return Err(RuntimeError::at(
                    span,
                    format!(
                        "variant '{}' expects {} payload value(s), found {}",
                        name,
                        runtime.payload_count,
                        values.len()
                    ),
                ));
            }
            let object = EnumObj {
                type_name: runtime.enum_name.clone(),
                variant: name.to_string(),
                payload: values,
            };
            Ok(Flow::Value(Value::Enum(Rc::new(object))))
        } else {
            Err(RuntimeError::at(
                span,
                format!("undefined function, struct or enum variant '{}'", name),
            ))
        }
    }

    #[inline(never)]
    fn eval_field(
        &mut self,
        object: &Expr,
        field: &str,
        env: &EnvRef,
        span: Span,
    ) -> Result<Flow, RuntimeError> {
        let value = flow_value!(self.eval(object, env));
        match value {
            Value::Struct(object) => {
                let type_name = object.borrow().type_name.clone();
                let index = self.field_index(&type_name, field, span)?;
                let borrowed = object.borrow();
                match borrowed.fields.get(index) {
                    Some(value) => Ok(Flow::Value(value.clone())),
                    None => Err(RuntimeError::at(
                        span,
                        format!("struct '{}' has no field '{}'", type_name, field),
                    )),
                }
            }
            other => Err(RuntimeError::at(
                span,
                format!("cannot access field '{}' on {}", field, other.display()),
            )),
        }
    }

    #[inline(never)]
    fn eval_set_field(
        &mut self,
        object: &Expr,
        field: &str,
        value: &Expr,
        env: &EnvRef,
        span: Span,
    ) -> Result<Flow, RuntimeError> {
        let object_value = flow_value!(self.eval(object, env));
        let new_value = flow_value!(self.eval(value, env));
        match object_value {
            Value::Struct(object) => {
                let type_name = object.borrow().type_name.clone();
                let index = self.field_index(&type_name, field, span)?;
                let mut borrowed = object.borrow_mut();
                match borrowed.fields.get_mut(index) {
                    Some(slot) => {
                        *slot = new_value;
                        Ok(Flow::Value(Value::Unit))
                    }
                    None => Err(RuntimeError::at(
                        span,
                        format!("struct '{}' has no field '{}'", type_name, field),
                    )),
                }
            }
            other => Err(RuntimeError::at(
                span,
                format!("cannot access field '{}' on {}", field, other.display()),
            )),
        }
    }

    #[inline(never)]
    fn eval_array(&mut self, elements: &[Expr], env: &EnvRef) -> Result<Flow, RuntimeError> {
        let mut values = Vec::with_capacity(elements.len());
        for element in elements {
            values.push(flow_value!(self.eval(element, env)));
        }
        Ok(Flow::Value(Value::Array(Rc::new(RefCell::new(values)))))
    }

    #[inline(never)]
    fn eval_at(
        &mut self,
        array: &Expr,
        index: &Expr,
        env: &EnvRef,
        span: Span,
    ) -> Result<Flow, RuntimeError> {
        let array_value = flow_value!(self.eval(array, env));
        let index_value = flow_value!(self.eval(index, env));
        let position = match index_value {
            Value::Int(value) => value,
            other => {
                return Err(RuntimeError::at(
                    index.span,
                    format!("array index must be int, found {}", other.display()),
                ));
            }
        };
        let items = match array_value {
            Value::Array(items) => items,
            other => {
                return Err(RuntimeError::at(
                    array.span,
                    format!("cannot index {}", other.display()),
                ));
            }
        };
        if position < 0 {
            return Err(RuntimeError::at(
                span,
                format!("array index {} is out of bounds", position),
            ));
        }
        let borrowed = items.borrow();
        let length = borrowed.len();
        match borrowed.get(position as usize) {
            Some(value) => Ok(Flow::Value(value.clone())),
            None => Err(RuntimeError::at(
                span,
                format!(
                    "array index {} is out of bounds (length {})",
                    position, length
                ),
            )),
        }
    }

    #[inline(never)]
    fn eval_set_at(
        &mut self,
        array: &Expr,
        index: &Expr,
        value: &Expr,
        env: &EnvRef,
        span: Span,
    ) -> Result<Flow, RuntimeError> {
        let array_value = flow_value!(self.eval(array, env));
        let index_value = flow_value!(self.eval(index, env));
        let new_value = flow_value!(self.eval(value, env));
        let position = match index_value {
            Value::Int(value) => value,
            other => {
                return Err(RuntimeError::at(
                    index.span,
                    format!("array index must be int, found {}", other.display()),
                ));
            }
        };
        let items = match array_value {
            Value::Array(items) => items,
            other => {
                return Err(RuntimeError::at(
                    array.span,
                    format!("cannot index {}", other.display()),
                ));
            }
        };
        if position < 0 {
            return Err(RuntimeError::at(
                span,
                format!("array index {} is out of bounds", position),
            ));
        }
        let mut borrowed = items.borrow_mut();
        let length = borrowed.len();
        match borrowed.get_mut(position as usize) {
            Some(slot) => {
                *slot = new_value;
                Ok(Flow::Value(Value::Unit))
            }
            None => Err(RuntimeError::at(
                span,
                format!(
                    "array index {} is out of bounds (length {})",
                    position, length
                ),
            )),
        }
    }

    #[inline(never)]
    fn eval_push(
        &mut self,
        array: &Expr,
        value: &Expr,
        env: &EnvRef,
    ) -> Result<Flow, RuntimeError> {
        let array_value = flow_value!(self.eval(array, env));
        let new_value = flow_value!(self.eval(value, env));
        match array_value {
            Value::Array(items) => {
                items.borrow_mut().push(new_value);
                Ok(Flow::Value(Value::Unit))
            }
            other => Err(RuntimeError::at(
                array.span,
                format!("cannot push into {}", other.display()),
            )),
        }
    }

    #[inline(never)]
    fn eval_len(&mut self, value: &Expr, env: &EnvRef, span: Span) -> Result<Flow, RuntimeError> {
        let evaluated = flow_value!(self.eval(value, env));
        match evaluated {
            Value::Str(text) => Ok(Flow::Value(Value::Int(text.chars().count() as i64))),
            Value::Array(items) => Ok(Flow::Value(Value::Int(items.borrow().len() as i64))),
            other => Err(RuntimeError::at(
                span,
                format!("len expects a string or array, found {}", other.display()),
            )),
        }
    }

    #[inline(never)]
    fn eval_to_str(&mut self, value: &Expr, env: &EnvRef) -> Result<Flow, RuntimeError> {
        let evaluated = flow_value!(self.eval(value, env));
        Ok(Flow::Value(Value::Str(Rc::from(
            evaluated.display().as_str(),
        ))))
    }

    #[inline(never)]
    fn eval_print(
        &mut self,
        newline: bool,
        stderr: bool,
        template: &Expr,
        args: &[Expr],
        env: &EnvRef,
        span: Span,
    ) -> Result<Flow, RuntimeError> {
        let template_value = flow_value!(self.eval(template, env));
        let template_text = match template_value {
            Value::Str(text) => text,
            other => {
                return Err(RuntimeError::at(
                    template.span,
                    format!("print format must be a string, found {}", other.display()),
                ));
            }
        };
        let mut values = Vec::with_capacity(args.len());
        for arg in args {
            values.push(flow_value!(self.eval(arg, env)));
        }
        let text = format_template(&template_text, &values, span)?;
        let written = if stderr {
            // Flush stdout first so interleaved output keeps program order.
            self.out.flush().and_then(|()| {
                if newline {
                    writeln!(self.err, "{}", text)
                } else {
                    write!(self.err, "{}", text)
                }
            })
        } else if newline {
            writeln!(self.out, "{}", text)
        } else {
            write!(self.out, "{}", text)
        };
        written
            .map_err(|error| RuntimeError::at(span, format!("cannot write output: {}", error)))?;
        Ok(Flow::Value(Value::Unit))
    }

    #[inline(never)]
    fn eval_and(&mut self, operands: &[Expr], env: &EnvRef) -> Result<Flow, RuntimeError> {
        for operand in operands {
            match flow_value!(self.eval(operand, env)) {
                Value::Bool(true) => {}
                Value::Bool(false) => return Ok(Flow::Value(Value::Bool(false))),
                other => {
                    return Err(RuntimeError::at(
                        operand.span,
                        format!("and expects bool, found {}", other.display()),
                    ));
                }
            }
        }
        Ok(Flow::Value(Value::Bool(true)))
    }

    #[inline(never)]
    fn eval_or(&mut self, operands: &[Expr], env: &EnvRef) -> Result<Flow, RuntimeError> {
        for operand in operands {
            match flow_value!(self.eval(operand, env)) {
                Value::Bool(false) => {}
                Value::Bool(true) => return Ok(Flow::Value(Value::Bool(true))),
                other => {
                    return Err(RuntimeError::at(
                        operand.span,
                        format!("or expects bool, found {}", other.display()),
                    ));
                }
            }
        }
        Ok(Flow::Value(Value::Bool(false)))
    }

    #[inline(never)]
    fn eval_not(&mut self, operand: &Expr, env: &EnvRef) -> Result<Flow, RuntimeError> {
        let value = flow_value!(self.eval(operand, env));
        match value {
            Value::Bool(inner) => Ok(Flow::Value(Value::Bool(!inner))),
            other => Err(RuntimeError::at(
                operand.span,
                format!("not expects bool, found {}", other.display()),
            )),
        }
    }

    #[inline(never)]
    fn eval_builtin(
        &mut self,
        builtin: Builtin,
        args: &[Expr],
        env: &EnvRef,
        span: Span,
    ) -> Result<Flow, RuntimeError> {
        let mut values = Vec::with_capacity(args.len());
        for arg in args {
            values.push(flow_value!(self.eval(arg, env)));
        }
        if builtin == Builtin::Exit {
            return Err(self.exit(&values[0], span));
        }
        if builtin == Builtin::RunProcess {
            return self.run_process(&values, span).map(Flow::Value);
        }
        apply_builtin(builtin, &values, span).map(Flow::Value)
    }

    /// Runs a program with inherited stdio and returns its exit status
    /// (128 + signal number when it is killed by a signal).
    fn run_process(&mut self, values: &[Value], span: Span) -> Result<Value, RuntimeError> {
        let program = match &values[0] {
            Value::Str(text) => text.clone(),
            other => {
                return Err(builtin_type_error(
                    "run-process",
                    "a program string",
                    other,
                    span,
                ));
            }
        };
        let args: Vec<String> = match &values[1] {
            Value::Array(items) => items
                .borrow()
                .iter()
                .map(|item| match item {
                    Value::Str(text) => text.to_string(),
                    other => other.display(),
                })
                .collect(),
            other => {
                return Err(builtin_type_error(
                    "run-process",
                    "an argument array",
                    other,
                    span,
                ));
            }
        };
        self.flush_streams(Some(span))?;
        let status = std::process::Command::new(program.as_ref())
            .args(&args)
            .status()
            .map_err(|error| {
                RuntimeError::at(
                    span,
                    format!("cannot run process '{}': {}", program.as_ref(), error),
                )
            })?;
        Ok(Value::Int(exit_code(status)))
    }

    /// Records the exit status and returns the error used to unwind the
    /// interpreter; `run` reports the status instead of the error.
    fn exit(&mut self, code: &Value, span: Span) -> RuntimeError {
        let code = match code {
            Value::Int(code) => *code,
            other => return builtin_type_error("exit", "an int status", other, span),
        };
        if !(0..=255).contains(&code) {
            return RuntimeError::at(
                span,
                format!("exit status must be between 0 and 255, found {}", code),
            );
        }
        self.exit_status = Some(code as i32);
        RuntimeError::at(span, "program exited")
    }

    #[inline(never)]
    fn eval_match(
        &mut self,
        scrutinee: &Expr,
        cases: &[MatchCase],
        else_branch: &Option<Vec<Expr>>,
        env: &EnvRef,
        span: Span,
    ) -> Result<Flow, RuntimeError> {
        let value = flow_value!(self.eval(scrutinee, env));
        if let Value::Enum(object) = &value {
            if let Some(case) = cases.iter().find(|case| {
                matches!(
                    &case.pattern,
                    MatchPattern::Variant(name) if name.as_str() == object.variant.as_str()
                )
            }) {
                if case.bindings.len() != object.payload.len() {
                    return Err(internal_error(
                        span,
                        format!(
                            "variant '{}' binding count does not match its payload",
                            object.variant
                        ),
                    ));
                }
                let case_env = Env::new(Some(env.clone()));
                for (binding, payload) in case.bindings.iter().zip(object.payload.iter()) {
                    env_define(&case_env, &binding.name, payload.clone());
                }
                return self.eval_body(&case.body, &case_env);
            }
        } else {
            for case in cases {
                if let MatchPattern::Literal(literal) = &case.pattern
                    && values_equal(&literal_value(literal), &value)
                {
                    let case_env = Env::new(Some(env.clone()));
                    return self.eval_body(&case.body, &case_env);
                }
            }
        }
        if let Some(body) = else_branch {
            let block_env = Env::new(Some(env.clone()));
            return self.eval_body(body, &block_env);
        }
        Err(RuntimeError::at(
            span,
            format!("no match case for {} and no else branch", value.display()),
        ))
    }

    #[inline(never)]
    fn eval_binary(
        &mut self,
        op: BinOp,
        operands: &[Expr],
        env: &EnvRef,
        span: Span,
    ) -> Result<Flow, RuntimeError> {
        let mut values = Vec::with_capacity(operands.len());
        for operand in operands {
            values.push(flow_value!(self.eval(operand, env)));
        }
        match op {
            BinOp::Add => add_values(&values, span).map(Flow::Value),
            BinOp::Sub => sub_values(&values, span).map(Flow::Value),
            BinOp::Mul => mul_values(&values, span).map(Flow::Value),
            BinOp::Div => div_values(&values, span).map(Flow::Value),
            BinOp::Mod => mod_values(&values, span).map(Flow::Value),
            BinOp::Eq => {
                require_two(&values, op, span)?;
                Ok(Flow::Value(Value::Bool(values_equal(
                    &values[0], &values[1],
                ))))
            }
            BinOp::Ne => {
                require_two(&values, op, span)?;
                Ok(Flow::Value(Value::Bool(!values_equal(
                    &values[0], &values[1],
                ))))
            }
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                require_two(&values, op, span)?;
                Ok(Flow::Value(Value::Bool(ordered_compare(
                    op, &values[0], &values[1], span,
                )?)))
            }
        }
    }
}

fn literal_value(literal: &MatchLiteral) -> Value {
    match literal {
        MatchLiteral::Unit => Value::Unit,
        MatchLiteral::Int(value) => Value::Int(*value),
        MatchLiteral::Float(value) => Value::Float(*value),
        MatchLiteral::Bool(value) => Value::Bool(*value),
        MatchLiteral::Str(text) => Value::Str(Rc::from(text.as_str())),
    }
}

fn builtin_type_error(name: &str, expected: &str, value: &Value, span: Span) -> RuntimeError {
    RuntimeError::at(
        span,
        format!("{} expects {}, found {}", name, expected, value.display()),
    )
}

fn builtin_int(value: &Value, name: &str, span: Span) -> Result<i64, RuntimeError> {
    match value {
        Value::Int(inner) => Ok(*inner),
        other => Err(builtin_type_error(name, "an int index", other, span)),
    }
}

fn apply_builtin(builtin: Builtin, values: &[Value], span: Span) -> Result<Value, RuntimeError> {
    let name = builtin.name();
    match builtin {
        Builtin::Abs => match &values[0] {
            Value::Int(value) => value
                .checked_abs()
                .map(Value::Int)
                .ok_or_else(|| overflow_error(span)),
            Value::Float(value) => Ok(Value::Float(value.abs())),
            other => Err(builtin_type_error(name, "int or float", other, span)),
        },
        Builtin::Min | Builtin::Max => {
            let use_min = builtin == Builtin::Min;
            match &values[0] {
                Value::Int(first) => {
                    let mut best = *first;
                    for value in &values[1..] {
                        match value {
                            Value::Int(inner) => {
                                if (use_min && *inner < best) || (!use_min && *inner > best) {
                                    best = *inner;
                                }
                            }
                            other => {
                                return Err(builtin_type_error(name, "int operands", other, span));
                            }
                        }
                    }
                    Ok(Value::Int(best))
                }
                Value::Float(first) => {
                    let mut best = *first;
                    for value in &values[1..] {
                        match value {
                            Value::Float(inner) => {
                                best = if use_min {
                                    best.min(*inner)
                                } else {
                                    best.max(*inner)
                                };
                            }
                            other => {
                                return Err(builtin_type_error(
                                    name,
                                    "float operands",
                                    other,
                                    span,
                                ));
                            }
                        }
                    }
                    Ok(Value::Float(best))
                }
                other => Err(builtin_type_error(
                    name,
                    "int or float operands",
                    other,
                    span,
                )),
            }
        }
        Builtin::Sqrt => match &values[0] {
            Value::Int(value) => Ok(Value::Float((*value as f64).sqrt())),
            Value::Float(value) => Ok(Value::Float(value.sqrt())),
            other => Err(builtin_type_error(name, "int or float", other, span)),
        },
        Builtin::Upper => match &values[0] {
            Value::Str(text) => Ok(Value::Str(Rc::from(text.to_uppercase()))),
            other => Err(builtin_type_error(name, "a string", other, span)),
        },
        Builtin::Lower => match &values[0] {
            Value::Str(text) => Ok(Value::Str(Rc::from(text.to_lowercase()))),
            other => Err(builtin_type_error(name, "a string", other, span)),
        },
        Builtin::Trim => match &values[0] {
            Value::Str(text) => Ok(Value::Str(Rc::from(text.trim()))),
            other => Err(builtin_type_error(name, "a string", other, span)),
        },
        Builtin::Chars => match &values[0] {
            Value::Str(text) => {
                let chars: Vec<Value> = text
                    .chars()
                    .map(|ch| Value::Str(Rc::from(ch.to_string())))
                    .collect();
                Ok(Value::Array(Rc::new(RefCell::new(chars))))
            }
            other => Err(builtin_type_error(name, "a string", other, span)),
        },
        Builtin::Whitespace => match &values[0] {
            Value::Str(text) => Ok(Value::Bool(
                !text.is_empty() && text.chars().all(|ch| ch.is_whitespace()),
            )),
            other => Err(builtin_type_error(name, "a string", other, span)),
        },
        Builtin::Contains => match (&values[0], &values[1]) {
            (Value::Str(text), Value::Str(needle)) => {
                Ok(Value::Bool(text.contains(needle.as_ref())))
            }
            (Value::Str(_), other) => Err(builtin_type_error(name, "a string needle", other, span)),
            (Value::Array(items), needle) => {
                let items = items.borrow();
                Ok(Value::Bool(
                    items.iter().any(|item| values_equal(item, needle)),
                ))
            }
            (other, _) => Err(builtin_type_error(
                name,
                "a string or array container",
                other,
                span,
            )),
        },
        Builtin::StartsWith | Builtin::EndsWith => match (&values[0], &values[1]) {
            (Value::Str(text), Value::Str(affix)) => {
                let matches = if builtin == Builtin::StartsWith {
                    text.starts_with(affix.as_ref())
                } else {
                    text.ends_with(affix.as_ref())
                };
                Ok(Value::Bool(matches))
            }
            (first, second) => Err(RuntimeError::at(
                span,
                format!(
                    "{} expects string arguments, found {} and {}",
                    name,
                    first.display(),
                    second.display()
                ),
            )),
        },
        Builtin::Split => match (&values[0], &values[1]) {
            (Value::Str(text), Value::Str(separator)) => {
                if separator.is_empty() {
                    return Err(RuntimeError::at(span, "split separator cannot be empty"));
                }
                let parts: Vec<Value> = text
                    .split(separator.as_ref())
                    .map(|part| Value::Str(Rc::from(part)))
                    .collect();
                Ok(Value::Array(Rc::new(RefCell::new(parts))))
            }
            (first, second) => Err(RuntimeError::at(
                span,
                format!(
                    "{} expects string arguments, found {} and {}",
                    name,
                    first.display(),
                    second.display()
                ),
            )),
        },
        Builtin::Join => match (&values[0], &values[1]) {
            (Value::Array(items), Value::Str(separator)) => {
                let items = items.borrow();
                let mut output = String::new();
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        output.push_str(separator);
                    }
                    match item {
                        Value::Str(text) => output.push_str(text),
                        other => {
                            return Err(builtin_type_error(
                                name,
                                "an array of strings",
                                other,
                                span,
                            ));
                        }
                    }
                }
                Ok(Value::Str(Rc::from(output)))
            }
            (first, second) => Err(RuntimeError::at(
                span,
                format!(
                    "{} expects an array and a string separator, found {} and {}",
                    name,
                    first.display(),
                    second.display()
                ),
            )),
        },
        Builtin::Replace => match (&values[0], &values[1], &values[2]) {
            (Value::Str(text), Value::Str(from), Value::Str(to)) => {
                if from.is_empty() {
                    return Err(RuntimeError::at(span, "replace source cannot be empty"));
                }
                Ok(Value::Str(Rc::from(
                    text.replace(from.as_ref(), to.as_ref()),
                )))
            }
            _ => Err(RuntimeError::at(
                span,
                format!("{} expects three string arguments", name),
            )),
        },
        Builtin::Insert => {
            let array = match &values[0] {
                Value::Array(items) => items,
                other => return Err(builtin_type_error(name, "an array", other, span)),
            };
            let position = builtin_int(&values[1], name, span)?;
            let mut items = array.borrow_mut();
            let length = items.len() as i64;
            if position < 0 || position > length {
                return Err(RuntimeError::at(
                    span,
                    format!(
                        "insert index {} is out of bounds (length {})",
                        position, length
                    ),
                ));
            }
            items.insert(position as usize, values[2].clone());
            Ok(Value::Unit)
        }
        Builtin::Remove => {
            let array = match &values[0] {
                Value::Array(items) => items,
                other => return Err(builtin_type_error(name, "an array", other, span)),
            };
            let position = builtin_int(&values[1], name, span)?;
            let mut items = array.borrow_mut();
            let length = items.len() as i64;
            if position < 0 || position >= length {
                return Err(RuntimeError::at(
                    span,
                    format!(
                        "remove index {} is out of bounds (length {})",
                        position, length
                    ),
                ));
            }
            items.remove(position as usize);
            Ok(Value::Unit)
        }
        Builtin::Slice => {
            let array = match &values[0] {
                Value::Array(items) => items,
                other => return Err(builtin_type_error(name, "an array", other, span)),
            };
            let start = builtin_int(&values[1], name, span)?;
            let end = builtin_int(&values[2], name, span)?;
            let items = array.borrow();
            let length = items.len() as i64;
            if start < 0 || end < start || end > length {
                return Err(RuntimeError::at(
                    span,
                    format!(
                        "slice range {}..{} is out of bounds (length {})",
                        start, end, length
                    ),
                ));
            }
            let part: Vec<Value> = items[start as usize..end as usize].to_vec();
            Ok(Value::Array(Rc::new(RefCell::new(part))))
        }
        Builtin::ParseInt => match &values[0] {
            Value::Str(text) => match text.parse::<i64>() {
                Ok(parsed) => Ok(Value::Int(parsed)),
                Err(_) => Err(RuntimeError::at(
                    span,
                    format!("cannot parse {:?} as int", text.as_ref()),
                )),
            },
            other => Err(builtin_type_error(name, "a string", other, span)),
        },
        Builtin::ParseFloat => match &values[0] {
            Value::Str(text) => match text.parse::<f64>() {
                Ok(parsed) => Ok(Value::Float(parsed)),
                Err(_) => Err(RuntimeError::at(
                    span,
                    format!("cannot parse {:?} as float", text.as_ref()),
                )),
            },
            other => Err(builtin_type_error(name, "a string", other, span)),
        },
        Builtin::ToInt => match &values[0] {
            Value::Float(value) => {
                if !value.is_finite() {
                    return Err(RuntimeError::at(
                        span,
                        format!("cannot convert {} to int: not a finite float", value),
                    ));
                }
                let truncated = value.trunc();
                let lower = i64::MIN as f64;
                let upper = i64::MAX as f64;
                if truncated < lower || truncated >= upper {
                    return Err(RuntimeError::at(
                        span,
                        format!("cannot convert {} to int: out of range", value),
                    ));
                }
                Ok(Value::Int(truncated as i64))
            }
            other => Err(builtin_type_error(name, "a float", other, span)),
        },
        Builtin::ToFloat => match &values[0] {
            Value::Int(value) => Ok(Value::Float(*value as f64)),
            other => Err(builtin_type_error(name, "an int", other, span)),
        },
        Builtin::ReadFile => match &values[0] {
            Value::Str(path) => {
                let contents = std::fs::read_to_string(path.as_ref()).map_err(|error| {
                    RuntimeError::at(
                        span,
                        format!("cannot read file '{}': {}", path.as_ref(), error),
                    )
                })?;
                Ok(Value::Str(Rc::from(contents)))
            }
            other => Err(builtin_type_error(name, "a file path string", other, span)),
        },
        Builtin::WriteFile => match (&values[0], &values[1]) {
            (Value::Str(path), Value::Str(text)) => {
                std::fs::write(path.as_ref(), text.as_bytes()).map_err(|error| {
                    RuntimeError::at(
                        span,
                        format!("cannot write file '{}': {}", path.as_ref(), error),
                    )
                })?;
                Ok(Value::Unit)
            }
            (first, second) => Err(RuntimeError::at(
                span,
                format!(
                    "{} expects a file path and a string, found {} and {}",
                    name,
                    first.display(),
                    second.display()
                ),
            )),
        },
        Builtin::AppendFile => match (&values[0], &values[1]) {
            (Value::Str(path), Value::Str(text)) => {
                let mut file = OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open(path.as_ref())
                    .map_err(|error| {
                        RuntimeError::at(
                            span,
                            format!("cannot append to file '{}': {}", path.as_ref(), error),
                        )
                    })?;
                file.write_all(text.as_bytes()).map_err(|error| {
                    RuntimeError::at(
                        span,
                        format!("cannot append to file '{}': {}", path.as_ref(), error),
                    )
                })?;
                Ok(Value::Unit)
            }
            (first, second) => Err(RuntimeError::at(
                span,
                format!(
                    "{} expects a file path and a string, found {} and {}",
                    name,
                    first.display(),
                    second.display()
                ),
            )),
        },
        Builtin::ReadLines => match &values[0] {
            Value::Str(path) => {
                let contents = std::fs::read_to_string(path.as_ref()).map_err(|error| {
                    RuntimeError::at(
                        span,
                        format!("cannot read file '{}': {}", path.as_ref(), error),
                    )
                })?;
                let lines: Vec<Value> = contents
                    .lines()
                    .map(|line| Value::Str(Rc::from(line)))
                    .collect();
                Ok(Value::Array(Rc::new(RefCell::new(lines))))
            }
            other => Err(builtin_type_error(name, "a file path string", other, span)),
        },
        Builtin::FileExists => match &values[0] {
            Value::Str(path) => Ok(Value::Bool(Path::new(path.as_ref()).is_file())),
            other => Err(builtin_type_error(name, "a file path string", other, span)),
        },
        Builtin::RemoveFile => match &values[0] {
            Value::Str(path) => {
                std::fs::remove_file(path.as_ref()).map_err(|error| {
                    RuntimeError::at(
                        span,
                        format!("cannot remove file '{}': {}", path.as_ref(), error),
                    )
                })?;
                Ok(Value::Unit)
            }
            other => Err(builtin_type_error(name, "a file path string", other, span)),
        },
        Builtin::Bytes => match &values[0] {
            Value::Str(text) => {
                let items = text.bytes().map(|byte| Value::Int(byte as i64)).collect();
                Ok(Value::Array(Rc::new(RefCell::new(items))))
            }
            other => Err(builtin_type_error(name, "a string", other, span)),
        },
        Builtin::Ord => match &values[0] {
            Value::Str(text) => {
                let mut chars = text.chars();
                match (chars.next(), chars.next()) {
                    (Some(ch), None) => Ok(Value::Int(ch as i64)),
                    _ => Err(RuntimeError::at(
                        span,
                        format!(
                            "ord expects a single-character string, found {} character(s)",
                            text.chars().count()
                        ),
                    )),
                }
            }
            other => Err(builtin_type_error(name, "a string", other, span)),
        },
        Builtin::Chr => match &values[0] {
            Value::Int(code) => u32::try_from(*code)
                .ok()
                .and_then(char::from_u32)
                .map(|ch| Value::Str(Rc::from(ch.to_string().as_str())))
                .ok_or_else(|| {
                    RuntimeError::at(
                        span,
                        format!("chr expects a Unicode scalar value, found {}", code),
                    )
                }),
            other => Err(builtin_type_error(name, "an int code point", other, span)),
        },
        Builtin::RunProcess => Err(internal_error(
            span,
            "run-process must be handled by the interpreter",
        )),
        Builtin::Exit => Err(internal_error(
            span,
            "exit must be handled by the interpreter",
        )),
    }
}

#[cfg(unix)]
fn exit_code(status: std::process::ExitStatus) -> i64 {
    use std::os::unix::process::ExitStatusExt;
    match (status.code(), status.signal()) {
        (Some(code), _) => code as i64,
        (None, Some(signal)) => 128 + signal as i64,
        (None, None) => -1,
    }
}

#[cfg(not(unix))]
fn exit_code(status: std::process::ExitStatus) -> i64 {
    status.code().map_or(-1, |code| code as i64)
}

fn internal_error(span: Span, message: impl Into<String>) -> RuntimeError {
    RuntimeError::at(
        span,
        format!("internal interpreter error: {}", message.into()),
    )
}

fn overflow_error(span: Span) -> RuntimeError {
    RuntimeError::at(span, "integer overflow")
}

fn require_two(values: &[Value], op: BinOp, span: Span) -> Result<(), RuntimeError> {
    if values.len() != 2 {
        return Err(RuntimeError::at(
            span,
            format!("operator '{}' expects exactly 2 operands", op.symbol()),
        ));
    }
    Ok(())
}

fn add_values(values: &[Value], span: Span) -> Result<Value, RuntimeError> {
    let first = values
        .first()
        .ok_or_else(|| internal_error(span, "operator '+' received no operands"))?;
    match first {
        Value::Int(_) => {
            let mut total: i64 = 0;
            for value in values {
                match value {
                    Value::Int(inner) => {
                        total = total
                            .checked_add(*inner)
                            .ok_or_else(|| overflow_error(span))?;
                    }
                    _ => return Err(internal_error(span, "operator '+' received mixed operands")),
                }
            }
            Ok(Value::Int(total))
        }
        Value::Float(_) => {
            let mut total: f64 = 0.0;
            for value in values {
                match value {
                    Value::Float(inner) => total += *inner,
                    _ => return Err(internal_error(span, "operator '+' received mixed operands")),
                }
            }
            Ok(Value::Float(total))
        }
        Value::Str(_) => {
            let mut text = String::new();
            for value in values {
                match value {
                    Value::Str(inner) => text.push_str(inner),
                    _ => return Err(internal_error(span, "operator '+' received mixed operands")),
                }
            }
            Ok(Value::Str(Rc::from(text.as_str())))
        }
        other => Err(internal_error(
            span,
            format!("operator '+' does not support {}", other.display()),
        )),
    }
}

fn sub_values(values: &[Value], span: Span) -> Result<Value, RuntimeError> {
    if values.len() == 1 {
        return match &values[0] {
            Value::Int(value) => value
                .checked_neg()
                .map(Value::Int)
                .ok_or_else(|| overflow_error(span)),
            Value::Float(value) => Ok(Value::Float(-*value)),
            other => Err(internal_error(
                span,
                format!("operator '-' does not support {}", other.display()),
            )),
        };
    }
    if values.len() != 2 {
        return Err(internal_error(
            span,
            "operator '-' received an unexpected number of operands",
        ));
    }
    match (&values[0], &values[1]) {
        (Value::Int(left), Value::Int(right)) => left
            .checked_sub(*right)
            .map(Value::Int)
            .ok_or_else(|| overflow_error(span)),
        (Value::Float(left), Value::Float(right)) => Ok(Value::Float(left - right)),
        _ => Err(internal_error(
            span,
            "operator '-' received incompatible operands",
        )),
    }
}

fn mul_values(values: &[Value], span: Span) -> Result<Value, RuntimeError> {
    let first = values
        .first()
        .ok_or_else(|| internal_error(span, "operator '*' received no operands"))?;
    match first {
        Value::Int(_) => {
            let mut product: i64 = 1;
            for value in values {
                match value {
                    Value::Int(inner) => {
                        product = product
                            .checked_mul(*inner)
                            .ok_or_else(|| overflow_error(span))?;
                    }
                    _ => return Err(internal_error(span, "operator '*' received mixed operands")),
                }
            }
            Ok(Value::Int(product))
        }
        Value::Float(_) => {
            let mut product: f64 = 1.0;
            for value in values {
                match value {
                    Value::Float(inner) => product *= *inner,
                    _ => return Err(internal_error(span, "operator '*' received mixed operands")),
                }
            }
            Ok(Value::Float(product))
        }
        other => Err(internal_error(
            span,
            format!("operator '*' does not support {}", other.display()),
        )),
    }
}

fn div_values(values: &[Value], span: Span) -> Result<Value, RuntimeError> {
    require_two(values, BinOp::Div, span)?;
    match (&values[0], &values[1]) {
        (Value::Int(left), Value::Int(right)) => {
            if *right == 0 {
                return Err(RuntimeError::at(span, "division by zero"));
            }
            left.checked_div(*right)
                .map(Value::Int)
                .ok_or_else(|| overflow_error(span))
        }
        (Value::Float(left), Value::Float(right)) => Ok(Value::Float(left / right)),
        _ => Err(internal_error(
            span,
            "operator '/' received incompatible operands",
        )),
    }
}

fn mod_values(values: &[Value], span: Span) -> Result<Value, RuntimeError> {
    require_two(values, BinOp::Mod, span)?;
    match (&values[0], &values[1]) {
        (Value::Int(left), Value::Int(right)) => {
            if *right == 0 {
                return Err(RuntimeError::at(span, "division by zero"));
            }
            left.checked_rem(*right)
                .map(Value::Int)
                .ok_or_else(|| overflow_error(span))
        }
        (Value::Float(left), Value::Float(right)) => Ok(Value::Float(left % right)),
        _ => Err(internal_error(
            span,
            "operator '%' received incompatible operands",
        )),
    }
}

fn values_equal(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Unit, Value::Unit) => true,
        (Value::Int(a), Value::Int(b)) => a == b,
        (Value::Float(a), Value::Float(b)) => a == b,
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::Str(a), Value::Str(b)) => a == b,
        (Value::Array(a), Value::Array(b)) => {
            let a = a.borrow();
            let b = b.borrow();
            a.len() == b.len()
                && a.iter()
                    .zip(b.iter())
                    .all(|(left, right)| values_equal(left, right))
        }
        (Value::Struct(a), Value::Struct(b)) => {
            let a = a.borrow();
            let b = b.borrow();
            a.type_name == b.type_name
                && a.fields.len() == b.fields.len()
                && a.fields
                    .iter()
                    .zip(b.fields.iter())
                    .all(|(left, right)| values_equal(left, right))
        }
        (Value::Enum(a), Value::Enum(b)) => {
            a.type_name == b.type_name
                && a.variant == b.variant
                && a.payload.len() == b.payload.len()
                && a.payload
                    .iter()
                    .zip(b.payload.iter())
                    .all(|(left, right)| values_equal(left, right))
        }
        _ => false,
    }
}

fn ordered_compare(
    op: BinOp,
    left: &Value,
    right: &Value,
    span: Span,
) -> Result<bool, RuntimeError> {
    match (left, right) {
        (Value::Int(a), Value::Int(b)) => Ok(match op {
            BinOp::Lt => a < b,
            BinOp::Le => a <= b,
            BinOp::Gt => a > b,
            BinOp::Ge => a >= b,
            _ => {
                return Err(internal_error(
                    span,
                    "ordered_compare received a non-ordering operator",
                ));
            }
        }),
        (Value::Float(a), Value::Float(b)) => Ok(match op {
            BinOp::Lt => a < b,
            BinOp::Le => a <= b,
            BinOp::Gt => a > b,
            BinOp::Ge => a >= b,
            _ => {
                return Err(internal_error(
                    span,
                    "ordered_compare received a non-ordering operator",
                ));
            }
        }),
        (Value::Str(a), Value::Str(b)) => Ok(match op {
            BinOp::Lt => a.as_ref() < b.as_ref(),
            BinOp::Le => a.as_ref() <= b.as_ref(),
            BinOp::Gt => a.as_ref() > b.as_ref(),
            BinOp::Ge => a.as_ref() >= b.as_ref(),
            _ => {
                return Err(internal_error(
                    span,
                    "ordered_compare received a non-ordering operator",
                ));
            }
        }),
        _ => Err(internal_error(span, "cannot compare incompatible values")),
    }
}

fn format_template(template: &str, args: &[Value], span: Span) -> Result<String, RuntimeError> {
    let mut output = String::new();
    let mut chars = template.chars().peekable();
    let mut used = 0usize;
    while let Some(ch) = chars.next() {
        match ch {
            '{' => match chars.peek().copied() {
                Some('{') => {
                    chars.next();
                    output.push('{');
                }
                Some('}') => {
                    chars.next();
                    let value = args.get(used).ok_or_else(|| {
                        RuntimeError::at(
                            span,
                            format!(
                                "not enough arguments for format string: placeholder {} has no argument",
                                used + 1
                            ),
                        )
                    })?;
                    output.push_str(&value.display());
                    used += 1;
                }
                _ => {
                    return Err(RuntimeError::at(
                        span,
                        "unmatched '{' in format string; use '{{' for a literal brace",
                    ));
                }
            },
            '}' => match chars.peek().copied() {
                Some('}') => {
                    chars.next();
                    output.push('}');
                }
                _ => {
                    return Err(RuntimeError::at(
                        span,
                        "unmatched '}' in format string; use '}}' for a literal brace",
                    ));
                }
            },
            other => output.push(other),
        }
    }
    if used != args.len() {
        return Err(RuntimeError::at(
            span,
            format!(
                "format string has {} placeholder(s) but {} argument(s) were given",
                used,
                args.len()
            ),
        ));
    }
    Ok(output)
}
