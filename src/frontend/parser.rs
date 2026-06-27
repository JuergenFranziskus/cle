use std::backtrace::Backtrace;

use crate::frontend::{
    ast::{
        ArrElement, ArrExpr, ArrSplatExpr, ArrTyExpr, Ast, BinaryExpr, BinaryExprKind, BlockExpr,
        CallArg, CallExpr, CastExpr, CastTy, DeclExpr, DeclTy, Else, Expr, FileMember, ForExpr,
        FuncParam, Function, IfExpr, Import, ImportAlias, IndexExpr, IntEncoding, IntSuffix,
        MemberExpr, PrefixExpr, PrefixExprKind, PrintExpr, PtrTyExpr, RangeExpr, RangeKind,
        SliceExpr, Statement, SymbolPath, SymbolPathMember, TyExpr, WhileExpr,
    },
    token::{Token, TokenKind, lex},
};

pub fn parse(src: &str) -> (Vec<Token>, Ast, Vec<Err>) {
    let tokens = lex(src);
    Parser::new(src, tokens).parse()
}

struct Parser<'a> {
    src: &'a str,
    tokens: Vec<Token>,
    index: usize,
    errs: Vec<Err>,
}
impl<'a> Parser<'a> {
    fn new(src: &'a str, tokens: Vec<Token>) -> Self {
        Self {
            src,
            tokens,
            index: 0,
            errs: Vec::new(),
        }
    }

    fn parse(mut self) -> (Vec<Token>, Ast, Vec<Err>) {
        let mut imports = Vec::new();
        while self.is_keyword("import") {
            let Ok(import) = self.parse_import() else {
                break;
            };
            imports.push(import);
        }

        let mut members = Vec::new();
        while !self.is(TokenKind::Eof) {
            let Ok(member) = self.parse_file_member() else {
                break;
            };
            members.push(member);
        }

        let ast = Ast { imports, members };

        (self.tokens, ast, self.errs)
    }

    fn parse_import(&mut self) -> Res<Import> {
        let import_keyword = self.take_keyword("import")?;
        let base = self.take(TokenKind::Ident)?;
        let mut members = Vec::new();
        members.push(SymbolPathMember {
            slash: None,
            name: base,
        });

        while self.is(TokenKind::Slash) {
            let slash = self.take(TokenKind::Slash)?;
            let name = self.take(TokenKind::Ident)?;
            members.push(SymbolPathMember {
                slash: Some(slash),
                name,
            });
        }

        let path = SymbolPath { members };

        let alias = if self.is_keyword("as") {
            let as_keyword = self.take_keyword("as")?;
            let name = self.take(TokenKind::Ident)?;
            Some(ImportAlias { as_keyword, name })
        } else {
            None
        };

        let semicolon = self.take(TokenKind::Semicolon)?;

        Ok(Import {
            import_keyword,
            semicolon,
            path,
            alias,
        })
    }

    fn parse_file_member(&mut self) -> Res<FileMember> {
        let name = self.take(TokenKind::Ident)?;
        let double_colon = self.take(TokenKind::DoubleColon)?;
        let pub_keyword = self.allow_keyword("pub");

        if self.is_keyword("fun") {
            let fun = self.parse_function(name, double_colon, pub_keyword)?;
            Ok(FileMember::Function(fun))
        } else {
            todo!()
        }
    }

    fn parse_function(
        &mut self,
        name: Token,
        double_colon: Token,
        pub_keyword: Option<Token>,
    ) -> Res<Function> {
        let fun_keyword = self.take_keyword("fun")?;
        let entry_keyword = self.allow_at_keyword("@entry");

        let open_paren = self.take(TokenKind::OpenParen)?;
        let params = self.parse_fun_params()?;
        let close_paren = self.take(TokenKind::CloseParen)?;

        let ret_ty = if self.is(TokenKind::OpenCurly) {
            None
        } else {
            Some(self.parse_ty_expr()?)
        };

        let body = self.parse_block_expr()?;

        Ok(Function {
            name,
            double_colon,
            pub_keyword,
            fun_keyword,
            entry_keyword,
            open_paren,
            params,
            close_paren,
            ret_ty,
            body,
        })
    }
    fn parse_fun_params(&mut self) -> Res<Vec<FuncParam>> {
        let mut params = Vec::new();

        while !self.is(TokenKind::CloseParen) {
            let name = self.take(TokenKind::Ident)?;
            let ty = self.parse_ty_expr()?;
            let comma = self.allow(TokenKind::Comma);
            params.push(FuncParam { name, ty, comma });
            if comma.is_none() {
                break;
            }
        }

        Ok(params)
    }

    fn parse_expr(&mut self) -> Res<Expr> {
        self.parse_expr_prime(false)
    }
    fn parse_expr_no_struct(&mut self) -> Res<Expr> {
        self.parse_expr_prime(true)
    }
    fn parse_expr_prime(&mut self, no_struct: bool) -> Res<Expr> {
        self.parse_pratt_expr(no_struct)
    }

    fn parse_pratt_expr(&mut self, no_struct: bool) -> Res<Expr> {
        self.parse_pratt_expr_prime(no_struct, i32::MIN)
    }
    fn parse_pratt_expr_prime(&mut self, no_struct: bool, min_bp: i32) -> Res<Expr> {
        let down = Self::parse_prefix_expr;
        let mut lhs = down(self, no_struct)?;

        loop {
            let op = match self.kind() {
                TokenKind::Plus => BinaryExprKind::Add,
                TokenKind::Minus => BinaryExprKind::Sub,
                TokenKind::Asterisk => BinaryExprKind::Mul,
                TokenKind::Slash => BinaryExprKind::Div,
                TokenKind::Percent => BinaryExprKind::Mod,
                TokenKind::DoubleLess => BinaryExprKind::Shl,
                TokenKind::DoubleGreater => BinaryExprKind::Shr,
                TokenKind::DoubleLessAnd => BinaryExprKind::ShlTrunc,
                TokenKind::DoubleGreaterAnd => BinaryExprKind::ShrTrunc,
                TokenKind::DoubleAmpersand => BinaryExprKind::And,
                TokenKind::DoubleBar => BinaryExprKind::Or,
                TokenKind::Ampersand => BinaryExprKind::BitAnd,
                TokenKind::Bar => BinaryExprKind::BitOr,
                TokenKind::Caret => BinaryExprKind::BitXor,
                TokenKind::DoubleEqual => BinaryExprKind::Equal,
                TokenKind::ExclaimEqual => BinaryExprKind::NotEqual,
                TokenKind::Less => BinaryExprKind::Less,
                TokenKind::LessEqual => BinaryExprKind::LessEqual,
                TokenKind::Greater => BinaryExprKind::Greater,
                TokenKind::GreaterEqual => BinaryExprKind::GreaterEqual,
                TokenKind::Equal => BinaryExprKind::Assign,
                TokenKind::PlusEqual => BinaryExprKind::AssignAdd,
                TokenKind::MinusEqual => BinaryExprKind::AssignSub,
                TokenKind::AsteriskEqual => BinaryExprKind::AssignMul,
                TokenKind::SlashEqual => BinaryExprKind::AssignDiv,
                TokenKind::PercentEqual => BinaryExprKind::AssignMod,
                TokenKind::AmpersandEqual => BinaryExprKind::AssignAnd,
                TokenKind::BarEqual => BinaryExprKind::AssignOr,
                TokenKind::CaretEqual => BinaryExprKind::AssignXor,

                _ => break,
            };

            let (lbp, rbp) = Self::bp(op);
            if lbp < min_bp {
                break;
            }

            let operator = self.next();
            let rhs = self.parse_pratt_expr_prime(false, rbp)?;
            lhs = Expr::Binary(BinaryExpr {
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                operator,
                kind: op,
            });
        }

        Ok(lhs)
    }
    fn bp(op: BinaryExprKind) -> (i32, i32) {
        use BinaryExprKind::*;
        match op {
            Assign | AssignAdd | AssignSub | AssignMul | AssignDiv | AssignMod | AssignAnd
            | AssignOr | AssignXor => (0, -1),
            Or => (10, 11),
            And => (20, 21),
            Equal | NotEqual => (30, 31),
            Less | LessEqual | Greater | GreaterEqual => (40, 41),
            BitOr => (50, 51),
            BitXor => (60, 61),
            BitAnd => (70, 71),
            Shl | Shr | ShlTrunc | ShrTrunc => (80, 81),
            Add | Sub => (90, 91),
            Mul | Div | Mod => (100, 101),
        }
    }

    fn parse_prefix_expr(&mut self, no_struct: bool) -> Res<Expr> {
        let kind = match self.kind() {
            TokenKind::Exclaim => PrefixExprKind::Not,
            TokenKind::Ampersand => PrefixExprKind::Addr,
            TokenKind::Hashtag => PrefixExprKind::AddrMut,
            TokenKind::Minus => PrefixExprKind::Minus,
            TokenKind::Asterisk => PrefixExprKind::Deref,
            _ => return self.parse_suffix_expr(no_struct),
        };
        let operator = self.next();
        let rhs = self.parse_prefix_expr(no_struct)?;
        Ok(Expr::Prefix(PrefixExpr {
            rhs: Box::new(rhs),
            operator,
            kind,
        }))
    }
    fn parse_suffix_expr(&mut self, no_struct: bool) -> Res<Expr> {
        let mut lhs = self.parse_leaf_expr(no_struct)?;

        loop {
            match self.kind() {
                TokenKind::OpenParen => lhs = self.parse_call_expr(lhs)?,
                TokenKind::OpenSquare => lhs = self.parse_index_expr(lhs)?,
                TokenKind::Period => {
                    let period = self.next();
                    let name = self.take(TokenKind::Ident)?;
                    lhs = Expr::Member(MemberExpr {
                        lhs: Box::new(lhs),
                        dot: period,
                        name,
                    })
                }
                _ => return Ok(lhs),
            }
        }
    }
    fn parse_call_expr(&mut self, lhs: Expr) -> Res<Expr> {
        let open_paren = self.take(TokenKind::OpenParen)?;
        let mut args = Vec::new();
        while !self.is(TokenKind::CloseParen) {
            let arg = self.parse_expr()?;

            if self.is(TokenKind::Comma) {
                let comma = self.next();
                args.push(CallArg {
                    value: arg,
                    comma: Some(comma),
                });
            } else {
                args.push(CallArg {
                    value: arg,
                    comma: None,
                });
                break;
            }
        }
        let close_paren = self.take(TokenKind::CloseParen)?;

        Ok(Expr::Call(CallExpr {
            lhs: Box::new(lhs),
            open_paren,
            args,
            close_paren,
        }))
    }
    fn parse_index_expr(&mut self, lhs: Expr) -> Res<Expr> {
        let open_square = self.take(TokenKind::OpenSquare)?;

        let mut lo = None;

        if !self.is(TokenKind::DoublePeriod) && !self.is(TokenKind::Colon) {
            lo = Some(self.parse_expr()?);
        }

        if lo.is_none() || !self.is(TokenKind::CloseSquare) {
            let range = self.parse_range_end(lo)?;
            let close_square = self.take(TokenKind::CloseSquare)?;

            Ok(Expr::Slice(SliceExpr {
                lhs: Box::new(lhs),
                open_square,
                range,
                close_square,
            }))
        } else {
            let lo = lo.unwrap();
            let close_square = self.take(TokenKind::CloseSquare)?;
            Ok(Expr::Index(IndexExpr {
                lhs: Box::new(lhs),
                open_square,
                index: Box::new(lo),
                close_square,
            }))
        }
    }
    fn parse_range_end(&mut self, lo: Option<Expr>) -> Res<RangeExpr> {
        let kind  = match self.kind() {
            TokenKind::DoublePeriod if self.peek_is(1, TokenKind::Equal) => {
                self.advance(2);
                let hi = self.parse_expr()?;
                RangeKind::Inclusive(Box::new(hi))
            }
            TokenKind::DoublePeriod => {
                self.next();
                let hi = if !self.is(TokenKind::CloseSquare) {
                    Some(Box::new(self.parse_expr()?))
                } else {
                    None
                };
                RangeKind::Exclusive(hi)
            }
            TokenKind::Colon => {
                self.next();
                let hi = Box::new(self.parse_expr()?);
                RangeKind::Length(hi)
            }
            _ => unreachable!(),
        };

        Ok(RangeExpr {
            lo: lo.map(Box::new),
            kind,
        })
    }

    fn parse_leaf_expr(&mut self, no_struct: bool) -> Res<Expr> {
        let curr = self.curr();
        let expr = match curr.kind {
            TokenKind::OpenCurly => Expr::Block(self.parse_block_expr()?),
            TokenKind::OpenSquare => self.parse_arr_expr()?,
            TokenKind::Decimal => self.parse_integer_expr()?,
            TokenKind::String => {
                let out = self.next();
                Expr::String(out)
            }
            TokenKind::Ident => {
                if self.peek_is(1, TokenKind::OpenCurly) && !no_struct {
                    todo!("parsing of struct literals is not implemented")
                } else if self.is_keyword("cast") {
                    self.parse_cast_expr()?
                } 
                else if self.is_keyword("if") {
                    self.parse_if_expr()?
                }
                else if self.is_keyword("while") || self.is_keyword("do_while") {
                    self.parse_while_expr()?
                }
                else if self.is_keyword("for") {
                    self.parse_for_expr()?
                }
                else if self.is_keyword("let") || self.is_keyword("lem") {
                    Expr::Decl(self.parse_decl_expr(true)?)
                }
                else {
                    self.next();
                    Expr::Identifier(curr)
                }
            }
            TokenKind::AtIdent => {
                if self.is_at_keyword("@print") || self.is_at_keyword("@println") {
                    self.parse_print_expr()?
                } else {
                    todo!()
                }
            }
            _ => {
                self.err(Expected::LeafExpr);
                return Err(());
            }
        };

        Ok(expr)
    }
    fn parse_integer_expr(&mut self) -> Res<Expr> {
        let token = self.curr();
        let encoding = match token.kind {
            TokenKind::Decimal => IntEncoding::Decimal,
            _ => {
                self.err(Expected::Int);
                return Err(());
            }
        };
        self.next();
        let suffix = self.parse_int_suffix()?;

        Ok(Expr::Integer(token, encoding, suffix))
    }
    fn parse_int_suffix(&mut self) -> Res<Option<IntSuffix>> {
        if !self.is(TokenKind::Ident) {
            return Ok(None);
        }

        let curr = self.curr();
        let src = &self.src[curr.span];
        let suffix = match src {
            "u8" => IntSuffix::U8,
            "i8" => IntSuffix::I8,
            "u16" => IntSuffix::U16,
            "i16" => IntSuffix::I16,
            "u32" => IntSuffix::U32,
            "i32" => IntSuffix::I32,
            "u64" => IntSuffix::U64,
            "i64" => IntSuffix::I64,
            "usize" => IntSuffix::USize,
            "isize" => IntSuffix::ISize,
            "uptr" => IntSuffix::UPtr,
            "iptr" => IntSuffix::IPtr,
            _ => return Ok(None),
        };
        self.next();
        Ok(Some(suffix))
    }
    fn parse_cast_expr(&mut self) -> Res<Expr> {
        let cast_keyword = self.take_keyword("cast")?;
        let open_paren = self.take(TokenKind::OpenParen)?;
        let value = self.parse_expr()?;
        let ty = if self.is(TokenKind::Comma) {
            let comma = self.take(TokenKind::Comma)?;
            let ty = self.parse_ty_expr()?;
            Some(CastTy { comma, ty })
        } else {
            None
        };
        let close_paren = self.take(TokenKind::CloseParen)?;

        let cast = CastExpr {
            cast_keyword,
            open_paren,
            value: Box::new(value),
            ty,
            close_paren,
        };

        Ok(Expr::Cast(cast))
    }
    fn parse_block_expr(&mut self) -> Res<BlockExpr> {
        let open_curly = self.take(TokenKind::OpenCurly)?;

        let mut statements = Vec::new();
        let mut value = None;

        while !self.is(TokenKind::CloseCurly) {
            let expr = self.parse_expr()?;
            if self.is(TokenKind::CloseCurly) {
                value = Some(Box::new(expr));
            } else if self.is(TokenKind::Semicolon) {
                let semicolon = self.take(TokenKind::Semicolon)?;
                statements.push(Statement {
                    expr,
                    semicolon: Some(semicolon),
                });
            } else if !Self::needs_semicolon(&expr) {
                statements.push(Statement {
                    expr,
                    semicolon: None,
                });
            } else {
                self.err(Expected::Token(TokenKind::Semicolon));
                return Err(());
            }
        }
        let close_curly = self.take(TokenKind::CloseCurly)?;

        Ok(BlockExpr {
            open_curly,
            statements,
            value,
            close_curly,
        })
    }
    fn needs_semicolon(expr: &Expr) -> bool {
        match expr {
            Expr::Bool(..) => true,
            Expr::Integer(..) => true,
            Expr::Identifier(..) => true,
            Expr::AtIdentifier(..) => true,
            Expr::String(..) => true,
            Expr::Block(..) => false,
            Expr::Member(..) => true,
            Expr::Binary(..) => true,
            Expr::Index(..) => true,
            Expr::Slice(..) => true,
            Expr::Call(..) => true,
            Expr::Prefix(..) => true,
            Expr::Decl(..) => true,
            Expr::Cast(..) => true,
            Expr::Paren(..) => true,
            Expr::If(..) => false,
            Expr::While(..) => false,
            Expr::For(..) => false,
            Expr::Print(..) => true,
            Expr::Array(..) => true,
            Expr::ArraySplat(..) => true,
        }
    }
        fn parse_if_expr(&mut self) -> Res<Expr> {
        let if_keyword = self.take_keyword("if")?;
        let condition = self.parse_expr_no_struct()?;
        let then_body = self.parse_block_expr()?;

        let else_body = if self.is_keyword("else") {
            let else_keyword = self.take_keyword("else")?;
            let body = if self.is_keyword("if") {
                self.parse_if_expr()?
            } else {
                Expr::Block(self.parse_block_expr()?)
            };

            Some(Else {
                else_keyword,
                body: Box::new(body),
            })
        } else {
            None
        };

        Ok(Expr::If(IfExpr {
            if_keyword,
            condition: Box::new(condition),
            then_body,
            else_body,
        }))
    }
    fn parse_while_expr(&mut self) -> Res<Expr> {
        let is_do_while = if self.is_keyword("while") {
            false
        } else if self.is_keyword("do_while") {
            true
        } else {
            self.err(Expected::Keyword("while"));
            return Err(());
        };

        let while_keyword = self.take(TokenKind::Ident)?;
        let condition = self.parse_expr_no_struct()?;
        let body = self.parse_block_expr()?;

        Ok(Expr::While(WhileExpr {
            while_keyword,
            is_do_while,
            condition: Box::new(condition),
            body,
        }))
    }
    fn parse_for_expr(&mut self) -> Res<Expr> {
        let for_keyword = self.take_keyword("for")?;
        let var = self.parse_decl_expr(false)?;
        let in_keyword = self.take_keyword("in")?;
        let start = Box::new(self.parse_expr()?);
        let comma0 = self.take(TokenKind::Comma)?;
        let condition = Box::new(self.parse_expr()?);
        let comma1 = self.take(TokenKind::Comma)?;
        let step = Box::new(self.parse_expr()?);
        let body = self.parse_block_expr()?;

        Ok(Expr::For(ForExpr {
            for_keyword,
            var,
            in_keyword,
            start,
            comma0,
            condition,
            comma1,
            step,
            body,
        }))
    }


    fn parse_print_expr(&mut self) -> Res<Expr> {
        let is_println = if self.is_at_keyword("@print") {
            false
        } else if self.is_at_keyword("@println") {
            true
        } else {
            self.err(Expected::AtKeyword("@print"));
            return Err(());
        };
        let print_keyword = self.curr();
        self.next();

        let value = self.parse_expr()?;

        Ok(Expr::Print(PrintExpr {
            print_keyword,
            is_println,
            value: Box::new(value),
        }))
    }
    
    fn parse_decl_expr(&mut self, needs_symbol: bool) -> Res<DeclExpr> {
        let (decl_symbol, mutable) = match self.kind() {
            TokenKind::Ident if self.is_keyword("let") => (Some(self.next()), false),
            TokenKind::Ident if self.is_keyword("lem") => (Some(self.next()), true),
            TokenKind::Ident if !needs_symbol => (None, false),
            _ => {
                self.err(Expected::Declaration);
                return Err(());
            }
        };
        let name = self.take(TokenKind::Ident)?;

        let ty = if self.is(TokenKind::Colon) {
            let colon = self.next();
            let ty = self.parse_ty_expr()?;
            Some(DeclTy { colon, ty })
        } else {
            None
        };

        Ok(DeclExpr {
            mutable,
            decl_symbol,
            name,
            ty,
        })
    }
    
    fn parse_arr_expr(&mut self) -> Res<Expr> {
        let open_square = self.take(TokenKind::OpenSquare)?;

        if self.is(TokenKind::CloseSquare) {
            let close_square = self.next();
            return Ok(Expr::Array(ArrExpr {
                open_square,
                elements: Vec::new(),
                close_square,
            }));
        }

        let first = self.parse_expr()?;
        if self.is(TokenKind::Semicolon) {
            let semicolon = self.next();
            let length = Box::new(self.parse_expr()?);
            let close_square = self.take(TokenKind::CloseSquare)?;
            Ok(Expr::ArraySplat(ArrSplatExpr {
                open_square,
                element: Box::new(first),
                semicolon,
                length,
                close_square,
            }))
        } else {
            let mut elements = Vec::new();
            let more = if self.is(TokenKind::Comma) {
                let comma = self.next();
                elements.push(ArrElement {
                    value: first,
                    comma: Some(comma),
                });
                true
            } else {
                elements.push(ArrElement {
                    value: first,
                    comma: None,
                });
                false
            };

            while !self.is(TokenKind::CloseSquare) && more {
                let value = self.parse_expr()?;
                if self.is(TokenKind::Comma) {
                    let comma = self.next();
                    elements.push(ArrElement {
                        value,
                        comma: Some(comma),
                    })
                } else {
                    elements.push(ArrElement { value, comma: None });
                    break;
                }
            }
            let close_square = self.take(TokenKind::CloseSquare)?;

            Ok(Expr::Array(ArrExpr {
                open_square,
                elements,
                close_square,
            }))
        }
    }

    fn parse_ty_expr(&mut self) -> Res<TyExpr> {
        match self.kind() {
            TokenKind::Exclaim => {
                let token = self.next();
                Ok(TyExpr::Never(token))
            }
            TokenKind::Ident => {
                let name = self.next();
                Ok(TyExpr::Name(name))
            }
            TokenKind::OpenSquare => {
                let open_square = self.next();
                let size = if self.is(TokenKind::CloseSquare) {
                    None
                } else {
                    Some(Box::new(self.parse_expr()?))
                };
                let close_square = self.take(TokenKind::CloseSquare)?;
                let element = Box::new(self.parse_ty_expr()?);
                Ok(TyExpr::Arr(ArrTyExpr {
                    open_square,
                    size,
                    close_square,
                    element,
                }))
            }
            TokenKind::Ampersand => {
                let ampersand = self.next();
                let pointee = Box::new(self.parse_ty_expr()?);
                Ok(TyExpr::Ptr(PtrTyExpr {
                    mutable: false,
                    ptr_symbol: ampersand,
                    pointee,
                }))
            }
            TokenKind::Hashtag => {
                let hashtag = self.next();
                let pointee = Box::new(self.parse_ty_expr()?);
                Ok(TyExpr::Ptr(PtrTyExpr {
                    mutable: true,
                    ptr_symbol: hashtag,
                    pointee,
                }))
            }

            _ => {
                self.err(Expected::TyExpr);
                return Err(());
            }
        }
    }

    fn peek(&self, offset: usize) -> Token {
        let i = self.index + offset;
        self.tokens[i]
    }
    fn curr(&self) -> Token {
        self.peek(0)
    }
    fn kind(&self) -> TokenKind {
        self.curr().kind
    }
    fn is(&self, kind: TokenKind) -> bool {
        self.kind() == kind
    }
    fn peek_kind(&self, offset: usize) -> TokenKind {
        self.peek(offset).kind
    }
    fn peek_is(&self, offset: usize, kind: TokenKind) -> bool {
        self.peek_kind(offset) == kind
    }
    fn is_keyword(&self, word: &str) -> bool {
        let span = self.curr().span;
        let src = &self.src[span];
        self.is(TokenKind::Ident) && src == word
    }
    fn is_at_keyword(&self, word: &str) -> bool {
        let span = self.curr().span;
        let src = &self.src[span];
        self.is(TokenKind::AtIdent) && src == word
    }

    fn advance(&mut self, by: usize) {
        self.index += by;
    }
    fn next(&mut self) -> Token {
        let out = self.curr();
        self.advance(1);
        out
    }
    fn take(&mut self, kind: TokenKind) -> Res<Token> {
        if self.is(kind) {
            let out = self.curr();
            self.next();
            Ok(out)
        } else {
            self.err(Expected::Token(kind));
            Err(())
        }
    }
    fn allow(&mut self, kind: TokenKind) -> Option<Token> {
        if self.is(kind) {
            let out = self.curr();
            self.next();
            Some(out)
        } else {
            None
        }
    }
    fn take_keyword(&mut self, word: &'static str) -> Res<Token> {
        if self.is_keyword(word) {
            let out = self.curr();
            self.next();
            Ok(out)
        } else {
            self.err(Expected::Keyword(word));
            Err(())
        }
    }
    fn allow_keyword(&mut self, word: &str) -> Option<Token> {
        if self.is_keyword(word) {
            let out = self.curr();
            self.next();
            Some(out)
        } else {
            None
        }
    }
    fn allow_at_keyword(&mut self, word: &str) -> Option<Token> {
        if self.is_at_keyword(word) {
            let out = self.curr();
            self.next();
            Some(out)
        } else {
            None
        }
    }

    fn err(&mut self, kind: impl Into<ErrKind>) {
        let at = self.curr();
        let backtrace = Backtrace::capture();
        self.errs.push(Err {
            backtrace,
            at,
            kind: kind.into(),
        })
    }
}

type Res<T> = Result<T, ()>;

#[derive(Debug)]
pub struct Err {
    pub backtrace: Backtrace,
    pub at: Token,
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
