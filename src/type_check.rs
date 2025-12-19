use std::collections::HashMap;

use crate::{
    ast::{self, Ast, AstMember, BinOp, TyExpr, TyExprKind, UnOp},
    expr_tree::{Expr, ExprKind, ExprTree, Func, ValueKind},
    span::Span,
    symbols::{FuncID, FuncParam, Symbols, VarID},
    types::{
        I8, I16, I32, I64, IPTR, ISIZE, IntKind, IntTy, PtrTy, Ty, U8, U16, U32, U64, UPTR, USIZE,
    },
};

pub struct TyCheck {
    scope: Scope,
    errors: Vec<TyErr>,
    in_func: Option<FuncID>,
}
impl TyCheck {
    pub fn new() -> Self {
        Self {
            scope: Scope::new(),
            errors: Vec::new(),
            in_func: None,
        }
    }

    pub fn type_check(mut self, ast: &Ast, sym: &mut Symbols) -> (ExprTree, Vec<TyErr>) {
        let mut funcs = Vec::new();
        let functions = self.collect_function_symbols(ast, sym);

        for (function, fid) in functions {
            funcs.push(self.check_func(function, fid, sym));
        }

        let expr_tree = ExprTree { funcs };
        (expr_tree, self.errors)
    }

    fn collect_function_symbols<'a>(
        &mut self,
        ast: &'a Ast,
        sym: &mut Symbols,
    ) -> Vec<(&'a ast::Func, FuncID)> {
        let mut out = Vec::new();
        for member in &ast.members {
            let AstMember::Function(func) = member else {
                continue;
            };
            let ret_ty = func
                .ret_ty
                .as_ref()
                .map(|t| self.check_ty(t, sym))
                .unwrap_or(Ty::Unit);
            let fid = sym.add_function(&func.name, ret_ty);

            for param in &func.params {
                let param_ty = self.check_ty(&param.ty, sym);
                let vid = sym.add_var(fid, &param.name, param_ty);
                sym[fid].params.push(FuncParam {
                    func: fid,
                    var: vid,
                });
            }

            out.push((func, fid));

            if self
                .scope
                .global
                .insert(func.name.clone(), Symbol::Func(fid))
                .is_some()
            {
                self.err(func.span, "duplicated global identifier");
            }
        }

        out
    }
    fn check_func(&mut self, func: &ast::Func, fid: FuncID, sym: &mut Symbols) -> Func {
        self.in_func = Some(fid);
        self.enter_block_scope();
        self.register_params(fid, sym);

        let ret_ty = sym[fid].ret_ty.clone();

        if !ret_ty.is_sized(sym) {
            self.err(func.span, "function return type needs to be sized");
        }

        let body = self.check_expr(&func.body, Some(&ret_ty), sym);
        let body = self.coerce(func.body.span, body, &ret_ty, sym);

        if ret_ty != body.ty {
            self.err(func.span, "function return type does not match");
        }

        if func.entry.is_some() {
            sym[fid].is_entry = true;
        }

        self.in_func = None;
        self.leave_block_scope();

        Func { id: fid, body }
    }
    fn register_params(&mut self, fid: FuncID, sym: &mut Symbols) {
        for param in &sym[fid].params {
            let var = &sym[param.var];
            self.register_block_identifier(var.name.clone(), Symbol::Var(var.id));
        }
    }

    fn check_expr(&mut self, expr: &ast::Expr, want_ty: Option<&Ty>, sym: &mut Symbols) -> Expr {
        match expr.kind {
            ast::ExprKind::Decimal(value) => {
                let ty = if let Some(want_ty) = want_ty
                    && let &Ty::Int(t) = want_ty
                    && t.fits(value)
                {
                    want_ty.clone()
                } else {
                    let candidates = [
                        IntKind::Byte,
                        IntKind::TwoByte,
                        IntKind::FourByte,
                        IntKind::EightByte,
                    ];
                    let mut selected = None;
                    'a: for signed in [false, true] {
                        for candidate in candidates {
                            let ty = IntTy {
                                signed,
                                kind: candidate,
                            };
                            if ty.fits(value) {
                                selected = Some(ty);
                                break 'a;
                            }
                        }
                    }
                    if selected.is_none() {
                        self.err(expr.span, "int literal does not fit into any integer type");
                        return Expr::err();
                    }
                    selected.unwrap().into()
                };

                Expr {
                    ty,
                    vkind: ValueKind::RValue,
                    kind: ExprKind::Decimal(value),
                }
            }
            ast::ExprKind::Block {
                ref statements,
                ref value,
            } => {
                self.enter_block_scope();

                let mut estatements = Vec::with_capacity(statements.len());
                for statement in statements {
                    estatements.push(self.check_expr(statement, None, sym));
                }
                let statements = estatements;
                let value = match value {
                    None => Expr::unit(),
                    Some(expr) => {
                        let value = self.check_expr(expr, want_ty, sym);
                        let value = self.coerce_maybe(expr.span, value, want_ty, sym);
                        value
                    }
                };

                self.leave_block_scope();

                Expr {
                    ty: value.ty.clone(),
                    vkind: ValueKind::RValue,
                    kind: ExprKind::Block {
                        statements,
                        value: Box::new(value),
                    },
                }
            }
            ast::ExprKind::Binary(op, ref lhs, ref rhs) => {
                self.check_binary_expr(expr.span, op, lhs, rhs, want_ty, sym)
            }
            ast::ExprKind::DeclareVar(ref name, mutable) => {
                self.check_declare_var_expr(expr.span, name, mutable, want_ty, sym)
            }
            ast::ExprKind::Name(ref name) => self.check_name_expr(expr.span, name, sym),
            ast::ExprKind::Call(ref func, ref args) => {
                self.check_call_expr(func, args, want_ty, sym)
            }
            ast::ExprKind::Unary(op, ref rhs) => self.check_unary_op(op, rhs, want_ty, sym),
        }
    }
    fn check_binary_expr(
        &mut self,
        span: Span,
        op: BinOp,
        lhs: &ast::Expr,
        rhs: &ast::Expr,
        want_ty: Option<&Ty>,
        sym: &mut Symbols,
    ) -> Expr {
        match op {
            BinOp::Add => self.check_add_expr(span, lhs, rhs, want_ty, sym),
            BinOp::Subtract => self.check_subtract_expr(span, lhs, rhs, want_ty, sym),
            BinOp::Multiply => self.check_multiply_expr(span, lhs, rhs, want_ty, sym),
            BinOp::Divide => self.check_divide_expr(span, lhs, rhs, want_ty, sym),
            BinOp::Assign => self.check_assign_expr(span, lhs, rhs, sym),
        }
    }
    fn check_add_expr(
        &mut self,
        span: Span,
        lhs: &ast::Expr,
        rhs: &ast::Expr,
        want_ty: Option<&Ty>,
        sym: &mut Symbols,
    ) -> Expr {
        self.check_arith_expr(
            span,
            lhs,
            rhs,
            false,
            want_ty,
            |a, b| ExprKind::Add(Box::new(a), Box::new(b)),
            sym,
        )
    }
    fn check_subtract_expr(
        &mut self,
        span: Span,
        lhs: &ast::Expr,
        rhs: &ast::Expr,
        want_ty: Option<&Ty>,
        sym: &mut Symbols,
    ) -> Expr {
        self.check_arith_expr(
            span,
            lhs,
            rhs,
            false,
            want_ty,
            |a, b| ExprKind::Subtract(Box::new(a), Box::new(b)),
            sym,
        )
    }
    fn check_multiply_expr(
        &mut self,
        span: Span,
        lhs: &ast::Expr,
        rhs: &ast::Expr,
        want_ty: Option<&Ty>,
        sym: &mut Symbols,
    ) -> Expr {
        self.check_arith_expr(
            span,
            lhs,
            rhs,
            false,
            want_ty,
            |a, b| ExprKind::Multiply(Box::new(a), Box::new(b)),
            sym,
        )
    }
    fn check_divide_expr(
        &mut self,
        span: Span,
        lhs: &ast::Expr,
        rhs: &ast::Expr,
        want_ty: Option<&Ty>,
        sym: &mut Symbols,
    ) -> Expr {
        self.check_arith_expr(
            span,
            lhs,
            rhs,
            false,
            want_ty,
            |a, b| ExprKind::Divide(Box::new(a), Box::new(b)),
            sym,
        )
    }
    fn check_assign_expr(
        &mut self,
        span: Span,
        lhs: &ast::Expr,
        rhs: &ast::Expr,
        sym: &mut Symbols,
    ) -> Expr {
        let r = self.check_expr(rhs, None, sym);
        let l = self.check_expr(lhs, Some(&r.ty), sym);

        let r = self.coerce(lhs.span, r, &l.ty, sym);

        if l.ty != r.ty {
            self.err(
                span,
                "value of assignment expression does not match type of variable",
            );
            return Expr::err();
        }

        if l.vkind != ValueKind::LValue(true) {
            self.err(span, "left hand of assignment expression is not assignable");
            return Expr::err();
        };

        Expr {
            vkind: ValueKind::RValue,
            ty: Ty::Unit,
            kind: ExprKind::Assign(Box::new(l), Box::new(r)),
        }
    }
    fn check_declare_var_expr(
        &mut self,
        span: Span,
        name: &str,
        mutable: bool,
        want_ty: Option<&Ty>,
        sym: &mut Symbols,
    ) -> Expr {
        let Some(want_ty) = want_ty else {
            self.err(span, "cannot infer type for variable declaration");
            return Expr::err();
        };

        let func = self.in_func.unwrap();
        let id = sym.add_var(func, name, want_ty.clone());

        sym[id].mutable = mutable;

        self.register_block_identifier(name.to_string(), Symbol::Var(id));

        Expr {
            ty: want_ty.clone(),
            vkind: ValueKind::LValue(true),
            kind: ExprKind::DeclareVar(id),
        }
    }
    fn check_name_expr(&mut self, span: Span, name: &str, sym: &mut Symbols) -> Expr {
        match self.resolve_identifier(span, name, sym) {
            Symbol::Error => Expr::err(),
            Symbol::Var(id) => {
                let ty = sym[id].ty.clone();
                let mutable = sym[id].mutable;
                Expr {
                    ty,
                    vkind: ValueKind::LValue(mutable),
                    kind: ExprKind::Var(id),
                }
            }
            Symbol::Func(fid) => {
                let ty = sym.func_ty(fid);
                Expr {
                    vkind: ValueKind::RValue,
                    ty,
                    kind: ExprKind::Func(fid),
                }
            }
        }
    }
    fn check_call_expr(
        &mut self,
        func: &ast::Expr,
        args: &[ast::Expr],
        want_ty: Option<&Ty>,
        sym: &mut Symbols,
    ) -> Expr {
        let lhs = self.check_expr(func, None, sym);

        let Ty::Func(func_ty) = &lhs.ty else {
            self.err(
                func.span,
                "left-hand side of call expression needs to be of function type",
            );
            return Expr::err();
        };

        let mut args_out = Vec::with_capacity(args.len());

        if func_ty.param_tys.len() != args.len() {
            self.err(
                func.span,
                "number of arguments does not match number of parameters",
            );
            return Expr::err();
        }

        for (param, arg) in func_ty.param_tys.iter().zip(args) {
            let arg_e = self.check_expr(arg, Some(param), sym);
            let arg_e = self.coerce(arg.span, arg_e, param, sym);
            if &arg_e.ty != param {
                self.err(arg.span, "call argument type does not match");
                args_out.push(Expr::err());
            } else {
                args_out.push(arg_e);
            }
        }

        let out = Expr {
            vkind: ValueKind::RValue,
            ty: Ty::clone(&func_ty.ret_ty),
            kind: ExprKind::Call(Box::new(lhs), args_out),
        };

        self.coerce_maybe(func.span, out, want_ty, sym)
    }
    fn check_unary_op(
        &mut self,
        op: UnOp,
        rhs: &ast::Expr,
        want_ty: Option<&Ty>,
        sym: &mut Symbols,
    ) -> Expr {
        match op {
            UnOp::AddrOf => self.check_addr_of_expr(rhs, want_ty, sym),
            UnOp::AddrOfMut => self.check_addr_of_mut_expr(rhs, want_ty, sym),
            UnOp::Dereference => self.check_deref_expr(rhs, want_ty, sym),
            UnOp::Negate => todo!(),
        }
    }
    fn check_addr_of_expr(
        &mut self,
        rhs: &ast::Expr,
        _want_ty: Option<&Ty>,
        sym: &mut Symbols,
    ) -> Expr {
        let r = self.check_expr(rhs, None, sym);

        if !matches!(r.vkind, ValueKind::LValue(_)) {
            self.err(rhs.span, "operand of & operator must be an l-value");
            return Expr::err();
        }

        let ptr_ty = Ty::Ptr(PtrTy {
            pointee: Box::new(r.ty.clone()),
            mutable: false,
        });

        Expr {
            ty: ptr_ty,
            vkind: ValueKind::RValue,
            kind: ExprKind::MakePtr(Box::new(r)),
        }
    }
    fn check_addr_of_mut_expr(
        &mut self,
        rhs: &ast::Expr,
        _want_ty: Option<&Ty>,
        sym: &mut Symbols,
    ) -> Expr {
        let r = self.check_expr(rhs, None, sym);

        if !matches!(r.vkind, ValueKind::LValue(true)) {
            self.err(rhs.span, "operand of &! operator must be a mutable l-value");
            return Expr::err();
        }

        let ptr_ty = Ty::Ptr(PtrTy {
            pointee: Box::new(r.ty.clone()),
            mutable: true,
        });

        Expr {
            ty: ptr_ty,
            vkind: ValueKind::RValue,
            kind: ExprKind::MakePtr(Box::new(r)),
        }
    }
    fn check_deref_expr(
        &mut self,
        rhs: &ast::Expr,
        _want_ty: Option<&Ty>,
        sym: &mut Symbols,
    ) -> Expr {
        let r = self.check_expr(rhs, None, sym);
        let r = self.make_rvalue(rhs.span, r, sym);

        let Ty::Ptr(ptr_ty) = &r.ty else {
            self.err(rhs.span, "operand of * operator must be of pointer type");
            return Expr::err();
        };

        let ty = Ty::clone(&ptr_ty.pointee);
        let mutable = ptr_ty.mutable;

        Expr {
            ty,
            vkind: ValueKind::LValue(mutable),
            kind: ExprKind::Deref(Box::new(r)),
        }
    }

    fn check_arith_expr(
        &mut self,
        span: Span,
        lhs: &ast::Expr,
        rhs: &ast::Expr,
        same_sign: bool,
        want_ty: Option<&Ty>,
        op: fn(Expr, Expr) -> ExprKind,
        sym: &mut Symbols,
    ) -> Expr {
        let el = self.check_expr(lhs, want_ty, sym);
        let er = self.check_expr(rhs, want_ty, sym);

        let el = self.coerce_maybe(lhs.span, el, want_ty, sym);
        let er = self.coerce_maybe(rhs.span, er, want_ty, sym);

        match (&el.ty, &er.ty) {
            (&Ty::Int(lt), &Ty::Int(rt)) => {
                let right_ty = lt.with_signed(rt.signed);
                let er = self.coerce(rhs.span, er, &Ty::Int(right_ty), sym);

                if er.ty != Ty::Int(right_ty) || (same_sign && lt.signed != right_ty.signed) {
                    self.err(
                        span,
                        &format!("arithmetic cannot be performed on types {lt:?} and {rt:?}"),
                    );
                    Expr::err()
                } else {
                    let ty = el.ty.clone();
                    let kind = op(el, er);
                    Expr {
                        ty,
                        vkind: ValueKind::RValue,
                        kind,
                    }
                }
            }
            _ => {
                self.err(
                    span,
                    &format!(
                        "arithmetic cannot be performed on types {:?} and {:?}",
                        el.ty, er.ty
                    ),
                );
                Expr::err()
            }
        }
    }

    fn make_rvalue(&mut self, span: Span, expr: Expr, sym: &mut Symbols) -> Expr {
        if expr.vkind == ValueKind::RValue {
            expr
        } else {
            if !expr.ty.is_sized(sym) {
                self.err(span, "rvalue cannot be created for unsized type");
            }
            Expr {
                ty: expr.ty.clone(),
                vkind: ValueKind::RValue,
                kind: ExprKind::MakeRValue(Box::new(expr)),
            }
        }
    }
    fn coerce(&mut self, span: Span, expr: Expr, to: &Ty, sym: &mut Symbols) -> Expr {
        let expr = self.make_rvalue(span, expr, sym);

        if &expr.ty == to {
            expr
        } else if let Ty::Int(f) = expr.ty
            && let &Ty::Int(t) = to
        {
            if f.signed && t.signed && f.rank() < t.rank() {
                Expr {
                    ty: to.clone(),
                    vkind: ValueKind::RValue,
                    kind: ExprKind::SignExtend(Box::new(expr)),
                }
            } else if !f.signed && !t.signed && f.rank() < t.rank() {
                Expr {
                    ty: to.clone(),
                    vkind: ValueKind::RValue,
                    kind: ExprKind::ZeroExtend(Box::new(expr)),
                }
            } else if !f.signed && t.signed && f.rank() < t.rank() {
                let extend = Expr {
                    ty: Ty::Int(f.with_kind(t.kind)),
                    vkind: ValueKind::RValue,
                    kind: ExprKind::ZeroExtend(Box::new(expr)),
                };
                Expr {
                    ty: to.clone(),
                    vkind: ValueKind::RValue,
                    kind: ExprKind::MakeSigned(Box::new(extend)),
                }
            } else {
                expr
            }
        } else {
            expr
        }
    }
    fn coerce_maybe(&mut self, span: Span, expr: Expr, to: Option<&Ty>, sym: &mut Symbols) -> Expr {
        if let Some(to) = to {
            self.coerce(span, expr, to, sym)
        } else {
            self.make_rvalue(span, expr, sym)
        }
    }

    fn check_ty(&mut self, t: &TyExpr, sym: &mut Symbols) -> Ty {
        match &t.kind {
            TyExprKind::Named(name) => match name.as_str() {
                "i8" => I8.into(),
                "i16" => I16.into(),
                "i32" => I32.into(),
                "i64" => I64.into(),
                "isize" => ISIZE.into(),
                "iptr" => IPTR.into(),
                "u8" => U8.into(),
                "u16" => U16.into(),
                "u32" => U32.into(),
                "u64" => U64.into(),
                "usize" => USIZE.into(),
                "uptr" => UPTR.into(),
                _ => {
                    self.err(t.span, "unknown identifier");
                    Ty::Never
                }
            },
            TyExprKind::Pointer(pointee, mutable) => {
                let pointee = self.check_ty(&pointee, sym);
                Ty::Ptr(PtrTy {
                    pointee: Box::new(pointee),
                    mutable: *mutable,
                })
            }
        }
    }

    fn enter_block_scope(&mut self) {
        self.scope.blocks.push(BlockScope::new());
    }
    fn leave_block_scope(&mut self) {
        self.scope.blocks.pop();
    }
    fn resolve_identifier(&mut self, span: Span, name: &str, _sym: &mut Symbols) -> Symbol {
        for block in self.scope.blocks.iter().rev() {
            if let Some(&symbol) = block.symbols.get(name) {
                return symbol;
            }
        }

        let Some(&symbol) = self.scope.global.get(name) else {
            self.err(span, "cannot resolve identifier");
            return Symbol::Error;
        };

        symbol
    }
    fn register_block_identifier(&mut self, name: String, symbol: Symbol) {
        let block = self.scope.blocks.last_mut().unwrap();
        block.symbols.insert(name, symbol);
    }

    fn err(&mut self, at: Span, message: impl Into<String>) {
        self.errors.push(TyErr {
            span: at,
            message: message.into(),
        })
    }
}

struct Scope {
    global: HashMap<String, Symbol>,
    blocks: Vec<BlockScope>,
}
impl Scope {
    fn new() -> Self {
        Self {
            global: HashMap::new(),
            blocks: Vec::new(),
        }
    }
}

struct BlockScope {
    symbols: HashMap<String, Symbol>,
}
impl BlockScope {
    fn new() -> Self {
        Self {
            symbols: HashMap::new(),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Symbol {
    Error,
    Var(VarID),
    Func(FuncID),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TyErr {
    pub span: Span,
    pub message: String,
}
