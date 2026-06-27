use std::{backtrace::Backtrace, collections::HashMap, rc::Rc};

use crate::frontend::{
    ast::{
        self, ArrSplatExpr, ArrTyExpr, Ast, BinaryExpr, BinaryExprKind, BlockExpr, CallExpr, CastExpr, DeclExpr, FileMember, ForExpr, IfExpr, IndexExpr, IntEncoding, IntSuffix, MemberExpr, PrefixExpr, PrefixExprKind, PrintExpr, PtrTyExpr, RangeExpr, SliceExpr, TyExpr, WhileExpr
    }, expr_tree::{Expr, ExprKind, ExprTree, Fun, Range, RangeKind, VKind}, span::Span, sym::{Function, Module, Sym, Var}, token::Token, ty::{IntTy, Ty}
};

pub struct TyCheck {
    sym: Rc<Sym>,
    errs: Vec<TyErr>,
    module: Rc<Module>,
    src: String,

    scopes: Vec<Scope>,
    in_fun: Option<Rc<Function>>,
}
impl TyCheck {
    pub fn check_tys(module: &Rc<Module>, sym: &Rc<Sym>) -> (ExprTree, Vec<TyErr>) {
        let src = module.src.as_ref().unwrap();
        let ast = src.ast.clone();
        let src = src.src.clone();

        let mut ty_check = TyCheck {
            sym: Rc::clone(sym),
            errs: Vec::new(),
            module: Rc::clone(module),
            src,
            scopes: Vec::new(),
            in_fun: None,
        };
        let expr_tree = ty_check.check_ast(&ast);
        (expr_tree, ty_check.errs)
    }
    fn check_ast(&mut self, ast: &Ast) -> ExprTree {
        self.enter_scope();
        let funs = self.register_symbols(&ast.members);

        let mut functions = Vec::with_capacity(funs.len());
        for (fun, id) in funs {
            functions.push(self.check_fun(fun, id));
        }

        self.leave_scope();
        ExprTree { functions }
    }

    fn register_symbols<'a>(
        &mut self,
        members: &'a [FileMember],
    ) -> Vec<(&'a ast::Function, Rc<Function>)> {
        let mut funs = Vec::with_capacity(members.len());

        for member in members {
            match member {
                FileMember::Function(function) => {
                    funs.push((function, self.register_fun(function)))
                }
            }
        }

        funs
    }
    fn register_fun(&mut self, fun: &ast::Function) -> Rc<Function> {
        let ret_ty = fun
            .ret_ty
            .as_ref()
            .map(|t| self.check_ty_expr(t))
            .unwrap_or(Ty::Unit);
        let name = self.src[fun.name.span].to_string();
        let fid = self.sym.add_function(&self.module, name.clone(), ret_ty);

        for param in &fun.params {
            let name = self.src[param.name.span].to_string();
            let ty = self.check_ty_expr(&param.ty);
            let vid = self.sym.add_var(&fid, name, ty, false);
            vid.make_param();
        }

        if fun.entry_keyword.is_some() {
            fid.set_is_entry();
        }

        self.register_fun_sym(name, &fid);

        fid
    }
    fn check_fun(
        &mut self,
        fun: &ast::Function,
        id: Rc<Function>,
    ) -> Fun {
        self.in_fun = Some(Rc::clone(&id));
        self.enter_scope();

        self.register_params();

        let ret_ty = id.ret_ty.clone();
        let body = self.check_block_expr(&fun.body, Some(&ret_ty));
        if body.ty != ret_ty {
            todo!();
        }

        self.leave_scope();
        self.in_fun = None;

        Fun { fun: id, body }
    }
    fn register_params(&mut self) {
        let fid = self.curr_fun();
        for param in fid.params().iter() {
            let name = param.name.clone();
            self.register_var_sym(name, param);
        }
    }

    fn check_and_coerce(
        &mut self,
        expr: &ast::Expr,
        wants_ty: Option<&Ty>,
    ) -> Expr {
        let expr = self.check_to_rvalue(expr, wants_ty);
        self.coerce(expr, wants_ty)
    }
    fn can_coerce(&self, from: &Ty, to: &Ty) -> bool {
        match (from, to) {
            (Ty::Never, _) => true,
            (Ty::Int(IntTy::Basic(a)), Ty::Int(IntTy::Basic(b))) => {
                let ra = a.kind.rank();
                let rb = b.kind.rank();
                let sa = a.signed;
                let sb = b.signed;
                (sa == sb || !sa) && ra < rb
            }
            _ => false,
        }
    }
    fn coerce(&self, expr: Expr, wants_ty: Option<&Ty>) -> Expr {
        let Some(wants) = wants_ty else { return expr };
        let wants = wants;

        if &expr.ty == wants {
            expr
        } else if self.can_coerce(&expr.ty, wants) {
            Expr {
                ty: wants.clone(),
                vkind: VKind::R,
                kind: ExprKind::Cast(Box::new(expr)),
            }
        } else {
            expr
        }
    }
    fn make_rvalue(&self, expr: Expr) -> Expr {
        if expr.vkind == VKind::R {
            expr
        } else {
            Expr {
                ty: expr.ty.clone(),
                vkind: VKind::R,
                kind: ExprKind::MakeRValue(Box::new(expr)),
            }
        }
    }
    fn check_to_rvalue(
        &mut self,
        expr: &ast::Expr,
        wants_ty: Option<&Ty>,
    ) -> Expr {
        let expr = self.check_expr(expr, wants_ty);
        self.make_rvalue(expr)
    }
    fn check_expr(
        &mut self,
        expr: &ast::Expr,
        wants_ty: Option<&Ty>,
    ) -> Expr {
        match expr {
            &ast::Expr::Bool(token) => self.check_bool_expr(token),
            &ast::Expr::Integer(token, encoding, suffix) => {
                self.check_integer_expr(token, encoding, suffix, wants_ty)
            }
            &ast::Expr::Identifier(token) => self.check_identifier_expr(token, wants_ty),
            &ast::Expr::AtIdentifier(_token) => todo!(),
            &ast::Expr::String(token) => self.check_string_expr(token),
            ast::Expr::Block(block_expr) => self.check_block_expr(block_expr, wants_ty),
            ast::Expr::Member(member_expr) => self.check_member_expr(member_expr),
            ast::Expr::Binary(binary_expr) => {
                self.check_binary_expr(binary_expr, wants_ty)
            }
            ast::Expr::Index(index_expr) => self.check_index_expr(index_expr),
            ast::Expr::Slice(slice_expr) => self.check_slice_expr(slice_expr),
            ast::Expr::Call(call_expr) => self.check_call_expr(call_expr, wants_ty),
            ast::Expr::Prefix(prefix_expr) => {
                self.check_prefix_expr(prefix_expr, wants_ty)
            }
            ast::Expr::Decl(decl_expr) => self.check_decl_expr(decl_expr, wants_ty),
            ast::Expr::Cast(cast_expr) => self.check_cast_expr(cast_expr, wants_ty),
            ast::Expr::Paren(_paren_expr) => todo!(),
            ast::Expr::If(if_expr) => self.check_if_expr(if_expr, wants_ty),
            ast::Expr::While(while_expr) => self.check_while_expr(while_expr),
            ast::Expr::For(for_expr) => self.check_for_expr(for_expr),
            ast::Expr::Print(print_expr) => self.check_print_expr(print_expr),
            ast::Expr::Array(_arr_expr) => todo!(),
            ast::Expr::ArraySplat(arr_splat_expr) => {
                self.check_array_splat_expr(arr_splat_expr, wants_ty)
            }
        }
    }
    fn check_bool_expr(&mut self, token: Token) -> Expr {
        let src = &self.src[token.span];
        let value = src == "true";
        Expr {
            ty: Ty::Bool,
            vkind: VKind::R,
            kind: ExprKind::Bool(value),
        }
    }
    fn check_integer_expr(
        &mut self,
        token: Token,
        encoding: IntEncoding,
        suffix: Option<IntSuffix>,
        wants_ty: Option<&Ty>,
    ) -> Expr {
        let src = &self.src[token.span];
        let (skip, radix) = match encoding {
            IntEncoding::Decimal => (0, 10),
            IntEncoding::Binary => (2, 2),
            IntEncoding::Hex => (2, 16),
        };
        let src = &src[skip..];

        let Ok(value) = i128::from_str_radix(src, radix) else {
            todo!()
        };
        let wants = wants_ty.filter(|t| t.is_int()).map(|t| t.as_int());

        let ty = if let Some(suffix) = suffix {
            match suffix {
                IntSuffix::U8 => IntTy::U8,
                IntSuffix::I8 => IntTy::I8,
                IntSuffix::U16 => IntTy::U16,
                IntSuffix::I16 => IntTy::I16,
                IntSuffix::U32 => IntTy::U32,
                IntSuffix::I32 => IntTy::I32,
                IntSuffix::U64 => IntTy::U64,
                IntSuffix::I64 => IntTy::I64,
                IntSuffix::USize => IntTy::USIZE,
                IntSuffix::ISize => IntTy::ISIZE,
                IntSuffix::UPtr => IntTy::UPTR,
                IntSuffix::IPtr => IntTy::IPTR,
            }
        } else if let Some(wants) = wants
            && wants.fits(value)
        {
            wants
        } else if IntTy::I32.fits(value) {
            IntTy::I32
        } else if IntTy::I64.fits(value) {
            IntTy::I64
        } else if IntTy::U64.fits(value) {
            IntTy::U64
        } else {
            todo!()
        };

        Expr {
            ty: ty.into(),
            vkind: VKind::R,
            kind: ExprKind::Int(value),
        }
    }
    fn check_identifier_expr(
        &mut self,
        token: Token,
        wants_ty: Option<&Ty>,
    ) -> Expr {
        let src = &self.src[token.span].to_string();

        match self.resolve_symbol(src) {
            None => Expr::err(wants_ty.cloned().unwrap_or(Ty::Error), ExprKind::Error),
            Some(symbol) => self.make_symbol_expr(symbol),
        }
    }
    fn check_string_expr(&mut self, token: Token) -> Expr {
        let src = &self.src[token.span];
        
        let src = &src[1..];
        let len = src.len();
        let src = &src[..len-1];
        

        let sli = Ty::sli(IntTy::U8);
        let ty = Ty::ptr(sli, false);

        
        Expr {
            ty,
            vkind: VKind::R,
            kind: ExprKind::String(src.to_string()),
        }
    }
    fn check_block_expr(
        &mut self,
        block: &BlockExpr,
        wants_ty: Option<&Ty>,
    ) -> Expr {
        self.enter_scope();

        let mut statements = Vec::with_capacity(block.statements.len());
        for statement in &block.statements {
            statements.push(self.check_expr(&statement.expr, None));
        }

        let value = match block.value.as_ref() {
            Some(value) => self.check_and_coerce(value, wants_ty),
            None => Expr::unit(),
        };

        self.leave_scope();

        Expr {
            ty: value.ty.clone(),
            vkind: VKind::R,
            kind: ExprKind::Block(statements, Box::new(value)),
        }
    }
    fn check_member_expr(&mut self, expr: &MemberExpr) -> Expr {
        if let Some(symbol) = self.resolve_member_symbol(expr) {
            self.make_symbol_expr(symbol)
        }
        else {
            todo!()
        }
    }
    fn resolve_member_symbol(&self, expr: &MemberExpr) -> Option<Symbol> {
        let ast::Expr::Identifier(token) = *expr.lhs else { return None };
        let name = &self.src[token.span];
        
        let mut module = None;
        let modules = self.module.imports();
        for (import, mname) in modules.iter() {
            if mname == name {
                module = Some(import);
                break;
            }
        }
        let Some(module) = module else { return None };
        let module = module.upgrade().unwrap();
        let name = &self.src[expr.name.span];
        for fid in module.functions().iter() {
            if fid.name == name {
                return Some(Symbol::Fun(Rc::clone(fid)));
            }
        }

        None
    }
    fn make_symbol_expr(&self, symbol: Symbol) -> Expr {
        match symbol {
            Symbol::Fun(fid) => {
                let fun_ty = fid.fun_ty().into();
                Expr {
                    ty: fun_ty,
                    vkind: VKind::R,
                    kind: ExprKind::Fun(fid),
                }
            }
            Symbol::Var(vid) => {
                let ty = vid.ty.clone();
                let mutable = vid.mutable;
                let vkind = if mutable {
                    VKind::MUTABLE
                } else {
                    VKind::IMMUTABLE
                };
                Expr {
                    ty,
                    vkind,
                    kind: ExprKind::Var(vid),
                }
            }
        }
    }
    fn check_binary_expr(
        &mut self,
        expr: &BinaryExpr,
        wants_ty: Option<&Ty>,
    ) -> Expr {
        match expr.kind {
            BinaryExprKind::Add => self.check_arithmetic_expr(expr, wants_ty),
            BinaryExprKind::Sub => self.check_arithmetic_expr(expr, wants_ty),
            BinaryExprKind::Mul => self.check_arithmetic_expr(expr, wants_ty),
            BinaryExprKind::Div => self.check_division_expr(expr, wants_ty),
            BinaryExprKind::Mod => self.check_division_expr(expr, wants_ty),
            BinaryExprKind::Shl => self.check_arithmetic_expr(expr, wants_ty),
            BinaryExprKind::Shr => self.check_arithmetic_expr(expr, wants_ty),
            BinaryExprKind::ShlTrunc => self.check_arithmetic_expr(expr, wants_ty),
            BinaryExprKind::ShrTrunc => self.check_arithmetic_expr(expr, wants_ty),
            BinaryExprKind::Assign => self.check_assign_expr(expr),
            BinaryExprKind::AssignAdd => self.check_assign_arithmetic_expr(expr),
            BinaryExprKind::AssignSub => self.check_assign_arithmetic_expr(expr),
            BinaryExprKind::AssignMul => self.check_assign_arithmetic_expr(expr),
            BinaryExprKind::AssignDiv => self.check_assign_div_expr(expr),
            BinaryExprKind::AssignMod => self.check_assign_div_expr(expr),
            BinaryExprKind::AssignAnd => self.check_bitwise_assign_expr(expr),
            BinaryExprKind::AssignOr => self.check_bitwise_assign_expr(expr),
            BinaryExprKind::AssignXor => self.check_bitwise_assign_expr(expr),
            BinaryExprKind::And => self.check_logical_expr(expr),
            BinaryExprKind::Or => self.check_logical_expr(expr),
            BinaryExprKind::BitAnd => self.check_bitwise_expr(expr, wants_ty),
            BinaryExprKind::BitOr => self.check_bitwise_expr(expr, wants_ty),
            BinaryExprKind::BitXor => self.check_bitwise_expr(expr, wants_ty),
            BinaryExprKind::Equal => self.check_equal_expr(expr),
            BinaryExprKind::NotEqual => self.check_equal_expr(expr),
            BinaryExprKind::Less => self.check_compare_expr(expr),
            BinaryExprKind::LessEqual => self.check_compare_expr(expr),
            BinaryExprKind::Greater => self.check_compare_expr(expr),
            BinaryExprKind::GreaterEqual => self.check_compare_expr(expr),
        }
    }
    fn check_arithmetic_expr(
        &mut self,
        expr: &BinaryExpr,
        wants_ty: Option<&Ty>,
    ) -> Expr {
        let a = self.check_to_rvalue(&expr.lhs, wants_ty);
        let b = self.check_and_coerce(&expr.rhs, Some(&a.ty));

        self.verify_int_ty(expr.lhs.span(), &a.ty);
        self.verify_int_ty(expr.rhs.span(), &b.ty);

        Expr {
            ty: a.ty.clone(),
            vkind: VKind::R,
            kind: ExprKind::Binary(Box::new(a), Box::new(b), expr.kind),
        }
    }
    fn check_division_expr(
        &mut self,
        expr: &BinaryExpr,
        wants_ty: Option<&Ty>,
    ) -> Expr {
        let a = self.check_to_rvalue(&expr.lhs, wants_ty);
        let b = self.check_and_coerce(&expr.rhs, Some(&a.ty));

        self.verify_int_ty(expr.lhs.span(), &a.ty);
        self.verify_int_ty(expr.rhs.span(), &b.ty);
        self.verify_same_ty(expr.operator.span, &a.ty, &b.ty);

        Expr {
            ty: a.ty.clone(),
            vkind: VKind::R,
            kind: ExprKind::Binary(Box::new(a), Box::new(b), expr.kind),
        }
    }
    fn check_assign_expr(&mut self, expr: &BinaryExpr) -> Expr {
        let (a, b) = if let ast::Expr::Decl(decl) = &*expr.lhs
            && decl.ty.is_none()
        {
            let b = self.check_to_rvalue(&expr.rhs, None);
            let a = self.check_expr(&expr.lhs, Some(&b.ty));
            (a, b)
        } else {
            let a = self.check_expr(&expr.lhs, None);
            let b = self.check_and_coerce(&expr.rhs, Some(&a.ty));
            (a, b)
        };

        self.verify_same_ty(expr.operator.span, &a.ty, &b.ty);
        self.verify_assignable(a.vkind);

        Expr {
            ty: Ty::Unit,
            vkind: VKind::R,
            kind: ExprKind::Binary(Box::new(a), Box::new(b), BinaryExprKind::Assign),
        }
    }
    fn check_compare_expr(&mut self, expr: &BinaryExpr) -> Expr {
        let a = self.check_to_rvalue(&expr.lhs, None);
        let b = self.check_and_coerce(&expr.rhs, Some(&a.ty));

        self.verify_int_ty(expr.lhs.span(), &a.ty);
        self.verify_int_ty(expr.rhs.span(), &b.ty);

        Expr {
            ty: Ty::Bool,
            vkind: VKind::R,
            kind: ExprKind::Binary(Box::new(a), Box::new(b), expr.kind),
        }
    }
    fn check_assign_arithmetic_expr(
        &mut self,
        expr: &BinaryExpr
    ) -> Expr {
        let a = self.check_expr(&expr.lhs, None);
        let b = self.check_and_coerce(&expr.rhs, Some(&a.ty));

        self.verify_int_ty(expr.lhs.span(), &a.ty);
        self.verify_int_ty(expr.rhs.span(), &b.ty);
        self.verify_assignable(a.vkind);

        Expr {
            ty: Ty::Bool,
            vkind: VKind::R,
            kind: ExprKind::Binary(Box::new(a), Box::new(b), expr.kind),
        }
    }
    fn check_assign_div_expr(&mut self, expr: &BinaryExpr) -> Expr {
        let a = self.check_expr(&expr.lhs, None);
        let b = self.check_and_coerce(&expr.rhs, Some(&a.ty));

        self.verify_int_ty(expr.lhs.span(), &a.ty);
        self.verify_int_ty(expr.rhs.span(), &b.ty);
        self.verify_assignable(a.vkind);
        self.verify_same_ty(expr.operator.span, &a.ty, &b.ty);

        Expr {
            ty: Ty::Bool,
            vkind: VKind::R,
            kind: ExprKind::Binary(Box::new(a), Box::new(b), expr.kind),
        }
    }
    fn check_bitwise_expr(
        &mut self,
        expr: &BinaryExpr,
        wants_ty: Option<&Ty>
    ) -> Expr {
        let a = self.check_to_rvalue(&expr.lhs, wants_ty);
        let b = self.check_and_coerce(&expr.rhs, Some(&a.ty));

        self.verify_bitwise_op(&a.ty, &b.ty);

        Expr {
            ty: a.ty.clone(),
            vkind: VKind::R,
            kind: ExprKind::Binary(Box::new(a), Box::new(b), expr.kind),
        }
    }
    fn check_bitwise_assign_expr(
        &mut self,
        expr: &BinaryExpr
    ) -> Expr {
        let a = self.check_expr(&expr.lhs, None, );
        let b = self.check_and_coerce(&expr.rhs, Some(&a.ty), );

        self.verify_bitwise_op(&a.ty, &b.ty);
        self.verify_assignable(a.vkind);

        Expr {
            ty: Ty::Unit,
            vkind: VKind::R,
            kind: ExprKind::Binary(Box::new(a), Box::new(b), expr.kind),
        }
    }
    fn verify_bitwise_op(&mut self, at: &Ty, bt: &Ty) -> bool {
        match (at, bt) {
            (Ty::Never, _) | (_, Ty::Never) => true,
            (Ty::Bool, Ty::Bool) => true,
            (Ty::Int(at), Ty::Int(bt)) if at == bt => true,
            (Ty::Int(IntTy::Basic(at)), Ty::Int(IntTy::Basic(bt))) => at.kind == bt.kind,
            (Ty::Int(IntTy::Special(at)), Ty::Int(IntTy::Special(bt))) => at.kind == bt.kind,
            _ => todo!(),
        }
    }
    fn check_logical_expr(&mut self, expr: &BinaryExpr) -> Expr {
        let a = self.check_to_rvalue(&expr.lhs, None, );
        let b = self.check_and_coerce(&expr.rhs, Some(&a.ty), );

        self.verify_ty(expr.lhs.span(), &a.ty, &Ty::Bool, );
        self.verify_ty(expr.rhs.span(), &b.ty, &Ty::Bool, );

        Expr {
            ty: Ty::Bool,
            vkind: VKind::R,
            kind: ExprKind::Binary(Box::new(a), Box::new(b), expr.kind),
        }
    }
    fn check_equal_expr(&mut self, expr: &BinaryExpr) -> Expr {
        let a = self.check_to_rvalue(&expr.lhs, None, );
        let b = self.check_and_coerce(&expr.rhs, Some(&a.ty), );

        match (&a.ty, &b.ty) {
            (Ty::Never, _) | (_, Ty::Never) => (),
            (Ty::Bool, Ty::Bool) => (),
            (Ty::Int(_), Ty::Int(_)) => (),
            _ => todo!(),
        };

        Expr {
            ty: Ty::Bool,
            vkind: VKind::R,
            kind: ExprKind::Binary(Box::new(a), Box::new(b), expr.kind),
        }
    }

    fn check_index_expr(&mut self, expr: &IndexExpr) -> Expr {
        let index = self.check_and_coerce(&expr.index, Some(&Ty::Int(IntTy::USIZE)), );
        self.verify_int_ty(expr.index.span(), &index.ty);

        let mut lhs = self.check_expr(&expr.lhs, None, );
        loop {
            match &lhs.ty {
                Ty::Ptr(_) => lhs = self.make_deref(lhs, ),
                Ty::Arr(_) | Ty::Sli(_) => break,
                _ => todo!(),
            }
        }

        let vkind = lhs.vkind;
        let ty = match &lhs.ty {
            Ty::Arr(arr) => arr.element.clone(),
            Ty::Sli(sli) => sli.element.clone(),
            _ => unreachable!(),
        };

        Expr {
            ty,
            vkind,
            kind: ExprKind::Index(Box::new(lhs), Box::new(index)),
        }
    }
    fn check_slice_expr(&mut self, expr: &SliceExpr) -> Expr {
        let mut lhs = self.check_expr(&expr.lhs, None, );
        loop {
            match &lhs.ty {
                Ty::Ptr(_) => lhs = self.make_deref(lhs, ),
                Ty::Arr(_) | Ty::Sli(_) => break,
                _ => todo!(),
            }
        }

        if !lhs.vkind.is_addressable() { todo!() };
        let vkind = lhs.vkind;
        let element = match &lhs.ty {
            Ty::Arr(arr) => arr.element.clone(),
            Ty::Sli(sli) => sli.element.clone(),
            _ => unreachable!(),
        };
        let ty = Ty::sli(element);

        let range = self.check_range(&expr.range, );

        Expr {
            ty,
            vkind,
            kind: ExprKind::Slice(Box::new(lhs), range),
        }
    }
    fn check_range(&mut self, range: &RangeExpr) -> Range {
        let usize_ty = Some(&IntTy::USIZE.into());
        let lo = range.lo.as_ref().map(|l| self.check_and_coerce(l, usize_ty, ));
        if let Some(lo) = &lo {
            let span = range.lo.as_ref().unwrap().span();
            self.verify_int_ty(span, &lo.ty);
        }


        let kind = match &range.kind {
            ast::RangeKind::Exclusive(expr) => RangeKind::Exclusive(expr.as_ref().map(|l| Box::new(self.check_and_coerce(l, usize_ty, )))),
            ast::RangeKind::Inclusive(expr) => RangeKind::Inclusive(Box::new(self.check_and_coerce(expr, usize_ty, ))),
            ast::RangeKind::Length(expr) => RangeKind::Length(Box::new(self.check_and_coerce(expr, usize_ty, ))),
        };

        Range {
            lo: lo.map(Box::new),
            kind,
        }
    }
    fn check_call_expr(&mut self, expr: &CallExpr, wants_ty: Option<&Ty>) -> Expr {
        let lhs = self.check_to_rvalue(&expr.lhs, None, );
        let Ty::Fun(funty) = &lhs.ty else { todo!() };

        let mut args = Vec::with_capacity(expr.args.len());
        for (i, arg) in expr.args.iter().enumerate() {
            let argty = &funty.params[i];
            let earg = self.check_and_coerce(&arg.value, Some(&argty), );
            self.verify_ty(arg.value.span(), &earg.ty, argty, );
            args.push(earg);
        }

        let call = Expr {
            ty: funty.ret.clone(),
            vkind: VKind::R,
            kind: ExprKind::Call(Box::new(lhs), args),
        };
        let call = self.coerce(call, wants_ty, );
        call
    }
    fn check_prefix_expr(
        &mut self,
        expr: &PrefixExpr,
        wants_ty: Option<&Ty>
    ) -> Expr {
        match expr.kind {
            PrefixExprKind::Addr => self.check_addr_expr(expr, false, ),
            PrefixExprKind::AddrMut => self.check_addr_expr(expr, true, ),
            PrefixExprKind::Deref => todo!(),
            PrefixExprKind::Not => todo!(),
            PrefixExprKind::Minus => self.check_minus_expr(expr, wants_ty, ),
        }
    }
    fn check_addr_expr(
        &mut self,
        expr: &PrefixExpr,
        mutable: bool,
    ) -> Expr {
        let a = self.check_expr(&expr.rhs, None, );

        if !a.vkind.is_addressable() {
            todo!();
        }
        if mutable && !a.vkind.is_assignable() {
            todo!();
        }

        let ty = Ty::ptr(a.ty.clone(), mutable);

        Expr {
            ty,
            vkind: VKind::R,
            kind: ExprKind::Prefix(Box::new(a), expr.kind),
        }
    }
    fn check_minus_expr(
        &mut self,
        expr: &PrefixExpr,
        wants_ty: Option<&Ty>
    ) -> Expr {
        let a = self.check_and_coerce(&expr.rhs, wants_ty, );
        self.verify_int_ty(expr.rhs.span(), &a.ty);

        Expr {
            ty: a.ty.clone(),
            vkind: VKind::R,
            kind: ExprKind::Prefix(Box::new(a), expr.kind),
        }
    }


    fn make_deref(&mut self, expr: Expr) -> Expr {
        let expr = self.make_rvalue(expr);
        let Ty::Ptr(ptr) = &expr.ty else { panic!() };

        let vkind = if ptr.mutable { VKind::MUTABLE } else { VKind::IMMUTABLE };
        let pointee = ptr.pointee.clone();

        Expr {
            vkind,
            ty: pointee,
            kind: ExprKind::Prefix(Box::new(expr), PrefixExprKind::Deref),
        }
    }

    fn check_decl_expr(
        &mut self,
        expr: &DeclExpr,
        wants_ty: Option<&Ty>
    ) -> Expr {
        let ty = if let Some(ty) = &expr.ty {
            self.check_ty_expr(&ty.ty, )
        } else if let Some(ty) = wants_ty {
            ty.clone()
        } else {
            todo!()
        };

        let name = self.src[expr.name.span].to_string();
        let fid = self.curr_fun();
        let vid = self.sym.add_var(&fid, name.clone(), ty.clone(), expr.mutable);
        self.register_var_sym(name, &vid);

        if !ty.is_sized() {
            todo!();
        }

        Expr {
            ty,
            vkind: VKind::DECL,
            kind: ExprKind::Var(vid),
        }
    }
    fn check_cast_expr(
        &mut self,
        expr: &CastExpr,
        wants_ty: Option<&Ty>
    ) -> Expr {
        let ty = if let Some(ty) = &expr.ty {
            self.check_ty_expr(&ty.ty, )
        } else if let Some(ty) = wants_ty {
            ty.clone()
        } else {
            todo!()
        };

        let a = self.check_and_coerce(&expr.value, Some(&ty), );

        if a.ty == ty {
            a
        } else if self.can_cast(&a.ty, &ty, ) {
            Expr {
                ty,
                vkind: VKind::R,
                kind: ExprKind::Cast(Box::new(a)),
            }
        } else {
            todo!()
        }
    }
    fn can_cast(&self, from: &Ty, to: &Ty) -> bool {
        match (from, to) {
            (_, _) if self.can_coerce(from, to, ) => true,
            (Ty::Int(_), Ty::Int(_)) => true,
            _ => false,
        }
    }

    fn check_if_expr(
        &mut self,
        expr: &IfExpr,
        wants_ty: Option<&Ty>
    ) -> Expr {
        let c = self.check_and_coerce(&expr.condition, Some(&Ty::Bool), );
        self.verify_ty(expr.condition.span(), &c.ty, &Ty::Bool, );

        let t = self.check_block_expr(&expr.then_body, wants_ty, );
        let f = match expr.else_body.as_ref() {
            None => Expr::unit(),
            Some(e) => self.check_and_coerce(&e.body, Some(&t.ty), ),
        };

        self.verify_same_ty(expr.if_keyword.span, &t.ty, &f.ty, );

        Expr {
            ty: t.ty.clone(),
            vkind: VKind::R,
            kind: ExprKind::If(Box::new(c), Box::new(t), Box::new(f)),
        }
    }
    fn check_while_expr(&mut self, expr: &WhileExpr) -> Expr {
        let c = self.check_and_coerce(&expr.condition, Some(&Ty::Bool), );
        self.verify_ty(expr.condition.span(), &c.ty, &Ty::Bool, );

        let body = self.check_block_expr(&expr.body, None, );
        self.verify_ty(expr.body.span(), &body.ty, &Ty::Unit, );

        Expr {
            ty: Ty::Unit,
            vkind: VKind::R,
            kind: ExprKind::While(expr.is_do_while, Box::new(c), Box::new(body)),
        }
    }
    fn check_for_expr(&mut self, expr: &ForExpr) -> Expr {
        let (var, start) = if expr.var.ty.is_none() {
            let init = self.check_to_rvalue(&expr.start, Some(&IntTy::USIZE.into()), );
            let var = self.check_decl_expr(&expr.var, Some(&init.ty), );
            (var, init)
        }
        else {
            let var = self.check_decl_expr(&expr.var, None, );
            let init = self.check_and_coerce(&expr.start, Some(&var.ty), );
            (var, init)
        };
        let ExprKind::Var(var) = var.kind else { todo!() };
        self.verify_int_ty(expr.var.name.span, &var.ty);

        self.verify_same_ty(expr.var.name.span, &var.ty, &start.ty, );

        let c = self.check_and_coerce(&expr.condition, Some(&Ty::Bool), );
        self.verify_ty(expr.condition.span(), &c.ty, &Ty::Bool, );
        
        let step = self.check_and_coerce(&expr.step, Some(&var.ty), );
        self.verify_same_ty(expr.step.span(), &var.ty, &step.ty, );

        let body = self.check_block_expr(&expr.body, None, );

        Expr {
            ty: Ty::Unit,
            vkind: VKind::R,
            kind: ExprKind::For { var, start: Box::new(start), condition: Box::new(c), step: Box::new(step), body: Box::new(body) }
        }
    }
    fn check_print_expr(&mut self, expr: &PrintExpr) -> Expr {
        let a = self.check_to_rvalue(&expr.value, None, );

        match &a.ty {
            Ty::Never => (),
            Ty::Bool => (),
            Ty::Int(_) => (),
            Ty::Ptr(ptr)
                if let Ty::Arr(arr) = &ptr.pointee
                    && arr.element == Ty::Int(IntTy::U8) =>
            {
                ()
            }
            Ty::Ptr(ptr)
                if let Ty::Sli(sli) = &ptr.pointee
                    && sli.element == Ty::Int(IntTy::U8) =>
            {
                ()
            }
            _ => todo!(),
        };

        Expr {
            ty: Ty::Unit,
            vkind: VKind::R,
            kind: ExprKind::Print(expr.is_println, Box::new(a)),
        }
    }
    fn check_array_splat_expr(
        &mut self,
        expr: &ArrSplatExpr,
        wants_ty: Option<&Ty>
    ) -> Expr {
        let wants_ty = match wants_ty {
            Some(Ty::Arr(arr)) => Some(&arr.element),
            _ => None,
        };

        let value = self.check_and_coerce(&expr.element, wants_ty, );
        if !value.ty.is_sized() {
            todo!();
        }

        let size = self.check_and_coerce(&expr.length, Some(&IntTy::USIZE.into()), );
        if !size.ty.is_int() {
            todo!();
        }

        let ExprKind::Int(size) = size.kind else {
            todo!()
        };
        let size: u64 = size.try_into().unwrap();

        let ty = Ty::arr(size, value.ty.clone());

        Expr {
            ty,
            vkind: VKind::R,
            kind: ExprKind::ArraySplat(Box::new(value)),
        }
    }

    fn verify_ty(&mut self, at: Span, is: &Ty, should: &Ty) -> bool {
        if is == should || is.is_never() {
            true
        } else {
            self.err(at, TyErrKind::ShouldTy { is: is.clone(), should: should.clone() });
            false
        }
    }
    fn verify_int_ty(&mut self, at: Span, is: &Ty) -> bool {
        if is.is_int() || is.is_never() {
            true
        } else {
            self.err(at, TyErrKind::ShouldIntTy { is: is.clone() });
            false
        }
    }
    fn verify_same_ty(&mut self, at: Span, a: &Ty, b: &Ty) -> bool {
        let either_never = a.is_never() || b.is_never();
        if a == b || either_never {
            true
        } else {
            self.err(at, TyErrKind::ShouldSameTy { a: a.clone(), b: b.clone() });
            false
        }
    }
    fn verify_assignable(&mut self, k: VKind) -> bool {
        if k.is_assignable() { true } else { todo!() }
    }

    fn check_ty_expr(&mut self, texpr: &TyExpr) -> Ty {
        match texpr {
            TyExpr::Never(_token) => Ty::Never,
            TyExpr::Ptr(ptr_ty_expr) => self.check_ptr_ty_expr(ptr_ty_expr, ),
            TyExpr::Arr(arr_ty_expr) => self.check_arr_ty_expr(arr_ty_expr, ),
            TyExpr::Name(token) => {
                let name = &self.src[token.span];
                match name {
                    "bool" => Ty::Bool,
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
                    _ => todo!(),
                }
            }
        }
    }
    fn check_ptr_ty_expr(&mut self, ptr: &PtrTyExpr) -> Ty {
        let pointee = self.check_ty_expr(&ptr.pointee, );
        Ty::ptr(pointee, ptr.mutable)
    }
    fn check_arr_ty_expr(&mut self, arr: &ArrTyExpr) -> Ty {
        let element = self.check_ty_expr(&arr.element, );
        if let Some(size) = &arr.size {
            let size = self.check_and_coerce(size, Some(&IntTy::USIZE.into()), );
            if size.ty != Ty::Int(IntTy::USIZE) {
                todo!();
            }
            let ExprKind::Int(size) = size.kind else {
                todo!()
            };
            let size = size.try_into().unwrap();
            Ty::arr(size, element)
        } else {
            Ty::sli(element)
        }
    }

    fn curr_fun(&self) -> Rc<Function> {
        self.in_fun.as_ref().cloned().unwrap()
    }
    fn enter_scope(&mut self) {
        self.scopes.push(Scope::new());
    }
    fn leave_scope(&mut self) {
        self.scopes.pop();
    }
    fn register_var_sym(&mut self, name: String, var: &Rc<Var>) {
        let scope = self.scopes.last_mut().unwrap();
        scope.symbols.insert(name, Symbol::Var(Rc::clone(var)));
    }
    fn register_fun_sym(&mut self, name: String, fid: &Rc<Function>) {
        let scope = self.scopes.last_mut().unwrap();
        scope.symbols.insert(name, Symbol::Fun(Rc::clone(fid)));
    }
    fn resolve_symbol(&mut self, name: &str) -> Option<Symbol> {
        for scope in self.scopes.iter().rev() {
            if let Some(symbol) = scope.symbols.get(name) {
                return Some(symbol.clone());
            }
        }

        None
    }


    fn err(&mut self, at: Span, kind: TyErrKind) {
        let err = TyErr {
            module: Rc::clone(&self.module),
            at,
            trace: Backtrace::capture(),
            kind,
        };
        eprintln!("{err:?}");
        self.errs.push(err);
    }
}

#[derive(Debug)]
pub struct TyErr {
    pub module: Rc<Module>,
    pub at: Span,
    pub trace: Backtrace,
    pub kind: TyErrKind,
}

#[derive(Clone, Debug)]
pub enum TyErrKind {
    ShouldTy { is: Ty, should: Ty },
    ShouldIntTy { is: Ty },
    ShouldSameTy { a: Ty, b: Ty },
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
    Fun(Rc<Function>),
    Var(Rc<Var>),
}
