use logos::Logos;

use crate::span::Span;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Token<'a> {
    pub src: &'a str,
    pub span: Span,
    pub kind: TokenKind,
}

pub fn lex(src: &'_ str) -> Vec<Token<'_>> {
    let mut tokens: Vec<_> = TokenKind::lexer(src)
        .spanned()
        .map(|(t, s)| {
            let span = Span::from_points(s.start, s.end);
            let t = t.unwrap_or(TokenKind::Error);
            let src = &src[span];
            Token { span, src, kind: t }
        })
        .collect();

    let eof = Token {
        span: Span::new(src.len(), 0),
        src: "",
        kind: TokenKind::Eof,
    };
    tokens.push(eof);

    tokens
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Logos)]
pub enum TokenKind {
    #[token("[")]
    OpenSquare,
    #[token("{")]
    OpenCurly,
    #[token("(")]
    OpenParen,
    #[token("]")]
    CloseSquare,
    #[token("}")]
    CloseCurly,
    #[token(")")]
    CloseParen,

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
    #[token("|")]
    Bar,
    #[token("=")]
    Equal,
    #[token(":")]
    Colon,
    #[token(";")]
    Semicolon,
    #[token("::")]
    DoubleColon,
    #[token("&")]
    Ampersand,
    #[token("!")]
    Exclaim,

    #[regex(r"-?[0-9][_0-9]*")]
    Decimal,
    #[regex(r"[_a-zA-Z][_a-zA-Z0-9]*")]
    Ident,
    #[regex(r"@[_a-zA-Z][_a-zA-Z0-9]*")]
    AtIdent,

    Eof,
    Error,

    #[regex(r"[ \t\n]", logos::skip)]
    Whitespace,

    #[token("+=")]
    PlusEqual,
    #[token("-=")]
    MinusEqual,
    #[token("*=")]
    AsteriskEqual,
    #[token("/=")]
    SlashEqual,
    #[token("%=")]
    PercentEqual,
    #[token("&=")]
    AmpersandEqual,
    #[token("|=")]
    BarEqual,
    #[token("^=")]
    CaretEqual,
    #[token("<<=")]
    DoubleLessEqual,
    #[token(">>=")]
    DoubleGreaterEqual,
    #[token("<<")]
    DoubleLess,
    #[token(">>")]
    DoubleGreater,
    #[token("^")]
    Caret,
    #[token("==")]
    DoubleEqual,
    #[token("!=")]
    ExclaimEqual,
    #[token("<")]
    Less,
    #[token("<=")]
    LessEqual,
    #[token(">")]
    Greater,
    #[token(">=")]
    GreaterEqual,
    #[token("&&")]
    DoubleAmpersand,
    #[token("||")]
    DoubleBar,
    #[token("#")]
    Hashtag,
    #[token(",")]
    Comma,
    #[token(".")]
    Period,
    #[token("..")]
    DoublePeriod,
}
