use crate::{
    ast::{
        Ast, AstMember, BinaryOp, BlockExpr, Expr, ExprKind, FuncParameter, Function, TyExpr,
        TyExprKind,
    },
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
        let params = self.parse_func_parameters()?;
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
            params,
            close_paren,
            ret_ty,
            body,
        })
    }
    fn parse_func_parameters(&mut self) -> Res<Vec<FuncParameter>> {
        let mut params = Vec::new();
        while !self.is(TokenKind::CloseParen) {
            let exclaim = self.maybe(TokenKind::Exclaim);
            let name = self.take(TokenKind::Identifier)?;
            let ty = self.parse_ty_expr()?;
            let span = Span::merge(name.span, ty.span);
            params.push(FuncParameter { span, exclaim, name, ty });

            if self.is(TokenKind::Comma) {
                self.next();
            } else if !self.is(TokenKind::CloseParen) {
                self.err(Expected::Token(TokenKind::CloseParen));
                return Err(());
            }
        }

        Ok(params)
    }

    fn parse_expr(&mut self) -> Res<Expr> {
        self.parse_assign_expr()
    }
    fn parse_assign_expr(&mut self) -> Res<Expr> {
        let lhs = self.parse_pratt_expr()?;
        if self.is(TokenKind::Equal) {
            self.next();
            let rhs = self.parse_pratt_expr()?;
            let span = Span::merge(lhs.span, rhs.span);
            Ok(Expr {
                span,
                kind: ExprKind::Assign(Box::new(lhs), Box::new(rhs)),
            })
        } else {
            Ok(lhs)
        }
    }
    fn parse_pratt_expr(&mut self) -> Res<Expr> {
        self.parse_pratt_expr_rec(i16::MIN)
    }
    fn parse_pratt_expr_rec(&mut self, min_bp: i16) -> Res<Expr> {
        let down = Self::parse_prefix_expr;

        let mut lhs = down(self)?;

        loop {
            let op = match self.kind() {
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Subtract,
                TokenKind::Asterisk => BinaryOp::Multiply,
                TokenKind::Slash => BinaryOp::Divide,
                TokenKind::Percent => BinaryOp::Modulo,
                TokenKind::DoubleEqual => BinaryOp::Equal,
                TokenKind::ExclaimEqual => BinaryOp::NotEqual,
                TokenKind::Greater => BinaryOp::Greater,
                TokenKind::Less => BinaryOp::Less,
                TokenKind::GreaterEqual => BinaryOp::GreaterEqual,
                TokenKind::LessEqual => BinaryOp::LessEqual,
                TokenKind::DoubleAmp => BinaryOp::LogicalAnd,
                TokenKind::DoubleBar => BinaryOp::LogicalOr,
                _ => break,
            };

            let (l_bp, r_bp) = op.binding_power();
            if l_bp < min_bp {
                break;
            }

            self.next();
            let rhs = self.parse_pratt_expr_rec(r_bp)?;
            lhs = Expr {
                span: Span::merge(lhs.span, rhs.span),
                kind: ExprKind::Binary(op, Box::new(lhs), Box::new(rhs)),
            };
        }

        Ok(lhs)
    }
    fn parse_prefix_expr(&mut self) -> Res<Expr> {
        match self.kind() {
            TokenKind::Amp => {
                let start = self.span();
                self.next();
                let rhs = self.parse_prefix_expr()?;
                let span = Span::merge(start, rhs.span);
                Ok(Expr { span, kind: ExprKind::AddrOf(false, Box::new(rhs)) })
            }
            TokenKind::AmpExclaim => {
                let start = self.span();
                self.next();
                let rhs = self.parse_prefix_expr()?;
                let span = Span::merge(start, rhs.span);
                Ok(Expr { span, kind: ExprKind::AddrOf(true, Box::new(rhs)) })
            }
            TokenKind::Asterisk => {
                let start = self.span();
                self.next();
                let rhs = self.parse_prefix_expr()?;
                let span = Span::merge(start, rhs.span);
                Ok(Expr { span, kind: ExprKind::Dereference(Box::new(rhs)) })
            }
            _ => self.parse_postfix_expr(),
        }
    }
    fn parse_postfix_expr(&mut self) -> Res<Expr> {
        let mut lhs = self.parse_leaf_expr()?;
        loop {
            match self.kind() {
                TokenKind::OpenParen => lhs = self.parse_call_expr(lhs)?,
                TokenKind::OpenBracket => lhs = self.parse_index_expr(lhs)?,
                _ => break,
            }
        }

        Ok(lhs)
    }
    
    fn parse_call_expr(&mut self, lhs: Expr) -> Res<Expr> {
        let open_paren = self.take(TokenKind::OpenParen)?;
        let mut args = Vec::new();

        while !self.is(TokenKind::CloseParen) {
            let arg = self.parse_expr()?;
            args.push(arg);
            if self.is(TokenKind::Comma) {
                self.next();
            } else if !self.is(TokenKind::CloseParen) {
                self.err(Expected::Token(TokenKind::CloseParen));
                return Err(());
            }
        }
        let close_paren = self.take(TokenKind::CloseParen)?;
        let span = Span::merge(open_paren.span, close_paren.span);

        Ok(Expr {
            span,
            kind: ExprKind::Call(Box::new(lhs), args),
        })
    }
    fn parse_index_expr(&mut self, lhs: Expr) -> Res<Expr> {
        let start = self.take(TokenKind::OpenBracket)?;
        let index = self.parse_expr()?;
        let end = self.take(TokenKind::CloseBracket)?;

        let span = Span::merge(start.span, end.span);

        Ok(Expr {
            span,
            kind: ExprKind::Index(Box::new(lhs), Box::new(index)),
        })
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
            TokenKind::OpenParen => self.parse_parenthesized_expr(),
            TokenKind::Identifier if self.is_identifier("while") => self.parse_while_expr(),
            TokenKind::Identifier => {
                let span = self.span();
                self.next();
                Ok(Expr {
                    span,
                    kind: ExprKind::Name,
                })
            }
            TokenKind::Plus if self.peek_kind(1) == TokenKind::Identifier => {
                let start = self.span();
                self.next();
                let token = self.curr();
                self.next();
                let span = Span::merge(start, token.span);
                Ok(Expr {
                    span,
                    kind: ExprKind::Declaration(false, token),
                })
            }
            TokenKind::PlusExclaim if self.peek_kind(1) == TokenKind::Identifier => {
                let start = self.span();
                self.next();
                let token = self.curr();
                self.next();
                let span = Span::merge(start, token.span);
                Ok(Expr {
                    span,
                    kind: ExprKind::Declaration(true, token),
                })
            }
            TokenKind::AtIdentifier if self.is_at_identifier("println") => self.parse_println_expr(),
            TokenKind::OpenBracket => self.parse_array_expr(),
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
            if let Some(value) = value.take() {
                statements.push(value);
            }

            let expr = self.parse_expr()?;
            let needs_semicolon = expr.kind.needs_semicolon();
            if let Some(_semicolon) = self.maybe(TokenKind::Semicolon) {
                statements.push(expr);
            } else {
                value = Some(expr);
                if needs_semicolon {
                    break;
                }
            }
        }
        let close_brace = self.take(TokenKind::CloseBrace)?;

        let span = Span::merge(open_brace.span, close_brace.span);

        Ok(BlockExpr {
            span,
            open_brace,
            close_brace,
            statements,
            value: value.map(Box::new),
        })
    }
    fn parse_parenthesized_expr(&mut self) -> Res<Expr> {
        let open = self.take(TokenKind::OpenParen)?;
        let inner = self.parse_expr()?;
        let close = self.take(TokenKind::CloseParen)?;

        Ok(Expr {
            span: Span::merge(open.span, close.span),
            kind: ExprKind::Parenthesized(open, Box::new(inner), close),
        })
    }
    fn parse_println_expr(&mut self) -> Res<Expr> {
        let println = self.take_at_keyword("println")?;
        let value = self.parse_expr()?;
        let span = Span::merge(println.span, value.span);

        Ok(Expr {
            span,
            kind: ExprKind::Println(Box::new(value)),
        })
    }
    fn parse_while_expr(&mut self) -> Res<Expr> {
        let while_word = self.take_keyword("while")?;
        let condition = self.parse_expr()?;

        let body = self.parse_block_expr()?;
        let body = Expr { span: body.span, kind: ExprKind::Block(body) };

        let span = Span::merge(while_word.span, body.span);

        Ok(Expr {span, kind: ExprKind::While(Box::new(condition), Box::new(body)) })
    }
    fn parse_array_expr(&mut self) -> Res<Expr> {
        let start = self.take(TokenKind::OpenBracket)?;

        let first = self.parse_expr()?;

        let kind = if self.is(TokenKind::Semicolon) {
            self.next();
            let size = self.parse_expr()?;
            ExprKind::ArraySplat(Box::new(first), Box::new(size))
        }
        else {
            let mut values = vec!(first);
            while !self.is(TokenKind::CloseBracket) {
                let value = self.parse_expr()?;
                values.push(value);

                if self.is(TokenKind::Comma) {
                    self.next();
                }
                else {
                    break;
                }
            }

            ExprKind::Array(values)
        };

        let end = self.take(TokenKind::CloseBracket)?;

        let span = Span::merge(start.span, end.span);
        Ok(Expr { span, kind })
    }

    fn parse_ty_expr(&mut self) -> Res<TyExpr> {
        self.parse_prefix_ty_expr()
    }
    fn parse_prefix_ty_expr(&mut self) -> Res<TyExpr> {
        match self.kind() {
            TokenKind::Amp => {
                let start = self.span();
                self.next();
                let rhs = self.parse_prefix_ty_expr()?;
                let span = Span::merge(start, rhs.span);
                Ok(TyExpr { span, kind: TyExprKind::Ptr(false, Box::new(rhs)) })
            }
            TokenKind::AmpExclaim => {
                let start = self.span();
                self.next();
                let rhs = self.parse_prefix_ty_expr()?;
                let span = Span::merge(start, rhs.span);
                Ok(TyExpr { span, kind: TyExprKind::Ptr(true, Box::new(rhs)) })
            }
            TokenKind::OpenBracket => {
                let start = self.span();
                if self.is(TokenKind::CloseBracket) {
                    todo!()
                }
                else {
                    let size = self.parse_expr()?;
                    self.take(TokenKind::CloseBracket)?;
                    let rhs = self.parse_prefix_ty_expr()?;
                    let span = Span::merge(start, rhs.span);
                    Ok(TyExpr { span, kind: TyExprKind::Array(size, Box::new(rhs)) })
                }
            }
            _ => self.parse_leaf_ty_expr()
        }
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
