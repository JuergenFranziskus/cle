use crate::{
    ast::{Ast, AstMember, BlockExpr, Expr, ExprKind, Function, TyExpr, TyExprKind},
    span::Span,
    token::{Token, TokenKind},
};

pub struct Parser<'a> {
    src: &'a str,
    tokens: &'a [Token],
    index: usize,
    errs: Vec<ParseErr>,
}
impl<'a> Parser<'a> {
    pub fn new(src: &'a str, tokens: &'a [Token]) -> Self {
        Self {
            src,
            tokens,
            index: 0,
            errs: Vec::new(),
        }
    }

    pub fn parse(mut self) -> (Ast, Vec<ParseErr>) {
        let mut members = Vec::new();

        while !self.is(TokenKind::Eof) {
            let Ok(member) = self.parse_ast_member() else {
                break;
            };
            members.push(member);
        }

        let ast = Ast { members };
        (ast, self.errs)
    }

    fn parse_ast_member(&mut self) -> Res<AstMember> {
        let name = self.take(TokenKind::Identifier)?;
        let double_colon = self.take(TokenKind::DoubleColon)?;

        if self.is_identifier("fun") {
            Ok(AstMember::Function(
                self.parse_function(name, double_colon)?,
            ))
        } else {
            todo!()
        }
    }
    fn parse_function(&mut self, name: Token, double_colon: Token) -> Res<Function> {
        let fun_keyword = self.take_keyword("fun")?;
        let entry_keyword = self.maybe_at_keyword("entry");
        let open_paren = self.take(TokenKind::OpenParen)?;
        let close_paren = self.take(TokenKind::CloseParen)?;
        let ret_ty = if self.is(TokenKind::OpenBrace) {
            None
        } else {
            Some(self.parse_ty_expr()?)
        };
        let body = self.parse_block_expr()?;

        let span = Span::merge(name.span, body.span);

        Ok(Function {
            span,
            name,
            double_colon,
            fun_keyword,
            entry_keyword,
            open_paren,
            close_paren,
            ret_ty,
            body,
        })
    }

    fn parse_expr(&mut self) -> Res<Expr> {
        self.parse_leaf_expr()
    }

    fn parse_leaf_expr(&mut self) -> Res<Expr> {
        match self.kind() {
            TokenKind::OpenBrace => {
                let block = self.parse_block_expr()?;
                Ok(Expr {
                    span: block.span,
                    kind: ExprKind::Block(block),
                })
            }
            TokenKind::DecimalLiteral => {
                let span = self.span();
                self.next();
                Ok(Expr {
                    span,
                    kind: ExprKind::Decimal,
                })
            }
            _ => {
                self.err(Expected::Expr);
                Err(())
            }
        }
    }
    fn parse_block_expr(&mut self) -> Res<BlockExpr> {
        let open_brace = self.take(TokenKind::OpenBrace)?;
        let mut statements = Vec::new();
        let mut value = None;

        while !self.is(TokenKind::CloseBrace) {
            let expr = self.parse_expr()?;
            if let Some(semicolon) = self.maybe(TokenKind::Semicolon) {
                statements.push((expr, semicolon));
            } else {
                value = Some(Box::new(expr));
                break;
            }
        }
        let close_brace = self.take(TokenKind::CloseBrace)?;

        let span = Span::merge(open_brace.span, close_brace.span);

        Ok(BlockExpr {
            span,
            open_brace,
            close_brace,
            statements,
            value,
        })
    }

    fn parse_ty_expr(&mut self) -> Res<TyExpr> {
        self.parse_leaf_ty_expr()
    }
    fn parse_leaf_ty_expr(&mut self) -> Res<TyExpr> {
        let token = self.take(TokenKind::Identifier)?;
        Ok(TyExpr {
            span: token.span,
            kind: TyExprKind::Named,
        })
    }

    fn maybe_at_keyword(&mut self, word: &str) -> Option<Token> {
        if self.is_at_identifier(word) {
            let token = self.curr();
            self.next();
            Some(token)
        } else {
            None
        }
    }
    fn maybe_keyword(&mut self, word: &str) -> Option<Token> {
        if self.is_identifier(word) {
            let token = self.curr();
            self.next();
            Some(token)
        } else {
            None
        }
    }
    fn maybe(&mut self, kind: TokenKind) -> Option<Token> {
        if self.is(kind) {
            let token = self.curr();
            self.next();
            Some(token)
        } else {
            None
        }
    }
    fn take_at_keyword(&mut self, word: &'static str) -> Res<Token> {
        if self.is_at_identifier(word) {
            let token = self.curr();
            self.next();
            Ok(token)
        } else {
            self.err(Expected::AtKeyword(word));
            Err(())
        }
    }
    fn take_keyword(&mut self, word: &'static str) -> Res<Token> {
        if self.is_identifier(word) {
            let token = self.curr();
            self.next();
            Ok(token)
        } else {
            self.err(Expected::Keyword(word));
            Err(())
        }
    }
    fn take(&mut self, kind: TokenKind) -> Res<Token> {
        if self.is(kind) {
            let token = self.curr();
            self.next();
            Ok(token)
        } else {
            self.err(Expected::Token(kind));
            Err(())
        }
    }
    fn next(&mut self) {
        self.advance(1);
    }
    fn advance(&mut self, by: usize) {
        self.index += by;
    }
    fn is_at_identifier(&self, name: &str) -> bool {
        let TokenKind::AtIdentifier = self.kind() else {
            return false;
        };
        let span = self.span();
        let src = &self.src[span];
        let src = &src[1..];
        src == name
    }
    fn is_identifier(&self, name: &str) -> bool {
        let TokenKind::Identifier = self.kind() else {
            return false;
        };
        let span = self.span();
        let src = &self.src[span];
        src == name
    }
    fn is(&self, kind: TokenKind) -> bool {
        self.kind() == kind
    }

    fn span(&self) -> Span {
        self.curr().span
    }
    fn kind(&self) -> TokenKind {
        self.curr().kind
    }
    fn curr(&self) -> Token {
        self.peek(0)
    }
    fn peek(&self, n: usize) -> Token {
        let i = self.index + n;
        self.tokens[i]
    }
    fn peek_kind(&self, n: usize) -> TokenKind {
        self.peek(n).kind
    }

    fn err(&mut self, kind: impl Into<ParseErrKind>) {
        let at = self.curr();
        self.errs.push(ParseErr {
            at,
            kind: kind.into(),
        });
    }
}

type Res<T> = Result<T, ()>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ParseErr {
    pub at: Token,
    pub kind: ParseErrKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ParseErrKind {
    Expected(Expected),
}
impl From<Expected> for ParseErrKind {
    fn from(value: Expected) -> Self {
        Self::Expected(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Expected {
    Token(TokenKind),
    Keyword(&'static str),
    AtKeyword(&'static str),
    TyExpr,
    Expr,
}
