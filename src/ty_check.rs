use std::{collections::HashMap, rc::Rc};

use crate::{
    ast::{self, Ast, AstMember, BinaryOp, BlockExpr, TyExpr, TyExprKind},
    etree::{ETree, Expr, ExprKind, Function, VKind},
    span::Span,
    sym::{Fun, Sym, Var},
    token::Token,
    ty::{ArrayTy, IntTy, PtrTy, Ty},
};

pub struct TyCheck<'a> {
    src: &'a str,
    sym: Rc<Sym>,
    etree: ETree,
    errs: Vec<TyErr>,

    in_fun: Option<Rc<Fun>>,
    scopes: Vec<Scope>,
}
impl<'a> TyCheck<'a> {
    pub fn new(src: &'a str, sym: Rc<Sym>) -> Self {
        Self {
            src,
            sym,
            etree: ETree::new(),
            errs: Vec::new(),

            in_fun: None,
            scopes: Vec::new(),
        }
    }

    pub fn check(mut self, ast: &Ast) -> (ETree, Vec<TyErr>) {
        self.enter_scope();

        let mut funcs_to_check = Vec::new();
        for member in &ast.members {
            if let AstMember::Function(func) = member {
                let fun = self.register_function(func);
                funcs_to_check.push((func, fun));
            }
        }

        for (func, fun) in funcs_to_check {
            self.check_function(func, fun);
        }

        self.exit_scope();

        (self.etree, self.errs)
    }

    fn register_function(&mut self, func: &ast::Function) -> Rc<Fun> {
        let name = self.src[func.name.span].to_string();
        let ret_ty = func
            .ret_ty
            .as_ref()
            .map(|t| self.check_ty_expr(t))
            .unwrap_or(Ty::Unit);
        let entry = func.entry_keyword.is_some();
        let fun = self.sym.add_fun(name.clone(), ret_ty, entry);

        for param in &func.params {
            let name = self.src[param.name.span].to_string();
            let ty = self.check_ty_expr(&param.ty);
            let mutable = param.exclaim.is_some();
            let var = self.sym.add_var(name, ty, mutable, Rc::clone(&fun));
            fun.params.borrow_mut().push(var);
        }

        self.add_symbol(name, Rc::clone(&fun));

        fun
    }
    fn check_function(&mut self, func: &ast::Function, fun: Rc<Fun>) {
        self.in_fun = Some(Rc::clone(&fun));
        self.enter_scope();

        for var in fun.vars.borrow().iter() {
            self.add_symbol(var.name.clone(), Rc::clone(var));
        }

        let body = self.check_block_expr(&func.body, Some(&fun.ret_ty));
        let body = self.coerce(body, Some(&fun.ret_ty));

        if body.ty != fun.ret_ty {
            self.err(
                func.fun_keyword.span,
                format!("function return type does not match return value"),
            );
        }

        self.exit_scope();
        self.in_fun = None;

        self.etree.functions.push(Function { fun, body });
    }
    fn enter_scope(&mut self) {
        self.scopes.push(Scope::new());
    }
    fn exit_scope(&mut self) {
        self.scopes.pop();
    }
    fn find_symbol(&self, name: &str) -> Option<Symbol> {
        for scope in self.scopes.iter().rev() {
            if let Some(symbol) = scope.symbols.get(name) {
                return Some(symbol.clone());
            }
        }

        None
    }
    fn add_symbol(&mut self, name: String, symbol: impl Into<Symbol>) {
        let symbol = symbol.into();
        self.scopes.last_mut().unwrap().symbols.insert(name, symbol);
    }

    fn check_expr(&mut self, expr: &ast::Expr, want_ty: Option<&Ty>) -> Expr {
        match expr.kind {
            ast::ExprKind::Block(ref block) => self.check_block_expr(block, want_ty),
            ast::ExprKind::Parenthesized(_open, ref inner, _close) => {
                self.check_expr(inner, want_ty)
            }
            ast::ExprKind::Decimal => self.check_decimal_expr(expr.span, want_ty),
            ast::ExprKind::Binary(op, ref lhs, ref rhs) => self.check_binary_expr(expr.span, lhs, rhs, op, want_ty),
            ast::ExprKind::Assign(ref lhs, ref rhs) => self.check_assign_expr(expr.span, lhs, rhs),
            ast::ExprKind::Declaration(exclaim, name) => self.check_declaration(expr.span, exclaim, name, want_ty),
            ast::ExprKind::Name => self.check_name_expr(expr.span),
            ast::ExprKind::Call(ref lhs, ref args) => self.check_call_expr(lhs, args, want_ty),
            ast::ExprKind::Println(ref value) => self.check_println_expr(expr.span, value),
            ast::ExprKind::While(ref condition, ref body) => self.check_while_expr(condition, body),
            ast::ExprKind::AddrOf(mutable, ref rhs) => self.check_addr_of_expr(mutable, rhs),
            ast::ExprKind::Dereference(ref rhs) => self.check_deref_expr(rhs),
            ast::ExprKind::Array(ref values) => self.check_array_expr(values, want_ty),
            ast::ExprKind::ArraySplat(ref value, ref size) => self.check_array_splat_expr(value, size, want_ty),
            ast::ExprKind::Index(ref lhs, ref index) => self.check_index_expr(lhs, index, want_ty),
            _ => todo!(),
        }
    }
    fn make_rvalue(&mut self, expr: Expr) -> Expr {
        match expr.vkind {
            VKind::R => expr,
            VKind::L(_) => {
                let layout = expr.ty.layout(&self.sym);
                if !layout.has_size() {
                    todo!();
                }

                Expr {
                    ty: expr.ty.clone(),
                    vkind: VKind::R,
                    kind: ExprKind::MakeRValue(Box::new(expr)),
                }
            }
        }
    }
    fn coerce(&mut self, expr: Expr, want_ty: Option<&Ty>) -> Expr {
        let expr = self.make_rvalue(expr);
        let Some(want_ty) = want_ty else { return expr };

        if &expr.ty == want_ty {
            expr
        } else if let Ty::Int(at) = expr.ty
            && let &Ty::Int(bt) = want_ty
        {
            if at.rank() < bt.rank() && (!at.is_signed() || at.is_signed() && bt.is_signed()) {
                self.convert_int(expr, bt)
            } else {
                expr
            }
        } else {
            expr
        }
    }
    fn check_to_rvalue(&mut self, expr: &ast::Expr, want_ty: Option<&Ty>) -> Expr {
        let expr = self.check_expr(expr, want_ty);
        self.make_rvalue(expr)
    }
    fn check_and_coerce(&mut self, expr: &ast::Expr, want_ty: Option<&Ty>) -> Expr {
        let expr = self.check_expr(expr, want_ty);
        self.coerce(expr, want_ty)
    }

    fn check_binary_expr(&mut self, span: Span, lhs: &ast::Expr, rhs: &ast::Expr, op: BinaryOp, want_ty: Option<&Ty>) -> Expr {
        use BinaryOp::*;
        match op {
            Add | Subtract => self.check_arithmetic_expr(span, lhs, rhs, op, true, want_ty),
            Multiply | Divide | Modulo => self.check_arithmetic_expr(span, lhs, rhs, op, false, want_ty),
            Equal | NotEqual | Greater | Less | GreaterEqual | LessEqual => self.check_comparision_expr(lhs, rhs, op),
            LogicalAnd => self.check_logical_expr(lhs, rhs, false),
            LogicalOr => self.check_logical_expr(lhs, rhs, true),
        }
    }
    fn check_block_expr(&mut self, block: &BlockExpr, want_ty: Option<&Ty>) -> Expr {
        let mut statements = Vec::with_capacity(block.statements.len());

        self.enter_scope();

        for statement in &block.statements {
            statements.push(self.check_expr(&statement, None));
        }

        let value = match block.value.as_ref() {
            Some(value) => self.check_and_coerce(value, want_ty),
            None => Expr::unit(),
        };

        self.exit_scope();

        Expr {
            ty: value.ty.clone(),
            vkind: VKind::R,
            kind: ExprKind::Block(statements, Box::new(value)),
        }
    }
    fn check_decimal_expr(&mut self, span: Span, want_ty: Option<&Ty>) -> Expr {
        let src = &self.src[span];
        let value = i128::from_str_radix(src, 10);
        let value = match value {
            Ok(value) => value,
            Err(err) => {
                self.err(
                    span,
                    format!("could not parse decimal integer literal: {err}"),
                );

                let ty = match want_ty {
                    Some(&Ty::Int(ty)) => Ty::Int(ty),
                    _ => Ty::Int(IntTy::I32),
                };

                return Expr {
                    ty,
                    vkind: VKind::R,
                    kind: ExprKind::Error,
                };
            }
        };

        if let Some(&Ty::Int(ty)) = want_ty
            && ty.fits(value)
        {
            Expr {
                ty: Ty::Int(ty),
                vkind: VKind::R,
                kind: ExprKind::Integer(value),
            }
        } else {
            let candidates = [IntTy::I32, IntTy::I64, IntTy::U64];
            for candidate in candidates {
                if candidate.fits(value) {
                    return Expr {
                        ty: Ty::Int(candidate),
                        vkind: VKind::R,
                        kind: ExprKind::Integer(value),
                    };
                }
            }

            self.err(
                span,
                format!("integer literal does not fit into any integer type"),
            );

            Expr {
                ty: Ty::Error,
                vkind: VKind::R,
                kind: ExprKind::Integer(value),
            }
        }
    }
    fn check_arithmetic_expr(
        &mut self,
        _span: Span,
        lhs: &ast::Expr,
        rhs: &ast::Expr,
        op: BinaryOp,
        allow_cast: bool,
        want_ty: Option<&Ty>,
    ) -> Expr {
        let a = self.check_to_rvalue(lhs, want_ty);
        let b = self.check_and_coerce(rhs, Some(&a.ty));

        let at = match a.ty {
            Ty::Int(at) => at,
            _ => {
                self.err(
                    lhs.span,
                    format!("arithmetic can only be performed on integer types"),
                );
                return Expr::error();
            }
        };

        let b = if allow_cast {
            self.convert_int(b, at)
        } else {
            b
        };
        let bt = match b.ty {
            Ty::Int(bt) => bt,
            _ => {
                self.err(
                    rhs.span,
                    format!("arithmetic can only be performed on integer types"),
                );
                return Expr {
                    ty: Ty::Int(at),
                    vkind: VKind::R,
                    kind: ExprKind::Error,
                };
            }
        };

        if at != bt {
            todo!()
        }

        let kind = match op {
            BinaryOp::Add => ExprKind::Add,
            BinaryOp::Subtract => ExprKind::Subtract,
            BinaryOp::Multiply => ExprKind::Multiply,
            BinaryOp::Divide => ExprKind::Divide,
            BinaryOp::Modulo => ExprKind::Modulo,
            _ => unreachable!(),
        };
        let kind = kind(Box::new(a), Box::new(b));
        Expr {
            ty: Ty::Int(at),
            vkind: VKind::R,
            kind,
        }
    }
    fn check_declaration(&mut self, span: Span, mutable: bool, name: Token, want_ty: Option<&Ty>) -> Expr {
        let name = self.src[name.span].to_string();
        let Some(ty) = want_ty else {
            self.err(
                span,
                format!("no type could be inferred for variable declaration"),
            );

            return Expr {
                ty: Ty::Error,
                vkind: VKind::L(true),
                kind: ExprKind::Error,
            };
        };

        let layout = ty.layout(&self.sym);
        if !layout.has_size() {
            todo!();
        }

        let fun = self.in_fun.as_ref().unwrap();
        let var = self
            .sym
            .add_var(name.clone(), ty.clone(), mutable, Rc::clone(fun));

        self.add_symbol(name, Rc::clone(&var));

        Expr {
            ty: ty.clone(),
            vkind: VKind::L(true),
            kind: ExprKind::Variable(var),
        }
    }
    fn check_assign_expr(&mut self, _span: Span, lhs: &ast::Expr, rhs: &ast::Expr) -> Expr {
        let b = self.check_to_rvalue(rhs, None);
        let a = self.check_expr(lhs, Some(&b.ty));

        if a.vkind != VKind::L(true) {
            todo!()
        }

        let b = self.coerce(b, Some(&a.ty));

        if a.ty != b.ty {
            todo!()
        }

        Expr {
            ty: Ty::Unit,
            vkind: VKind::R,
            kind: ExprKind::Assign(Box::new(a), Box::new(b)),
        }
    }
    fn check_name_expr(&mut self, span: Span) -> Expr {
        let name = &self.src[span];
        if name == "true" {
            return Expr {
                ty: Ty::Bool,
                vkind: VKind::R,
                kind: ExprKind::Bool(true),
            };
        }
        else if name == "false" {
            return Expr {
                ty: Ty::Bool,
                vkind: VKind::R,
                kind: ExprKind::Bool(false),
            };
        }


        let Some(symbol) = self.find_symbol(name) else {
            self.err(span, "could not resolve name".to_string());

            return Expr {
                ty: Ty::Error,
                vkind: VKind::R,
                kind: ExprKind::Error,
            };
        };

        match symbol {
            Symbol::Variable(var) => {
                let mutable = var.mutable;
                let ty = var.ty.clone();
                Expr {
                    ty,
                    vkind: VKind::L(mutable),
                    kind: ExprKind::Variable(var),
                }
            }
            Symbol::Function(fun) => {
                let fun_ty = fun.fun_ty();
                Expr {
                    ty: Ty::Fun(Rc::new(fun_ty)),
                    vkind: VKind::R,
                    kind: ExprKind::Function(fun),
                }
            }
        }
    }
    fn check_call_expr(
        &mut self,
        lhs: &ast::Expr,
        args: &[ast::Expr],
        want_ty: Option<&Ty>,
    ) -> Expr {
        let func = self.check_to_rvalue(lhs, None);
        let Ty::Fun(fun_ty) = &func.ty else { todo!() };

        if fun_ty.params.len() != args.len() {
            self.err(
                lhs.span,
                format!(
                    "function call has {} arguments, but only {} parameters are needed",
                    args.len(),
                    fun_ty.params.len()
                ),
            )
        }

        let mut new_args = Vec::with_capacity(args.len());
        for (arg, param) in args.iter().zip(&fun_ty.params) {
            let new_arg = self.check_and_coerce(arg, Some(param));
            if &new_arg.ty != param {
                todo!()
            }

            new_args.push(new_arg);
        }

        let call = Expr {
            ty: fun_ty.ret.clone(),
            vkind: VKind::R,
            kind: ExprKind::Call(Box::new(func), new_args),
        };

        self.coerce(call, want_ty)
    }
    fn check_println_expr(&mut self, _span: Span, value: &ast::Expr) -> Expr {
        let rhs = self.check_to_rvalue(value, None);

        match rhs.ty {
            Ty::Int(_) => {
                Expr {
                    ty: Ty::Unit,
                    vkind: VKind::R,
                    kind: ExprKind::Println(Box::new(rhs)),
                }   
            }
            Ty::Bool => Expr { ty: Ty::Unit, vkind: VKind::R, kind: ExprKind::Println(Box::new(rhs)) },
            _ => todo!(),
        }
    }
    fn check_comparision_expr(&mut self, lhs: &ast::Expr, rhs: &ast::Expr, op: BinaryOp) -> Expr {
        let l = self.check_to_rvalue(lhs, None);
        let r = self.check_and_coerce(rhs, Some(&l.ty));
        let l = if l.ty != r.ty { self.coerce(l, Some(&r.ty)) } else { l };

        if l.ty != r.ty {
            todo!()
        }

        let kind = match op {
            BinaryOp::Equal => ExprKind::Equal,
            BinaryOp::NotEqual => ExprKind::NotEqual,
            BinaryOp::Greater => ExprKind::Greater,
            BinaryOp::Less => ExprKind::Less,
            BinaryOp::GreaterEqual => ExprKind::GreaterEqual,
            BinaryOp::LessEqual => ExprKind::LessEqual,
            _ => unreachable!(),
        };

        match (&l.ty, &r.ty) {
            (Ty::Int(_lt), Ty::Int(_rt)) => {
                Expr {
                    ty: Ty::Bool,
                    vkind: VKind::R,
                    kind: kind(Box::new(l), Box::new(r)),
                }
            }
            (Ty::Bool, Ty::Bool) => {
                if op != BinaryOp::Equal && op != BinaryOp::NotEqual {
                    todo!();
                }

                Expr {
                    ty: Ty::Bool,
                    vkind: VKind::R,
                    kind: kind(Box::new(l), Box::new(r)),
                }
            }
            _ => todo!(),
        }
    }
    fn check_logical_expr(&mut self, lhs: &ast::Expr, rhs: &ast::Expr, or: bool) -> Expr {
        let a = self.check_and_coerce(lhs, Some(&Ty::Bool));
        let b = self.check_and_coerce(rhs, Some(&Ty::Bool));

        if a.ty != Ty::Bool {
            todo!();
        }
        if b.ty != Ty::Bool {
            todo!();
        }

        let kind = if or { ExprKind::LogicalOr } else { ExprKind::LogicalAnd };
        Expr {
            ty: Ty::Bool,
            vkind: VKind::R,
            kind: kind(Box::new(a), Box::new(b)),
        }
    }
    fn check_while_expr(&mut self, condition: &ast::Expr, body: &ast::Expr) -> Expr {
        let c = self.check_and_coerce(condition, Some(&Ty::Bool));
        let b = self.check_to_rvalue(body, None);

        if c.ty != Ty::Bool { todo!(); }
        if b.ty != Ty::Unit { todo!(); }


        Expr {
            ty: Ty::Unit,
            vkind: VKind::R,
            kind: ExprKind::While(Box::new(c), Box::new(b)),
        }
    }
    fn check_addr_of_expr(&mut self, mutable: bool, rhs: &ast::Expr) -> Expr {
        let b = self.check_expr(rhs, None);

        let VKind::L(is_mutable) = b.vkind else { todo!(); };
        if mutable && !is_mutable {
            todo!();
        }

        let ty = Ty::Ptr(Rc::new(PtrTy::new(b.ty.clone(), mutable)));

        Expr {
            ty,
            vkind: VKind::R,
            kind: ExprKind::AddrOf(Box::new(b)),
        }
    }
    fn check_deref_expr(&mut self, rhs: &ast::Expr) -> Expr {
        let rhs = self.check_to_rvalue(rhs, None);
        let Ty::Ptr(ty) = &rhs.ty else { todo!(); };

        let mutable = ty.mutable;
        let pointee = ty.pointee.clone();

        Expr {
            ty: pointee,
            vkind: VKind::L(mutable),
            kind: ExprKind::Deref(Box::new(rhs)),
        }
    }
    fn check_array_expr(&mut self, values: &[ast::Expr], want_ty: Option<&Ty>) -> Expr {
        let want_element_ty = match want_ty {
            Some(Ty::Array(arr_ty)) => Some(&arr_ty.element),
            _ => None,
        };

        let amount = values.len() as u64;
        if amount == 0 {
            todo!();
        }


        let (first, rest) = values.split_first().unwrap();
        let first = self.check_and_coerce(first, want_element_ty);
        let first_ty = first.ty.clone();

        let mut values = vec!(first);
        for expr in rest {
            let value = self.check_and_coerce(expr, Some(&first_ty));
            if value.ty != first_ty { todo!(); }
            values.push(value);
        }


        let ty = Ty::Array(Rc::new(ArrayTy::new(first_ty, amount)));

        Expr {
            ty,
            vkind: VKind::R,
            kind: ExprKind::Array(values),
        }
    }
    fn check_array_splat_expr(&mut self, value: &ast::Expr, size: &ast::Expr, want_ty: Option<&Ty>) -> Expr {
        let size = self.check_array_size(size);
        let want_element_ty = match want_ty {
            Some(Ty::Array(arr_ty)) => Some(&arr_ty.element),
            _ => None,
        };

        let value = self.check_and_coerce(value, want_element_ty);
        let ty = Ty::Array(Rc::new(ArrayTy::new(value.ty.clone(), size)));

        Expr {
            ty,
            vkind: VKind::R,
            kind: ExprKind::ArraySplat(size, Box::new(value)),
        }
    }
    fn check_index_expr(&mut self, lhs: &ast::Expr, index: &ast::Expr, _want_ty: Option<&Ty>) -> Expr {
        let a = self.check_expr(lhs, None);
        let i = self.check_to_rvalue(index, None);

        let Ty::Array(arr_ty) = &a.ty else { todo!(); };
        let Ty::Int(_it) = i.ty else { todo!() };

        match a.vkind {
            VKind::R => {
                Expr {
                    ty: arr_ty.element.clone(),
                    vkind: VKind::R,
                    kind: ExprKind::Index(Box::new(a), Box::new(i)),
                }
            }
            VKind::L(mutable) => {
                Expr {
                    ty: arr_ty.element.clone(),
                    vkind: VKind::L(mutable),
                    kind: ExprKind::Index(Box::new(a), Box::new(i))
                }
            }
        }
    } 

    fn convert_int(&mut self, expr: Expr, to_ty: IntTy) -> Expr {
        let Ty::Int(at) = expr.ty else { panic!() };
        assert_eq!(expr.vkind, VKind::R);

        let bt = to_ty;

        if at == bt {
            return expr;
        }

        let a_size = at.layout(&self.sym).size().bytes();
        let b_size = bt.layout(&self.sym).size().bytes();
        let a_sign = at.is_signed();
        let b_sign = bt.is_signed();

        let expr = if a_size < b_size {
            Expr {
                ty: Ty::Int(bt.with_signed(a_sign)),
                vkind: VKind::R,
                kind: ExprKind::Extend(Box::new(expr)),
            }
        } else if a_size > b_size {
            Expr {
                ty: Ty::Int(bt.with_signed(a_sign)),
                vkind: VKind::R,
                kind: ExprKind::Truncate(Box::new(expr)),
            }
        } else {
            expr
        };

        if a_sign != b_sign {
            Expr {
                ty: Ty::Int(bt),
                vkind: VKind::R,
                kind: ExprKind::ChangeSigned(Box::new(expr)),
            }
        } else {
            expr
        }
    }

    fn check_ty_expr(&mut self, ty_expr: &TyExpr) -> Ty {
        match ty_expr.kind {
            TyExprKind::Named => {
                let name = &self.src[ty_expr.span];
                match name {
                    "u8" => Ty::Int(IntTy::U8),
                    "u16" => Ty::Int(IntTy::U16),
                    "u32" => Ty::Int(IntTy::U32),
                    "u64" => Ty::Int(IntTy::U64),
                    "i8" => Ty::Int(IntTy::I8),
                    "i16" => Ty::Int(IntTy::I16),
                    "i32" => Ty::Int(IntTy::I32),
                    "i64" => Ty::Int(IntTy::I64),
                    "usize" => Ty::Int(IntTy::USIZE),
                    "uptr" => Ty::Int(IntTy::UPTR),
                    "isize" => Ty::Int(IntTy::ISIZE),
                    "iptr" => Ty::Int(IntTy::IPTR),
                    _ => {
                        self.err(ty_expr.span, format!("{name} is not a valid type name"));
                        Ty::Error
                    }
                }
            }
            TyExprKind::Ptr(mutable, ref pointee) => {
                let pointee = self.check_ty_expr(pointee);
                Ty::Ptr(Rc::new(PtrTy::new(pointee, mutable)))
            }
            TyExprKind::Array(ref size, ref element) => {
                let element = self.check_ty_expr(element);
                if !element.layout(&self.sym).has_size() {
                    todo!();
                }

                let size = self.check_array_size(size);
                Ty::Array(Rc::new(ArrayTy::new(element, size)))
            }
        }
    }
    fn check_array_size(&mut self, size: &ast::Expr) -> u64 {
        let size = self.check_expr(size, Some(&Ty::Int(IntTy::U64)));

        match size.kind {
            ExprKind::Integer(value) => {
                if value < 0 || value > u64::MAX as i128 { todo!(); }
                value as u64
            }
            _ => todo!(),
        }
    }

    fn err(&mut self, span: Span, message: String) {
        self.errs.push(TyErr { span, message });
    }
}

#[derive(Clone, Debug)]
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
    Variable(Rc<Var>),
    Function(Rc<Fun>),
}
impl From<Rc<Var>> for Symbol {
    fn from(value: Rc<Var>) -> Self {
        Self::Variable(value)
    }
}
impl From<Rc<Fun>> for Symbol {
    fn from(value: Rc<Fun>) -> Self {
        Self::Function(value)
    }
}

pub struct TyErr {
    pub span: Span,
    pub message: String,
}
