use crate::{
    ast::{Ast, AstMember, BinOp, Expr, ExprKind, Func, FuncParam, TyExpr, TyExprKind, UnOp},
    span::Span,
    token::{Token, TokenKind},
};

pub struct Parser<'a, 'b> {
    src: &'b str,
    tokens: &'a [Token],
    index: usize,
    errors: Vec<ParseErr>,
}
impl<'a, 'b> Parser<'a, 'b> {
    pub fn new(tokens: &'a [Token], src: &'b str) -> Self {
        Self {
            src,
            tokens,
            index: 0,
            errors: Vec::new(),
        }
    }

    pub fn parse(mut self) -> (Ast, Vec<ParseErr>) {
        let mut members = Vec::new();
        while !self.is(TokenKind::Eof) {
            let Ok(member) = self.parse_named_member() else {
                break;
            };
            members.push(member);
        }

        let ast = Ast { members };

        (ast, self.errors)
    }

    fn parse_named_member(&mut self) -> Res<AstMember> {
        let name_at = self.take(TokenKind::Identifier)?;
        let name = self.src[name_at].to_string();
        self.take(TokenKind::DoubleColon)?;

        let src = &self.src[self.at()];
        let kind = match self.kind() {
            TokenKind::Identifier if src == "fun" => {
                self.next();
                AstMember::Function(self.parse_func(name_at, name)?)
            }
            _ => {
                self.err(Expected::NamedMember);
                return Err(());
            }
        };

        Ok(kind)
    }
    fn parse_func(&mut self, start: Span, name: String) -> Res<Func> {
        let entry = self.maybe_escaped("entry");
        let params = self.parse_func_params()?;
        let ret_ty = if self.is(TokenKind::OpenBrace) {
            None
        } else {
            Some(self.parse_ty_expr()?)
        };
        let body = self.parse_block_expr()?;

        let span = Span::merge(start, body.span);
        Ok(Func {
            span,
            name,
            entry,
            ret_ty,
            params,
            body,
        })
    }

    fn parse_func_params(&mut self) -> Res<Vec<FuncParam>> {
        self.take(TokenKind::OpenParenthesis)?;
        let params = self.parse_comma_list(Self::parse_func_param, TokenKind::CloseParenthesis)?;
        self.take(TokenKind::CloseParenthesis)?;
        Ok(params)
    }
    fn parse_func_param(&mut self) -> Res<FuncParam> {
        let name = self.take(TokenKind::Identifier)?;
        let start = name;
        let name = self.src[name].to_string();
        let ty = self.parse_ty_expr()?;

        Ok(FuncParam {
            span: Span::merge(start, ty.span),
            name,
            ty,
        })
    }

    fn parse_expr(&mut self) -> Res<Expr> {
        self.parse_pratt_expr()
    }
    fn parse_pratt_expr(&mut self) -> Res<Expr> {
        self.parse_pratt_expr_prime(i8::MIN)
    }
    fn parse_pratt_expr_prime(&mut self, min_bp: i8) -> Res<Expr> {
        let mut lhs = self.parse_prefix_expr()?;

        loop {
            let op = match self.kind() {
                TokenKind::Plus => BinOp::Add,
                TokenKind::Minus => BinOp::Subtract,
                TokenKind::Asterisk => BinOp::Multiply,
                TokenKind::Slash => BinOp::Divide,
                TokenKind::Equal => BinOp::Assign,
                _ => break,
            };

            let (lbp, rbp) = op.binding_power();
            if lbp < min_bp {
                break;
            }
            self.next();
            let rhs = self.parse_pratt_expr_prime(rbp)?;

            lhs = Expr {
                span: Span::merge(lhs.span, rhs.span),
                kind: ExprKind::Binary(op, Box::new(lhs), Box::new(rhs)),
            };
        }

        Ok(lhs)
    }
    fn parse_prefix_expr(&mut self) -> Res<Expr> {
        let start = self.at();
        let op = match self.kind() {
            TokenKind::Minus => UnOp::Negate,
            TokenKind::Ampersand => {
                if self.peek_is(TokenKind::Exclamation) {
                    self.next();
                    UnOp::AddrOfMut
                } else {
                    UnOp::AddrOf
                }
            }
            TokenKind::Asterisk => UnOp::Dereference,
            _ => return self.parse_postfix_expr(),
        };
        self.next();

        let rhs = self.parse_prefix_expr()?;

        Ok(Expr {
            span: Span::merge(start, rhs.span),
            kind: ExprKind::Unary(op, Box::new(rhs)),
        })
    }
    fn parse_postfix_expr(&mut self) -> Res<Expr> {
        let mut lhs = self.parse_leaf_expr()?;

        loop {
            lhs = match self.kind() {
                TokenKind::OpenParenthesis => self.parse_call_expr(lhs)?,
                _ => break,
            }
        }

        Ok(lhs)
    }
    fn parse_call_expr(&mut self, lhs: Expr) -> Res<Expr> {
        let start = self.take(TokenKind::OpenParenthesis)?;

        let args = self.parse_comma_list(Self::parse_expr, TokenKind::CloseParenthesis)?;
        let end = self.take(TokenKind::CloseParenthesis)?;

        Ok(Expr {
            span: Span::merge(start, end),
            kind: ExprKind::Call(Box::new(lhs), args),
        })
    }

    fn parse_leaf_expr(&mut self) -> Res<Expr> {
        let span = self.at();
        let kind = match self.kind() {
            TokenKind::OpenParenthesis => return self.parse_paren_expr(),
            TokenKind::DecimalLiteral => {
                let src = &self.src[span];
                let value = src.parse().unwrap();
                self.next();
                ExprKind::Decimal(value)
            }
            TokenKind::OpenBrace => return self.parse_block_expr(),
            TokenKind::Plus => return self.parse_var_decl_expr(),
            TokenKind::Identifier => return self.parse_name_expr(),
            _ => {
                self.err(Expected::Expr);
                return Err(());
            }
        };

        Ok(Expr { kind, span })
    }
    fn parse_block_expr(&mut self) -> Res<Expr> {
        let start = self.take(TokenKind::OpenBrace)?;
        let mut statements = Vec::new();
        let mut value = None;
        while !self.is(TokenKind::CloseBrace) {
            match self.parse_expr() {
                Ok(expr) => {
                    if self.is(TokenKind::Semicolon) {
                        self.next();
                        statements.push(expr);
                    } else if self.is(TokenKind::CloseBrace) {
                        value = Some(expr);
                        break;
                    }
                }
                Err(()) => {
                    if self.recover(TokenKind::Semicolon) {
                        continue;
                    } else if self.recover(TokenKind::CloseBrace) {
                        break;
                    } else {
                        return Err(());
                    }
                }
            }
        }
        let end = self.take(TokenKind::CloseBrace)?;

        Ok(Expr {
            span: Span::merge(start, end),
            kind: ExprKind::Block {
                statements,
                value: value.map(Box::new),
            },
        })
    }
    fn parse_paren_expr(&mut self) -> Res<Expr> {
        self.take(TokenKind::OpenParenthesis)?;
        let expr = self.parse_expr()?;
        self.take(TokenKind::CloseParenthesis)?;

        Ok(expr)
    }
    fn parse_var_decl_expr(&mut self) -> Res<Expr> {
        let start = self.take(TokenKind::Plus)?;

        let mutable = if self.is(TokenKind::Exclamation) {
            self.next();
            true
        } else {
            false
        };

        let name = self.take(TokenKind::Identifier)?;

        let span = Span::merge(start, name);

        let name = self.src[name].to_string();

        Ok(Expr {
            span,
            kind: ExprKind::DeclareVar(name, mutable),
        })
    }
    fn parse_name_expr(&mut self) -> Res<Expr> {
        let name = self.take(TokenKind::Identifier)?;
        let span = name;
        let name = self.src[name].to_string();

        Ok(Expr {
            span,
            kind: ExprKind::Name(name),
        })
    }

    fn parse_ty_expr(&mut self) -> Res<TyExpr> {
        let start = self.at();
        match self.kind() {
            TokenKind::Ampersand => {
                self.next();
                let mutable = self.is(TokenKind::Exclamation);
                if mutable {
                    self.next()
                };
                let rhs = self.parse_ty_expr()?;

                Ok(TyExpr {
                    span: Span::merge(start, rhs.span),
                    kind: TyExprKind::Pointer(Box::new(rhs), mutable),
                })
            }
            _ => self.parse_leaf_ty_expr(),
        }
    }
    fn parse_leaf_ty_expr(&mut self) -> Res<TyExpr> {
        let span = self.at();
        let kind = match self.kind() {
            TokenKind::Identifier => {
                let src = &self.src[span];
                self.next();
                TyExprKind::Named(src.to_string())
            }
            _ => {
                self.err(Expected::TyExpr);
                return Err(());
            }
        };

        Ok(TyExpr { kind, span })
    }

    fn parse_comma_list<T>(
        &mut self,
        parse: fn(&mut Self) -> Res<T>,
        end: TokenKind,
    ) -> Res<Vec<T>> {
        let mut out = Vec::new();

        while !self.is(end) {
            let param = parse(self)?;
            out.push(param);

            if self.is(TokenKind::Comma) {
                self.next();
            } else {
                break;
            }
        }

        Ok(out)
    }

    fn recover(&mut self, to: TokenKind) -> bool {
        for i in self.index..self.tokens.len() {
            if self.tokens[i].kind == to {
                self.index = i + 1;
                return true;
            }
        }
        false
    }

    fn maybe_escaped(&mut self, word: &str) -> Option<Span> {
        let TokenKind::EscapedIdentifier = self.kind() else {
            return None;
        };
        let at = self.at();
        let src = &self.src[at];
        let src = &src[1..];
        if src == word {
            self.next();
            Some(at)
        } else {
            None
        }
    }
    fn take(&mut self, kind: TokenKind) -> Res<Span> {
        if self.is(kind) {
            let at = self.at();
            self.next();
            Ok(at)
        } else {
            self.err(Expected::Token(kind));
            Err(())
        }
    }
    fn peek_is(&self, kind: TokenKind) -> bool {
        let index = self.index + 1;
        self.tokens[index].kind == kind
    }
    fn is(&self, kind: TokenKind) -> bool {
        self.kind() == kind
    }
    fn at(&self) -> Span {
        self.cur().span
    }
    fn kind(&self) -> TokenKind {
        self.cur().kind
    }
    fn cur(&self) -> Token {
        self.tokens[self.index]
    }
    fn next(&mut self) {
        self.index += 1;
    }

    fn err(&mut self, kind: impl Into<ParseErrKind>) {
        let at = self.cur();
        let kind = kind.into();
        self.errors.push(ParseErr { kind, at })
    }
}

type Res<T> = Result<T, ()>;

#[derive(Clone, Debug)]
pub struct ParseErr {
    pub kind: ParseErrKind,
    pub at: Token,
}

#[derive(Clone, Debug)]
pub enum ParseErrKind {
    Expected(Expected),
}
impl From<Expected> for ParseErrKind {
    fn from(value: Expected) -> Self {
        ParseErrKind::Expected(value)
    }
}

#[derive(Clone, Debug)]
pub enum Expected {
    Token(TokenKind),
    Expr,
    TyExpr,
    NamedMember,
}
