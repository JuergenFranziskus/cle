use logos::Logos;

use crate::span::Span;

pub fn lex(src: &str) -> Vec<Token> {
    let mut tokens: Vec<Token> = TokenKind::lexer(src)
        .spanned()
        .map(|(t, s)| {
            let kind = t.unwrap_or(TokenKind::Error);
            let span = Span::from_points(s.start as u32, s.end as u32);
            Token { kind, span }
        })
        .collect();
    tokens.push(Token {
        kind: TokenKind::Eof,
        span: Span::new(src.len() as u32, 0),
    });
    tokens
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

#[derive(Logos, Copy, Clone, Debug, PartialEq, Eq)]
pub enum TokenKind {
    #[regex("[a-zA-Z_][0-9a-zA-Z_]*[']*")]
    Identifier,
    #[regex("@[a-zA-Z_][0-9a-zA-Z_]*[']*")]
    EscapedIdentifier,
    #[regex("-?[0-9][0-9_]*")]
    DecimalLiteral,

    #[token("::")]
    DoubleColon,
    #[token(";")]
    Semicolon,
    #[token("(")]
    OpenParenthesis,
    #[token(")")]
    CloseParenthesis,
    #[token("{")]
    OpenBrace,
    #[token("}")]
    CloseBrace,
    #[token("+")]
    Plus,
    #[token("-")]
    Minus,
    #[token("*")]
    Asterisk,
    #[token("/")]
    Slash,
    #[token("=")]
    Equal,
    #[token(",")]
    Comma,
    #[token("!")]
    Exclamation,
    #[token("&")]
    Ampersand,

    #[regex(r"//[^\n]*", logos::skip)]
    Comment,
    #[regex(r"[ \n\t\f]+", logos::skip)]
    Whitespace,
    Error,
    Eof,
}
