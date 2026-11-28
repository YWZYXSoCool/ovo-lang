use std::collections::{HashMap, HashSet};

use crate::ast::{
    BinOp, Builtin, Expr, ExprKind, FnDef, MatchCase, MatchLiteral, MatchPattern, Program, TypeExpr,
};
use crate::error::Error;
use crate::span::Span;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ty {
    Int,
    Float,
    Bool,
    String,
    Unit,
    Never,
    Array(Box<Ty>),
    Struct(String),
    Enum(String),
}

impl Ty {
    pub fn show(&self) -> String {
        match self {
            Ty::Int => "int".to_string(),
            Ty::Float => "float".to_string(),
            Ty::Bool => "bool".to_string(),
            Ty::String => "string".to_string(),
            Ty::Unit => "Unit".to_string(),
            Ty::Never => "!".to_string(),
            Ty::Array(inner) => format!("(array {})", inner.show()),
            Ty::Struct(name) => name.clone(),
            Ty::Enum(name) => name.clone(),
        }
    }
}

fn primitive_type(name: &str) -> Option<Ty> {
    match name {
        "int" | "Int" => Some(Ty::Int),
        "float" | "Float" => Some(Ty::Float),
        "bool" | "Bool" => Some(Ty::Bool),
        "string" | "String" => Some(Ty::String),
        "unit" | "Unit" => Some(Ty::Unit),
        _ => None,
    }
}

fn is_primitive_type_name(name: &str) -> bool {
    primitive_type(name).is_some()
}

fn resolve_type(
    expr: &TypeExpr,
    struct_names: &HashSet<String>,
    enum_names: &HashSet<String>,
) -> Result<Ty, Error> {
    if expr.name == "array" {
        if expr.args.len() != 1 {
            return Err(Error::at(
                expr.span,
                "type (array T) takes exactly one element type",
            ));
        }
        return Ok(Ty::Array(Box::new(resolve_type(
            &expr.args[0],
            struct_names,
            enum_names,
        )?)));
    }
    if !expr.args.is_empty() {
        return Err(Error::at(
            expr.span,
            format!("unknown type constructor '{}'", expr.name),
        ));
    }
    if let Some(ty) = primitive_type(&expr.name) {
        return Ok(ty);
    }
    if struct_names.contains(&expr.name) {
        return Ok(Ty::Struct(expr.name.clone()));
    }
    if enum_names.contains(&expr.name) {
        return Ok(Ty::Enum(expr.name.clone()));
    }
    Err(Error::at(
        expr.span,
        format!("unknown type '{}'", expr.name),
    ))
}

#[derive(Clone)]
struct FnSig {
    params: Vec<Ty>,
    ret: Ty,
    span: Span,
}

#[derive(Clone)]
struct StructInfo {
    fields: Vec<(String, Ty)>,
}

#[derive(Clone)]
struct EnumInfo {
    variants: Vec<(String, Vec<Ty>)>,
}

fn match_literal_type(literal: &MatchLiteral) -> Ty {
    match literal {
        MatchLiteral::Unit => Ty::Unit,
        MatchLiteral::Int(_) => Ty::Int,
        MatchLiteral::Float(_) => Ty::Float,
        MatchLiteral::Bool(_) => Ty::Bool,
        MatchLiteral::Str(_) => Ty::String,
    }
}

fn combine_match_types(left: Ty, right: Ty, span: Span) -> Result<Ty, Error> {
    Ok(match (left, right) {
        (Ty::Never, Ty::Never) => Ty::Never,
        (Ty::Never, other) => other,
        (other, Ty::Never) => other,
        (left, right) if left == right => left,
        (left, right) => {
            return Err(Error::at(
                span,
                format!(
                    "match arms have different types: {} and {}",
                    left.show(),
                    right.show()
                ),
            ));
        }
    })
}

pub fn check(program: &Program) -> Result<(), Error> {
    let mut function_spans: HashMap<String, Span> = HashMap::new();
    for function in &program.functions {
        if function_spans
            .insert(function.name.clone(), function.span)
            .is_some()
        {
            return Err(Error::at(
                function.span,
                format!("function '{}' is defined more than once", function.name),
            ));
        }
    }

    let mut struct_names: HashSet<String> = HashSet::new();
    for structure in &program.structs {
        if is_primitive_type_name(&structure.name) {
            return Err(Error::at(
                structure.span,
                format!(
                    "struct name '{}' conflicts with the built-in type '{}'",
                    structure.name, structure.name
                ),
            ));
        }
        if !struct_names.insert(structure.name.clone()) {
            return Err(Error::at(
                structure.span,
                format!("struct '{}' is defined more than once", structure.name),
            ));
        }
        if function_spans.contains_key(&structure.name) {
            return Err(Error::at(
                structure.span,
                format!(
                    "name '{}' is defined as both a function and a struct",
                    structure.name
                ),
            ));
        }
    }
    let mut enum_names: HashSet<String> = HashSet::new();
    for enumeration in &program.enums {
        if is_primitive_type_name(&enumeration.name) {
            return Err(Error::at(
                enumeration.span,
                format!(
                    "enum name '{}' conflicts with the built-in type '{}'",
                    enumeration.name, enumeration.name
                ),
            ));
        }
        if !enum_names.insert(enumeration.name.clone()) {
            return Err(Error::at(
                enumeration.span,
                format!("enum '{}' is defined more than once", enumeration.name),
            ));
        }
        if function_spans.contains_key(&enumeration.name) {
            return Err(Error::at(
                enumeration.span,
                format!(
                    "name '{}' is defined as both a function and an enum",
                    enumeration.name
                ),
            ));
        }
        if struct_names.contains(&enumeration.name) {
            return Err(Error::at(
                enumeration.span,
                format!(
                    "name '{}' is defined as both a struct and an enum",
                    enumeration.name
                ),
            ));
        }
    }
    for function in &program.functions {
        if struct_names.contains(&function.name) {
            return Err(Error::at(
                function.span,
                format!(
                    "name '{}' is defined as both a function and a struct",
                    function.name
                ),
            ));
        }
        if enum_names.contains(&function.name) {
            return Err(Error::at(
                function.span,
                format!(
                    "name '{}' is defined as both a function and an enum",
                    function.name
                ),
            ));
        }
    }

    let mut structs: HashMap<String, StructInfo> = HashMap::new();
    for structure in &program.structs {
        let mut fields = Vec::new();
        let mut seen = HashSet::new();
        for field in &structure.fields {
            if !seen.insert(field.name.clone()) {
                return Err(Error::at(
                    field.span,
                    format!(
                        "struct '{}' has duplicate field '{}'",
                        structure.name, field.name
                    ),
                ));
            }
            let ty = resolve_type(&field.ty, &struct_names, &enum_names)?;
            fields.push((field.name.clone(), ty));
        }
        structs.insert(structure.name.clone(), StructInfo { fields });
    }

    check_struct_recursion(program, &struct_names)?;

    let mut enums: HashMap<String, EnumInfo> = HashMap::new();
    let mut constructors: HashMap<String, (String, Vec<Ty>)> = HashMap::new();
    for enumeration in &program.enums {
        let mut variants: Vec<(String, Vec<Ty>)> = Vec::new();
        let mut seen = HashSet::new();
        for variant in &enumeration.variants {
            if !seen.insert(variant.name.clone()) {
                return Err(Error::at(
                    variant.span,
                    format!(
                        "enum '{}' has duplicate variant '{}'",
                        enumeration.name, variant.name
                    ),
                ));
            }
            if function_spans.contains_key(&variant.name)
                || struct_names.contains(&variant.name)
                || enum_names.contains(&variant.name)
            {
                return Err(Error::at(
                    variant.span,
                    format!(
                        "variant '{}' conflicts with an existing definition name",
                        variant.name
                    ),
                ));
            }
            let mut payload = Vec::new();
            for ty in &variant.payload {
                payload.push(resolve_type(ty, &struct_names, &enum_names)?);
            }
            if constructors
                .insert(
                    variant.name.clone(),
                    (enumeration.name.clone(), payload.clone()),
                )
                .is_some()
            {
                return Err(Error::at(
                    variant.span,
                    format!(
                        "variant '{}' is defined more than once across enums",
                        variant.name
                    ),
                ));
            }
            variants.push((variant.name.clone(), payload));
        }
        enums.insert(enumeration.name.clone(), EnumInfo { variants });
    }

    let mut functions: HashMap<String, FnSig> = HashMap::new();
    for function in &program.functions {
        let mut params = Vec::new();
        let mut seen = HashSet::new();
        for param in &function.params {
            if !seen.insert(param.name.clone()) {
                return Err(Error::at(
                    param.span,
                    format!("duplicate parameter '{}'", param.name),
                ));
            }
            params.push(resolve_type(&param.ty, &struct_names, &enum_names)?);
        }
        let ret = resolve_type(&function.ret, &struct_names, &enum_names)?;
        functions.insert(
            function.name.clone(),
            FnSig {
                params,
                ret,
                span: function.span,
            },
        );
    }

    match functions.get("main") {
        None => return Err(Error::anywhere("missing entry function 'main'")),
        Some(signature) => {
            let params_ok = match signature.params.as_slice() {
                [] => true,
                [Ty::Array(inner)] => inner.as_ref() == &Ty::String,
                _ => false,
            };
            if !params_ok || signature.ret != Ty::Unit {
                return Err(Error::at(
                    signature.span,
                    "entry function 'main' must take no parameters or a single (array string) parameter, and return Unit",
                ));
            }
        }
    }

    let mut checker = Checker {
        functions,
        structs,
        enums,
        constructors,
        struct_names,
        enum_names,
        scopes: Vec::new(),
        current_return: None,
    };
    for function in &program.functions {
        checker.check_function(function)?;
    }
    Ok(())
}

fn collect_struct_refs(expr: &TypeExpr, names: &HashSet<String>, output: &mut Vec<String>) {
    if expr.name == "array" {
        for child in &expr.args {
            collect_struct_refs(child, names, output);
        }
    } else if expr.args.is_empty() && names.contains(&expr.name) {
        output.push(expr.name.clone());
    }
}

fn check_struct_recursion(program: &Program, names: &HashSet<String>) -> Result<(), Error> {
    let mut edges: HashMap<String, Vec<String>> = HashMap::new();
    for structure in &program.structs {
        let mut refs = Vec::new();
        for field in &structure.fields {
            collect_struct_refs(&field.ty, names, &mut refs);
        }
        edges.insert(structure.name.clone(), refs);
    }
    let mut state: HashMap<String, u8> = HashMap::new();
    for structure in &program.structs {
        if has_cycle(&structure.name, &edges, &mut state) {
            return Err(Error::at(
                structure.span,
                format!(
                    "struct '{}' is recursively defined; recursive struct types are not supported",
                    structure.name
                ),
            ));
        }
    }
    Ok(())
}

fn has_cycle(
    name: &str,
    edges: &HashMap<String, Vec<String>>,
    state: &mut HashMap<String, u8>,
) -> bool {
    match state.get(name).copied() {
        Some(1) => return true,
        Some(2) => return false,
        _ => {}
    }
    state.insert(name.to_string(), 1);
    if let Some(targets) = edges.get(name) {
        for target in targets {
            if has_cycle(target, edges, state) {
                return true;
            }
        }
    }
    state.insert(name.to_string(), 2);
    false
}

struct Checker {
    functions: HashMap<String, FnSig>,
    structs: HashMap<String, StructInfo>,
    enums: HashMap<String, EnumInfo>,
    constructors: HashMap<String, (String, Vec<Ty>)>,
    struct_names: HashSet<String>,
    enum_names: HashSet<String>,
    scopes: Vec<HashMap<String, Ty>>,
    current_return: Option<Ty>,
}

impl Checker {
    fn lookup(&self, name: &str) -> Option<Ty> {
        for scope in self.scopes.iter().rev() {
            if let Some(ty) = scope.get(name) {
                return Some(ty.clone());
            }
        }
        None
    }

    fn insert(&mut self, name: &str, ty: Ty) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), ty);
        }
    }

    fn resolve_type(&self, expr: &TypeExpr) -> Result<Ty, Error> {
        resolve_type(expr, &self.struct_names, &self.enum_names)
    }

    fn require(&self, actual: Ty, expected: Option<&Ty>, span: Span) -> Result<Ty, Error> {
        if let Some(expected) = expected
            && &actual != expected
            && actual != Ty::Never
        {
            return Err(Error::at(
                span,
                format!(
                    "type mismatch: expected {}, found {}",
                    expected.show(),
                    actual.show()
                ),
            ));
        }
        Ok(actual)
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn check_function(&mut self, function: &FnDef) -> Result<(), Error> {
        let signature = match self.functions.get(&function.name) {
            Some(signature) => signature.clone(),
            None => {
                return Err(Error::at(
                    function.span,
                    format!("unknown function '{}'", function.name),
                ));
            }
        };
        self.push_scope();
        for (param, ty) in function.params.iter().zip(signature.params.iter()) {
            self.insert(&param.name, ty.clone());
        }
        self.current_return = Some(signature.ret.clone());
        if signature.ret == Ty::Unit {
            for expression in &function.body {
                self.check_expr(expression, None)?;
            }
        } else {
            if function.body.is_empty() {
                return Err(Error::at(
                    function.span,
                    format!(
                        "function '{}' must return a value of type {}",
                        function.name,
                        signature.ret.show()
                    ),
                ));
            }
            self.check_sequence(&function.body, Some(&signature.ret), function.span)?;
        }
        self.pop_scope();
        Ok(())
    }

    fn check_sequence(
        &mut self,
        expressions: &[Expr],
        expected: Option<&Ty>,
        span: Span,
    ) -> Result<Ty, Error> {
        if expressions.is_empty() {
            return self.require(Ty::Unit, expected, span);
        }
        for expression in &expressions[..expressions.len() - 1] {
            self.check_expr(expression, None)?;
        }
        self.check_expr(expressions.last().unwrap(), expected)
    }

    fn check_expr(&mut self, expr: &Expr, expected: Option<&Ty>) -> Result<Ty, Error> {
        let ty = match &expr.kind {
            ExprKind::Unit => Ty::Unit,
            ExprKind::Int(_) => Ty::Int,
            ExprKind::Float(_) => Ty::Float,
            ExprKind::Bool(_) => Ty::Bool,
            ExprKind::Str(_) => Ty::String,
            ExprKind::Var(name) => match self.lookup(name) {
                Some(ty) => ty,
                None => {
                    return Err(Error::at(
                        expr.span,
                        format!("undefined variable '{}'", name),
                    ));
                }
            },
            ExprKind::Let { name, ann, value } => {
                let declared = match ann {
                    Some(ann) => Some(self.resolve_type(ann)?),
                    None => None,
                };
                let value_ty = self.check_expr(value, declared.as_ref())?;
                let bound = match declared {
                    Some(ty) => ty,
                    None => value_ty,
                };
                self.insert(name, bound.clone());
                bound
            }
            ExprKind::Set { name, value } => {
                let target = match self.lookup(name) {
                    Some(ty) => ty,
                    None => {
                        return Err(Error::at(
                            expr.span,
                            format!("undefined variable '{}'", name),
                        ));
                    }
                };
                self.check_expr(value, Some(&target))?;
                Ty::Unit
            }
            ExprKind::If {
                cond,
                then_branch,
                else_branch,
            } => {
                self.check_expr(cond, Some(&Ty::Bool))?;
                self.push_scope();
                let then_ty = self.check_expr(then_branch, expected)?;
                self.pop_scope();
                self.push_scope();
                let else_ty = self.check_expr(else_branch, expected)?;
                self.pop_scope();
                match expected {
                    Some(expected) => expected.clone(),
                    None => match (then_ty, else_ty) {
                        (Ty::Never, Ty::Never) => Ty::Never,
                        (Ty::Never, other) => other,
                        (other, Ty::Never) => other,
                        (then_ty, else_ty) if then_ty == else_ty => then_ty,
                        (then_ty, else_ty) => {
                            return Err(Error::at(
                                else_branch.span,
                                format!(
                                    "if branches have different types: {} and {}",
                                    then_ty.show(),
                                    else_ty.show()
                                ),
                            ));
                        }
                    },
                }
            }
            ExprKind::While { cond, body } => {
                self.check_expr(cond, Some(&Ty::Bool))?;
                self.push_scope();
                for expression in body {
                    self.check_expr(expression, None)?;
                }
                self.pop_scope();
                Ty::Unit
            }
            ExprKind::Do(expressions) => {
                self.push_scope();
                let ty = self.check_sequence(expressions, expected, expr.span)?;
                self.pop_scope();
                ty
            }
            ExprKind::Call { name, args } => {
                if let Some(signature) = self.functions.get(name).cloned() {
                    if args.len() != signature.params.len() {
                        return Err(Error::at(
                            expr.span,
                            format!(
                                "function '{}' expects {} argument(s), found {}",
                                name,
                                signature.params.len(),
                                args.len()
                            ),
                        ));
                    }
                    for (arg, param_ty) in args.iter().zip(signature.params.iter()) {
                        self.check_expr(arg, Some(param_ty))?;
                    }
                    signature.ret
                } else if let Some(info) = self.structs.get(name).cloned() {
                    if args.len() != info.fields.len() {
                        return Err(Error::at(
                            expr.span,
                            format!(
                                "struct '{}' expects {} field value(s), found {}",
                                name,
                                info.fields.len(),
                                args.len()
                            ),
                        ));
                    }
                    for (arg, (_, field_ty)) in args.iter().zip(info.fields.iter()) {
                        self.check_expr(arg, Some(field_ty))?;
                    }
                    Ty::Struct(name.clone())
                } else if let Some((enum_name, payload)) = self.constructors.get(name).cloned() {
                    if args.len() != payload.len() {
                        return Err(Error::at(
                            expr.span,
                            format!(
                                "variant '{}' expects {} payload value(s), found {}",
                                name,
                                payload.len(),
                                args.len()
                            ),
                        ));
                    }
                    for (arg, payload_ty) in args.iter().zip(payload.iter()) {
                        self.check_expr(arg, Some(payload_ty))?;
                    }
                    Ty::Enum(enum_name)
                } else {
                    return Err(Error::at(
                        expr.span,
                        format!("undefined function, struct or enum variant '{}'", name),
                    ));
                }
            }
            ExprKind::Field { object, field } => {
                let object_ty = self.check_expr(object, None)?;
                match object_ty {
                    Ty::Struct(type_name) => {
                        let info = match self.structs.get(&type_name) {
                            Some(info) => info,
                            None => {
                                return Err(Error::at(
                                    expr.span,
                                    format!("unknown struct '{}'", type_name),
                                ));
                            }
                        };
                        match info.fields.iter().find(|(name, _)| name == field) {
                            Some((_, ty)) => ty.clone(),
                            None => {
                                return Err(Error::at(
                                    expr.span,
                                    format!("struct '{}' has no field '{}'", type_name, field),
                                ));
                            }
                        }
                    }
                    other => {
                        return Err(Error::at(
                            expr.span,
                            format!(
                                "cannot access field '{}' on a value of type {}",
                                field,
                                other.show()
                            ),
                        ));
                    }
                }
            }
            ExprKind::SetField {
                object,
                field,
                value,
            } => {
                let object_ty = self.check_expr(object, None)?;
                match object_ty {
                    Ty::Struct(type_name) => {
                        let field_ty = self.structs.get(&type_name).and_then(|info| {
                            info.fields
                                .iter()
                                .find(|(name, _)| name == field)
                                .map(|(_, ty)| ty.clone())
                        });
                        let field_ty = match field_ty {
                            Some(ty) => ty,
                            None => {
                                return Err(Error::at(
                                    expr.span,
                                    format!("struct '{}' has no field '{}'", type_name, field),
                                ));
                            }
                        };
                        self.check_expr(value, Some(&field_ty))?;
                    }
                    other => {
                        return Err(Error::at(
                            expr.span,
                            format!(
                                "cannot access field '{}' on a value of type {}",
                                field,
                                other.show()
                            ),
                        ));
                    }
                }
                Ty::Unit
            }
            ExprKind::Array(elements) => {
                let mut element_ty = match expected {
                    Some(Ty::Array(inner)) => Some((**inner).clone()),
                    _ => None,
                };
                for element in elements {
                    let ty = self.check_expr(element, element_ty.as_ref())?;
                    if ty == Ty::Never {
                        continue;
                    }
                    match &element_ty {
                        Some(known) => {
                            if known != &ty {
                                return Err(Error::at(
                                    element.span,
                                    format!(
                                        "array element type mismatch: expected {}, found {}",
                                        known.show(),
                                        ty.show()
                                    ),
                                ));
                            }
                        }
                        None => element_ty = Some(ty),
                    }
                }
                match element_ty {
                    Some(inner) => Ty::Array(Box::new(inner)),
                    None if elements.is_empty() => {
                        return Err(Error::at(
                            expr.span,
                            "cannot infer the element type of an empty array; add a type annotation",
                        ));
                    }
                    None => Ty::Never,
                }
            }
            ExprKind::At { array, index } => {
                let array_ty = self.check_expr(array, None)?;
                let element_ty = match array_ty {
                    Ty::Array(inner) => *inner,
                    other => {
                        return Err(Error::at(
                            expr.span,
                            format!("cannot index a value of type {}", other.show()),
                        ));
                    }
                };
                self.check_expr(index, Some(&Ty::Int))?;
                element_ty
            }
            ExprKind::SetAt {
                array,
                index,
                value,
            } => {
                let array_ty = self.check_expr(array, None)?;
                let element_ty = match array_ty {
                    Ty::Array(inner) => *inner,
                    other => {
                        return Err(Error::at(
                            expr.span,
                            format!("cannot index a value of type {}", other.show()),
                        ));
                    }
                };
                self.check_expr(index, Some(&Ty::Int))?;
                self.check_expr(value, Some(&element_ty))?;
                Ty::Unit
            }
            ExprKind::Push { array, value } => {
                let array_ty = self.check_expr(array, None)?;
                match array_ty {
                    Ty::Array(inner) => {
                        self.check_expr(value, Some(&inner))?;
                    }
                    other => {
                        return Err(Error::at(
                            expr.span,
                            format!("cannot push into a value of type {}", other.show()),
                        ));
                    }
                }
                Ty::Unit
            }
            ExprKind::Len(value) => {
                let value_ty = self.check_expr(value, None)?;
                match value_ty {
                    Ty::String | Ty::Array(_) => {}
                    other => {
                        return Err(Error::at(
                            expr.span,
                            format!("len expects a string or array, found {}", other.show()),
                        ));
                    }
                }
                Ty::Int
            }
            ExprKind::ToStr(value) => {
                self.check_expr(value, None)?;
                Ty::String
            }
            ExprKind::Print { template, args, .. } => {
                self.check_expr(template, Some(&Ty::String))?;
                for arg in args {
                    self.check_expr(arg, None)?;
                }
                Ty::Unit
            }
            ExprKind::Binary { op, operands } => self.check_binary(*op, operands, expr.span)?,
            ExprKind::And(operands) | ExprKind::Or(operands) => {
                for operand in operands {
                    self.check_expr(operand, Some(&Ty::Bool))?;
                }
                Ty::Bool
            }
            ExprKind::Not(operand) => {
                self.check_expr(operand, Some(&Ty::Bool))?;
                Ty::Bool
            }
            ExprKind::Builtin { builtin, args } => self.check_builtin(*builtin, args, expr.span)?,
            ExprKind::Match {
                scrutinee,
                cases,
                else_branch,
            } => self.check_match(scrutinee, cases, else_branch, expected, expr.span)?,
            ExprKind::Return { value } => {
                let return_ty = match self.current_return.clone() {
                    Some(ty) => ty,
                    None => {
                        return Err(Error::at(
                            expr.span,
                            "return is only allowed inside a function",
                        ));
                    }
                };
                match value {
                    Some(value) => {
                        self.check_expr(value, Some(&return_ty))?;
                    }
                    None => {
                        self.require(Ty::Unit, Some(&return_ty), expr.span)?;
                    }
                }
                Ty::Never
            }
        };
        self.require(ty, expected, expr.span)
    }

    fn check_match(
        &mut self,
        scrutinee: &Expr,
        cases: &[MatchCase],
        else_branch: &Option<Vec<Expr>>,
        expected: Option<&Ty>,
        span: Span,
    ) -> Result<Ty, Error> {
        let scrutinee_ty = self.check_expr(scrutinee, None)?;
        match scrutinee_ty {
            Ty::Never => Ok(Ty::Never),
            Ty::Enum(enum_name) => {
                self.check_enum_match(&enum_name, cases, else_branch, expected, span)
            }
            scrutinee_ty @ (Ty::Int | Ty::Float | Ty::Bool | Ty::String | Ty::Unit) => {
                self.check_literal_match(scrutinee_ty, cases, else_branch, expected, span)
            }
            other => Err(Error::at(
                span,
                format!(
                    "match scrutinee must be an enum or primitive value, found {}",
                    other.show()
                ),
            )),
        }
    }

    fn check_enum_match(
        &mut self,
        enum_name: &str,
        cases: &[MatchCase],
        else_branch: &Option<Vec<Expr>>,
        expected: Option<&Ty>,
        span: Span,
    ) -> Result<Ty, Error> {
        let info = match self.enums.get(enum_name).cloned() {
            Some(info) => info,
            None => {
                return Err(Error::at(span, format!("unknown enum '{}'", enum_name)));
            }
        };
        let mut seen: HashSet<String> = HashSet::new();
        let mut result_ty: Option<Ty> = expected.cloned();
        for case in cases {
            let variant = match &case.pattern {
                MatchPattern::Variant(name) => name.clone(),
                MatchPattern::Literal(_) => {
                    return Err(Error::at(
                        case.span,
                        format!("cannot match a literal against enum '{}'", enum_name),
                    ));
                }
            };
            let payload = match info.variants.iter().find(|(name, _)| name == &variant) {
                Some((_, payload)) => payload.clone(),
                None => {
                    return Err(Error::at(
                        case.span,
                        format!("enum '{}' has no variant '{}'", enum_name, variant),
                    ));
                }
            };
            if !seen.insert(variant.clone()) {
                return Err(Error::at(
                    case.span,
                    format!("variant '{}' is matched more than once", variant),
                ));
            }
            if case.bindings.len() != payload.len() {
                return Err(Error::at(
                    case.span,
                    format!(
                        "variant '{}' expects {} binding(s), found {}",
                        variant,
                        payload.len(),
                        case.bindings.len()
                    ),
                ));
            }
            self.push_scope();
            for (binding, ty) in case.bindings.iter().zip(payload.iter()) {
                self.insert(&binding.name, ty.clone());
            }
            self.check_match_arm(&case.body, expected, &mut result_ty, case.span)?;
            self.pop_scope();
        }
        if let Some(body) = else_branch {
            self.check_match_arm(body, expected, &mut result_ty, span)?;
        } else {
            let missing: Vec<String> = info
                .variants
                .iter()
                .filter(|(name, _)| !seen.contains(name))
                .map(|(name, _)| name.clone())
                .collect();
            if !missing.is_empty() {
                return Err(Error::at(
                    span,
                    format!(
                        "match on enum '{}' is not exhaustive; missing variant(s): {}; add (else ...) or handle them",
                        enum_name,
                        missing.join(", ")
                    ),
                ));
            }
        }
        Ok(result_ty.unwrap_or(Ty::Never))
    }

    fn check_literal_match(
        &mut self,
        scrutinee_ty: Ty,
        cases: &[MatchCase],
        else_branch: &Option<Vec<Expr>>,
        expected: Option<&Ty>,
        span: Span,
    ) -> Result<Ty, Error> {
        let mut seen: Vec<MatchLiteral> = Vec::new();
        let mut result_ty: Option<Ty> = expected.cloned();
        for case in cases {
            let literal = match &case.pattern {
                MatchPattern::Literal(literal) => literal.clone(),
                MatchPattern::Variant(name) => {
                    return Err(Error::at(
                        case.span,
                        format!(
                            "cannot match enum variant '{}' against {}",
                            name,
                            scrutinee_ty.show()
                        ),
                    ));
                }
            };
            let literal_ty = match_literal_type(&literal);
            if literal_ty != scrutinee_ty {
                return Err(Error::at(
                    case.span,
                    format!(
                        "case literal type mismatch: expected {}, found {}",
                        scrutinee_ty.show(),
                        literal_ty.show()
                    ),
                ));
            }
            if seen.contains(&literal) {
                return Err(Error::at(case.span, "literal is matched more than once"));
            }
            seen.push(literal);
            self.check_match_arm(&case.body, expected, &mut result_ty, case.span)?;
        }
        match else_branch {
            Some(body) => {
                self.check_match_arm(body, expected, &mut result_ty, span)?;
            }
            None => {
                return Err(Error::at(
                    span,
                    format!("match on {} requires an else arm", scrutinee_ty.show()),
                ));
            }
        }
        Ok(result_ty.unwrap_or(Ty::Never))
    }

    fn check_match_arm(
        &mut self,
        body: &[Expr],
        expected: Option<&Ty>,
        result_ty: &mut Option<Ty>,
        span: Span,
    ) -> Result<(), Error> {
        let arm_expected: Option<Ty> = match expected {
            Some(ty) => Some(ty.clone()),
            None => match &*result_ty {
                Some(Ty::Never) | None => None,
                Some(ty) => Some(ty.clone()),
            },
        };
        self.push_scope();
        let arm_ty = self.check_sequence(body, arm_expected.as_ref(), span)?;
        self.pop_scope();
        *result_ty = Some(match expected {
            Some(expected_ty) => expected_ty.clone(),
            None => match result_ty.take() {
                None => arm_ty,
                Some(known) => combine_match_types(known, arm_ty, span)?,
            },
        });
        Ok(())
    }

    fn check_builtin(&mut self, builtin: Builtin, args: &[Expr], span: Span) -> Result<Ty, Error> {
        let name = builtin.name();
        match builtin {
            Builtin::Abs => {
                let ty = self.check_expr(&args[0], None)?;
                match ty {
                    Ty::Int | Ty::Float => Ok(ty),
                    other => Err(Error::at(
                        span,
                        format!("{} expects int or float, found {}", name, other.show()),
                    )),
                }
            }
            Builtin::Min | Builtin::Max => {
                let first = self.check_expr(&args[0], None)?;
                if !matches!(first, Ty::Int | Ty::Float) {
                    return Err(Error::at(
                        span,
                        format!(
                            "{} expects int or float operands, found {}",
                            name,
                            first.show()
                        ),
                    ));
                }
                for arg in &args[1..] {
                    self.check_expr(arg, Some(&first))?;
                }
                Ok(first)
            }
            Builtin::Sqrt => {
                let ty = self.check_expr(&args[0], None)?;
                match ty {
                    Ty::Int | Ty::Float => Ok(Ty::Float),
                    other => Err(Error::at(
                        span,
                        format!("{} expects int or float, found {}", name, other.show()),
                    )),
                }
            }
            Builtin::Upper | Builtin::Lower | Builtin::Trim => {
                self.check_expr(&args[0], Some(&Ty::String))?;
                Ok(Ty::String)
            }
            Builtin::Chars => {
                self.check_expr(&args[0], Some(&Ty::String))?;
                Ok(Ty::Array(Box::new(Ty::String)))
            }
            Builtin::Whitespace => {
                self.check_expr(&args[0], Some(&Ty::String))?;
                Ok(Ty::Bool)
            }
            Builtin::Contains => {
                let container = self.check_expr(&args[0], None)?;
                match container {
                    Ty::String => {
                        self.check_expr(&args[1], Some(&Ty::String))?;
                    }
                    Ty::Array(inner) => {
                        self.check_expr(&args[1], Some(inner.as_ref()))?;
                    }
                    other => {
                        return Err(Error::at(
                            span,
                            format!(
                                "{} expects a string or array container, found {}",
                                name,
                                other.show()
                            ),
                        ));
                    }
                }
                Ok(Ty::Bool)
            }
            Builtin::StartsWith | Builtin::EndsWith | Builtin::Split => {
                self.check_expr(&args[0], Some(&Ty::String))?;
                self.check_expr(&args[1], Some(&Ty::String))?;
                if builtin == Builtin::Split {
                    Ok(Ty::Array(Box::new(Ty::String)))
                } else {
                    Ok(Ty::Bool)
                }
            }
            Builtin::Join => {
                let array_ty = self.check_expr(&args[0], None)?;
                match array_ty {
                    Ty::Array(inner) => {
                        if *inner != Ty::String {
                            return Err(Error::at(
                                span,
                                format!(
                                    "{} expects an array of strings, found (array {})",
                                    name,
                                    inner.show()
                                ),
                            ));
                        }
                    }
                    other => {
                        return Err(Error::at(
                            span,
                            format!(
                                "{} expects an array of strings, found {}",
                                name,
                                other.show()
                            ),
                        ));
                    }
                }
                self.check_expr(&args[1], Some(&Ty::String))?;
                Ok(Ty::String)
            }
            Builtin::Replace => {
                for arg in args {
                    self.check_expr(arg, Some(&Ty::String))?;
                }
                Ok(Ty::String)
            }
            Builtin::Insert => {
                let array_ty = self.check_expr(&args[0], None)?;
                match array_ty {
                    Ty::Array(inner) => {
                        self.check_expr(&args[1], Some(&Ty::Int))?;
                        self.check_expr(&args[2], Some(inner.as_ref()))?;
                    }
                    other => {
                        return Err(Error::at(
                            span,
                            format!("{} expects an array, found {}", name, other.show()),
                        ));
                    }
                }
                Ok(Ty::Unit)
            }
            Builtin::Remove => {
                let array_ty = self.check_expr(&args[0], None)?;
                match array_ty {
                    Ty::Array(_) => {
                        self.check_expr(&args[1], Some(&Ty::Int))?;
                    }
                    other => {
                        return Err(Error::at(
                            span,
                            format!("{} expects an array, found {}", name, other.show()),
                        ));
                    }
                }
                Ok(Ty::Unit)
            }
            Builtin::Slice => {
                let array_ty = self.check_expr(&args[0], None)?;
                match array_ty {
                    Ty::Array(inner) => {
                        self.check_expr(&args[1], Some(&Ty::Int))?;
                        self.check_expr(&args[2], Some(&Ty::Int))?;
                        Ok(Ty::Array(inner))
                    }
                    other => Err(Error::at(
                        span,
                        format!("{} expects an array, found {}", name, other.show()),
                    )),
                }
            }
            Builtin::ParseInt => {
                self.check_expr(&args[0], Some(&Ty::String))?;
                Ok(Ty::Int)
            }
            Builtin::ParseFloat => {
                self.check_expr(&args[0], Some(&Ty::String))?;
                Ok(Ty::Float)
            }
            Builtin::ToInt => {
                self.check_expr(&args[0], Some(&Ty::Float))?;
                Ok(Ty::Int)
            }
            Builtin::ToFloat => {
                self.check_expr(&args[0], Some(&Ty::Int))?;
                Ok(Ty::Float)
            }
            Builtin::ReadFile => {
                self.check_expr(&args[0], Some(&Ty::String))?;
                Ok(Ty::String)
            }
            Builtin::WriteFile | Builtin::AppendFile => {
                self.check_expr(&args[0], Some(&Ty::String))?;
                self.check_expr(&args[1], Some(&Ty::String))?;
                Ok(Ty::Unit)
            }
            Builtin::ReadLines => {
                self.check_expr(&args[0], Some(&Ty::String))?;
                Ok(Ty::Array(Box::new(Ty::String)))
            }
            Builtin::FileExists => {
                self.check_expr(&args[0], Some(&Ty::String))?;
                Ok(Ty::Bool)
            }
            Builtin::RemoveFile => {
                self.check_expr(&args[0], Some(&Ty::String))?;
                Ok(Ty::Unit)
            }
            Builtin::Bytes => {
                self.check_expr(&args[0], Some(&Ty::String))?;
                Ok(Ty::Array(Box::new(Ty::Int)))
            }
            Builtin::Ord => {
                self.check_expr(&args[0], Some(&Ty::String))?;
                Ok(Ty::Int)
            }
            Builtin::Chr => {
                self.check_expr(&args[0], Some(&Ty::Int))?;
                Ok(Ty::String)
            }
            Builtin::Exit => {
                self.check_expr(&args[0], Some(&Ty::Int))?;
                Ok(Ty::Never)
            }
            Builtin::RunProcess => {
                self.check_expr(&args[0], Some(&Ty::String))?;
                self.check_expr(&args[1], Some(&Ty::Array(Box::new(Ty::String))))?;
                Ok(Ty::Int)
            }
        }
    }

    fn check_binary(&mut self, op: BinOp, operands: &[Expr], span: Span) -> Result<Ty, Error> {
        match op {
            BinOp::Add => {
                if operands.len() < 2 {
                    return Err(Error::at(span, "operator '+' expects at least 2 operands"));
                }
                let mut first: Option<Ty> = None;
                for operand in operands {
                    let ty = self.check_expr(operand, None)?;
                    if ty == Ty::Never {
                        continue;
                    }
                    match &first {
                        None => {
                            if !matches!(ty, Ty::Int | Ty::Float | Ty::String) {
                                return Err(Error::at(
                                    operand.span,
                                    format!("operator '+' does not support {}", ty.show()),
                                ));
                            }
                            first = Some(ty);
                        }
                        Some(known) => {
                            if known != &ty {
                                return Err(Error::at(
                                    operand.span,
                                    format!(
                                        "operator '+' operand type mismatch: expected {}, found {}",
                                        known.show(),
                                        ty.show()
                                    ),
                                ));
                            }
                        }
                    }
                }
                Ok(first.unwrap_or(Ty::Never))
            }
            BinOp::Sub => {
                if operands.len() == 1 {
                    let ty = self.check_expr(&operands[0], None)?;
                    if ty == Ty::Never {
                        return Ok(Ty::Never);
                    }
                    if !matches!(ty, Ty::Int | Ty::Float) {
                        return Err(Error::at(
                            operands[0].span,
                            format!("operator '-' does not support {}", ty.show()),
                        ));
                    }
                    return Ok(ty);
                }
                if operands.len() != 2 {
                    return Err(Error::at(span, "operator '-' expects 1 or 2 operands"));
                }
                let left = self.check_expr(&operands[0], None)?;
                let right = self.check_expr(
                    &operands[1],
                    if left == Ty::Never { None } else { Some(&left) },
                )?;
                let ty = if left == Ty::Never { right } else { left };
                if ty == Ty::Never {
                    return Ok(Ty::Never);
                }
                if !matches!(ty, Ty::Int | Ty::Float) {
                    return Err(Error::at(
                        operands[0].span,
                        format!("operator '-' does not support {}", ty.show()),
                    ));
                }
                Ok(ty)
            }
            BinOp::Mul => {
                if operands.len() < 2 {
                    return Err(Error::at(span, "operator '*' expects at least 2 operands"));
                }
                let mut first: Option<Ty> = None;
                for operand in operands {
                    let ty = self.check_expr(operand, None)?;
                    if ty == Ty::Never {
                        continue;
                    }
                    match &first {
                        None => {
                            if !matches!(ty, Ty::Int | Ty::Float) {
                                return Err(Error::at(
                                    operand.span,
                                    format!("operator '*' does not support {}", ty.show()),
                                ));
                            }
                            first = Some(ty);
                        }
                        Some(known) => {
                            if known != &ty {
                                return Err(Error::at(
                                    operand.span,
                                    format!(
                                        "operator '*' operand type mismatch: expected {}, found {}",
                                        known.show(),
                                        ty.show()
                                    ),
                                ));
                            }
                        }
                    }
                }
                Ok(first.unwrap_or(Ty::Never))
            }
            BinOp::Div | BinOp::Mod => {
                if operands.len() != 2 {
                    return Err(Error::at(
                        span,
                        format!("operator '{}' expects exactly 2 operands", op.symbol()),
                    ));
                }
                let left = self.check_expr(&operands[0], None)?;
                let right = self.check_expr(
                    &operands[1],
                    if left == Ty::Never { None } else { Some(&left) },
                )?;
                let ty = if left == Ty::Never { right } else { left };
                if ty == Ty::Never {
                    return Ok(Ty::Never);
                }
                if !matches!(ty, Ty::Int | Ty::Float) {
                    return Err(Error::at(
                        operands[0].span,
                        format!("operator '{}' does not support {}", op.symbol(), ty.show()),
                    ));
                }
                Ok(ty)
            }
            BinOp::Eq | BinOp::Ne => {
                if operands.len() != 2 {
                    return Err(Error::at(
                        span,
                        format!("operator '{}' expects exactly 2 operands", op.symbol()),
                    ));
                }
                let left = self.check_expr(&operands[0], None)?;
                let right = self.check_expr(&operands[1], None)?;
                if left != right && left != Ty::Never && right != Ty::Never {
                    return Err(Error::at(
                        operands[1].span,
                        format!(
                            "operator '{}' operand type mismatch: {} and {}",
                            op.symbol(),
                            left.show(),
                            right.show()
                        ),
                    ));
                }
                Ok(Ty::Bool)
            }
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                if operands.len() != 2 {
                    return Err(Error::at(
                        span,
                        format!("operator '{}' expects exactly 2 operands", op.symbol()),
                    ));
                }
                let left = self.check_expr(&operands[0], None)?;
                let right = self.check_expr(&operands[1], None)?;
                if left == Ty::Never || right == Ty::Never {
                    return Ok(Ty::Bool);
                }
                let numeric = matches!(left, Ty::Int | Ty::Float) && left == right;
                let strings = matches!(left, Ty::String) && matches!(right, Ty::String);
                if !(numeric || strings) {
                    return Err(Error::at(
                        span,
                        format!(
                            "operator '{}' cannot compare {} and {}",
                            op.symbol(),
                            left.show(),
                            right.show()
                        ),
                    ));
                }
                Ok(Ty::Bool)
            }
        }
    }
}
