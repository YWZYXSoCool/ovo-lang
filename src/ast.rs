use crate::span::Span;

#[derive(Clone, Debug)]
pub struct TypeExpr {
    pub name: String,
    pub args: Vec<TypeExpr>,
    pub span: Span,
}

impl TypeExpr {
    pub fn render(&self) -> String {
        if self.args.is_empty() {
            self.name.clone()
        } else {
            let args: Vec<String> = self.args.iter().map(|arg| arg.render()).collect();
            format!("({} {})", self.name, args.join(" "))
        }
    }

    pub fn is_unit(&self) -> bool {
        self.args.is_empty() && (self.name == "unit" || self.name == "Unit")
    }

    pub fn argument(&self) -> Option<&TypeExpr> {
        self.args.first()
    }
}

#[derive(Clone, Debug)]
pub struct Program {
    pub functions: Vec<FnDef>,
    pub structs: Vec<StructDef>,
    pub enums: Vec<EnumDef>,
}

#[derive(Clone, Debug)]
pub struct FnDef {
    pub name: String,
    pub params: Vec<Param>,
    pub ret: TypeExpr,
    pub body: Vec<Expr>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: String,
    pub ty: TypeExpr,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct StructDef {
    pub name: String,
    pub fields: Vec<FieldDef>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct FieldDef {
    pub name: String,
    pub ty: TypeExpr,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct EnumDef {
    pub name: String,
    pub variants: Vec<VariantDef>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct VariantDef {
    pub name: String,
    pub payload: Vec<TypeExpr>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MatchLiteral {
    Unit,
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum MatchPattern {
    Variant(String),
    Literal(MatchLiteral),
}

#[derive(Clone, Debug)]
pub struct MatchCase {
    pub pattern: MatchPattern,
    pub bindings: Vec<MatchBinding>,
    pub body: Vec<Expr>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct MatchBinding {
    pub name: String,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl BinOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Mod => "%",
            BinOp::Eq => "=",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Builtin {
    Abs,
    Min,
    Max,
    Sqrt,
    Upper,
    Lower,
    Trim,
    Contains,
    StartsWith,
    EndsWith,
    Split,
    Join,
    Replace,
    Insert,
    Remove,
    Slice,
    ParseInt,
    ParseFloat,
    ToInt,
    ToFloat,
    ReadFile,
    WriteFile,
    AppendFile,
    ReadLines,
    FileExists,
    RemoveFile,
    Chars,
    Whitespace,
    Bytes,
    Ord,
    Chr,
    Exit,
    RunProcess,
}

impl Builtin {
    pub fn from_name(name: &str) -> Option<Builtin> {
        match name {
            "abs" => Some(Builtin::Abs),
            "min" => Some(Builtin::Min),
            "max" => Some(Builtin::Max),
            "sqrt" => Some(Builtin::Sqrt),
            "upper" => Some(Builtin::Upper),
            "lower" => Some(Builtin::Lower),
            "trim" => Some(Builtin::Trim),
            "contains" => Some(Builtin::Contains),
            "starts-with" => Some(Builtin::StartsWith),
            "ends-with" => Some(Builtin::EndsWith),
            "split" => Some(Builtin::Split),
            "join" => Some(Builtin::Join),
            "replace" => Some(Builtin::Replace),
            "insert" => Some(Builtin::Insert),
            "remove" => Some(Builtin::Remove),
            "slice" => Some(Builtin::Slice),
            "parse-int" => Some(Builtin::ParseInt),
            "parse-float" => Some(Builtin::ParseFloat),
            "to-int" => Some(Builtin::ToInt),
            "to-float" => Some(Builtin::ToFloat),
            "read-file" => Some(Builtin::ReadFile),
            "write-file" => Some(Builtin::WriteFile),
            "append-file" => Some(Builtin::AppendFile),
            "read-lines" => Some(Builtin::ReadLines),
            "file-exists?" => Some(Builtin::FileExists),
            "remove-file" => Some(Builtin::RemoveFile),
            "chars" => Some(Builtin::Chars),
            "whitespace?" => Some(Builtin::Whitespace),
            "bytes" => Some(Builtin::Bytes),
            "ord" => Some(Builtin::Ord),
            "chr" => Some(Builtin::Chr),
            "exit" => Some(Builtin::Exit),
            "run-process" => Some(Builtin::RunProcess),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Builtin::Abs => "abs",
            Builtin::Min => "min",
            Builtin::Max => "max",
            Builtin::Sqrt => "sqrt",
            Builtin::Upper => "upper",
            Builtin::Lower => "lower",
            Builtin::Trim => "trim",
            Builtin::Contains => "contains",
            Builtin::StartsWith => "starts-with",
            Builtin::EndsWith => "ends-with",
            Builtin::Split => "split",
            Builtin::Join => "join",
            Builtin::Replace => "replace",
            Builtin::Insert => "insert",
            Builtin::Remove => "remove",
            Builtin::Slice => "slice",
            Builtin::ParseInt => "parse-int",
            Builtin::ParseFloat => "parse-float",
            Builtin::ToInt => "to-int",
            Builtin::ToFloat => "to-float",
            Builtin::ReadFile => "read-file",
            Builtin::WriteFile => "write-file",
            Builtin::AppendFile => "append-file",
            Builtin::ReadLines => "read-lines",
            Builtin::FileExists => "file-exists?",
            Builtin::RemoveFile => "remove-file",
            Builtin::Chars => "chars",
            Builtin::Whitespace => "whitespace?",
            Builtin::Bytes => "bytes",
            Builtin::Ord => "ord",
            Builtin::Chr => "chr",
            Builtin::Exit => "exit",
            Builtin::RunProcess => "run-process",
        }
    }

    pub fn arity(self) -> usize {
        match self {
            Builtin::Replace | Builtin::Insert | Builtin::Slice => 3,
            Builtin::Min
            | Builtin::Max
            | Builtin::Contains
            | Builtin::StartsWith
            | Builtin::EndsWith
            | Builtin::Split
            | Builtin::Join
            | Builtin::Remove
            | Builtin::WriteFile
            | Builtin::AppendFile
            | Builtin::RunProcess => 2,
            Builtin::Abs
            | Builtin::Sqrt
            | Builtin::Upper
            | Builtin::Lower
            | Builtin::Trim
            | Builtin::ParseInt
            | Builtin::ParseFloat
            | Builtin::ToInt
            | Builtin::ToFloat
            | Builtin::ReadFile
            | Builtin::ReadLines
            | Builtin::FileExists
            | Builtin::RemoveFile
            | Builtin::Chars
            | Builtin::Whitespace
            | Builtin::Bytes
            | Builtin::Ord
            | Builtin::Chr
            | Builtin::Exit => 1,
        }
    }

    pub fn is_variadic(self) -> bool {
        matches!(self, Builtin::Min | Builtin::Max)
    }
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Unit,
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Var(String),
    Let {
        name: String,
        ann: Option<TypeExpr>,
        value: Box<Expr>,
    },
    Set {
        name: String,
        value: Box<Expr>,
    },
    If {
        cond: Box<Expr>,
        then_branch: Box<Expr>,
        else_branch: Box<Expr>,
    },
    While {
        cond: Box<Expr>,
        body: Vec<Expr>,
    },
    Do(Vec<Expr>),
    Call {
        name: String,
        args: Vec<Expr>,
    },
    Field {
        object: Box<Expr>,
        field: String,
    },
    SetField {
        object: Box<Expr>,
        field: String,
        value: Box<Expr>,
    },
    Array(Vec<Expr>),
    At {
        array: Box<Expr>,
        index: Box<Expr>,
    },
    SetAt {
        array: Box<Expr>,
        index: Box<Expr>,
        value: Box<Expr>,
    },
    Push {
        array: Box<Expr>,
        value: Box<Expr>,
    },
    Len(Box<Expr>),
    ToStr(Box<Expr>),
    Print {
        newline: bool,
        stderr: bool,
        template: Box<Expr>,
        args: Vec<Expr>,
    },
    Binary {
        op: BinOp,
        operands: Vec<Expr>,
    },
    And(Vec<Expr>),
    Or(Vec<Expr>),
    Not(Box<Expr>),
    Builtin {
        builtin: Builtin,
        args: Vec<Expr>,
    },
    Match {
        scrutinee: Box<Expr>,
        cases: Vec<MatchCase>,
        else_branch: Option<Vec<Expr>>,
    },
    Return {
        value: Option<Box<Expr>>,
    },
}
