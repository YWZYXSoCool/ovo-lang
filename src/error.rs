use crate::span::Span;

#[derive(Clone, Debug)]
pub struct Error {
    pub span: Option<Span>,
    pub message: String,
}

impl Error {
    pub fn at(span: Span, message: impl Into<String>) -> Self {
        Error {
            span: Some(span),
            message: message.into(),
        }
    }

    pub fn anywhere(message: impl Into<String>) -> Self {
        Error {
            span: None,
            message: message.into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Frame {
    pub function: String,
    pub span: Option<Span>,
}

#[derive(Clone, Debug)]
pub struct RuntimeError {
    pub span: Option<Span>,
    pub message: String,
    pub trace: Vec<Frame>,
    pub omitted_frames: usize,
}

impl RuntimeError {
    pub fn at(span: Span, message: impl Into<String>) -> Self {
        RuntimeError {
            span: Some(span),
            message: message.into(),
            trace: Vec::new(),
            omitted_frames: 0,
        }
    }

    pub fn anywhere(message: impl Into<String>) -> Self {
        RuntimeError {
            span: None,
            message: message.into(),
            trace: Vec::new(),
            omitted_frames: 0,
        }
    }
}

fn line_text(source: &str, line: usize) -> Option<&str> {
    if line == 0 {
        return None;
    }
    source.lines().nth(line - 1)
}

fn snippet(source: &str, span: Span) -> String {
    let mut out = String::new();
    let text = match line_text(source, span.line) {
        Some(text) => text,
        None => return out,
    };
    out.push_str(text);
    out.push('\n');
    let width = text.chars().count();
    let target = span.col.min(width + 1).saturating_sub(1);
    for (used, ch) in text.chars().enumerate() {
        if used >= target {
            break;
        }
        out.push(if ch == '\t' { '\t' } else { ' ' });
    }
    out.push('^');
    out.push('\n');
    out
}

fn header(file: &str, span: Option<Span>, kind: &str, message: &str) -> String {
    match span {
        Some(span) => format!(
            "{}:{}:{}: {}: {}\n",
            file, span.line, span.col, kind, message
        ),
        None => format!("{}: {}: {}\n", file, kind, message),
    }
}

pub fn render_compile_error(file: &str, source: &str, error: &Error) -> String {
    let mut out = header(file, error.span, "error", &error.message);
    if let Some(span) = error.span {
        out.push_str(&snippet(source, span));
    }
    out
}

pub fn render_runtime_error(file: &str, source: &str, error: &RuntimeError) -> String {
    let mut out = header(file, error.span, "runtime error", &error.message);
    if let Some(span) = error.span {
        out.push_str(&snippet(source, span));
    }
    for frame in &error.trace {
        match frame.span {
            Some(span) => out.push_str(&format!(
                "  in function '{}' (called at {}:{}:{})\n",
                frame.function, file, span.line, span.col
            )),
            None => out.push_str(&format!("  in function '{}'\n", frame.function)),
        }
    }
    if error.omitted_frames > 0 {
        out.push_str(&format!(
            "  ... ({} more call frame(s))\n",
            error.omitted_frames
        ));
    }
    out
}
