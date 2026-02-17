use logos::{Logos, skip};

use crate::span::Span;

pub fn lex(src: &str) -> Vec<Token> {
    let mut tokens: Vec<_> = TokenKind::lexer(src)
        .spanned()
        .map(|(k, s)| {
            let k = k.unwrap_or(TokenKind::Error);
            let s = Span::from_points(s.start, s.end);
            Token { kind: k, span: s }
        })
        .collect();
    tokens.push(Token {
        kind: TokenKind::Eof,
        span: Span::new(src.len(), 0),
    });
    tokens
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Token {
    pub span: Span,
    pub kind: TokenKind,
}

#[derive(Logos, Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum TokenKind {
    #[token("{")]
    OpenBrace,
    #[token("[")]
    OpenBracket,
    #[token("(")]
    OpenParen,
    #[token("}")]
    CloseBrace,
    #[token("]")]
    CloseBracket,
    #[token(")")]
    CloseParen,

    #[token(":")]
    Colon,
    #[token("::")]
    DoubleColon,
    #[token(";")]
    Semicolon,
    #[token(",")]
    Comma,

    #[token("+!")]
    PlusExclaim,

    #[token("+")]
    Plus,
    #[token("-")]
    Minus,
    #[token("*")]
    Asterisk,
    #[token("/")]
    Slash,
    #[token("%")]
    Percent,

    #[token("=")]
    Equal,
    #[token("!")]
    Exclaim,

    #[token("==")]
    DoubleEqual,
    #[token("!=")]
    ExclaimEqual,
    #[token("<")]
    Less,
    #[token(">")]
    Greater,
    #[token("<=")]
    LessEqual,
    #[token(">=")]
    GreaterEqual,

    #[token("&&")]
    DoubleAmp,
    #[token("||")]
    DoubleBar,

    #[token("&")]
    Amp,
    #[token("&!")]
    AmpExclaim,

    #[regex(r"\@[_a-zA-Z][_a-zA-Z0-9]*")]
    AtIdentifier,
    #[regex(r"[_a-zA-Z][_a-zA-Z0-9]*")]
    Identifier,
    #[regex(r"-?[0-9][0-9_]*")]
    DecimalLiteral,

    #[regex(r"[ \t\n]", skip)]
    Whitespace,
    #[regex(r"//.*\n", skip)]
    Comment,
    Error,
    Eof,
}
