use std::rc::Rc;

use crate::{
    etree::*,
    sym::Sym,
    ty::{IntTy, Ty},
};
use cle_parser::{
    ast::{self, Ast, BinaryExpr, FileMember, IntEncoding, TyExpr, TyExprKind},
    span::Span,
};

pub struct TyCheck<'a> {
    src: &'a str,
    sym: Rc<Sym>,
    etree: ETree,
    errors: Vec<TyErr>,
}
impl<'a> TyCheck<'a> {
    pub fn new(src: &'a str, sym: Rc<Sym>) -> Self {
        Self {
            src,
            sym,
            etree: ETree::new(),
            errors: Vec::new(),
        }
    }

    pub fn check(mut self, ast: &Ast) -> (ETree, Vec<TyErr>) {
        for member in &ast.members {
            match member {
                FileMember::Fun(fun) => {
                    let fun = self.check_fun_def(fun);
                    self.etree.funs.push(fun);
                }
            }
        }

        (self.etree, self.errors)
    }

    fn check_fun_def(&mut self, fun_def: &ast::FunDef) -> FunDef {
        let name = self.src[fun_def.name].to_string();
        let ret_ty = fun_def
            .ret_ty
            .as_ref()
            .map(|t| self.check_ty_expr(t))
            .unwrap_or(Ty::Unit);
        let fun = self.sym.add_fun(name, ret_ty.clone());
        let body = self.check_and_coerce(&fun_def.body, Some(&ret_ty));

        if body.ty != ret_ty {
            let should = self.format_ty(&ret_ty);
            let is = self.format_ty(&body.ty);
            let span = fun_def.body.span;
            self.err(
                span,
                format!(
                    "function body type \"{is}\" does not match declared return type \"{should}\""
                ),
            );
        }

        FunDef { fun, body }
    }

    fn make_rvalue(&mut self, expr: Expr) -> Expr {
        if expr.vkind == VKind::R {
            expr
        } else {
            todo!()
        }
    }
    fn coerce(&mut self, expr: Expr, want_ty: Option<&Ty>) -> Expr {
        let expr = self.make_rvalue(expr);
        let Some(want) = want_ty else { return expr };
        if &expr.ty == want {
            expr
        } else if expr.ty == Ty::Never {
            Expr {
                ty: want.clone(),
                vkind: VKind::R,
                kind: ExprKind::CastNever(Box::new(expr)),
            }
        } else {
            expr
        }
    }
    fn check_and_coerce(&mut self, expr: &ast::Expr, want_ty: Option<&Ty>) -> Expr {
        let e = self.check_expr(expr, want_ty);
        self.coerce(e, want_ty)
    }
    fn check_to_rvalue(&mut self, expr: &ast::Expr, want_ty: Option<&Ty>) -> Expr {
        let e = self.check_expr(expr, want_ty);
        self.make_rvalue(e)
    }
    fn check_expr(&mut self, expr: &ast::Expr, want_ty: Option<&Ty>) -> Expr {
        match &expr.kind {
            ast::ExprKind::Int(int_literal) => {
                let src = &self.src[int_literal.src];
                let (radix, offset) = match int_literal.encoding {
                    IntEncoding::Bin => (2, 2),
                    IntEncoding::Decimal => (10, 0),
                    IntEncoding::Hex => (16, 2),
                };
                let value = match i128::from_str_radix(&src[offset..], radix) {
                    Ok(value) => value,
                    Err(err) => {
                        self.err(expr.span, format!("could not parse integer: {err}"));
                        0
                    }
                };

                let ty = if let Some(suffix) = int_literal.suffix {
                    Ty::Int(match suffix {
                        ast::IntSuffix::I8 => IntTy::I8,
                        ast::IntSuffix::I16 => IntTy::I16,
                        ast::IntSuffix::I32 => IntTy::I32,
                        ast::IntSuffix::I64 => IntTy::I64,
                        ast::IntSuffix::ISize => IntTy::ISIZE,
                        ast::IntSuffix::IPtr => IntTy::IPTR,
                        ast::IntSuffix::U8 => IntTy::U8,
                        ast::IntSuffix::U16 => IntTy::U16,
                        ast::IntSuffix::U32 => IntTy::U32,
                        ast::IntSuffix::U64 => IntTy::U64,
                        ast::IntSuffix::USize => IntTy::USIZE,
                        ast::IntSuffix::UPtr => IntTy::UPTR,
                    })
                } else if let Some(&Ty::Int(int)) = want_ty
                    && int.fits_literal(value)
                {
                    Ty::Int(int)
                } else {
                    let mut final_ty = None;
                    let tys = [IntTy::I32, IntTy::I64, IntTy::U64];
                    for ty in tys {
                        if ty.fits_literal(value) {
                            final_ty = Some(ty);
                            break;
                        }
                    }
                    match final_ty {
                        Some(ty) => Ty::Int(ty),
                        None => {
                            self.err(
                                expr.span,
                                format!("could not find compatible type for integer literal"),
                            );
                            Ty::Error
                        }
                    }
                };

                Expr {
                    ty,
                    vkind: VKind::R,
                    kind: ExprKind::Int(value),
                }
            }
            ast::ExprKind::Block { statements, value } => {
                let statements = statements
                    .iter()
                    .map(|s| self.check_expr(s, None))
                    .collect();
                let value = value
                    .as_ref()
                    .map(|e| self.check_and_coerce(e, want_ty))
                    .unwrap_or(Expr::unit());
                Expr {
                    ty: value.ty.clone(),
                    vkind: VKind::R,
                    kind: ExprKind::Block(statements, Box::new(value)),
                }
            }
            ast::ExprKind::Binary(BinaryExpr::Add, lhs, rhs) => {
                self.check_arith_expr(expr.span, BinaryOp::Add, lhs, rhs, want_ty)
            }
            ast::ExprKind::Binary(BinaryExpr::Sub, lhs, rhs) => {
                self.check_arith_expr(expr.span, BinaryOp::Sub, lhs, rhs, want_ty)
            }
            ast::ExprKind::Binary(BinaryExpr::Mul, lhs, rhs) => {
                self.check_arith_expr(expr.span, BinaryOp::Mul, lhs, rhs, want_ty)
            }
            ast::ExprKind::Binary(BinaryExpr::Div, lhs, rhs) => {
                self.check_arith_expr(expr.span, BinaryOp::Div, lhs, rhs, want_ty)
            }
            ast::ExprKind::Binary(BinaryExpr::Mod, lhs, rhs) => {
                self.check_arith_expr(expr.span, BinaryOp::Mod, lhs, rhs, want_ty)
            }
            ast::ExprKind::Print(value) => {
                self.check_print_expr(value, |v| ExprKind::Print(Box::new(v)))
            }
            ast::ExprKind::Println(value) => {
                self.check_print_expr(value, |v| ExprKind::Println(Box::new(v)))
            }
        }
    }
    fn check_arith_expr(
        &mut self,
        span: Span,
        op: BinaryOp,
        lhs: &ast::Expr,
        rhs: &ast::Expr,
        want_ty: Option<&Ty>,
    ) -> Expr {
        let a = self.check_to_rvalue(lhs, want_ty);
        let b = self.check_and_coerce(rhs, Some(&a.ty));

        let ty = match (&a.ty, &b.ty) {
            (&Ty::Int(at), Ty::Int(_) | Ty::Never | Ty::Error) => Ty::Int(at),
            (Ty::Never, Ty::Int(_) | Ty::Never | Ty::Error) => Ty::Never,
            (Ty::Error, Ty::Int(_) | Ty::Never | Ty::Error) => Ty::Error,
            _ => {
                let at = self.format_ty(&a.ty);
                let bt = self.format_ty(&b.ty);
                self.err(span, format!("cannot add \"{at}\" and \"{bt}\""));

                Ty::Error
            }
        };

        Expr {
            ty,
            vkind: VKind::R,
            kind: ExprKind::Binary(op, Box::new(a), Box::new(b)),
        }
    }
    fn check_print_expr(&mut self, value: &ast::Expr, make: fn(Expr) -> ExprKind) -> Expr {
        let a = self.check_to_rvalue(value, None);

        match a.ty {
            Ty::Error => (),
            Ty::Never => (),
            Ty::Unit => (),
            Ty::Int(_) => (),
            _ => {
                let ty = self.format_ty(&a.ty);
                self.err(value.span, format!("cannot print value of type \"{ty}\""));
            }
        }

        Expr {
            ty: Ty::Unit,
            vkind: VKind::R,
            kind: make(a),
        }
    }

    fn check_ty_expr(&mut self, ty_expr: &TyExpr) -> Ty {
        match ty_expr.kind {
            TyExprKind::Ident => {
                let name = &self.src[ty_expr.span];
                match name {
                    "u8" => Ty::Int(IntTy::U8),
                    "u16" => Ty::Int(IntTy::U16),
                    "u32" => Ty::Int(IntTy::U32),
                    "u64" => Ty::Int(IntTy::U64),
                    "usize" => Ty::Int(IntTy::USIZE),
                    "uptr" => Ty::Int(IntTy::UPTR),
                    "i8" => Ty::Int(IntTy::I8),
                    "i16" => Ty::Int(IntTy::I16),
                    "i32" => Ty::Int(IntTy::I32),
                    "i64" => Ty::Int(IntTy::I64),
                    "isize" => Ty::Int(IntTy::ISIZE),
                    "iptr" => Ty::Int(IntTy::IPTR),
                    _ => {
                        self.err(ty_expr.span, format!("\"{name}\" is not a valid type name"));
                        Ty::Error
                    }
                }
            }
        }
    }

    fn format_ty(&self, ty: &Ty) -> String {
        match ty {
            Ty::Error => "{error}".into(),
            Ty::Never => "!".into(),
            Ty::Unit => "()".into(),
            Ty::Int(int) => int.name().to_string(),
        }
    }
    fn err(&mut self, span: Span, message: String) {
        self.errors.push(TyErr { span, message })
    }
}

#[derive(Clone, Debug)]
pub struct TyErr {
    pub span: Span,
    pub message: String,
}
