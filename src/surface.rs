use crate::ast::*;
use crate::error::Error;
use crate::parser::{Node, NodeKind};
use crate::span::Span;

const KEYWORDS: &[&str] = &[
    "fn",
    "struct",
    "enum",
    "match",
    "case",
    "else",
    "return",
    "let",
    "set",
    "if",
    "while",
    "do",
    "and",
    "or",
    "not",
    ".",
    "set-field",
    "array",
    "at",
    "set-at",
    "push",
    "len",
    "str",
    "print",
    "println",
    "eprint",
    "eprintln",
    "param",
    "field",
];

const OPERATORS: &[&str] = &[
    "+", "-", "*", "/", "%", "=", "!=", "<>", "<", "<=", ">", ">=",
];

pub fn is_reserved_name(name: &str) -> bool {
    KEYWORDS.contains(&name)
        || OPERATORS.contains(&name)
        || Builtin::from_name(name).is_some()
        || matches!(name, "true" | "false" | "unit")
}

#[derive(Clone, Copy, Debug)]
enum AtomLiteral {
    Unit,
    Bool(bool),
    Int(i64),
    Float(f64),
}

fn parse_literal_atom(text: &str, span: Span) -> Result<Option<AtomLiteral>, Error> {
    match text {
        "unit" => return Ok(Some(AtomLiteral::Unit)),
        "true" => return Ok(Some(AtomLiteral::Bool(true))),
        "false" => return Ok(Some(AtomLiteral::Bool(false))),
        _ => {}
    }
    if !looks_numeric(text) {
        return Ok(None);
    }
    parse_number(text)
        .map(Some)
        .map_err(|message| Error::at(span, message))
}

fn looks_numeric(text: &str) -> bool {
    let mut chars = text.chars();
    let first = match chars.next() {
        Some(ch) => ch,
        None => return false,
    };
    let after_sign = if first == '+' || first == '-' {
        chars.next()
    } else {
        Some(first)
    };
    match after_sign {
        Some(ch) if ch.is_ascii_digit() => true,
        Some('.') => matches!(chars.next(), Some(ch) if ch.is_ascii_digit()),
        _ => false,
    }
}

fn parse_number(text: &str) -> Result<AtomLiteral, String> {
    let (negative, body) = if let Some(rest) = text.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = text.strip_prefix('+') {
        (false, rest)
    } else {
        (false, text)
    };
    for (prefix, radix) in [
        ("0x", 16u32),
        ("0X", 16u32),
        ("0o", 8u32),
        ("0O", 8u32),
        ("0b", 2u32),
        ("0B", 2u32),
    ] {
        if let Some(digits) = body.strip_prefix(prefix) {
            return parse_radix_integer(text, digits, radix, negative);
        }
    }
    parse_decimal(text, body, negative)
}

fn clean_digits(text: &str, radix: u32) -> Option<String> {
    let mut cleaned = String::new();
    let mut previous_digit = false;
    for ch in text.chars() {
        if ch == '_' {
            if !previous_digit {
                return None;
            }
            previous_digit = false;
        } else if ch.is_digit(radix) {
            cleaned.push(ch);
            previous_digit = true;
        } else {
            return None;
        }
    }
    if !previous_digit {
        return None;
    }
    Some(cleaned)
}

fn parse_radix_integer(
    text: &str,
    digits: &str,
    radix: u32,
    negative: bool,
) -> Result<AtomLiteral, String> {
    let cleaned = clean_digits(digits, radix).ok_or_else(|| invalid_number_message(text))?;
    let mut value: u128 = 0;
    for ch in cleaned.chars() {
        let digit = ch
            .to_digit(radix)
            .ok_or_else(|| invalid_number_message(text))? as u128;
        value = value
            .checked_mul(radix as u128)
            .and_then(|current| current.checked_add(digit))
            .ok_or_else(|| out_of_range_message(text))?;
    }
    let limit = if negative {
        1u128 << 63
    } else {
        i64::MAX as u128
    };
    if value > limit {
        return Err(out_of_range_message(text));
    }
    let result = if negative {
        if value == (1u128 << 63) {
            i64::MIN
        } else {
            -(value as i64)
        }
    } else {
        value as i64
    };
    Ok(AtomLiteral::Int(result))
}

fn parse_decimal(text: &str, body: &str, negative: bool) -> Result<AtomLiteral, String> {
    let (mantissa, exponent) = match body.split_once('e').or_else(|| body.split_once('E')) {
        Some((mantissa, exponent)) => (mantissa, Some(exponent)),
        None => (body, None),
    };
    let (integer_part, fraction_part, has_dot) = match mantissa.split_once('.') {
        Some((left, right)) => (left, right, true),
        None => (mantissa, "", false),
    };
    let integer_digits = if has_dot && integer_part.is_empty() {
        String::from("0")
    } else {
        clean_digits(integer_part, 10).ok_or_else(|| invalid_number_message(text))?
    };
    let fraction_digits = if has_dot {
        if fraction_part.is_empty() {
            Some(String::new())
        } else {
            clean_digits(fraction_part, 10)
        }
        .ok_or_else(|| invalid_number_message(text))?
    } else {
        String::new()
    };
    let exponent_digits = match exponent {
        Some(exp) => {
            let (exp_negative, digits) = if let Some(rest) = exp.strip_prefix('-') {
                (true, rest)
            } else if let Some(rest) = exp.strip_prefix('+') {
                (false, rest)
            } else {
                (false, exp)
            };
            let digits = clean_digits(digits, 10).ok_or_else(|| invalid_number_message(text))?;
            Some((exp_negative, digits))
        }
        None => None,
    };
    if has_dot || exponent_digits.is_some() {
        let mut normalized = String::new();
        if negative {
            normalized.push('-');
        }
        normalized.push_str(&integer_digits);
        if has_dot {
            normalized.push('.');
            if fraction_digits.is_empty() {
                normalized.push('0');
            } else {
                normalized.push_str(&fraction_digits);
            }
        }
        if let Some((exp_negative, digits)) = &exponent_digits {
            normalized.push('e');
            if *exp_negative {
                normalized.push('-');
            }
            normalized.push_str(digits);
        }
        normalized
            .parse::<f64>()
            .map(AtomLiteral::Float)
            .map_err(|_| invalid_number_message(text))
    } else {
        let mut normalized = String::new();
        if negative {
            normalized.push('-');
        }
        normalized.push_str(&integer_digits);
        normalized
            .parse::<i64>()
            .map(AtomLiteral::Int)
            .map_err(|_| out_of_range_message(text))
    }
}

fn invalid_number_message(text: &str) -> String {
    format!("invalid number literal '{}'", text)
}

fn out_of_range_message(text: &str) -> String {
    format!("integer literal '{}' is out of range", text)
}

fn validate_name(name: &str, span: Span, what: &str) -> Result<(), Error> {
    let mut chars = name.chars();
    let first = match chars.next() {
        Some(ch) => ch,
        None => return Err(Error::at(span, format!("{} name cannot be empty", what))),
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return Err(Error::at(
            span,
            format!(
                "{} name '{}' must start with an ASCII letter or underscore",
                what, name
            ),
        ));
    }
    for ch in name.chars() {
        if !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == '?' || ch == '!') {
            return Err(Error::at(
                span,
                format!(
                    "{} name '{}' contains an invalid character '{}'",
                    what, name, ch
                ),
            ));
        }
    }
    if matches!(parse_literal_atom(name, span), Ok(Some(_))) {
        return Err(Error::at(
            span,
            format!("'{}' is a literal, not a valid {} name", name, what),
        ));
    }
    if is_reserved_name(name) {
        return Err(Error::at(
            span,
            format!(
                "'{}' is reserved and cannot be used as a {} name",
                name, what
            ),
        ));
    }
    Ok(())
}

fn atom_name<'a>(node: &'a Node, what: &str) -> Result<&'a str, Error> {
    node.as_atom()
        .ok_or_else(|| Error::at(node.span, format!("expected {}", what)))
}

fn parse_many(nodes: &[Node]) -> Result<Vec<Expr>, Error> {
    let mut expressions = Vec::new();
    for node in nodes {
        expressions.push(parse_expr(node)?);
    }
    Ok(expressions)
}

fn require_arity(span: Span, items: &[Node], expected: usize, form: &str) -> Result<(), Error> {
    if items.len() != expected {
        return Err(Error::at(
            span,
            format!(
                "{} expects {} argument(s), found {}",
                form,
                expected - 1,
                items.len() - 1
            ),
        ));
    }
    Ok(())
}

pub fn build_program(nodes: &[Node]) -> Result<Program, Error> {
    let mut functions = Vec::new();
    let mut structs = Vec::new();
    let mut enums = Vec::new();
    for node in nodes {
        let items = match node.as_list() {
            Some(items) if !items.is_empty() => items,
            Some(_) => return Err(Error::at(node.span, "empty top-level form")),
            None => {
                return Err(Error::at(
                    node.span,
                    "top-level item must be a (fn ...), (struct ...) or (enum ...) form",
                ));
            }
        };
        let head = atom_name(&items[0], "a top-level form name")?;
        match head {
            "fn" => functions.push(parse_fn(node, items)?),
            "struct" => structs.push(parse_struct(node, items)?),
            "enum" => enums.push(parse_enum(node, items)?),
            _ => {
                return Err(Error::at(
                    items[0].span,
                    format!("unknown top-level form '{}'", head),
                ));
            }
        }
    }
    Ok(Program {
        functions,
        structs,
        enums,
    })
}

fn parse_fn(node: &Node, items: &[Node]) -> Result<FnDef, Error> {
    if items.len() != 5 {
        return Err(Error::at(
            node.span,
            "fn expects (fn name (params...) return-type (body...))",
        ));
    }
    let name = atom_name(&items[1], "a function name")?;
    validate_name(name, items[1].span, "function")?;
    let params_node = items[2]
        .as_list()
        .ok_or_else(|| Error::at(items[2].span, "parameter list must be a list"))?;
    let mut params = Vec::new();
    for param in params_node {
        let parts = param
            .as_list()
            .ok_or_else(|| Error::at(param.span, "each parameter must be (param name type)"))?;
        if parts.len() != 3 {
            return Err(Error::at(
                param.span,
                "param expects exactly a name and a type",
            ));
        }
        if parts[0].as_atom() != Some("param") {
            return Err(Error::at(
                parts[0].span,
                "each parameter must start with 'param'",
            ));
        }
        let param_name = atom_name(&parts[1], "a parameter name")?;
        validate_name(param_name, parts[1].span, "parameter")?;
        let ty = parse_type(&parts[2])?;
        params.push(Param {
            name: param_name.to_string(),
            ty,
            span: param.span,
        });
    }
    let ret = parse_type(&items[3])?;
    let body_node = items[4]
        .as_list()
        .ok_or_else(|| Error::at(items[4].span, "function body must be a list of expressions"))?;
    let body = parse_many(body_node)?;
    Ok(FnDef {
        name: name.to_string(),
        params,
        ret,
        body,
        span: node.span,
    })
}

fn parse_struct(node: &Node, items: &[Node]) -> Result<StructDef, Error> {
    if items.len() != 3 {
        return Err(Error::at(
            node.span,
            "struct expects (struct Name ((field name type) ...))",
        ));
    }
    let name = atom_name(&items[1], "a struct name")?;
    validate_name(name, items[1].span, "struct")?;
    let fields_node = items[2]
        .as_list()
        .ok_or_else(|| Error::at(items[2].span, "struct field list must be a list"))?;
    let mut fields = Vec::new();
    for field in fields_node {
        let parts = field
            .as_list()
            .ok_or_else(|| Error::at(field.span, "each field must be (field name type)"))?;
        if parts.len() != 3 {
            return Err(Error::at(
                field.span,
                "field expects exactly a name and a type",
            ));
        }
        if parts[0].as_atom() != Some("field") {
            return Err(Error::at(
                parts[0].span,
                "each struct field must start with 'field'",
            ));
        }
        let field_name = atom_name(&parts[1], "a field name")?;
        validate_name(field_name, parts[1].span, "field")?;
        let ty = parse_type(&parts[2])?;
        fields.push(FieldDef {
            name: field_name.to_string(),
            ty,
            span: field.span,
        });
    }
    Ok(StructDef {
        name: name.to_string(),
        fields,
        span: node.span,
    })
}

fn parse_enum(node: &Node, items: &[Node]) -> Result<EnumDef, Error> {
    if items.len() != 3 {
        return Err(Error::at(
            node.span,
            "enum expects (enum Name ((case Variant type...) ...))",
        ));
    }
    let name = atom_name(&items[1], "an enum name")?;
    validate_name(name, items[1].span, "enum")?;
    let variants_node = items[2]
        .as_list()
        .ok_or_else(|| Error::at(items[2].span, "enum variant list must be a list"))?;
    if variants_node.is_empty() {
        return Err(Error::at(
            items[2].span,
            "enum must declare at least one variant",
        ));
    }
    let mut variants: Vec<VariantDef> = Vec::new();
    for variant in variants_node {
        let parts = variant.as_list().ok_or_else(|| {
            Error::at(variant.span, "each variant must be (case Variant type...)")
        })?;
        if parts.len() < 2 {
            return Err(Error::at(
                variant.span,
                "case expects a variant name and optional payload types",
            ));
        }
        if parts[0].as_atom() != Some("case") {
            return Err(Error::at(
                parts[0].span,
                "each enum variant must start with 'case'",
            ));
        }
        let variant_name = atom_name(&parts[1], "a variant name")?;
        validate_name(variant_name, parts[1].span, "variant")?;
        if variants
            .iter()
            .any(|existing| existing.name == variant_name)
        {
            return Err(Error::at(
                parts[1].span,
                format!("variant '{}' is declared more than once", variant_name),
            ));
        }
        let mut payload = Vec::new();
        for type_node in &parts[2..] {
            payload.push(parse_type(type_node)?);
        }
        variants.push(VariantDef {
            name: variant_name.to_string(),
            payload,
            span: variant.span,
        });
    }
    Ok(EnumDef {
        name: name.to_string(),
        variants,
        span: node.span,
    })
}

pub fn parse_type(node: &Node) -> Result<TypeExpr, Error> {
    match &node.kind {
        NodeKind::Atom(name) => Ok(TypeExpr {
            name: name.clone(),
            args: Vec::new(),
            span: node.span,
        }),
        NodeKind::List(items) => {
            if items.is_empty() {
                return Err(Error::at(node.span, "type cannot be an empty list"));
            }
            let head = atom_name(&items[0], "a type constructor name")?;
            if head != "array" {
                return Err(Error::at(
                    items[0].span,
                    format!("unknown type constructor '{}'", head),
                ));
            }
            if items.len() != 2 {
                return Err(Error::at(
                    node.span,
                    "type (array T) takes exactly one element type",
                ));
            }
            let inner = parse_type(&items[1])?;
            Ok(TypeExpr {
                name: "array".to_string(),
                args: vec![inner],
                span: node.span,
            })
        }
        NodeKind::Str(_) => Err(Error::at(node.span, "a string is not a type")),
    }
}

pub fn parse_expr(node: &Node) -> Result<Expr, Error> {
    match &node.kind {
        NodeKind::Atom(text) => {
            let kind = match parse_literal_atom(text, node.span)? {
                Some(AtomLiteral::Unit) => ExprKind::Unit,
                Some(AtomLiteral::Bool(value)) => ExprKind::Bool(value),
                Some(AtomLiteral::Int(value)) => ExprKind::Int(value),
                Some(AtomLiteral::Float(value)) => ExprKind::Float(value),
                None => ExprKind::Var(text.clone()),
            };
            Ok(Expr {
                kind,
                span: node.span,
            })
        }
        NodeKind::Str(text) => Ok(Expr {
            kind: ExprKind::Str(text.clone()),
            span: node.span,
        }),
        NodeKind::List(items) => {
            if items.is_empty() {
                return Ok(Expr {
                    kind: ExprKind::Unit,
                    span: node.span,
                });
            }
            let head_span = items[0].span;
            let head = atom_name(&items[0], "an expression form")?;
            parse_head(head, head_span, node.span, items)
        }
    }
}

fn parse_head(head: &str, head_span: Span, span: Span, items: &[Node]) -> Result<Expr, Error> {
    match head {
        "let" => parse_let(span, items),
        "set" => parse_set(span, items),
        "if" => parse_if(span, items),
        "while" => parse_while(span, items),
        "do" => Ok(Expr {
            kind: ExprKind::Do(parse_many(&items[1..])?),
            span,
        }),
        "and" => parse_and_or(span, items, true),
        "or" => parse_and_or(span, items, false),
        "not" => parse_not(span, items),
        "." => parse_field(span, items),
        "set-field" => parse_set_field(span, items),
        "array" => Ok(Expr {
            kind: ExprKind::Array(parse_many(&items[1..])?),
            span,
        }),
        "at" => parse_at(span, items),
        "set-at" => parse_set_at(span, items),
        "push" => parse_push(span, items),
        "len" => parse_len(span, items),
        "str" => parse_str(span, items),
        "print" => parse_print(span, items, false, false),
        "println" => parse_print(span, items, true, false),
        "eprint" => parse_print(span, items, false, true),
        "eprintln" => parse_print(span, items, true, true),
        "match" => parse_match(span, items),
        "return" => parse_return(span, items),
        "fn" => Err(Error::at(
            head_span,
            "fn forms are only allowed at top level",
        )),
        "struct" => Err(Error::at(
            head_span,
            "struct forms are only allowed at top level",
        )),
        "enum" => Err(Error::at(
            head_span,
            "enum forms are only allowed at top level",
        )),
        "case" => Err(Error::at(head_span, "case is only valid inside a match")),
        "else" => Err(Error::at(head_span, "else is only valid inside a match")),
        "param" => Err(Error::at(
            head_span,
            "param is only valid inside a parameter list",
        )),
        "field" => Err(Error::at(
            head_span,
            "field is only valid inside a struct field list",
        )),
        _ => {
            if let Some(op) = binary_op(head) {
                let operands = parse_many(&items[1..])?;
                return Ok(Expr {
                    kind: ExprKind::Binary { op, operands },
                    span,
                });
            }
            if let Some(builtin) = Builtin::from_name(head) {
                return parse_builtin(span, items, builtin);
            }
            if parse_literal_atom(head, head_span)?.is_some() {
                return Err(Error::at(
                    head_span,
                    format!("literal '{}' cannot be called", head),
                ));
            }
            let args = parse_many(&items[1..])?;
            Ok(Expr {
                kind: ExprKind::Call {
                    name: head.to_string(),
                    args,
                },
                span,
            })
        }
    }
}

fn binary_op(head: &str) -> Option<BinOp> {
    match head {
        "+" => Some(BinOp::Add),
        "-" => Some(BinOp::Sub),
        "*" => Some(BinOp::Mul),
        "/" => Some(BinOp::Div),
        "%" => Some(BinOp::Mod),
        "=" => Some(BinOp::Eq),
        "!=" | "<>" => Some(BinOp::Ne),
        "<" => Some(BinOp::Lt),
        "<=" => Some(BinOp::Le),
        ">" => Some(BinOp::Gt),
        ">=" => Some(BinOp::Ge),
        _ => None,
    }
}

fn parse_let(span: Span, items: &[Node]) -> Result<Expr, Error> {
    if items.len() != 3 && items.len() != 4 {
        return Err(Error::at(
            span,
            "let expects (let name value) or (let name type value)",
        ));
    }
    let name = atom_name(&items[1], "a variable name")?;
    validate_name(name, items[1].span, "variable")?;
    let (ann, value_node) = if items.len() == 4 {
        (Some(parse_type(&items[2])?), &items[3])
    } else {
        (None, &items[2])
    };
    let value = parse_expr(value_node)?;
    Ok(Expr {
        kind: ExprKind::Let {
            name: name.to_string(),
            ann,
            value: Box::new(value),
        },
        span,
    })
}

fn parse_set(span: Span, items: &[Node]) -> Result<Expr, Error> {
    require_arity(span, items, 3, "set")?;
    let name = atom_name(&items[1], "a variable name")?;
    validate_name(name, items[1].span, "variable")?;
    let value = parse_expr(&items[2])?;
    Ok(Expr {
        kind: ExprKind::Set {
            name: name.to_string(),
            value: Box::new(value),
        },
        span,
    })
}

fn parse_if(span: Span, items: &[Node]) -> Result<Expr, Error> {
    require_arity(span, items, 4, "if")?;
    let cond = parse_expr(&items[1])?;
    let then_branch = parse_expr(&items[2])?;
    let else_branch = parse_expr(&items[3])?;
    Ok(Expr {
        kind: ExprKind::If {
            cond: Box::new(cond),
            then_branch: Box::new(then_branch),
            else_branch: Box::new(else_branch),
        },
        span,
    })
}

fn parse_while(span: Span, items: &[Node]) -> Result<Expr, Error> {
    if items.len() < 3 {
        return Err(Error::at(
            span,
            "while expects a condition and at least one body expression",
        ));
    }
    let cond = parse_expr(&items[1])?;
    let body = parse_many(&items[2..])?;
    Ok(Expr {
        kind: ExprKind::While {
            cond: Box::new(cond),
            body,
        },
        span,
    })
}

fn parse_and_or(span: Span, items: &[Node], is_and: bool) -> Result<Expr, Error> {
    if items.len() < 3 {
        return Err(Error::at(
            span,
            format!(
                "{} expects at least 2 operands",
                if is_and { "and" } else { "or" }
            ),
        ));
    }
    let operands = parse_many(&items[1..])?;
    let kind = if is_and {
        ExprKind::And(operands)
    } else {
        ExprKind::Or(operands)
    };
    Ok(Expr { kind, span })
}

fn parse_not(span: Span, items: &[Node]) -> Result<Expr, Error> {
    require_arity(span, items, 2, "not")?;
    let operand = parse_expr(&items[1])?;
    Ok(Expr {
        kind: ExprKind::Not(Box::new(operand)),
        span,
    })
}

fn parse_field(span: Span, items: &[Node]) -> Result<Expr, Error> {
    require_arity(span, items, 3, ".")?;
    let object = parse_expr(&items[1])?;
    let field = atom_name(&items[2], "a field name")?;
    validate_name(field, items[2].span, "field")?;
    Ok(Expr {
        kind: ExprKind::Field {
            object: Box::new(object),
            field: field.to_string(),
        },
        span,
    })
}

fn parse_set_field(span: Span, items: &[Node]) -> Result<Expr, Error> {
    require_arity(span, items, 4, "set-field")?;
    let object = parse_expr(&items[1])?;
    let field = atom_name(&items[2], "a field name")?;
    validate_name(field, items[2].span, "field")?;
    let value = parse_expr(&items[3])?;
    Ok(Expr {
        kind: ExprKind::SetField {
            object: Box::new(object),
            field: field.to_string(),
            value: Box::new(value),
        },
        span,
    })
}

fn parse_at(span: Span, items: &[Node]) -> Result<Expr, Error> {
    require_arity(span, items, 3, "at")?;
    let array = parse_expr(&items[1])?;
    let index = parse_expr(&items[2])?;
    Ok(Expr {
        kind: ExprKind::At {
            array: Box::new(array),
            index: Box::new(index),
        },
        span,
    })
}

fn parse_set_at(span: Span, items: &[Node]) -> Result<Expr, Error> {
    require_arity(span, items, 4, "set-at")?;
    let array = parse_expr(&items[1])?;
    let index = parse_expr(&items[2])?;
    let value = parse_expr(&items[3])?;
    Ok(Expr {
        kind: ExprKind::SetAt {
            array: Box::new(array),
            index: Box::new(index),
            value: Box::new(value),
        },
        span,
    })
}

fn parse_push(span: Span, items: &[Node]) -> Result<Expr, Error> {
    require_arity(span, items, 3, "push")?;
    let array = parse_expr(&items[1])?;
    let value = parse_expr(&items[2])?;
    Ok(Expr {
        kind: ExprKind::Push {
            array: Box::new(array),
            value: Box::new(value),
        },
        span,
    })
}

fn parse_len(span: Span, items: &[Node]) -> Result<Expr, Error> {
    require_arity(span, items, 2, "len")?;
    let value = parse_expr(&items[1])?;
    Ok(Expr {
        kind: ExprKind::Len(Box::new(value)),
        span,
    })
}

fn parse_str(span: Span, items: &[Node]) -> Result<Expr, Error> {
    require_arity(span, items, 2, "str")?;
    let value = parse_expr(&items[1])?;
    Ok(Expr {
        kind: ExprKind::ToStr(Box::new(value)),
        span,
    })
}

fn parse_print(span: Span, items: &[Node], newline: bool, stderr: bool) -> Result<Expr, Error> {
    if items.len() < 2 {
        let name = match (stderr, newline) {
            (false, false) => "print",
            (false, true) => "println",
            (true, false) => "eprint",
            (true, true) => "eprintln",
        };
        return Err(Error::at(span, format!("{} expects a format string", name)));
    }
    let template = parse_expr(&items[1])?;
    let args = parse_many(&items[2..])?;
    Ok(Expr {
        kind: ExprKind::Print {
            newline,
            stderr,
            template: Box::new(template),
            args,
        },
        span,
    })
}

fn parse_return(span: Span, items: &[Node]) -> Result<Expr, Error> {
    if items.len() > 2 {
        return Err(Error::at(
            span,
            "return expects (return) or (return expression)",
        ));
    }
    let value = match items.get(1) {
        Some(node) => Some(Box::new(parse_expr(node)?)),
        None => None,
    };
    Ok(Expr {
        kind: ExprKind::Return { value },
        span,
    })
}

fn parse_match(span: Span, items: &[Node]) -> Result<Expr, Error> {
    if items.len() < 3 {
        return Err(Error::at(
            span,
            "match expects a scrutinee and at least one (case ...) or (else ...) arm",
        ));
    }
    let scrutinee = parse_expr(&items[1])?;
    let mut cases: Vec<MatchCase> = Vec::new();
    let mut else_branch: Option<Vec<Expr>> = None;
    for arm in &items[2..] {
        let parts = arm
            .as_list()
            .ok_or_else(|| Error::at(arm.span, "match arm must be a list"))?;
        if parts.is_empty() {
            return Err(Error::at(arm.span, "match arm cannot be empty"));
        }
        let head = atom_name(&parts[0], "a match arm name")?;
        match head {
            "case" => {
                if else_branch.is_some() {
                    return Err(Error::at(arm.span, "case arms must precede the else arm"));
                }
                if parts.len() < 2 {
                    return Err(Error::at(
                        arm.span,
                        "case expects a variant or literal followed by a body",
                    ));
                }
                let pattern = parse_match_pattern(&parts[1])?;
                match &pattern {
                    MatchPattern::Literal(_) => {
                        let body = parse_many(&parts[2..])?;
                        cases.push(MatchCase {
                            pattern,
                            bindings: Vec::new(),
                            body,
                            span: arm.span,
                        });
                    }
                    MatchPattern::Variant(_) => {
                        if parts.len() < 3 {
                            return Err(Error::at(
                                arm.span,
                                "variant case expects (case Variant (binding...) body-expression...)",
                            ));
                        }
                        let bindings_node = parts[2].as_list().ok_or_else(|| {
                            Error::at(parts[2].span, "case bindings must be a list")
                        })?;
                        let mut bindings = Vec::new();
                        for binding in bindings_node {
                            let binding_name = atom_name(binding, "a binding name")?;
                            validate_name(binding_name, binding.span, "binding")?;
                            if bindings
                                .iter()
                                .any(|existing: &MatchBinding| existing.name == binding_name)
                            {
                                return Err(Error::at(
                                    binding.span,
                                    format!("duplicate binding '{}' in case", binding_name),
                                ));
                            }
                            bindings.push(MatchBinding {
                                name: binding_name.to_string(),
                                span: binding.span,
                            });
                        }
                        let body = parse_many(&parts[3..])?;
                        cases.push(MatchCase {
                            pattern,
                            bindings,
                            body,
                            span: arm.span,
                        });
                    }
                }
            }
            "else" => {
                if else_branch.is_some() {
                    return Err(Error::at(arm.span, "match can only have one else arm"));
                }
                else_branch = Some(parse_many(&parts[1..])?);
            }
            _ => {
                return Err(Error::at(
                    parts[0].span,
                    "match arm must start with 'case' or 'else'",
                ));
            }
        }
    }
    Ok(Expr {
        kind: ExprKind::Match {
            scrutinee: Box::new(scrutinee),
            cases,
            else_branch,
        },
        span,
    })
}

fn parse_match_pattern(node: &Node) -> Result<MatchPattern, Error> {
    match &node.kind {
        NodeKind::Str(text) => Ok(MatchPattern::Literal(MatchLiteral::Str(text.clone()))),
        NodeKind::Atom(text) => {
            let literal = match parse_literal_atom(text, node.span)? {
                Some(AtomLiteral::Unit) => Some(MatchLiteral::Unit),
                Some(AtomLiteral::Bool(value)) => Some(MatchLiteral::Bool(value)),
                Some(AtomLiteral::Int(value)) => Some(MatchLiteral::Int(value)),
                Some(AtomLiteral::Float(value)) => Some(MatchLiteral::Float(value)),
                None => None,
            };
            match literal {
                Some(literal) => Ok(MatchPattern::Literal(literal)),
                None => Ok(MatchPattern::Variant(text.clone())),
            }
        }
        NodeKind::List(_) => Err(Error::at(
            node.span,
            "match case target must be a variant name or literal",
        )),
    }
}

fn parse_builtin(span: Span, items: &[Node], builtin: Builtin) -> Result<Expr, Error> {
    let given = items.len() - 1;
    let expected = builtin.arity();
    if builtin.is_variadic() {
        if given < expected {
            return Err(Error::at(
                span,
                format!(
                    "{} expects at least {} argument(s), found {}",
                    builtin.name(),
                    expected,
                    given
                ),
            ));
        }
    } else if given != expected {
        return Err(Error::at(
            span,
            format!(
                "{} expects {} argument(s), found {}",
                builtin.name(),
                expected,
                given
            ),
        ));
    }
    Ok(Expr {
        kind: ExprKind::Builtin {
            builtin,
            args: parse_many(&items[1..])?,
        },
        span,
    })
}
