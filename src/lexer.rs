use crate::error::Error;
use crate::span::Span;

#[derive(Clone, Debug, PartialEq)]
pub enum TokenKind {
    LParen,
    RParen,
    Atom(String),
    Str(String),
    Eof,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

pub fn tokenize(source: &str) -> Result<Vec<Token>, Error> {
    let mut tokens = Vec::new();
    let mut chars = source.chars().peekable();
    let mut line = 1usize;
    let mut col = 1usize;

    while let Some(&ch) = chars.peek() {
        if ch == '\n' {
            chars.next();
            line += 1;
            col = 1;
            continue;
        }
        if ch.is_whitespace() {
            chars.next();
            col += 1;
            continue;
        }
        if ch == ';' {
            while let Some(&c) = chars.peek() {
                if c == '\n' {
                    break;
                }
                chars.next();
                col += 1;
            }
            continue;
        }
        let span = Span::new(line, col);
        match ch {
            '(' => {
                chars.next();
                col += 1;
                tokens.push(Token {
                    kind: TokenKind::LParen,
                    span,
                });
            }
            ')' => {
                chars.next();
                col += 1;
                tokens.push(Token {
                    kind: TokenKind::RParen,
                    span,
                });
            }
            '"' => {
                chars.next();
                col += 1;
                let mut text = String::new();
                loop {
                    match chars.next() {
                        None => return Err(Error::at(span, "unterminated string literal")),
                        Some('"') => {
                            col += 1;
                            break;
                        }
                        Some('\\') => {
                            col += 1;
                            match chars.next() {
                                None => return Err(Error::at(span, "unterminated string literal")),
                                Some('n') => {
                                    text.push('\n');
                                    col += 1;
                                }
                                Some('t') => {
                                    text.push('\t');
                                    col += 1;
                                }
                                Some('r') => {
                                    text.push('\r');
                                    col += 1;
                                }
                                Some('\\') => {
                                    text.push('\\');
                                    col += 1;
                                }
                                Some('"') => {
                                    text.push('"');
                                    col += 1;
                                }
                                Some('\n') => {
                                    text.push('\n');
                                    line += 1;
                                    col = 1;
                                }
                                Some(other) => {
                                    return Err(Error::at(
                                        span,
                                        format!("unknown string escape '\\{}'", other),
                                    ));
                                }
                            }
                        }
                        Some('\n') => {
                            text.push('\n');
                            line += 1;
                            col = 1;
                        }
                        Some(other) => {
                            text.push(other);
                            col += 1;
                        }
                    }
                }
                tokens.push(Token {
                    kind: TokenKind::Str(text),
                    span,
                });
            }
            _ => {
                let mut text = String::new();
                while let Some(&c) = chars.peek() {
                    if c.is_whitespace() || c == '(' || c == ')' || c == '"' || c == ';' {
                        break;
                    }
                    text.push(c);
                    chars.next();
                    col += 1;
                }
                tokens.push(Token {
                    kind: TokenKind::Atom(text),
                    span,
                });
            }
        }
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        span: Span::new(line, col),
    });
    Ok(tokens)
}
