use std::{collections::HashMap, rc::Rc};

use cle_parser::{
    ast::{
        self, Ast, AstEntry, BinaryOp, BlockExpr, IfExpr, IntEncoding, IntSuffix, TyExpr,
        TyExprKind, WhileExpr,
    },
    span::Span,
    token::Token,
};

use crate::{
    etree::*,
    sym::{Fun, Sym, Var},
    ty::{IntTy, Ty},
};

pub struct TyCheck<'a> {
    src: &'a str,
    sym: Rc<Sym>,
    etree: ETree,
    errors: Vec<TyErr>,

    in_fun: Option<Rc<Fun>>,
    scopes: Vec<Scope>,
}
impl<'a> TyCheck<'a> {
    pub fn new(src: &'a str, sym: Rc<Sym>) -> Self {
        Self {
            src,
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
            self.add_symbol(name, fun);
        }

        funs
    }
    fn check_fun_def(&mut self, fun_def: &ast::Function, fun: Rc<Fun>) -> FunDef {
        let ret_ty = &fun.ret_ty;
        self.in_fun = Some(Rc::clone(&fun));
        self.enter_scope();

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
        self.coerce(expr.span, e, want_ty)
    }
    fn check_to_rvalue(&mut self, expr: &ast::Expr, want_ty: Option<&Ty>) -> Expr {
        let e = self.check_expr(expr, want_ty);
        self.make_rvalue(expr.span, e)
    }
    fn check_expr(&mut self, expr: &ast::Expr, want_ty: Option<&Ty>) -> Expr {
        match &expr.kind {
            ast::ExprKind::Int(int_literal) => {
                let src = int_literal.src;
                let (radix, offset) = match int_literal.encoding {
                    IntEncoding::Bin => (2, 2),
                    IntEncoding::Dec => (10, 0),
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
            &ast::ExprKind::Declaration {
                symbol: _,
                mutable,
                name,
                ref ty,
            } => self.check_decl_expr(mutable, name, ty.as_ref(), want_ty),
            &ast::ExprKind::Name(name) => self.check_name_expr(name, want_ty),
            ast::ExprKind::Binary((tok, BinaryOp::Assign), lhs, rhs) => {
                self.check_assign_expr(tok.span, lhs, rhs)
            }
            ast::ExprKind::Binary((tok, BinaryOp::AssignAdd), lhs, rhs) => {
                self.check_assign_arith_expr(tok.span, BinaryOp::AssignAdd, lhs, rhs)
            }
            ast::ExprKind::Binary((tok, BinaryOp::AssignSub), lhs, rhs) => {
                self.check_assign_arith_expr(tok.span, BinaryOp::AssignAdd, lhs, rhs)
            }
            ast::ExprKind::Binary((tok, BinaryOp::AssignMul), lhs, rhs) => {
                self.check_assign_arith_expr(tok.span, BinaryOp::AssignAdd, lhs, rhs)
            }
            ast::ExprKind::Binary((tok, BinaryOp::AssignDiv), lhs, rhs) => {
                self.check_assign_arith_expr(tok.span, BinaryOp::AssignAdd, lhs, rhs)
            }
            ast::ExprKind::Binary((tok, BinaryOp::AssignMod), lhs, rhs) => {
                self.check_assign_arith_expr(tok.span, BinaryOp::AssignAdd, lhs, rhs)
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
    fn check_decl_expr(
        &mut self,
        mutable: bool,
        name: Token,
        ty: Option<&TyExpr>,
        want_ty: Option<&Ty>,
    ) -> Expr {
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
            mutable,
        );
        self.add_symbol(name_src, Rc::clone(&var));

        Expr {
            ty,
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
            Symbol::Fun(_fun) => todo!(),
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
        let (a, b) = if let ast::ExprKind::Declaration { ty: None, .. } = &lhs.kind {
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

    fn check_ty_expr(&mut self, ty_expr: &TyExpr) -> Ty {
        match ty_expr.kind {
            TyExprKind::Name(name) => {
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
        }
    }

    fn format_ty(&self, ty: &Ty) -> String {
        match ty {
            Ty::Error => "{error}".into(),
            Ty::Never => "!".into(),
            Ty::Unit => "()".into(),
            Ty::Bool => "bool".into(),
            Ty::Int(int) => int.name().to_string(),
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
