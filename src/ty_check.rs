use crate::{
    ast::{self, Ast, AstMember, TyExpr, TyExprKind},
    etree::{ETree, Expr, ExprKind, Function, ValueKind},
    span::Span,
    sym::Sym,
    tys::{
        Ty, Tys,
        int_tys::{I8, I16, I32, I64, IPTR, ISIZE, U8, U16, U32, U64, UPTR, USIZE},
    },
};

pub struct TyCheck<'a> {
    src: &'a str,
    errs: Vec<TyErr>,
}
impl<'a> TyCheck<'a> {
    pub fn new(src: &'a str) -> Self {
        Self {
            src,
            errs: Vec::new(),
        }
    }

    pub fn check(mut self, ast: &Ast, sym: &mut Sym, ty: &mut Tys) -> (ETree, Vec<TyErr>) {
        let mut functions = Vec::new();

        for member in &ast.members {
            match member {
                AstMember::Function(fun) => functions.push(self.check_function(fun, sym, ty)),
            }
        }

        let tree = ETree { functions };
        (tree, self.errs)
    }

    fn check_function(&mut self, fun: &ast::Function, sym: &mut Sym, ty: &mut Tys) -> Function {
        let name = self.src[fun.name.span].to_string();
        let is_entry = fun.entry_keyword.is_some();
        let ret_ty = fun
            .ret_ty
            .as_ref()
            .map(|t| self.check_ty_expr(t, sym, ty))
            .unwrap_or(Ty::Unit);

        let fid = sym.add_fun(name, ret_ty);
        if is_entry {
            sym[fid].set_entry();
        }

        let body = self.check_block_expr(&fun.body, sym, ty, Some(ret_ty));
        let body = self.coerce(fun.body.span, body, sym, ty, Some(ret_ty));

        if body.ty != ret_ty {
            self.err(fun.body.span, "return value does not match return type");
        }

        Function { id: fid, body }
    }

    fn check_and_coerce(
        &mut self,
        expr: &ast::Expr,
        sym: &mut Sym,
        ty: &mut Tys,
        want: Option<Ty>,
    ) -> Expr {
        let span = expr.span;
        let expr = self.check_expr(expr, sym, ty, want);
        self.coerce(span, expr, sym, ty, want)
    }
    fn coerce(
        &mut self,
        span: Span,
        expr: Expr,
        sym: &mut Sym,
        ty: &mut Tys,
        want: Option<Ty>,
    ) -> Expr {
        let expr = self.make_rvalue(span, expr, sym, ty);
        let Some(want) = want else { return expr };

        if expr.ty == want { expr } else { todo!() }
    }
    fn make_rvalue(&mut self, span: Span, expr: Expr, _sym: &mut Sym, _ty: &mut Tys) -> Expr {
        match expr.value {
            ValueKind::R => expr,
            ValueKind::L(_) => Expr {
                ty: expr.ty,
                kind: ExprKind::MakeRValue(Box::new(expr)),
                value: ValueKind::R,
            },
            ValueKind::I => {
                self.err(span, "an init value cannot be converted to an rvalue");
                Expr::error()
            }
        }
    }
    fn check_expr(
        &mut self,
        expr: &ast::Expr,
        sym: &mut Sym,
        ty: &mut Tys,
        want: Option<Ty>,
    ) -> Expr {
        match &expr.kind {
            ast::ExprKind::Block(block) => self.check_block_expr(block, sym, ty, want),
            ast::ExprKind::Decimal => self.check_decimal_expr(expr.span, sym, ty, want),
        }
    }
    fn check_block_expr(
        &mut self,
        block: &ast::BlockExpr,
        sym: &mut Sym,
        ty: &mut Tys,
        want: Option<Ty>,
    ) -> Expr {
        let mut statements = Vec::with_capacity(block.statements.len());

        for (statement, _) in &block.statements {
            statements.push(self.check_expr(statement, sym, ty, None));
        }

        let value = match &block.value {
            None => Expr::unit(),
            Some(expr) => self.check_and_coerce(expr, sym, ty, want),
        };

        Expr {
            ty: value.ty,
            kind: ExprKind::Block(statements, Box::new(value)),
            value: ValueKind::R,
        }
    }
    fn check_decimal_expr(
        &mut self,
        span: Span,
        _sym: &mut Sym,
        _ty: &mut Tys,
        want: Option<Ty>,
    ) -> Expr {
        let src = &self.src[span];
        let value = match i128::from_str_radix(src, 10) {
            Ok(value) => value,
            Err(err) => {
                self.err(span, format!("could not parse decimal literal: {err}"));
                return Expr::error();
            }
        };

        let ty = if let Some(Ty::Int(i)) = want
            && i.fits(value)
        {
            i
        } else if I32.fits(value) {
            I32
        } else if I64.fits(value) {
            I64
        } else if U64.fits(value) {
            U64
        } else {
            self.err(span, "integer literal does not fit into any integer type");
            return Expr::error();
        };

        let ty = Ty::Int(ty);

        Expr {
            ty,
            kind: ExprKind::Integer(value),
            value: ValueKind::R,
        }
    }

    fn check_ty_expr(&mut self, ty_expr: &TyExpr, sym: &mut Sym, ty: &mut Tys) -> Ty {
        match ty_expr.kind {
            TyExprKind::Named => self.check_named_ty_expr(ty_expr.span, sym, ty),
        }
    }
    fn check_named_ty_expr(&mut self, span: Span, _sym: &mut Sym, _ty: &mut Tys) -> Ty {
        let name = &self.src[span];
        match name {
            "i8" => Ty::Int(I8),
            "i16" => Ty::Int(I16),
            "i32" => Ty::Int(I32),
            "i64" => Ty::Int(I64),
            "isize" => Ty::Int(ISIZE),
            "iptr" => Ty::Int(IPTR),
            "u8" => Ty::Int(U8),
            "u16" => Ty::Int(U16),
            "u32" => Ty::Int(U32),
            "u64" => Ty::Int(U64),
            "usize" => Ty::Int(USIZE),
            "uptr" => Ty::Int(UPTR),
            _ => {
                self.err(span, format!("\"{name}\" does not refer to any known type"));
                Ty::Error
            }
        }
    }

    fn err(&mut self, span: Span, message: impl Into<String>) {
        self.errs.push(TyErr {
            span,
            message: message.into(),
        });
    }
}

pub struct TyErr {
    pub span: Span,
    pub message: String,
}
