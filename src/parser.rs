use crate::error::Error;
use crate::lexer::{Token, TokenKind};
use crate::span::Span;

#[derive(Clone, Debug)]
pub enum NodeKind {
    Atom(String),
    Str(String),
    List(Vec<Node>),
}

#[derive(Clone, Debug)]
pub struct Node {
    pub kind: NodeKind,
    pub span: Span,
}

impl Node {
    pub fn as_atom(&self) -> Option<&str> {
        match &self.kind {
            NodeKind::Atom(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[Node]> {
        match &self.kind {
            NodeKind::List(items) => Some(items),
            _ => None,
        }
    }
}

const MAX_NESTING: usize = 1000;

pub fn parse(tokens: &[Token]) -> Result<Vec<Node>, Error> {
    let mut position = 0usize;
    let mut nodes = Vec::new();
    loop {
        match &tokens[position].kind {
            TokenKind::Eof => break,
            _ => nodes.push(parse_node(tokens, &mut position, 0)?),
        }
    }
    Ok(nodes)
}

fn parse_node(tokens: &[Token], position: &mut usize, depth: usize) -> Result<Node, Error> {
    let token = &tokens[*position];
    if depth > MAX_NESTING {
        return Err(Error::at(token.span, "expression nesting is too deep"));
    }
    match &token.kind {
        TokenKind::LParen => {
            let span = token.span;
            *position += 1;
            let mut items = Vec::new();
            loop {
                match &tokens[*position].kind {
                    TokenKind::RParen => {
                        *position += 1;
                        break;
                    }
                    TokenKind::Eof => {
                        return Err(Error::at(span, "unclosed '('"));
                    }
                    _ => items.push(parse_node(tokens, position, depth + 1)?),
                }
            }
            Ok(Node {
                kind: NodeKind::List(items),
                span,
            })
        }
        TokenKind::RParen => Err(Error::at(token.span, "unexpected ')'")),
        TokenKind::Atom(text) => {
            let node = Node {
                kind: NodeKind::Atom(text.clone()),
                span: token.span,
            };
            *position += 1;
            Ok(node)
        }
        TokenKind::Str(text) => {
            let node = Node {
                kind: NodeKind::Str(text.clone()),
                span: token.span,
            };
            *position += 1;
            Ok(node)
        }
        TokenKind::Eof => Err(Error::at(token.span, "unexpected end of input")),
    }
}
