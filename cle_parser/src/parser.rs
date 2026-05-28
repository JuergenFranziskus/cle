use std::backtrace::Backtrace;

use crate::{
    ast::{
        ArrTyExpr, Ast, AstEntry, BinaryOp, BlockExpr, Declaration, DoWhileExpr, Expr, ExprKind,
        ForExpr, Function, IfExpr, Int, IntEncoding, IntSuffix, Range, RangeMode, Statement,
        TyExpr, TyExprKind, UnaryOp, WhileExpr,
    },
    span::Span,
    token::{Token, TokenKind, lex},
};

pub fn parse(src: &str) -> (Ast<'_>, Vec<Err<'_>>) {
    let tokens = lex(src);
    Parser::new(&tokens).parse()
}

struct Parser<'a, 'b> {
    tokens: &'b [Token<'a>],
    index: usize,
    errs: Vec<Err<'a>>,
}
impl<'a, 'b> Parser<'a, 'b> {
    fn new(tokens: &'b [Token<'a>]) -> Parser<'a, 'b> {
        Parser {
            tokens,
            index: 0,
            errs: Vec::new(),
        }
    }
    fn parse(mut self) -> (Ast<'a>, Vec<Err<'a>>) {
        let mut entries = Vec::new();

        while !self.is(TokenKind::Eof) {
            let Ok(entry) = self.parse_ast_entry() else {
                break;
            };
            entries.push(entry);
        }

        let ast = Ast { entries };

        (ast, self.errs)
    }

    fn parse_ast_entry(&mut self) -> Res<AstEntry<'a>> {
        match (self.kind(), self.peek_kind(1)) {
            (TokenKind::Ident, TokenKind::DoubleColon) => {
                let name = self.take(TokenKind::Ident)?;
                let double_colon = self.take(TokenKind::DoubleColon)?;
                if self.is_keyword("fun") {
                    Ok(AstEntry::Function(self.parse_function(name, double_colon)?))
                } else {
                    self.err(Expected::AstEntry);
                    Err(())
                }
            }
            _ => {
                self.err(Expected::AstEntry);
                Err(())
            }
        }
    }

    fn parse_function(&mut self, name: Token<'a>, double_colon: Token<'a>) -> Res<Function<'a>> {
        let fun_keyword = self.take_keyword("fun")?;
        let open_paren = self.take(TokenKind::OpenParen)?;
        let params = self.parse_fun_params()?;
        let close_paren = self.take(TokenKind::CloseParen)?;
        let ret_ty = if self.is(TokenKind::OpenCurly) {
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
            open_paren,
            params,
            close_paren,
            ret_ty,
            body,
        })
    }
    fn parse_fun_params(&mut self) -> Res<Vec<Declaration<'a>>> {
        let mut params = Vec::new();

        while !self.is(TokenKind::CloseParen) {
            let param = self.parse_fun_param()?;
            params.push(param);
            if self.is(TokenKind::Comma) {
                self.next();
            } else {
                break;
            }
        }

        Ok(params)
    }
    fn parse_fun_param(&mut self) -> Res<Declaration<'a>> {
        self.parse_declaration(false, false)
    }

    fn parse_expr(&mut self) -> Res<Expr<'a>> {
        self.parse_pratt_expr()
    }
    fn parse_pratt_expr(&mut self) -> Res<Expr<'a>> {
        self.parse_pratt_expr_prime(i16::MIN)
    }
    fn parse_pratt_expr_prime(&mut self, min_bp: i16) -> Res<Expr<'a>> {
        let down = Self::parse_suffix_expr;

        let mut lhs = if let Some(op) = self.extract_prefix_op() {
            let ((), r_bp) = prefix_bp(op.1);
            self.next();
            let rhs = self.parse_pratt_expr_prime(r_bp)?;
            Expr {
                span: Span::merge(op.0.span, rhs.span),
                kind: ExprKind::Unary(op, Box::new(rhs)),
            }
        } else {
            down(self)?
        };
        loop {
            let Some((op_token, op)) = self.extract_infix_op() else {
                break;
            };

            let (l_bp, r_bp) = infix_bp(op);
            if l_bp < min_bp {
                break;
            }

            self.next();
            let rhs = self.parse_pratt_expr_prime(r_bp)?;
            lhs = Expr {
                span: Span::merge(lhs.span, rhs.span),
                kind: ExprKind::Binary((op_token, op), Box::new(lhs), Box::new(rhs)),
            }
        }

        Ok(lhs)
    }
    fn extract_prefix_op(&self) -> Option<(Token<'a>, UnaryOp)> {
        let op = match self.kind() {
            TokenKind::Minus => UnaryOp::Negate,
            TokenKind::Exclaim => UnaryOp::Not,
            TokenKind::Asterisk => UnaryOp::Deref,
            TokenKind::Ampersand => UnaryOp::Addr,
            TokenKind::Hashtag => UnaryOp::AddrMut,
            _ => return None,
        };
        let tok = self.curr();
        Some((tok, op))
    }
    fn extract_infix_op(&self) -> Option<(Token<'a>, BinaryOp)> {
        let op = match self.kind() {
            TokenKind::Plus => BinaryOp::Add,
            TokenKind::Minus => BinaryOp::Sub,
            TokenKind::Asterisk => BinaryOp::Mul,
            TokenKind::Slash => BinaryOp::Div,
            TokenKind::Percent => BinaryOp::Mod,
            TokenKind::Equal => BinaryOp::Assign,
            TokenKind::PlusEqual => BinaryOp::AssignAdd,
            TokenKind::MinusEqual => BinaryOp::AssignSub,
            TokenKind::AsteriskEqual => BinaryOp::AssignMul,
            TokenKind::SlashEqual => BinaryOp::AssignDiv,
            TokenKind::PercentEqual => BinaryOp::AssignMod,
            TokenKind::AmpersandEqual => BinaryOp::AssignAnd,
            TokenKind::BarEqual => BinaryOp::AssignOr,
            TokenKind::CaretEqual => BinaryOp::AssignXor,
            TokenKind::DoubleLessEqual => BinaryOp::AssignShiftLeft,
            TokenKind::DoubleGreaterEqual => BinaryOp::AssignShiftRight,
            TokenKind::DoubleLess => BinaryOp::ShiftLeft,
            TokenKind::DoubleGreater => BinaryOp::ShiftRight,
            TokenKind::Ampersand => BinaryOp::BitAnd,
            TokenKind::Bar => BinaryOp::BitOr,
            TokenKind::Caret => BinaryOp::Xor,
            TokenKind::DoubleEqual => BinaryOp::Equal,
            TokenKind::ExclaimEqual => BinaryOp::NotEqual,
            TokenKind::Less => BinaryOp::Less,
            TokenKind::LessEqual => BinaryOp::LessEqual,
            TokenKind::Greater => BinaryOp::Greater,
            TokenKind::GreaterEqual => BinaryOp::GreaterEqual,
            TokenKind::DoubleAmpersand => BinaryOp::And,
            TokenKind::DoubleBar => BinaryOp::Or,
            _ => return None,
        };
        let op_token = self.curr();
        Some((op_token, op))
    }
    fn parse_suffix_expr(&mut self) -> Res<Expr<'a>> {
        let mut lhs = self.parse_leaf_expr()?;

        loop {
            lhs = match self.kind() {
                TokenKind::OpenSquare => self.parse_index_expr(lhs)?,
                TokenKind::OpenParen => self.parse_call_expr(lhs)?,
                _ => return Ok(lhs),
            }
        }
    }
    fn parse_index_expr(&mut self, lhs: Expr<'a>) -> Res<Expr<'a>> {
        let _open_square = self.take(TokenKind::OpenSquare)?;

        if self.is(TokenKind::DoublePeriod) {
            let range = self.parse_range(TokenKind::CloseSquare)?;
            let close_square = self.take(TokenKind::CloseSquare)?;
            let span = Span::merge(lhs.span, close_square.span);
            Ok(Expr {
                span,
                kind: ExprKind::Slice(Box::new(lhs), Box::new(range)),
            })
        } else {
            let base = self.parse_expr()?;
            if self.is(TokenKind::CloseSquare) {
                let close_square = self.take(TokenKind::CloseSquare)?;
                let span = Span::merge(lhs.span, close_square.span);
                Ok(Expr {
                    span,
                    kind: ExprKind::Index(Box::new(lhs), Box::new(base)),
                })
            } else {
                let range = self.parse_range_prime(Some(base), TokenKind::CloseSquare)?;
                let close_square = self.take(TokenKind::CloseSquare)?;
                let span = Span::merge(lhs.span, close_square.span);
                Ok(Expr {
                    span,
                    kind: ExprKind::Slice(Box::new(lhs), Box::new(range)),
                })
            }
        }
    }
    fn parse_call_expr(&mut self, lhs: Expr<'a>) -> Res<Expr<'a>> {
        let mut args = Vec::new();
        let _open_paren = self.take(TokenKind::OpenParen)?;

        while !self.is(TokenKind::CloseParen) {
            let arg = self.parse_expr()?;
            args.push(arg);
            if self.is(TokenKind::Comma) {
                self.next();
            } else {
                break;
            }
        }

        let close_paren = self.take(TokenKind::CloseParen)?;

        let span = Span::merge(lhs.span, close_paren.span);

        Ok(Expr {
            span,
            kind: ExprKind::Call(Box::new(lhs), args),
        })
    }
    fn parse_leaf_expr(&mut self) -> Res<Expr<'a>> {
        match self.kind() {
            TokenKind::OpenSquare => self.parse_array_expr(),
            TokenKind::OpenCurly => self.parse_block_expr(),
            TokenKind::Decimal => self.parse_int_expr(),
            TokenKind::Slash | TokenKind::Bar if self.peek_is(1, TokenKind::Ident) => {
                self.parse_declaration_expr()
            }
            TokenKind::AtIdent if self.is_at_keyword("@println") => self.parse_println_expr(),
            TokenKind::AtIdent if self.is_at_keyword("@print") => self.parse_print_expr(),
            TokenKind::Ident if self.is_keyword("if") => self.parse_if_expr(),
            TokenKind::Ident if self.is_keyword("while") => self.parse_while_expr(),
            TokenKind::Ident if self.is_keyword("do_while") => self.parse_do_while_expr(),
            TokenKind::Ident if self.is_keyword("cast") => self.parse_cast_expr(),
            TokenKind::Ident if self.is_keyword("for") => self.parse_for_expr(),
            TokenKind::Ident => self.parse_name_expr(),

            _ => {
                self.err(Expected::LeafExpr);
                Err(())
            }
        }
    }
    fn parse_int_expr(&mut self) -> Res<Expr<'a>> {
        let int = self.parse_int()?;
        Ok(Expr {
            span: int.span,
            kind: ExprKind::Int(int),
        })
    }
    fn parse_block_expr(&mut self) -> Res<Expr<'a>> {
        let mut statements = Vec::new();
        let mut value = None;
        let open_curly = self.take(TokenKind::OpenCurly)?;

        while !self.is(TokenKind::CloseCurly) {
            let expr = self.parse_expr()?;

            if self.is(TokenKind::Semicolon) {
                let semicolon = self.curr();
                self.next();
                statements.push(Statement {
                    span: Span::merge(semicolon.span, expr.span),
                    expr,
                    semicolon: Some(semicolon),
                });
            } else if !self.is(TokenKind::CloseCurly) && !expr.needs_semicolon() {
                statements.push(Statement {
                    span: expr.span,
                    expr,
                    semicolon: None,
                });
            } else {
                value = Some(expr);
                break;
            }
        }

        let close_curly = self.take(TokenKind::CloseCurly)?;

        let block = BlockExpr {
            span: Span::merge(open_curly.span, close_curly.span),
            open_curly,
            statements,
            value: value.map(Box::new),
            close_curly,
        };

        Ok(Expr {
            span: Span::merge(open_curly.span, close_curly.span),
            kind: ExprKind::Block(block),
        })
    }
    fn parse_print_expr(&mut self) -> Res<Expr<'a>> {
        let print_keyword = self.take_at_keyword("@print")?;
        let a = self.parse_expr()?;

        Ok(Expr {
            span: Span::merge(print_keyword.span, a.span),
            kind: ExprKind::Print(Box::new(a)),
        })
    }
    fn parse_println_expr(&mut self) -> Res<Expr<'a>> {
        let println_keyword = self.take_at_keyword("@println")?;
        let a = self.parse_expr()?;

        Ok(Expr {
            span: Span::merge(println_keyword.span, a.span),
            kind: ExprKind::Println(Box::new(a)),
        })
    }
    fn parse_declaration_expr(&mut self) -> Res<Expr<'a>> {
        let declaration = self.parse_declaration(true, true)?;

        Ok(Expr {
            span: declaration.span,
            kind: ExprKind::Declaration(declaration),
        })
    }
    fn parse_name_expr(&mut self) -> Res<Expr<'a>> {
        let name = self.take(TokenKind::Ident)?;

        Ok(Expr {
            span: name.span,
            kind: ExprKind::Name(name),
        })
    }
    fn parse_if_expr(&mut self) -> Res<Expr<'a>> {
        let if_keyword = self.take_keyword("if")?;
        let condition = self.parse_expr()?;
        let then_body = self.parse_block_expr()?;

        let else_body = if self.is_keyword("else") {
            let else_keyword = self.curr();
            self.next();
            let body = if self.is_keyword("if") {
                self.parse_if_expr()?
            } else {
                self.parse_block_expr()?
            };
            Some((else_keyword, Box::new(body)))
        } else {
            None
        };

        let end = else_body
            .as_ref()
            .map(|b| b.1.span)
            .unwrap_or(then_body.span);
        let span = Span::merge(if_keyword.span, end);

        let if_expr = IfExpr {
            span,
            if_keyword,
            condition: Box::new(condition),
            then_body: Box::new(then_body),
            else_body,
        };

        Ok(Expr {
            span,
            kind: ExprKind::If(if_expr),
        })
    }
    fn parse_while_expr(&mut self) -> Res<Expr<'a>> {
        let while_keyword = self.take_keyword("while")?;
        let condition = self.parse_expr()?;
        let body = self.parse_block_expr()?;

        let span = Span::merge(while_keyword.span, body.span);
        let while_expr = WhileExpr {
            span,
            while_keyword,
            condition: Box::new(condition),
            body: Box::new(body),
        };

        Ok(Expr {
            span,
            kind: ExprKind::While(while_expr),
        })
    }
    fn parse_array_expr(&mut self) -> Res<Expr<'a>> {
        let open_square = self.take(TokenKind::OpenSquare)?;

        let first = self.parse_expr()?;
        let kind = if self.is(TokenKind::Semicolon) {
            self.next();
            let size = self.parse_expr()?;
            ExprKind::ArraySplat(Box::new(first), Box::new(size))
        } else {
            todo!()
        };

        let close_square = self.take(TokenKind::CloseSquare)?;

        let span = Span::merge(open_square.span, close_square.span);

        Ok(Expr { span, kind })
    }
    fn parse_cast_expr(&mut self) -> Res<Expr<'a>> {
        let cast_keyword = self.take_keyword("cast")?;
        let _open_paren = self.take(TokenKind::OpenParen)?;
        let ty = self.parse_ty_expr()?;
        let _close_paren = self.take(TokenKind::CloseParen)?;
        let value = self.parse_expr()?;

        Ok(Expr {
            span: Span::merge(cast_keyword.span, value.span),
            kind: ExprKind::Cast(ty, Box::new(value)),
        })
    }
    fn parse_do_while_expr(&mut self) -> Res<Expr<'a>> {
        let do_while_keyword = self.take_keyword("do_while")?;
        let condition = self.parse_expr()?;
        let body = self.parse_block_expr()?;

        let span = Span::merge(do_while_keyword.span, body.span);
        let while_expr = DoWhileExpr {
            span,
            do_while_keyword,
            condition: Box::new(condition),
            body: Box::new(body),
        };

        Ok(Expr {
            span,
            kind: ExprKind::DoWhile(while_expr),
        })
    }
    fn parse_for_expr(&mut self) -> Res<Expr<'a>> {
        let for_keyword = self.take_keyword("for")?;
        let declaration = self.parse_declaration(false, true)?;
        let _in_keyword = self.take_keyword("in")?;
        let range = self.parse_range(TokenKind::OpenCurly)?;
        let body = self.parse_block_expr()?;

        let for_expr = ForExpr {
            span: Span::merge(for_keyword.span, body.span),
            for_keyword,
            declaration,
            range: Box::new(range),
            body: Box::new(body),
        };

        Ok(Expr {
            span: for_expr.span,
            kind: ExprKind::For(for_expr),
        })
    }

    fn parse_declaration(&mut self, needs_slash: bool, needs_colon: bool) -> Res<Declaration<'a>> {
        let start = self.at();
        let mutable = match self.kind() {
            TokenKind::Slash => {
                self.next();
                false
            }
            TokenKind::Bar => {
                self.next();
                true
            }
            _ if !needs_slash => false,
            _ => {
                self.err(Expected::Declaration);
                return Err(());
            }
        };

        let name = self.take(TokenKind::Ident)?;

        let ty = if self.is(TokenKind::Colon) || !needs_colon {
            if self.is(TokenKind::Colon) {
                self.next();
            }
            Some(self.parse_ty_expr()?)
        } else {
            None
        };

        Ok(Declaration {
            span: Span::merge(start, name.span),
            mutable,
            name,
            ty,
        })
    }

    fn parse_range(&mut self, end: TokenKind) -> Res<Range<'a>> {
        if self.is(TokenKind::DoublePeriod) {
            self.parse_range_prime(None, end)
        } else {
            let base = self.parse_expr()?;
            self.parse_range_prime(Some(base), end)
        }
    }
    fn parse_range_prime(&mut self, lower: Option<Expr<'a>>, end: TokenKind) -> Res<Range<'a>> {
        if self.is(TokenKind::DoublePeriod) && self.peek_is(1, end) {
            let end = self.at();
            let start = lower.as_ref().map(|b| b.span).unwrap_or(end);
            self.next();
            Ok(Range {
                span: Span::merge(start, end),
                lower,
                upper: None,
                mode: RangeMode::Exclusive,
            })
        } else {
            let at = self.at();
            let start = lower.as_ref().map(|b| b.span).unwrap_or(at);
            let (mode, next) = match self.kind() {
                TokenKind::DoublePeriod if self.peek_is(1, TokenKind::Equal) => {
                    (RangeMode::Inclusive, 2)
                }
                TokenKind::DoublePeriod => (RangeMode::Exclusive, 1),
                TokenKind::Colon => (RangeMode::Length, 1),
                _ => todo!(),
            };
            self.advance(next);

            let upper = self.parse_expr()?;
            let span = Span::merge(start, upper.span);

            Ok(Range {
                span,
                lower,
                upper: Some(upper),
                mode,
            })
        }
    }

    fn parse_ty_expr(&mut self) -> Res<TyExpr<'a>> {
        match self.kind() {
            TokenKind::OpenSquare => self.parse_arr_ty_expr(),
            TokenKind::Ident => self.parse_name_ty_expr(),
            TokenKind::Ampersand => {
                let amp = self.take(TokenKind::Ampersand)?;
                let pointee = self.parse_ty_expr()?;
                Ok(TyExpr {
                    span: Span::merge(amp.span, pointee.span),
                    kind: TyExprKind::Ptr(Box::new(pointee), false),
                })
            }
            TokenKind::Hashtag => {
                let amp = self.take(TokenKind::Hashtag)?;
                let pointee = self.parse_ty_expr()?;
                Ok(TyExpr {
                    span: Span::merge(amp.span, pointee.span),
                    kind: TyExprKind::Ptr(Box::new(pointee), true),
                })
            }
            _ => {
                self.err(Expected::TyExpr);
                Err(())
            }
        }
    }
    fn parse_name_ty_expr(&mut self) -> Res<TyExpr<'a>> {
        let name = self.take(TokenKind::Ident)?;
        Ok(TyExpr {
            span: name.span,
            kind: TyExprKind::Name(name),
        })
    }
    fn parse_arr_ty_expr(&mut self) -> Res<TyExpr<'a>> {
        let open_square = self.take(TokenKind::OpenSquare)?;
        let size = if self.is(TokenKind::CloseSquare) {
            None
        } else {
            Some(self.parse_expr()?)
        };
        let close_square = self.take(TokenKind::CloseSquare)?;
        let element = self.parse_ty_expr()?;

        let span = Span::merge(open_square.span, close_square.span);
        let arr_ty_expr = ArrTyExpr {
            span,
            open_square,
            size: size.map(Box::new),
            close_square,
            element: Box::new(element),
        };

        Ok(TyExpr {
            span,
            kind: TyExprKind::Array(arr_ty_expr),
        })
    }

    fn parse_int(&mut self) -> Res<Int<'a>> {
        let start = self.at();
        let (src, encoding) = match self.kind() {
            TokenKind::Decimal => (self.src(), IntEncoding::Dec),
            _ => {
                self.err(Expected::Int);
                return Err(());
            }
        };
        self.next();

        let suffix = if self.is(TokenKind::Ident) {
            let curr = self.curr();
            match self.src() {
                "u8" => Some((curr, IntSuffix::U8)),
                "u16" => Some((curr, IntSuffix::U16)),
                "u32" => Some((curr, IntSuffix::U32)),
                "u64" => Some((curr, IntSuffix::U64)),
                "usize" => Some((curr, IntSuffix::USize)),
                "uptr" => Some((curr, IntSuffix::UPtr)),
                "i8" => Some((curr, IntSuffix::I8)),
                "i16" => Some((curr, IntSuffix::I16)),
                "i32" => Some((curr, IntSuffix::I32)),
                "i64" => Some((curr, IntSuffix::I64)),
                "isize" => Some((curr, IntSuffix::ISize)),
                "iptr" => Some((curr, IntSuffix::IPtr)),
                _ => None,
            }
        } else {
            None
        };
        if suffix.is_some() {
            self.next();
        }

        let span = suffix
            .map(|s| Span::merge(s.0.span, start))
            .unwrap_or(start);
        Ok(Int {
            span,
            src,
            encoding,
            suffix,
        })
    }

    fn take_at_keyword(&mut self, word: &'static str) -> Res<Token<'a>> {
        if self.is_at_keyword(word) {
            let ret = self.curr();
            self.next();
            Ok(ret)
        } else {
            self.err(Expected::AtKeyword(word));
            Err(())
        }
    }
    fn take_keyword(&mut self, word: &'static str) -> Res<Token<'a>> {
        if self.is_keyword(word) {
            let ret = self.curr();
            self.next();
            Ok(ret)
        } else {
            self.err(Expected::Keyword(word));
            Err(())
        }
    }
    fn take(&mut self, kind: TokenKind) -> Res<Token<'a>> {
        if self.is(kind) {
            let ret = self.curr();
            self.next();
            Ok(ret)
        } else {
            self.err(Expected::Token(kind));
            Err(())
        }
    }

    fn is_at_keyword(&self, word: &str) -> bool {
        self.peek_is_at_keyword(0, word)
    }
    fn peek_is_at_keyword(&self, offset: usize, word: &str) -> bool {
        self.peek_is(offset, TokenKind::AtIdent) && self.peek_src(offset) == word
    }
    fn is_keyword(&self, word: &str) -> bool {
        self.peek_is_keyword(0, word)
    }
    fn peek_is_keyword(&self, offset: usize, word: &str) -> bool {
        self.peek_is(offset, TokenKind::Ident) && self.peek_src(offset) == word
    }
    fn is(&self, kind: TokenKind) -> bool {
        self.peek_is(0, kind)
    }
    fn peek_is(&self, offset: usize, kind: TokenKind) -> bool {
        self.peek_kind(offset) == kind
    }

    fn advance(&mut self, by: usize) {
        self.index += by;
    }
    fn next(&mut self) {
        self.advance(1);
    }

    fn peek_src(&self, offset: usize) -> &'a str {
        self.peek(offset).src
    }
    fn peek_kind(&self, offset: usize) -> TokenKind {
        self.peek(offset).kind
    }
    fn src(&self) -> &'a str {
        self.curr().src
    }
    fn kind(&self) -> TokenKind {
        self.curr().kind
    }
    fn at(&self) -> Span {
        self.curr().span
    }
    fn curr(&self) -> Token<'a> {
        self.peek(0)
    }
    fn peek(&self, offset: usize) -> Token<'a> {
        let i = self.index + offset;
        self.tokens[i]
    }

    fn err(&mut self, kind: impl Into<ErrKind>) {
        let backtrace = Backtrace::capture();
        let at = self.curr();
        self.errs.push(Err {
            backtrace,
            at,
            kind: kind.into(),
        });
    }
}

type Res<T> = Result<T, ()>;

#[derive(Debug)]
pub struct Err<'a> {
    pub backtrace: Backtrace,
    pub at: Token<'a>,
    pub kind: ErrKind,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrKind {
    Expected(Expected),
}
impl From<Expected> for ErrKind {
    fn from(value: Expected) -> Self {
        Self::Expected(value)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Expected {
    Token(TokenKind),
    Keyword(&'static str),
    AtKeyword(&'static str),
    TyExpr,
    Int,
    LeafExpr,
    AstEntry,
    Declaration,
}

pub fn prefix_bp(op: UnaryOp) -> ((), i16) {
    use UnaryOp::*;
    match op {
        Negate | Not | Deref | Addr | AddrMut => ((), 9999),
    }
}
pub fn infix_bp(op: BinaryOp) -> (i16, i16) {
    use BinaryOp::*;
    match op {
        Mul | Div | Mod => (900, 901),
        Add | Sub => (800, 801),
        ShiftLeft | ShiftRight => (700, 701),
        BitAnd => (600, 601),
        BitOr => (500, 501),
        Xor => (400, 401),
        Equal | NotEqual | Less | Greater | LessEqual | GreaterEqual => (300, 301),
        And => (200, 201),
        Or => (100, 101),
        Assign | AssignAdd | AssignSub | AssignMul | AssignDiv | AssignMod | AssignAnd
        | AssignOr | AssignXor | AssignShiftLeft | AssignShiftRight => (0, -1),
    }
}
