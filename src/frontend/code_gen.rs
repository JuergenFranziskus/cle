use std::{collections::HashMap, rc::Rc};

use eir::frontend::function::CallConv;
use eir::frontend::global::GlobalID;
use eir::frontend::instruction::Value;
use eir::frontend::register::{RegID, VarID};
use eir::frontend::{builder::Builder, function::FunID};
use eir::frontend::types::{Ty as ETy, ITy, RecTyID};
use eir::target::Target;
use crate::frontend::ast::{BinaryExprKind, PrefixExprKind};
use crate::frontend::expr_tree::{self, Expr, ExprKind, ExprTree, Range, RangeKind, VKind};
use crate::frontend::sym::{Function, Sym, Var};
use crate::frontend::ty::{IntTy, Ty};
use eir::frontend::module::Module as EModule;



pub struct CodeGen<'a> {
    out: Builder<'a>,
    sym: Rc<Sym>,

    fat_ptr: RecTyID,
    newline: GlobalID,

    funs: HashMap<usize, FunID>,
    vars: HashMap<usize, RegID>,

    string_lit_ctr: u64,
}
impl<'a> CodeGen<'a> {
    pub fn new(module: &'a mut EModule, sym: &Rc<Sym>) -> Self {
        let mut out = Builder::new(module);
        let fat_ptr = out.create_rec_ty(vec![ETy::Ptr, ITy::I64.into()]);
        let arr = out.create_arr_ty(ITy::I8, 1);
        let newline = out.create_global("_CLEinewline", arr);
        out.set_global_initialized(newline, false, "\n");

        Self {
            out,
            sym: Rc::clone(sym),
            fat_ptr,
            newline,
            funs: HashMap::new(),
            vars: HashMap::new(),
            string_lit_ctr: 0,
        }
    }

   
    pub fn gen_exe(mut self, etrees: &[ExprTree], num: usize) -> Option<String> {
        self.register_funs(etrees);

        let mut i = 0;
        for tree in etrees {
            for fun in &tree.functions {
                if !fun.fun.is_entry() { continue; }
                if i < num {
                    i += 1;
                    continue;
                }

                self.gen_entry_point(&fun.fun);
                let name = fun.fun.name.clone();
                return Some(name);
            }
        }


        None
    }
    fn gen_entry_point(&mut self, fun: &Rc<Function>) {
        let fid = self.out.create_fun("_start", ETy::Void);
        self.out.select_fun(fid);
        self.out.set_cc(CallConv::SysVEntry);

        let entry = self.out.add_block();
        self.out.set_entry_point(entry);

        self.out.select_block(entry);
        let call_fid = self.funs[&fun.id];
        self.out.call(call_fid, ());

        self.out.syscall_x64_linux(ETy::Void, 60, [Value::from(0u64)]);
    }
   
    pub fn gen_lib(mut self, etrees: &[ExprTree]) {
        self.register_funs(etrees);
        self.gen_funs(etrees);
    }
    fn register_funs(&mut self, etrees: &[ExprTree]) {
        for tree in etrees {
            for fun in &tree.functions {
                let fun = &fun.fun;
                let name = self.mangle_fun_name(fun);
                let ety = self.get_ety(&fun.ret_ty);
                let fid = self.out.create_fun(name, ety);
                self.funs.insert(fun.id, fid);
                self.out.set_fun_cc(fid, CallConv::Simple);
            }
        }
    }
    fn gen_funs(&mut self, etrees: &[ExprTree]) {
        for tree in etrees {
            for fun in &tree.functions {
                self.gen_fun(fun);        
            }
        }
    }
    fn gen_fun(&mut self, fun: &expr_tree::Fun) {
        self.init_new_fun();
        let fid = self.funs[&fun.fun.id];
        self.out.select_fun(fid);
        let entry = self.out.add_block();
        self.out.select_block(entry);
        self.out.set_entry_point(entry);

        self.register_params(&fun.fun);
        self.register_vars(&fun.fun);

        let ret = self.gen_expr(&fun.body);
        self.out.ret(ret);
    }
    fn init_new_fun(&mut self) {
        self.vars.clear();
    }
    fn register_params(&mut self, fun: &Rc<Function>) {
        for param in fun.params().iter() {
            let vid = self.register_var(param);
            let ty = self.out[vid].ty;
            let p = self.out.add_new_param(ty);
            let addr = self.out.set_var_ptr(vid);
            self.out.store(addr, p);
            self.vars.insert(param.id, addr);
        }
    }
    fn register_vars(&mut self, fun: &Rc<Function>) {
        for var in fun.vars().iter() {
            if self.vars.contains_key(&var.id) { continue; }
            let vid = self.register_var(var);
            let addr = self.out.set_var_ptr(vid);
            self.vars.insert(var.id, addr);
        }
    }
    fn register_var(&mut self, var: &Var) -> VarID {
        let ty = self.get_ety(&var.ty);
        let vid = self.out.add_var(ty);
        vid
    }


    fn gen_expr(&mut self, expr: &Expr) -> Value {
        match &expr.kind {
            ExprKind::Error => todo!(),
            ExprKind::Unit => Value::Void,
            &ExprKind::Bool(_) => todo!(),
            &ExprKind::Int(value) => self.gen_int_expr(value, &expr.ty),
            ExprKind::String(src) => self.gen_string_expr(src),
            ExprKind::Block(statements, value) => self.gen_block_expr(statements, value),
            ExprKind::Cast(a) => self.gen_cast_expr(a, &expr.ty),
            ExprKind::Binary(a, b, kind) => self.gen_binary_expr(a, b, *kind),
            ExprKind::Slice(lhs, range) => self.gen_slice_expr(lhs, range),
            ExprKind::Index(lhs, index) => self.gen_index_expr(lhs, index),
            ExprKind::MakeRValue(expr) => self.gen_make_rvalue_expr(expr),
            ExprKind::MakeLValue(expr) => todo!(),
            ExprKind::Var(var) => self.gen_var_expr(var),
            ExprKind::Fun(fun) => todo!(),
            ExprKind::Call(lhs, args) => self.gen_call_expr(lhs, args),
            ExprKind::Prefix(expr, prefix_expr_kind) => self.gen_prefix_expr(expr, *prefix_expr_kind),
            ExprKind::If(c, t, f) => self.gen_if_expr(c, t, f),
            ExprKind::While(do_while, condition, body) => self.gen_while_expr(*do_while, condition, body),
            ExprKind::For { var, start, condition, step, body } => self.gen_for_expr(var, start, condition, step, body),
            ExprKind::Print(line, expr) => self.gen_print_expr(*line, expr),
            ExprKind::ArraySplat(value) => self.gen_array_splat_expr(value, &expr.ty),
            ExprKind::Array(exprs) => todo!(),
        }
    }
    fn gen_int_expr(&mut self, value: i128, ty: &Ty) -> Value {
        let ty = ty.as_int();
        let ety = self.get_ity(ty);

        Value::Int(value as i64, ety)
    }
    fn gen_block_expr(&mut self, statements: &[Expr], value: &Expr) -> Value {
        for statement in statements {
            self.gen_expr(statement);
        }

        self.gen_expr(value)
    }
    fn gen_cast_expr(&mut self, expr: &Expr, ty: &Ty) -> Value {
        let from = &expr.ty;
        let to = ty;

        let a = self.gen_expr(expr);

        match (from, to) {
            (Ty::Never, _) => {
                let ty = self.get_ety(to);
                self.out.set_poison(ty).into()
            }
            (&Ty::Int(f), &Ty::Int(t)) => self.cast_int(a, f, t),
            _ => panic!(),
        }
    }
    fn cast_int(&mut self, a: Value, f: IntTy, t: IntTy) -> Value {
        let fs = f.signed();

        let f = self.get_ity(f);
        let t = self.get_ity(t);

        let fr = self.ity_rank(f);
        let tr = self.ity_rank(t);

        if fr < tr {
            if fs {
                self.out.sext(t, a).into()
            }
            else {
                self.out.zext(t, a).into()
            }
        }
        else if fr > tr {
            self.out.trunc(t, a).into()
        }
        else {
            a
        }
    }
    fn gen_string_expr(&mut self, src: &String) -> Value {
        let num = self.string_lit_ctr;
        self.string_lit_ctr += 1;

        let len = src.len() as u64;
        let arr_ty = self.out.create_arr_ty(ITy::I8, len);

        let name = format!("_CLEstrlit{num}");
        let gid = self.out.create_global(name, arr_ty);
        self.out.set_global_initialized(gid, false, src.clone());

        let ptr = self.out.set_global_ptr(gid);

        self.out.set_record(self.fat_ptr, [Value::from(ptr), len.into()]).into()
    }
    fn gen_binary_expr(&mut self, lhs: &Expr, rhs: &Expr, kind: BinaryExprKind) -> Value {
        match kind {
            BinaryExprKind::Add => self.gen_arith_expr(lhs, rhs, kind),
            BinaryExprKind::Sub => self.gen_arith_expr(lhs, rhs, kind),
            BinaryExprKind::Mul => self.gen_arith_expr(lhs, rhs, kind),
            BinaryExprKind::Div => self.gen_div_expr(lhs, rhs, true),
            BinaryExprKind::Mod => self.gen_div_expr(lhs, rhs, false),
            BinaryExprKind::Shl => todo!(),
            BinaryExprKind::Shr => todo!(),
            BinaryExprKind::ShlTrunc => todo!(),
            BinaryExprKind::ShrTrunc => todo!(),
            BinaryExprKind::Assign => self.gen_assign_expr(lhs, rhs),
            BinaryExprKind::AssignAdd => self.gen_assign_arith_expr(lhs, rhs, kind),
            BinaryExprKind::AssignSub => self.gen_assign_arith_expr(lhs, rhs, kind),
            BinaryExprKind::AssignMul => self.gen_assign_arith_expr(lhs, rhs, kind),
            BinaryExprKind::AssignDiv => self.gen_assign_div_expr(lhs, rhs, true),
            BinaryExprKind::AssignMod => self.gen_assign_div_expr(lhs, rhs, false),
            BinaryExprKind::AssignAnd => self.gen_assign_bitwise_expr(lhs, rhs, kind),
            BinaryExprKind::AssignOr =>  self.gen_assign_bitwise_expr(lhs, rhs, kind),
            BinaryExprKind::AssignXor => self.gen_assign_bitwise_expr(lhs, rhs, kind),
            BinaryExprKind::And => self.gen_and_expr(lhs, rhs),
            BinaryExprKind::Or => self.gen_or_expr(lhs, rhs),
            BinaryExprKind::BitAnd => self.gen_bitwise_expr(lhs, rhs, kind),
            BinaryExprKind::BitOr =>  self.gen_bitwise_expr(lhs, rhs, kind),
            BinaryExprKind::BitXor => self.gen_bitwise_expr(lhs, rhs, kind),
            BinaryExprKind::Equal => self.gen_equal_expr(lhs, rhs, kind),
            BinaryExprKind::NotEqual => self.gen_equal_expr(lhs, rhs, kind),
            BinaryExprKind::Less => self.gen_cmp_expr(lhs, rhs, kind),
            BinaryExprKind::LessEqual => self.gen_cmp_expr(lhs, rhs, kind),
            BinaryExprKind::Greater => self.gen_cmp_expr(lhs, rhs, kind),
            BinaryExprKind::GreaterEqual => self.gen_cmp_expr(lhs, rhs, kind),
        }
    }
    fn gen_arith_expr(&mut self, lhs: &Expr, rhs: &Expr, kind: BinaryExprKind) -> Value {
        let make: fn(&mut Builder<'a>, Value, Value) -> RegID = match kind {
            BinaryExprKind::Add => Builder::add,
            BinaryExprKind::Sub => Builder::sub,
            BinaryExprKind::Mul => Builder::mul,
            _ => unreachable!(),
        };

        let a = self.gen_expr(lhs);
        let b = self.gen_expr(rhs);
        let at = lhs.ty.as_int();
        let bt = rhs.ty.as_int();
        let b = self.cast_int(b, bt, at);

        make(&mut self.out, a, b).into()
    }
    fn gen_div_expr(&mut self, lhs: &Expr, rhs: &Expr, div: bool) -> Value {
        let a = self.gen_expr(lhs);
        let b = self.gen_expr(rhs);

        let ty = lhs.ty.as_int();
        let signed = ty.signed();
        
        if signed && div {
            self.out.idiv(a, b).into()
        }
        else if signed {
            self.out.imod(a, b).into()
        }
        else if div {
            self.out.udiv(a, b).into()
        }
        else {
            self.out.umod(a, b).into()
        }
    }
    fn gen_assign_expr(&mut self, lhs: &Expr, rhs: &Expr) -> Value {
        let a = self.gen_expr(lhs).as_reg();
        let b = self.gen_expr(rhs);

        self.out.store(a, b);

        Value::Void
    }
    fn gen_assign_arith_expr(&mut self, lhs: &Expr, rhs: &Expr, kind: BinaryExprKind) -> Value {
        let make: fn(&mut Builder<'a>, Value, Value) -> RegID = match kind {
            BinaryExprKind::AssignAdd => Builder::add,
            BinaryExprKind::AssignSub => Builder::sub,
            BinaryExprKind::AssignMul => Builder::mul,
            _ => unreachable!(),
        };

        let a_ptr = self.gen_expr(lhs).as_reg();
        let b = self.gen_expr(rhs);
        let at = lhs.ty.as_int();
        let bt = rhs.ty.as_int();
        let b = self.cast_int(b, bt, at);
        let at = self.get_ity(at);
        let a = self.out.load(at, a_ptr).into();
        let a = make(&mut self.out, a, b);
        self.out.store(a_ptr, a);
        Value::Void
    }
    fn gen_assign_div_expr(&mut self, lhs: &Expr, rhs: &Expr, div: bool) -> Value {
        let a_ptr = self.gen_expr(lhs).as_reg();
        let b = self.gen_expr(rhs);

        let ty = lhs.ty.as_int();
        let signed = ty.signed();
        let ty = self.get_ity(ty);

        let a = self.out.load(ty, a_ptr);
        let a = if signed && div {
            self.out.idiv(a, b)
        }
        else if signed {
            self.out.imod(a, b)
        }
        else if div {
            self.out.udiv(a, b)
        }
        else {
            self.out.umod(a, b)
        };

        self.out.store(a_ptr, a);
        Value::Void
    }
    fn gen_assign_bitwise_expr(&mut self, lhs: &Expr, rhs: &Expr, kind: BinaryExprKind) -> Value {
        let make: fn(&mut Builder<'a>, Value, Value) -> RegID = match kind {
            BinaryExprKind::AssignAnd => Builder::and,
            BinaryExprKind::AssignOr => Builder::or,
            BinaryExprKind::AssignXor => Builder::xor,
            _ => unreachable!(),
        };

        let a_ptr = self.gen_expr(lhs).as_reg();
        let at = self.get_ety(&lhs.ty);
        let a = self.out.load(at, a_ptr).into();
        let b = self.gen_expr(rhs);
        let a = make(&mut self.out, a, b);
        self.out.store(a_ptr, a);

        Value::Void
    }
    fn gen_and_expr(&mut self, lhs: &Expr, rhs: &Expr) -> Value {
        let eval_b = self.out.add_block();
        let end = self.out.add_block();

        let a = self.gen_expr(lhs);
        self.out.branch(a, eval_b, (end, [Value::from(false)]));

        self.out.select_block(eval_b);
        let b = self.gen_expr(rhs);
        self.out.jump((end, [Value::from(b)]));

        self.out.select_block(end);
        let out = self.out.add_new_block_param(ETy::Bool);
        out.into()
    }
    fn gen_or_expr(&mut self, lhs: &Expr, rhs: &Expr) -> Value {
        let eval_b = self.out.add_block();
        let end = self.out.add_block();

        let a = self.gen_expr(lhs);
        self.out.branch(a, (end, [Value::from(true)]), eval_b);

        self.out.select_block(eval_b);
        let b = self.gen_expr(rhs);
        self.out.jump((end, [Value::from(b)]));

        self.out.select_block(end);
        let out = self.out.add_new_block_param(ETy::Bool);
        out.into()
    }
    fn gen_bitwise_expr(&mut self, lhs: &Expr, rhs: &Expr, kind: BinaryExprKind) -> Value {
        let make: fn(&mut Builder<'a>, Value, Value) -> RegID = match kind {
            BinaryExprKind::BitAnd => Builder::and,
            BinaryExprKind::BitOr => Builder::or,
            BinaryExprKind::BitXor => Builder::xor,
            _ => unreachable!(),
        };

        let a = self.gen_expr(lhs);
        let b = self.gen_expr(rhs);
        make(&mut self.out, a, b).into()
    }
    fn gen_equal_expr(&mut self, lhs: &Expr, rhs: &Expr, kind: BinaryExprKind) -> Value {
        let make: fn(&mut Builder<'a>, Value, Value) -> RegID = match kind {
            BinaryExprKind::Equal => Builder::test_eq,
            BinaryExprKind::NotEqual => Builder::test_ne,
            _ => unreachable!(),
        };
        let a = self.gen_expr(lhs);
        let b = self.gen_expr(rhs);
        make(&mut self.out, a, b).into()
    }
    fn gen_cmp_expr(&mut self, lhs: &Expr, rhs: &Expr, op: BinaryExprKind) -> Value {
        let a = self.gen_expr(lhs);
        let b = self.gen_expr(rhs);

        let at = lhs.ty.as_int();
        let bt = rhs.ty.as_int();
        let ati = self.get_ity(at);
        let bti = self.get_ity(bt);
        let ar = self.ity_rank(ati);
        let br = self.ity_rank(bti);
        let ai = at.signed();
        let bi = bt.signed();

        let (mode, makei, makeu): (bool, fn(&mut Builder<'a>, Value, Value) -> RegID, fn(&mut Builder<'a>, Value, Value) -> RegID) = match op {
            BinaryExprKind::Less => (false, Builder::test_l, Builder::test_b),
            BinaryExprKind::LessEqual => (false, Builder::test_le, Builder::test_be),
            BinaryExprKind::Greater => (false, Builder::test_g, Builder::test_a),
            BinaryExprKind::GreaterEqual => (false, Builder::test_ge, Builder::test_ae),
            _ => unreachable!(),
        };

        let mut make = |s, a, b| {
            if s {
                makei(&mut self.out, a, b)
            }
            else {
                makeu(&mut self.out, a, b)
            }
        };

        let out = if at == bt {
            make(ai, a, b)
        }
        else {
            todo!()
        };

        out.into()
    }

    fn gen_slice_expr(&mut self, lhs: &Expr, range: &Range) -> Value {
        let ptr = self.gen_expr(lhs).as_reg();

        let (elem, ptr, len): (&Ty, RegID, Value) = match &lhs.ty {
            Ty::Arr(arr) => (&arr.element, ptr, arr.size.into()),
            Ty::Sli(sli) => {
                let ptr = self.out.get_member(ptr, 0);
                let len = self.out.get_member(ptr, 1);
                (&sli.element, ptr, len.into())
            }
            _ => unreachable!(),
        };
        let elem = self.get_ety(elem);

        let start = range.lo.as_ref().map(|e| { let a = self.gen_expr(e); self.cast_int(a, e.ty.as_int(), IntTy::USIZE) }).unwrap_or(Value::from(0u64));
        let base = self.out.index_array(ptr, elem, start);

        let len = match &range.kind {
            RangeKind::Exclusive(expr) => {
                let end = expr.as_ref().map(|e| { let a = self.gen_expr(e); self.cast_int(a, e.ty.as_int(), IntTy::USIZE) }).unwrap_or(len);
                self.out.sub(end, start).into()
            }
            RangeKind::Inclusive(expr) => {
                let end = self.gen_expr(expr); let end = self.cast_int(end, expr.ty.as_int(), IntTy::USIZE);
                let diff = self.out.sub(end, start);
                self.out.add(diff, 1).into()
            }
            RangeKind::Length(expr) => { let a = self.gen_expr(expr); self.cast_int(a, expr.ty.as_int(), IntTy::USIZE) }
        };

        self.out.set_record(self.fat_ptr, [base.into(), len]).into()
    }
    fn gen_index_expr(&mut self, lhs: &Expr, index: &Expr) -> Value {
        let i = self.gen_expr(index);
        let it = index.ty.as_int();
        let i = self.cast_int(i, it, IntTy::USIZE);

        let a = self.gen_expr(lhs).as_reg();
        if lhs.vkind == VKind::R {
            self.out.get_element(a, i).into()
        }
        else {
            let ptr = a;
            let element = match &lhs.ty {
                Ty::Arr(arr) => &arr.element,
                Ty::Sli(sli) => &sli.element,
                _ => panic!(),
            };
            let element = self.get_ety(element);
            let sized = lhs.ty.is_sized();

            let ptr = if sized { ptr } else { self.out.get_member(ptr, 0) };
            let ptr = self.out.index_array(ptr, element, i);
            ptr.into()
        }
    }
    fn gen_make_rvalue_expr(&mut self, lhs: &Expr) -> Value {
        let ty = self.get_ety(&lhs.ty);
        let ptr = self.gen_expr(lhs).as_reg();

        self.out.load(ty, ptr).into()
    }
    fn gen_var_expr(&mut self, var: &Var) -> Value {
        let ptr = self.vars[&var.id];
        ptr.into()
    }
    fn gen_call_expr(&mut self, lhs: &Expr, args: &[Expr]) -> Value {
        let args: Vec<Value> = args.iter().map(|a| self.gen_expr(a).into()).collect();

        if let ExprKind::Fun(fun) = &lhs.kind {
            let fid = self.funs[&fun.id];
            self.out.call(fid, args).into()
        }
        else {
            todo!()
        }
    }
    fn gen_prefix_expr(&mut self, rhs: &Expr, kind: PrefixExprKind) -> Value {
        match kind {
            PrefixExprKind::Addr => self.gen_addr_expr(rhs),
            PrefixExprKind::AddrMut => self.gen_addr_expr(rhs),
            PrefixExprKind::Deref => todo!(),
            PrefixExprKind::Not => todo!(),
            PrefixExprKind::Minus => self.gen_minus_expr(rhs),
        }
    }
    fn gen_addr_expr(&mut self, rhs: &Expr) -> Value {
        self.gen_expr(rhs).into()
    }
    fn gen_minus_expr(&mut self, rhs: &Expr) -> Value {
        let b = self.gen_expr(rhs);
        self.out.neg(b).into()
    }
    
    fn gen_if_expr(&mut self, con: &Expr, then: &Expr, els: &Expr) -> Value {
        let then_block = self.out.add_block();
        let else_block = self.out.add_block();
        let done_block = self.out.add_block();

        let c = self.gen_expr(con);
        self.out.branch(c, then_block, else_block);

        self.out.select_block(then_block);
        let t = self.gen_expr(then);
        self.out.jump((done_block, [t]));

        self.out.select_block(else_block);
        let f = self.gen_expr(els);
        self.out.jump((done_block, [f]));

        self.out.select_block(done_block);
        let ty = self.get_ety(&then.ty);
        let p = self.out.add_new_block_param(ty);
        p.into()
    }
    fn gen_while_expr(&mut self, do_while: bool, condition: &Expr, body: &Expr) -> Value {

        let header = self.out.add_block();
        let main = self.out.add_block();
        let end = self.out.add_block();

        if do_while {
            self.out.jump(main);
        }
        else {
            self.out.jump(header);
        }

        self.out.select_block(header);
        let c = self.gen_expr(condition);
        self.out.branch(c, main, end);

        self.out.select_block(main);
        self.gen_expr(body);
        self.out.jump(header);

        self.out.select_block(end);
        Value::Void
    }
    fn gen_for_expr(&mut self, var: &Var, start: &Expr, condition: &Expr, step: &Expr, body: &Expr) -> Value {
        let header = self.out.add_block();
        let main = self.out.add_block();
        let end = self.out.add_block();

        let vty = self.get_ety(&var.ty);
        let init = self.gen_expr(start);
        let vptr = self.vars[&var.id];
        let add = self.gen_expr(step);
        let add = self.cast_int(add, step.ty.as_int(), var.ty.as_int());

        self.out.jump((header, [init]));
        
        self.out.select_block(header);
        let i = self.out.add_new_block_param(vty);
        self.out.store(vptr, i);
        let c = self.gen_expr(condition);
        self.out.branch(c, main, end);

        self.out.select_block(main);
        self.gen_expr(body);
        let i = self.out.add(i, add);
        self.out.jump((header, [i]));

        self.out.select_block(end);

        Value::Void
    }
    fn gen_print_expr(&mut self, line: bool, value: &Expr) -> Value {
        const STDOUT: u64 = 1;
        const SYSWRITE: u64 = 1;
        
        let a = self.gen_expr(value);

        match &value.ty {
            Ty::Ptr(ptr) => match &ptr.pointee {
                Ty::Sli(sli) if sli.element == Ty::Int(IntTy::U8) => {
                    let a = a.as_reg();
                    let ptr = self.out.get_member(a, 0);
                    let len = self.out.get_member(a, 1);
                    self.out.syscall_x64_linux(ITy::I64, SYSWRITE, [Value::from(STDOUT), ptr.into(), len.into()]);
                }
                _ => unreachable!(),
            }
            _ => unreachable!(),
        }

        if line {
            let newline = self.out.set_global_ptr(self.newline);
            self.out.syscall_x64_linux(ITy::I64, SYSWRITE, [Value::from(STDOUT), newline.into(), 1u64.into()]);
        }

        Value::Void
    }
    fn gen_array_splat_expr(&mut self, value: &Expr, ty: &Ty) -> Value {
        let Ty::Arr(arr) = ty else { panic!() };
        let size = arr.size;
        let a = self.gen_expr(value);

        self.out.set_array_splat(a, size).into()
    }

    fn get_ety(&mut self, ty: &Ty) -> ETy {
        match ty {
            Ty::Error => ETy::Void,
            Ty::Never => ETy::Void,
            Ty::Unit =>  ETy::Void,
            Ty::Bool =>  ETy::Bool,
            &Ty::Int(int_ty) => self.get_ity(int_ty).into(),
            Ty::Ptr(ptr_ty) => {
                if ptr_ty.pointee.is_sized() {
                    ETy::Ptr
                }
                else {
                    self.fat_ptr.into()
                }
            }
            Ty::Arr(arr_ty) => {
                let size = arr_ty.size;
                let element = self.get_ety(&arr_ty.element);
                self.out.create_arr_ty(element, size).into()
            }
            Ty::Sli(sli_ty) => todo!(),
            Ty::Fun(fun_ty) => ETy::Ptr,
        }
    }
    fn get_ity(&self, ty: IntTy) -> ITy {
        assert_eq!(self.sym.target, Target::LINUX_X64);
        
        match ty {
            IntTy::U8 => ITy::I8,
            IntTy::U16 => ITy::I16,
            IntTy::U32 => ITy::I32,
            IntTy::U64 => ITy::I64,
            IntTy::I8 => ITy::I8,
            IntTy::I16 => ITy::I16,
            IntTy::I32 => ITy::I32,
            IntTy::I64 => ITy::I64,
            IntTy::USIZE => ITy::I64,
            IntTy::UPTR => ITy::I64,
            IntTy::ISIZE => ITy::I64,
            IntTy::IPTR => ITy::I64,
        }
    }
    fn ity_rank(&self, ty: ITy) -> u8 {
        match ty {
            ITy::I8 => 0,
            ITy::I16 => 1,
            ITy::I32 => 2,
            ITy::I64 => 3,
        }
    }

    fn mangle_fun_name(&self, fun: &Rc<Function>) -> String {
        let module = fun.module.upgrade().unwrap();
        let package = module.package.upgrade().unwrap();

        let author = &package.author;
        let pname = &package.name;

        let components = &module.name_components;
        let components_len = components.len() + 2;

        let author_len = author.len();
        let pname_len = pname.len();
        let mut mangled = format!("_CLEfun{components_len}_{author_len}{author}{pname_len}{pname}");

        for component in components {
            let component_len = component.len();
            mangled = format!("{mangled}{component_len}{component}");
        }

        let mname = &module.name;
        let mname_len = mname.len();
        mangled = format!("{mangled}{mname_len}{mname}");

        let fname = &fun.name;
        let fname_len = fname.len();
        mangled = format!("{mangled}_{fname_len}{fname}");

        mangled
    }
}
