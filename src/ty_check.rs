use std::{collections::HashMap, rc::Rc};

use cle_parser::{
    ast::{
        self, ArrTyExpr, Ast, AstEntry, BinaryOp, BlockExpr, Declaration, DoWhileExpr, ForExpr,
        IfExpr, Int, IntEncoding, IntSuffix, TyExpr, TyExprKind, UnaryOp, WhileExpr,
    },
    span::Span,
    token::Token,
};

use crate::{
    etree::*,
    sym::{Fun, Sym, Var},
    ty::{ArrayTy, FunTy, IntKind, IntTy, PtrTy, SliceTy, Ty},
};

pub struct TyCheck<'a> {
    _src: &'a str,
    sym: Rc<Sym>,
    etree: ETree,
    errors: Vec<TyErr>,

    in_fun: Option<Rc<Fun>>,
    scopes: Vec<Scope>,
}
impl<'a> TyCheck<'a> {
    pub fn new(src: &'a str, sym: Rc<Sym>) -> Self {
        Self {
            _src: src,
            sym,
            etree: ETree::new(),
            errors: Vec::new(),

            in_fun: None,
            scopes: Vec::new(),
        }
    }

    pub fn check(mut self, ast: &Ast<'a>) -> (ETree, Vec<TyErr>) {
        self.enter_scope();
        let funs = self.register_funs(ast);

        for member in &ast.entries {
            match member {
                AstEntry::Function(_) => (),
            }
        }

        for (fundef, fun) in funs {
            let fun = self.check_fun_def(fundef, fun);
            self.etree.funs.push(fun);
        }

        (self.etree, self.errors)
    }
    fn register_funs<'b>(&mut self, ast: &'b Ast<'a>) -> Vec<(&'b ast::Function<'a>, Rc<Fun>)> {
        let mut funs = Vec::new();

        for member in &ast.entries {
            #[allow(irrefutable_let_patterns)]
            let AstEntry::Function(def) = member else {
                continue;
            };
            let name = def.name.src.to_string();
            let ret_ty = def
                .ret_ty
                .as_ref()
                .map(|t| self.check_ty_expr(t))
                .unwrap_or(Ty::Unit);
            let fun = self.sym.add_fun(name.clone(), ret_ty);
            funs.push((def, Rc::clone(&fun)));
            for param in &def.params {
                self.check_fun_param(param, &fun);
            }
            self.add_symbol(name, fun);
        }

        funs
    }
    fn check_fun_param(&mut self, param: &ast::Declaration, fun: &Rc<Fun>) {
        let name = param.name.src.to_string();
        let mutable = param.mutable;
        let ty = param
            .ty
            .as_ref()
            .map(|t| self.check_ty_expr(t))
            .unwrap_or(Ty::Error);
        if !ty.has_size() {
            todo!();
        }

        self.sym.add_param(fun, name, ty, mutable);
    }
    fn check_fun_def(&mut self, fun_def: &ast::Function, fun: Rc<Fun>) -> FunDef {
        let ret_ty = &fun.ret_ty;
        self.in_fun = Some(Rc::clone(&fun));
        self.enter_scope();

        for param in fun.params().iter() {
            self.add_symbol(param.name.clone(), Rc::clone(param));
        }

        let body = self.check_and_coerce(&fun_def.body, Some(ret_ty));
        if &body.ty != ret_ty {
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

        self.exit_scope();
        self.in_fun = None;

        FunDef { fun, body }
    }

    fn make_rvalue(&mut self, span: Span, expr: Expr) -> Expr {
        if expr.vkind == VKind::R {
            expr
        } else {
            if !expr.ty.has_size() {
                let ty = self.format_ty(&expr.ty);
                self.err(
                    span,
                    format!("cannot make rvalue of expression of type \"{ty}\""),
                );
            }

            Expr {
                ty: expr.ty.clone(),
                vkind: VKind::R,
                kind: ExprKind::MakeRValue(Box::new(expr)),
            }
        }
    }
    fn coerce(&mut self, span: Span, expr: Expr, want_ty: Option<&Ty>) -> Expr {
        let expr = self.make_rvalue(span, expr);
        let Some(want) = want_ty else { return expr };

        let from = expr.ty.clone();
        let to = want.clone();

        if from == to {
            expr
        } else if from == Ty::Never {
            Expr {
                ty: want.clone(),
                vkind: VKind::R,
                kind: ExprKind::CastNever(Box::new(expr)),
            }
        } else if let Ty::Int(from) = from
            && let Ty::Int(to) = to
        {
            let fs = from.signed;
            let ts = to.signed;
            let IntKind::Regular(from) = from.kind else {
                return expr;
            };
            let IntKind::Regular(to) = to.kind else {
                return expr;
            };

            let can_coerce = (fs == ts || !fs) && from.rank() < to.rank();

            if can_coerce {
                Expr {
                    ty: Ty::Int(IntTy {
                        signed: ts,
                        kind: IntKind::Regular(to),
                    }),
                    vkind: VKind::R,
                    kind: ExprKind::CastInt(Box::new(expr)),
                }
            } else {
                expr
            }
        } else {
            expr
        }
    }
    fn check_and_coerce(&mut self, expr: &ast::Expr, want_ty: Option<&Ty>) -> Expr {
        let e = self.check_expr(expr, want_ty);
        self.coerce(expr.span, e, want_ty)
    }
    fn check_to_rvalue(&mut self, expr: &ast::Expr, want_ty: Option<&Ty>) -> Expr {
        let e = self.check_expr(expr, want_ty);
        self.make_rvalue(expr.span, e)
    }
    fn check_expr(&mut self, expr: &ast::Expr, want_ty: Option<&Ty>) -> Expr {
        match &expr.kind {
            &ast::ExprKind::Int(int_literal) => {
                let (value, ty) = self.eval_int(int_literal, want_ty);

                Expr {
                    ty,
                    vkind: VKind::R,
                    kind: ExprKind::Int(value),
                }
            }
            ast::ExprKind::Block(block) => self.check_block_expr(block, want_ty),
            ast::ExprKind::Binary((tok, BinaryOp::Add), lhs, rhs) => {
                self.check_arith_expr(tok.span, BinOp::Add, lhs, rhs, want_ty)
            }
            ast::ExprKind::Binary((tok, BinaryOp::Sub), lhs, rhs) => {
                self.check_arith_expr(tok.span, BinOp::Sub, lhs, rhs, want_ty)
            }
            ast::ExprKind::Binary((tok, BinaryOp::Mul), lhs, rhs) => {
                self.check_arith_expr(tok.span, BinOp::Mul, lhs, rhs, want_ty)
            }
            ast::ExprKind::Binary((tok, BinaryOp::Div), lhs, rhs) => {
                self.check_arith_expr(tok.span, BinOp::Div, lhs, rhs, want_ty)
            }
            ast::ExprKind::Binary((tok, BinaryOp::Mod), lhs, rhs) => {
                self.check_arith_expr(tok.span, BinOp::Mod, lhs, rhs, want_ty)
            }
            ast::ExprKind::Print(value) => {
                self.check_print_expr(value, |v| ExprKind::Print(Box::new(v)))
            }
            ast::ExprKind::Println(value) => {
                self.check_print_expr(value, |v| ExprKind::Println(Box::new(v)))
            }
            ast::ExprKind::Declaration(decl) => self.check_decl_expr(decl, want_ty),
            &ast::ExprKind::Name(name) => self.check_name_expr(name, want_ty),
            ast::ExprKind::Binary((tok, BinaryOp::Assign), lhs, rhs) => {
                self.check_assign_expr(tok.span, lhs, rhs)
            }
            ast::ExprKind::Binary((tok, BinaryOp::AssignAdd), lhs, rhs) => {
                self.check_assign_arith_expr(tok.span, BinaryOp::AssignAdd, lhs, rhs)
            }
            ast::ExprKind::Binary((tok, BinaryOp::AssignSub), lhs, rhs) => {
                self.check_assign_arith_expr(tok.span, BinaryOp::AssignSub, lhs, rhs)
            }
            ast::ExprKind::Binary((tok, BinaryOp::AssignMul), lhs, rhs) => {
                self.check_assign_arith_expr(tok.span, BinaryOp::AssignMul, lhs, rhs)
            }
            ast::ExprKind::Binary((tok, BinaryOp::AssignDiv), lhs, rhs) => {
                self.check_assign_arith_expr(tok.span, BinaryOp::AssignDiv, lhs, rhs)
            }
            ast::ExprKind::Binary((tok, BinaryOp::AssignMod), lhs, rhs) => {
                self.check_assign_arith_expr(tok.span, BinaryOp::AssignMod, lhs, rhs)
            }
            ast::ExprKind::Binary((tok, BinaryOp::Equal), lhs, rhs) => {
                self.check_equal_expr(tok.span, lhs, rhs, false)
            }
            ast::ExprKind::Binary((tok, BinaryOp::NotEqual), lhs, rhs) => {
                self.check_equal_expr(tok.span, lhs, rhs, true)
            }
            ast::ExprKind::Binary((tok, BinaryOp::Less), lhs, rhs) => {
                self.check_cmp_expr(tok.span, lhs, rhs, BinOp::Less)
            }
            ast::ExprKind::Binary((tok, BinaryOp::LessEqual), lhs, rhs) => {
                self.check_cmp_expr(tok.span, lhs, rhs, BinOp::LessEqual)
            }
            ast::ExprKind::Binary((tok, BinaryOp::Greater), lhs, rhs) => {
                self.check_cmp_expr(tok.span, lhs, rhs, BinOp::Greater)
            }
            ast::ExprKind::Binary((tok, BinaryOp::GreaterEqual), lhs, rhs) => {
                self.check_cmp_expr(tok.span, lhs, rhs, BinOp::GreaterEqual)
            }
            ast::ExprKind::If(if_expr) => self.check_if_expr(if_expr, want_ty),
            ast::ExprKind::While(while_expr) => self.check_while_expr(while_expr),
            ast::ExprKind::Binary((tok, BinaryOp::And), lhs, rhs) => {
                self.check_logical_expr(tok.span, lhs, rhs, BinOp::And)
            }
            ast::ExprKind::Binary((tok, BinaryOp::Or), lhs, rhs) => {
                self.check_logical_expr(tok.span, lhs, rhs, BinOp::Or)
            }
            ast::ExprKind::ArraySplat(value, size) => {
                self.check_arr_splat_expr(value, size, want_ty)
            }
            ast::ExprKind::Index(lhs, index) => self.check_index_expr(lhs, index),
            ast::ExprKind::Unary((tok, UnaryOp::Addr), rhs) => {
                self.check_addr_expr(tok.span, rhs, false)
            }
            ast::ExprKind::Unary((tok, UnaryOp::AddrMut), rhs) => {
                self.check_addr_expr(tok.span, rhs, true)
            }
            ast::ExprKind::Unary((tok, UnaryOp::Deref), rhs) => {
                self.check_deref_expr(tok.span, rhs)
            }
            ast::ExprKind::Unary((tok, UnaryOp::Negate), rhs) => {
                self.check_negate_expr(tok.span, rhs, want_ty)
            }
            ast::ExprKind::Call(lhs, args) => self.check_call_expr(expr.span, lhs, args, want_ty),
            ast::ExprKind::Cast(ty, value) => self.check_cast_expr(expr.span, ty, value),
            ast::ExprKind::DoWhile(do_while) => self.check_do_while(do_while),
            ast::ExprKind::Slice(lhs, range) => self.check_slice_expr(expr.span, lhs, range),
            ast::ExprKind::For(for_expr) => self.check_for_expr(for_expr),
            or => todo!("cannot yet typecheck {or:?}"),
        }
    }
    fn check_block_expr(&mut self, block: &BlockExpr, want_ty: Option<&Ty>) -> Expr {
        self.enter_scope();
        let statements = block
            .statements
            .iter()
            .map(|s| self.check_expr(&s.expr, None))
            .collect();
        let value = block
            .value
            .as_ref()
            .map(|e| self.check_and_coerce(e, want_ty))
            .unwrap_or(Expr::unit());
        self.exit_scope();
        Expr {
            ty: value.ty.clone(),
            vkind: VKind::R,
            kind: ExprKind::Block(statements, Box::new(value)),
        }
    }
    fn check_arith_expr(
        &mut self,
        span: Span,
        op: BinOp,
        lhs: &ast::Expr,
        rhs: &ast::Expr,
        want_ty: Option<&Ty>,
    ) -> Expr {
        let a = self.check_to_rvalue(lhs, want_ty);
        let b = self.check_and_coerce(rhs, Some(&a.ty));

        let ty = self.verify_arithmetic_ty(span, &a, &b);

        Expr {
            ty,
            vkind: VKind::R,
            kind: ExprKind::Binary(op, Box::new(a), Box::new(b)),
        }
    }
    fn check_print_expr(&mut self, value: &ast::Expr, make: fn(Expr) -> ExprKind) -> Expr {
        let a = self.check_to_rvalue(value, None);
        let mut err = false;
        match &a.ty {
            Ty::Error => (),
            Ty::Never => (),
            Ty::Unit => (),
            Ty::Int(_) => (),
            Ty::Ptr(ptr) => match &*ptr.pointee {
                Ty::Slice(sli) if *sli.element == Ty::Int(IntTy::U8) => (),
                _ => err = true,
            },
            _ => err = true,
        }

        if err {
            let ty = self.format_ty(&a.ty);
            self.err(value.span, format!("cannot print value of type \"{ty}\""));
        }

        Expr {
            ty: Ty::Unit,
            vkind: VKind::R,
            kind: make(a),
        }
    }
    fn check_decl_expr(&mut self, decl: &Declaration, want_ty: Option<&Ty>) -> Expr {
        let var = self.check_declaration(decl, want_ty);
        self.add_symbol(decl.name.src.to_string(), Rc::clone(&var));

        Expr {
            ty: var.ty.clone(),
            vkind: VKind::L(true),
            kind: ExprKind::Var(var),
        }
    }
    fn check_name_expr(&mut self, name: Token, _want_ty: Option<&Ty>) -> Expr {
        let name_src = name.src.to_string();
        let symbol = self.find_symbol(&name_src);
        let Some(symbol) = symbol else {
            self.err(name.span, "could not resolve identifier".to_string());
            return Expr::error();
        };

        match symbol {
            Symbol::Fun(fun) => {
                let ret = fun.ret_ty.clone();
                let params = fun.params().iter().map(|p| p.ty.clone()).collect();
                let ty = Ty::Fun(FunTy {
                    ret: Box::new(ret),
                    params,
                });
                Expr {
                    ty,
                    vkind: VKind::R,
                    kind: ExprKind::Fun(fun),
                }
            }
            Symbol::Var(var) => {
                let ty = var.ty.clone();
                let mutable = var.mutable;

                Expr {
                    ty,
                    vkind: VKind::L(mutable),
                    kind: ExprKind::Var(var),
                }
            }
        }
    }
    fn check_assign_expr(&mut self, span: Span, lhs: &ast::Expr, rhs: &ast::Expr) -> Expr {
        let (a, b) = if let ast::ExprKind::Declaration(Declaration { ty: None, .. }) = &lhs.kind {
            let b = self.check_to_rvalue(rhs, None);
            let a = self.check_expr(lhs, Some(&b.ty));
            (a, b)
        } else {
            let a = self.check_expr(lhs, None);
            let b = self.check_and_coerce(rhs, Some(&a.ty));
            (a, b)
        };

        if a.ty != b.ty {
            let aty = self.format_ty(&a.ty);
            let bty = self.format_ty(&b.ty);
            self.err(
                span,
                format!("cannot assign value of type \"{bty}\" to lvalue of type \"{aty}\""),
            );
        }

        if !a.ty.has_size() {
            self.err(span, format!("cannot assign to lvalue of unsized type"));
        }

        self.verify_assign_lvalue(span, &a);

        Expr {
            ty: Ty::Unit,
            vkind: VKind::R,
            kind: ExprKind::Binary(BinOp::Assign, Box::new(a), Box::new(b)),
        }
    }
    fn check_assign_arith_expr(
        &mut self,
        span: Span,
        op: BinaryOp,
        lhs: &ast::Expr,
        rhs: &ast::Expr,
    ) -> Expr {
        let a = self.check_expr(lhs, None);
        let b = self.check_and_coerce(rhs, Some(&a.ty));

        self.verify_assign_lvalue(span, &a);
        self.verify_arithmetic_ty(span, &a, &b);

        let op = match op {
            BinaryOp::AssignAdd => BinOp::AssignAdd,
            BinaryOp::AssignSub => BinOp::AssignSub,
            BinaryOp::AssignMul => BinOp::AssignMul,
            BinaryOp::AssignDiv => BinOp::AssignDiv,
            BinaryOp::AssignMod => BinOp::AssignMod,
            _ => unreachable!(),
        };

        Expr {
            ty: Ty::Unit,
            vkind: VKind::R,
            kind: ExprKind::Binary(op, Box::new(a), Box::new(b)),
        }
    }
    fn verify_assign_lvalue(&mut self, span: Span, a: &Expr) -> bool {
        match a.vkind {
            VKind::R => self.err(
                span,
                "left hand side of assignment expression must be an lvalue".to_string(),
            ),
            VKind::L(false) => self.err(
                span,
                "left hand side of assignment expression must be mutable".to_string(),
            ),
            VKind::L(true) => return true,
        }
        false
    }
    fn verify_arithmetic_ty(&mut self, span: Span, a: &Expr, b: &Expr) -> Ty {
        let ty = match (&a.ty, &b.ty) {
            (&Ty::Int(at), Ty::Int(_) | Ty::Never | Ty::Error) => Ty::Int(at),
            (Ty::Never, Ty::Int(_) | Ty::Never | Ty::Error) => Ty::Never,
            (Ty::Error, Ty::Int(_) | Ty::Never | Ty::Error) => Ty::Error,
            _ => {
                let at = self.format_ty(&a.ty);
                let bt = self.format_ty(&b.ty);
                self.err(
                    span,
                    format!("cannot do arithmetic on \"{at}\" and \"{bt}\""),
                );

                Ty::Error
            }
        };

        ty
    }
    fn check_equal_expr(&mut self, span: Span, lhs: &ast::Expr, rhs: &ast::Expr, ne: bool) -> Expr {
        let a = self.check_to_rvalue(lhs, None);
        let b = self.check_and_coerce(rhs, Some(&a.ty));

        match (&a.ty, &b.ty) {
            (Ty::Bool, Ty::Bool | Ty::Never | Ty::Error) => (),
            (Ty::Int(_), Ty::Int(_) | Ty::Never | Ty::Error) => (),
            (Ty::Never, Ty::Bool | Ty::Int(_) | Ty::Never | Ty::Error) => (),
            (Ty::Error, Ty::Bool | Ty::Int(_) | Ty::Never | Ty::Error) => (),
            _ => {
                let at = self.format_ty(&a.ty);
                let bt = self.format_ty(&b.ty);
                self.err(
                    span,
                    format!("cannot do comparision on \"{at}\" and \"{bt}\""),
                );
            }
        }

        let op = if ne { BinOp::NotEqual } else { BinOp::Equal };

        Expr {
            ty: Ty::Bool,
            vkind: VKind::R,
            kind: ExprKind::Binary(op, Box::new(a), Box::new(b)),
        }
    }
    fn check_cmp_expr(&mut self, span: Span, lhs: &ast::Expr, rhs: &ast::Expr, op: BinOp) -> Expr {
        let a = self.check_to_rvalue(lhs, None);
        let b = self.check_and_coerce(rhs, Some(&a.ty));

        match (&a.ty, &b.ty) {
            (&Ty::Int(_), Ty::Int(_) | Ty::Never | Ty::Error) => (),
            (Ty::Never, Ty::Int(_) | Ty::Never | Ty::Error) => (),
            (Ty::Error, Ty::Int(_) | Ty::Never | Ty::Error) => (),
            _ => {
                let at = self.format_ty(&a.ty);
                let bt = self.format_ty(&b.ty);
                self.err(span, format!("cannot compare \"{at}\" and \"{bt}\""));
            }
        }

        Expr {
            ty: Ty::Bool,
            vkind: VKind::R,
            kind: ExprKind::Binary(op, Box::new(a), Box::new(b)),
        }
    }
    fn check_if_expr(&mut self, if_expr: &IfExpr, want_ty: Option<&Ty>) -> Expr {
        let c = self.check_and_coerce(&if_expr.condition, Some(&Ty::Bool));
        if c.ty != Ty::Bool && !c.ty.quiets_errs() {
            let cty = self.format_ty(&c.ty);
            self.err(if_expr.condition.span, format!("condition of if expression does not have boolean type: condition has type \"{cty}\""));
        }

        let t = self.check_and_coerce(&if_expr.then_body, want_ty);
        let f = if let Some(e) = &if_expr.else_body {
            self.check_and_coerce(&e.1, Some(&t.ty))
        } else {
            Expr::unit()
        };

        if t.ty != f.ty && !t.ty.quiets_errs() && !f.ty.quiets_errs() {
            let tty = self.format_ty(&t.ty);
            let fty = self.format_ty(&f.ty);
            self.err(
                if_expr.if_keyword.span,
                format!("bodies of if expression have different types: then-body has type \"{tty}\", else_body has type \"{fty}\"")
            );
        }

        Expr {
            ty: t.ty.clone(),
            vkind: VKind::R,
            kind: ExprKind::If(Box::new(c), Box::new(t), Box::new(f)),
        }
    }
    fn check_while_expr(&mut self, while_expr: &WhileExpr) -> Expr {
        let c = self.check_and_coerce(&while_expr.condition, Some(&Ty::Bool));
        if c.ty != Ty::Bool && !c.ty.quiets_errs() {
            let cty = self.format_ty(&c.ty);
            self.err(while_expr.condition.span, format!("condition of while expression does not have boolean type: condition has type \"{cty}\""));
        }
        let b = self.check_expr(&while_expr.body, None);

        Expr {
            ty: Ty::Unit,
            vkind: VKind::R,
            kind: ExprKind::While(Box::new(c), Box::new(b)),
        }
    }
    fn check_logical_expr(
        &mut self,
        span: Span,
        lhs: &ast::Expr,
        rhs: &ast::Expr,
        op: BinOp,
    ) -> Expr {
        let a = self.check_and_coerce(lhs, Some(&Ty::Bool));
        let b = self.check_and_coerce(rhs, Some(&Ty::Bool));

        if a.ty != Ty::Bool && !a.ty.quiets_errs() {
            self.err(
                span,
                format!("left operand of logical expression must have boolean type"),
            );
        }
        if b.ty != Ty::Bool && !a.ty.quiets_errs() {
            self.err(
                span,
                format!("right operand of logical expression must have boolean type"),
            );
        }

        Expr {
            ty: Ty::Bool,
            vkind: VKind::R,
            kind: ExprKind::Binary(op, Box::new(a), Box::new(b)),
        }
    }
    fn check_arr_splat_expr(
        &mut self,
        value: &ast::Expr,
        size: &ast::Expr,
        want_ty: Option<&Ty>,
    ) -> Expr {
        let Ok(size) = self.eval_arr_ty_size(size) else {
            return Expr::error();
        };
        let element_want_ty = match want_ty {
            Some(Ty::Array(arr)) => Some(&*arr.element),
            _ => None,
        };
        let element = self.check_and_coerce(value, element_want_ty);
        if !element.ty.has_size() {
            todo!()
        }

        let ty = Ty::Array(ArrayTy {
            size,
            element: Box::new(element.ty.clone()),
        });

        Expr {
            ty,
            vkind: VKind::R,
            kind: ExprKind::ArraySplat(Box::new(element), size),
        }
    }
    fn check_index_expr(&mut self, lhs: &ast::Expr, index: &ast::Expr) -> Expr {
        let lhs = self.check_expr(lhs, None);
        let i = self.check_to_rvalue(index, None);

        if !i.ty.is_int() && !i.ty.quiets_errs() {
            let i_ty = self.format_ty(&i.ty);
            self.err(
                index.span,
                format!("cannot index into array with type \"{i_ty}\""),
            );
        }

        let element = match &lhs.ty {
            Ty::Array(arr) => Ty::clone(&arr.element),
            Ty::Slice(slice) => Ty::clone(&slice.element),
            or if !or.quiets_errs() => todo!(),
            _ => Ty::Error,
        };

        let vkind = lhs.vkind;

        Expr {
            ty: element,
            vkind,
            kind: ExprKind::Index(Box::new(lhs), Box::new(i)),
        }
    }
    fn check_addr_expr(&mut self, _span: Span, rhs: &ast::Expr, should_mut: bool) -> Expr {
        let b = self.check_expr(rhs, None);
        let is_mut = match b.vkind {
            VKind::R => todo!(),
            VKind::L(is_mut) => is_mut,
        };

        if should_mut && !is_mut {
            todo!()
        }

        let ty = Ty::Ptr(PtrTy {
            pointee: Box::new(b.ty.clone()),
            mutable: should_mut,
        });

        Expr {
            ty,
            vkind: VKind::R,
            kind: ExprKind::Addr(Box::new(b)),
        }
    }
    fn check_deref_expr(&mut self, _span: Span, rhs: &ast::Expr) -> Expr {
        let b = self.check_to_rvalue(rhs, None);

        let Ty::Ptr(ptr) = &b.ty else { todo!() };
        let vkind = VKind::L(ptr.mutable);
        let ty = Ty::clone(&ptr.pointee);

        Expr {
            ty,
            vkind,
            kind: ExprKind::Deref(Box::new(b)),
        }
    }
    fn check_call_expr(
        &mut self,
        span: Span,
        lhs: &ast::Expr,
        args: &[ast::Expr],
        want_ty: Option<&Ty>,
    ) -> Expr {
        let l = self.check_to_rvalue(lhs, None);
        let Ty::Fun(fun) = &l.ty else { todo!() };

        let mut nargs = Vec::with_capacity(args.len());
        for (p, a) in fun.params.iter().zip(args) {
            let na = self.check_and_coerce(a, Some(p));
            if &na.ty != p {
                todo!();
            }

            nargs.push(na);
        }

        if args.len() != fun.params.len() {
            todo!();
        }

        let call = Expr {
            ty: Ty::clone(&fun.ret),
            vkind: VKind::R,
            kind: ExprKind::Call(Box::new(l), nargs),
        };
        let call = self.coerce(span, call, want_ty);
        call
    }
    fn check_cast_expr(&mut self, _span: Span, ty: &TyExpr, value: &ast::Expr) -> Expr {
        let ty = self.check_ty_expr(ty);
        let value = self.check_and_coerce(value, Some(&ty));

        let from = value.ty.clone();
        let to = ty;

        if from == to {
            value
        } else if let Ty::Int(_from) = from
            && let Ty::Int(to) = to
        {
            Expr {
                ty: Ty::Int(to),
                vkind: VKind::R,
                kind: ExprKind::CastInt(Box::new(value)),
            }
        } else {
            todo!()
        }
    }
    fn check_negate_expr(&mut self, _span: Span, rhs: &ast::Expr, want_ty: Option<&Ty>) -> Expr {
        let b = self.check_and_coerce(rhs, want_ty);

        if !b.ty.is_int() {
            todo!();
        }

        Expr {
            ty: b.ty.clone(),
            vkind: VKind::R,
            kind: ExprKind::Negate(Box::new(b)),
        }
    }
    fn check_do_while(&mut self, do_while: &DoWhileExpr) -> Expr {
        let c = self.check_and_coerce(&do_while.condition, Some(&Ty::Bool));
        if c.ty != Ty::Bool && !c.ty.quiets_errs() {
            let cty = self.format_ty(&c.ty);
            self.err(do_while.condition.span, format!("condition of do_while expression does not have boolean type: condition has type \"{cty}\""));
        }
        let b = self.check_expr(&do_while.body, None);

        Expr {
            ty: Ty::Unit,
            vkind: VKind::R,
            kind: ExprKind::DoWhile(Box::new(c), Box::new(b)),
        }
    }
    fn check_slice_expr(&mut self, _span: Span, lhs: &ast::Expr, range: &ast::Range) -> Expr {
        let a = self.check_expr(lhs, None);
        let a = match (a.vkind, &a.ty) {
            (VKind::L(_), Ty::Slice(_)) => a,
            (VKind::L(_), Ty::Array(_)) => a,
            (_, Ty::Ptr(ptr)) => match &*ptr.pointee {
                Ty::Slice(_) => self.deref(lhs.span, a),
                Ty::Array(_) => self.deref(lhs.span, a),
                _ => todo!(),
            },
            _ => todo!(),
        };

        let range = self.check_range(range, Some(&Ty::Int(IntTy::USIZE)));
        let VKind::L(mutable) = a.vkind else {
            unreachable!()
        };

        let ty = match &a.ty {
            Ty::Slice(_) => Ty::clone(&a.ty),
            Ty::Array(arr) => Ty::Slice(SliceTy::new(Ty::clone(&arr.element))),
            _ => todo!(),
        };

        Expr {
            ty,
            vkind: VKind::L(mutable),
            kind: ExprKind::Slice(Box::new(a), Box::new(range)),
        }
    }
    fn check_range(&mut self, range: &ast::Range, wants_ty: Option<&Ty>) -> Range {
        let lo = range
            .lower
            .as_ref()
            .map(|l| self.check_and_coerce(l, wants_ty));
        let hi = range
            .upper
            .as_ref()
            .map(|l| self.check_and_coerce(l, wants_ty));

        let (lo, hi) = match (lo, hi) {
            (None, None) => (None, None),
            (None, Some(hi)) => (None, Some(hi)),
            (Some(lo), None) => (Some(lo), None),
            (Some(lo), Some(hi)) => {
                if lo.ty != hi.ty {
                    todo!();
                }

                (Some(lo), Some(hi))
            }
        };

        let mut ty = None;

        if lo.is_none() && hi.is_none() {
            ty = Some(IntTy::USIZE);
        }
        if let Some(lot) = lo.as_ref().map(|l| &l.ty) {
            if let &Ty::Int(lot) = lot {
                ty = Some(lot);
            } else {
                todo!();
            }
        }
        if let Some(hit) = hi.as_ref().map(|l| &l.ty) {
            if let &Ty::Int(hit) = hit {
                ty = Some(hit);
            } else {
                todo!();
            }
        }

        let Some(ty) = ty else { todo!() };

        Range {
            ty,
            lower: lo,
            upper: hi,
            mode: range.mode,
        }
    }
    fn check_for_expr(&mut self, for_expr: &ForExpr) -> Expr {
        let ForExpr {
            declaration,
            range,
            body,
            ..
        } = for_expr;

        let (var, ran) = if declaration.ty.is_some() {
            let var = self.check_declaration(declaration, None);
            let range = self.check_range(range, Some(&var.ty));
            (var, range)
        } else {
            let ran = self.check_range(range, None);
            let var = self.check_declaration(declaration, Some(&Ty::Int(ran.ty)));
            (var, ran)
        };

        if var.ty != Ty::Int(ran.ty) {
            todo!();
        }

        self.enter_scope();
        self.add_symbol(declaration.name.src.to_string(), Rc::clone(&var));
        self.enter_scope();

        let body = self.check_expr(body, None);

        self.exit_scope();
        self.exit_scope();

        Expr {
            ty: Ty::Unit,
            vkind: VKind::R,
            kind: ExprKind::For(var, Box::new(ran), Box::new(body)),
        }
    }

    fn check_declaration(&mut self, decl: &Declaration, want_ty: Option<&Ty>) -> Rc<Var> {
        let Declaration {
            mutable, name, ty, ..
        } = decl;
        let ty = ty.as_ref();
        let name_src = name.src.to_string();
        let ty = ty
            .map(|t| self.check_ty_expr(t))
            .or_else(|| want_ty.cloned());
        if ty.is_none() {
            self.err(name.span, "cannot infer type for declaration".into());
        }
        let ty = ty.unwrap_or(Ty::Error);

        if !ty.has_size() {
            let ty = self.format_ty(&ty);
            self.err(
                name.span,
                format!("variable cannot have unsized type; type \"{ty}\" is unsized"),
            )
        }

        let var = self.sym.add_var(
            self.in_fun.as_ref().unwrap(),
            name_src.clone(),
            ty.clone(),
            *mutable,
        );
        var
    }
    fn deref(&mut self, span: Span, expr: Expr) -> Expr {
        let expr = self.make_rvalue(span, expr);
        let Ty::Ptr(ptr) = &expr.ty else { panic!() };
        let VKind::R = expr.vkind else { panic!() };

        Expr {
            ty: Ty::clone(&ptr.pointee),
            vkind: VKind::L(ptr.mutable),
            kind: ExprKind::Deref(Box::new(expr)),
        }
    }

    fn check_ty_expr(&mut self, ty_expr: &TyExpr) -> Ty {
        match &ty_expr.kind {
            &TyExprKind::Name(name) => {
                let name = name.src;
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
            TyExprKind::Array(arr) => self.check_array_ty_expr(arr),
            TyExprKind::Ptr(pointee, mutable) => {
                let pointee = self.check_ty_expr(pointee);
                Ty::Ptr(PtrTy {
                    pointee: Box::new(pointee),
                    mutable: *mutable,
                })
            }
        }
    }
    fn check_array_ty_expr(&mut self, arr: &ArrTyExpr) -> Ty {
        let element = self.check_ty_expr(&arr.element);

        if let Some(size) = arr.size.as_ref() {
            let Ok(size) = self.eval_arr_ty_size(size) else {
                return Ty::Error;
            };
            Ty::Array(ArrayTy {
                size,
                element: Box::new(element),
            })
        } else {
            Ty::Slice(SliceTy {
                element: Box::new(element),
            })
        }
    }
    fn eval_arr_ty_size(&mut self, size: &ast::Expr) -> Result<u64, ()> {
        match &size.kind {
            &ast::ExprKind::Int(int) => {
                let (value, _) = self.eval_int(int, None);
                let Ok(value) = TryInto::<u64>::try_into(value) else {
                    todo!()
                };

                Ok(value)
            }
            _ => todo!(),
        }
    }

    fn eval_int(&mut self, int_literal: Int, want_ty: Option<&Ty>) -> (i128, Ty) {
        let src = int_literal.src;
        let (radix, offset) = match int_literal.encoding {
            IntEncoding::Bin => (2, 2),
            IntEncoding::Dec => (10, 0),
            IntEncoding::Hex => (16, 2),
        };
        let value = match i128::from_str_radix(&src[offset..], radix) {
            Ok(value) => value,
            Err(err) => {
                self.err(int_literal.span, format!("could not parse integer: {err}"));
                0
            }
        };

        let ty = if let Some(suffix) = int_literal.suffix {
            Ty::Int(match suffix.1 {
                IntSuffix::I8 => IntTy::I8,
                IntSuffix::I16 => IntTy::I16,
                IntSuffix::I32 => IntTy::I32,
                IntSuffix::I64 => IntTy::I64,
                IntSuffix::ISize => IntTy::ISIZE,
                IntSuffix::IPtr => IntTy::IPTR,
                IntSuffix::U8 => IntTy::U8,
                IntSuffix::U16 => IntTy::U16,
                IntSuffix::U32 => IntTy::U32,
                IntSuffix::U64 => IntTy::U64,
                IntSuffix::USize => IntTy::USIZE,
                IntSuffix::UPtr => IntTy::UPTR,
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
                        int_literal.span,
                        format!("could not find compatible type for integer literal"),
                    );
                    Ty::Error
                }
            }
        };

        (value, ty)
    }

    fn format_ty(&self, ty: &Ty) -> String {
        match &ty {
            Ty::Error => "{error}".into(),
            Ty::Never => "!".into(),
            Ty::Unit => "()".into(),
            Ty::Bool => "bool".into(),
            Ty::Int(int) => int.name().to_string(),
            Ty::Array(arr) => {
                let element = self.format_ty(&arr.element);
                format!("[{}]{element}", arr.size)
            }
            Ty::Slice(slice) => {
                let element = self.format_ty(&slice.element);
                format!("[]{element}")
            }
            Ty::Ptr(ptr) => {
                let pointee = self.format_ty(&ptr.pointee);
                let m = if ptr.mutable { "|" } else { "" };
                format!("&{m}{pointee}")
            }
            Ty::Fun(fun) => {
                let ret = self.format_ty(&fun.ret);
                let mut string = "fun(".to_string();
                for (i, p) in fun.params.iter().enumerate() {
                    let last = i + 1 == fun.params.len();
                    let p = self.format_ty(p);
                    if last {
                        string = format!("{string}{p}");
                    } else {
                        string = format!("{string}{p}, ");
                    }
                }
                format!("{string}) {ret}")
            }
        }
    }
    fn err(&mut self, span: Span, message: String) {
        self.errors.push(TyErr { span, message })
    }

    fn enter_scope(&mut self) {
        self.scopes.push(Scope::new());
    }
    fn exit_scope(&mut self) {
        self.scopes.pop();
    }
    fn add_symbol(&mut self, name: String, symbol: impl Into<Symbol>) {
        let scope = self.scopes.last_mut().unwrap();
        scope.symbols.insert(name, symbol.into());
    }
    fn find_symbol(&mut self, name: &str) -> Option<Symbol> {
        for scope in self.scopes.iter().rev() {
            if let Some(sym) = scope.symbols.get(name) {
                return Some(sym.clone());
            }
        }

        None
    }
}

#[derive(Clone, Debug)]
pub struct TyErr {
    pub span: Span,
    pub message: String,
}

struct Scope {
    symbols: HashMap<String, Symbol>,
}
impl Scope {
    fn new() -> Self {
        Self {
            symbols: HashMap::new(),
        }
    }
}

#[derive(Clone, Debug)]
enum Symbol {
    Fun(Rc<Fun>),
    Var(Rc<Var>),
}
impl From<Rc<Fun>> for Symbol {
    fn from(value: Rc<Fun>) -> Self {
        Self::Fun(value)
    }
}
impl From<Rc<Var>> for Symbol {
    fn from(value: Rc<Var>) -> Self {
        Self::Var(value)
    }
}
