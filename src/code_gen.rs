use std::{collections::HashMap, rc::Rc};

use cle_parser::ast::RangeMode;
use eir::{
    frontend::{
        builder::Builder,
        function::{CallConv, FunID},
        global::GlobalID,
        instruction::Value,
        module::Module,
        register::RegID,
        types::{ITy, RecTyID, Ty as ETy},
    },
    target::Target,
};

use crate::{
    etree::{BinOp, ETree, Expr, ExprKind, FunDef, Range, VKind},
    sym::{Sym, Var},
    ty::{IntTy, Ty},
};

pub struct CodeGen<'a> {
    sym: Rc<Sym>,
    builder: Builder<'a>,
    funs: HashMap<usize, FunID>,
    newline: Option<GlobalID>,
    print_buffer: Option<GlobalID>,
    vars: HashMap<usize, RegID>,
    print_funs: HashMap<Ty, FunID>,
    fat_ptr: RecTyID,
}
impl<'a> CodeGen<'a> {
    pub fn new(sym: Rc<Sym>, module: &'a mut Module) -> Self {
        let mut builder = Builder::new(module);
        let fat_ptr = builder.create_rec_ty(vec![ETy::Ptr, ITy::I64.into()]);

        Self {
            sym,
            builder,
            funs: HashMap::new(),
            newline: None,
            print_buffer: None,
            vars: HashMap::new(),
            print_funs: HashMap::new(),
            fat_ptr,
        }
    }

    pub fn gen_code(&mut self, etree: &ETree) {
        self.init_globals();
        self.register_funs(etree);
        self.gen_funs(etree);
        self.gen_print_funs();
        self.gen_entry_point(etree);
    }
    fn init_globals(&mut self) {
        let array = self.builder.create_arr_ty(ITy::I8, 1);
        let newline = self.builder.create_global("_CLEglobal_newline", array);
        self.builder.set_global_initialized(newline, false, "\n");
        self.newline = Some(newline);

        let array = self.builder.create_arr_ty(ITy::I8, 32);
        let buffer = self.builder.create_global("_CLEglobal_print_buffer", array);
        self.builder.set_global_uninitialized(buffer, false);
        self.print_buffer = Some(buffer);
    }
    fn register_funs(&mut self, etree: &ETree) {
        for fun in &etree.funs {
            let name = fun.fun.name.clone();
            let ret_ty = self.make_ir_ty(&fun.fun.ret_ty);
            let fid = self.builder.create_fun(name, ret_ty);
            self.funs.insert(fun.fun.id, fid);
        }
    }
    fn gen_funs(&mut self, etree: &ETree) {
        for fun in &etree.funs {
            self.gen_fun(fun);
        }
    }
    fn gen_print_funs(&mut self) {
        let funs = std::mem::take(&mut self.print_funs);
        for (ty, fid) in funs {
            self.gen_print_fun(&ty, fid);
        }
    }
    fn gen_entry_point(&mut self, etree: &ETree) {
        match self.sym.target {
            Target::LINUX_X64 => self.gen_entry_point_linux_x64(etree),
        }
    }
    fn gen_entry_point_linux_x64(&mut self, etree: &ETree) {
        let Some(entry) = etree.funs.iter().find(|f| f.fun.name == "main") else {
            return;
        };
        let entry_fid = self.funs[&entry.fun.id];

        let start = self.builder.create_fun("_start", ETy::Void);
        self.builder.select_fun(start);
        self.builder.set_cc(CallConv::SysVEntry);
        let entry = self.builder.add_block();
        self.builder.set_entry_point(entry);
        self.builder.select_block(entry);

        let ret = self.builder.call(entry_fid, ());
        let ty = self.builder[ret].ty;
        let ret = if let ETy::Int(int) = ty {
            match int {
                ITy::I64 => ret.into(),
                _ => self.builder.sext(ITy::I64, ret).into(),
            }
        } else {
            Value::from(0u64)
        };
        let code = Value::from(60u64);
        self.builder.syscall_x64_linux(ETy::Void, code, [ret]);
    }

    fn gen_fun(&mut self, fun: &FunDef) {
        self.vars.clear();

        let fid = self.funs[&fun.fun.id];
        self.builder.select_fun(fid);
        self.builder.set_cc(CallConv::Simple);

        let entry = self.builder.add_block();
        self.builder.set_entry_point(entry);
        self.builder.select_block(entry);

        self.register_params(fun);
        self.register_vars(fun);

        let value = self.gen_expr(&fun.body);
        self.builder.ret(value);
    }
    fn register_params(&mut self, fun: &FunDef) {
        let params = fun.fun.params();
        for param in params.iter() {
            let ty = self.make_ir_ty(&param.ty);
            let p = self.builder.add_new_param(ty);
            let vid = self.builder.add_var(ty);
            let ptr = self.builder.set_var_ptr(vid);
            self.builder.store(ptr, p);
            self.vars.insert(param.id, ptr);
        }
    }
    fn register_vars(&mut self, fun: &FunDef) {
        let vars = fun.fun.vars();
        for var in vars.iter() {
            if self.vars.contains_key(&var.id) {
                continue;
            }

            let ty = self.make_ir_ty(&var.ty);
            let vid = self.builder.add_var(ty);
            let ptr = self.builder.set_var_ptr(vid);
            self.vars.insert(var.id, ptr);
        }
    }

    fn gen_expr(&mut self, expr: &Expr) -> Value {
        match &expr.kind {
            ExprKind::Unit => Value::Void,
            ExprKind::Error => {
                let ty = self.make_ir_ty(&expr.ty);
                self.builder.set_poison(ty).into()
            }
            &ExprKind::Int(value) => {
                let Ty::Int(int) = expr.ty else {
                    unreachable!()
                };
                let ty = self.make_ir_int_ty(int);
                Value::Int(value as i64, ty)
            }
            ExprKind::Block(statements, value) => {
                for statement in statements {
                    let _ = self.gen_expr(statement);
                }
                self.gen_expr(value)
            }
            ExprKind::Binary(BinOp::Add, a, b) => {
                self.gen_arith_expr(a, b, |s, a, b| s.builder.add(a, b))
            }
            ExprKind::Binary(BinOp::Sub, a, b) => {
                self.gen_arith_expr(a, b, |s, a, b| s.builder.sub(a, b))
            }
            ExprKind::Binary(BinOp::Mul, a, b) => {
                self.gen_arith_expr(a, b, |s, a, b| s.builder.mul(a, b))
            }
            ExprKind::Binary(BinOp::Div, a, b) => self.gen_div_expr(a, b),
            ExprKind::Binary(BinOp::Mod, a, b) => self.gen_mod_expr(a, b),
            ExprKind::Print(a) => self.gen_print_expr(a),
            ExprKind::Println(a) => self.gen_println_expr(a),
            ExprKind::Var(var) => self.gen_var_expr(var),
            ExprKind::Binary(BinOp::Assign, a, b) => self.gen_assign_expr(a, b),
            ExprKind::MakeRValue(a) => self.gen_make_rvalue_expr(a),
            ExprKind::Binary(BinOp::AssignAdd, a, b) => {
                self.gen_assign_arith_expr(a, b, |c, a, b| c.builder.add(a, b))
            }
            ExprKind::Binary(BinOp::AssignSub, a, b) => {
                self.gen_assign_arith_expr(a, b, |c, a, b| c.builder.sub(a, b))
            }
            ExprKind::Binary(BinOp::AssignMul, a, b) => {
                self.gen_assign_arith_expr(a, b, |c, a, b| c.builder.mul(a, b))
            }
            ExprKind::Binary(BinOp::AssignDiv, a, b) => self.gen_assign_div_expr(a, b),
            ExprKind::Binary(BinOp::AssignMod, a, b) => self.gen_assign_mod_expr(a, b),
            ExprKind::While(c, b) => self.gen_while_expr(c, b),
            ExprKind::Binary(BinOp::Less, a, b) => {
                self.gen_cmp_expr(a, b, true, [Builder::test_l, Builder::test_b])
            }
            ExprKind::Binary(BinOp::LessEqual, a, b) => {
                self.gen_cmp_expr(a, b, true, [Builder::test_le, Builder::test_be])
            }
            ExprKind::Binary(BinOp::Greater, a, b) => {
                self.gen_cmp_expr(a, b, false, [Builder::test_g, Builder::test_a])
            }
            ExprKind::Binary(BinOp::GreaterEqual, a, b) => {
                self.gen_cmp_expr(a, b, false, [Builder::test_ge, Builder::test_ae])
            }
            ExprKind::If(c, t, f) => self.gen_if_expr(c, t, f),
            ExprKind::CastNever(a) => self.gen_cast_never(&expr.ty, a),
            ExprKind::Binary(BinOp::Equal, a, b) => self.gen_equal_expr(a, b, false),
            ExprKind::Binary(BinOp::NotEqual, a, b) => self.gen_equal_expr(a, b, true),
            ExprKind::Binary(BinOp::And, a, b) => self.gen_and_expr(a, b),
            ExprKind::Binary(BinOp::Or, a, b) => self.gen_or_expr(a, b),
            ExprKind::ArraySplat(value, size) => self.gen_arr_splat(value, *size),
            ExprKind::Index(lhs, index) => self.gen_index_expr(lhs, index),
            ExprKind::Addr(rhs) => self.gen_addr_expr(rhs),
            ExprKind::Deref(rhs) => self.gen_deref_expr(rhs),
            ExprKind::Call(lhs, args) => self.gen_call_expr(lhs, args),
            ExprKind::CastInt(rhs) => self.gen_cast_int_expr(&expr.ty, rhs),
            ExprKind::Negate(rhs) => self.gen_negate_expr(rhs),
            ExprKind::DoWhile(c, b) => self.gen_do_while_expr(c, b),
            ExprKind::Slice(lhs, range) => self.gen_slice_expr(lhs, range),
            ExprKind::For(var, range, body) => self.gen_for_expr(var, range, body),
            or => todo!("cannot compile {or:?}"),
        }
    }
    fn gen_arith_expr(
        &mut self,
        a: &Expr,
        b: &Expr,
        make: fn(&mut Self, Value, Value) -> RegID,
    ) -> Value {
        let l = self.gen_expr(a);
        let r = self.gen_expr(b);

        let at = a.ty.as_int();
        let bt = b.ty.as_int();

        let r = self.convert_int(r, bt, at);

        make(self, l, r).into()
    }
    fn gen_div_expr(&mut self, a: &Expr, b: &Expr) -> Value {
        let l = self.gen_expr(a);
        let r = self.gen_expr(b);

        let at = a.ty.as_int();
        let bt = b.ty.as_int();

        let r = self.convert_int(r, bt, at);

        if at.signed {
            self.builder.idiv(l, r).into()
        } else {
            self.builder.udiv(l, r).into()
        }
    }
    fn gen_mod_expr(&mut self, a: &Expr, b: &Expr) -> Value {
        let l = self.gen_expr(a);
        let r = self.gen_expr(b);

        let at = a.ty.as_int();
        let bt = b.ty.as_int();

        let r = self.convert_int(r, bt, at);

        if at.signed {
            self.builder.imod(l, r).into()
        } else {
            self.builder.umod(l, r).into()
        }
    }
    fn gen_print_expr(&mut self, a: &Expr) -> Value {
        let value = self.gen_expr(a);

        let fun = self.get_print_fun(&a.ty);
        self.builder.call(fun, [value]);

        Value::Void
    }
    fn print_int(&mut self, a: RegID, ty: IntTy) {
        let size = 32;
        let aty = self.builder[a].ty.as_int();
        let a = if aty == ITy::I64 {
            a
        } else if ty.signed {
            self.builder.sext(ITy::I64, a)
        } else {
            self.builder.zext(ITy::I64, a)
        };

        let buffer = self.print_buffer.unwrap();
        let buffer = self.builder.set_global_ptr(buffer);
        let buff_ptr = self.builder.index_array(buffer, ITy::I8, size);

        let abs_a = if ty.signed {
            let is_neg = self.builder.test_l(a, 0i64);
            let neg = self.builder.neg(a);
            let abs = self.builder.select(is_neg, neg, a);
            abs
        } else {
            a
        };

        let gen_digits = self.builder.add_block();
        let end = self.builder.add_block();

        self.builder.jump((
            gen_digits,
            [Value::from(abs_a), buff_ptr.into(), 0u64.into()],
        ));

        self.builder.select_block(gen_digits);
        let remain = self.builder.add_new_block_param(ITy::I64);
        let buff_ptr = self.builder.add_new_block_param(ETy::Ptr);
        let count = self.builder.add_new_block_param(ITy::I64);
        let q = self.builder.udiv(remain, 10u64);
        let r = self.builder.umod(remain, 10u64);
        let r = self.builder.trunc(ITy::I8, r);
        let digit = self.builder.add(r, b'0');
        let buff_ptr = self.builder.index_array(buff_ptr, ITy::I8, -1i64);
        self.builder.store(buff_ptr, digit);
        let count = self.builder.add(count, 1u64);
        let is_done = self.builder.test_eq(q, 0u64);
        self.builder.branch(
            is_done,
            (end, [buff_ptr, count]),
            (gen_digits, [q, buff_ptr, count]),
        );

        self.builder.select_block(end);
        let buff_ptr = self.builder.add_new_block_param(ETy::Ptr);
        let count = self.builder.add_new_block_param(ITy::I64);
        let (buff_ptr, count) = if ty.signed {
            let set_minus = self.builder.add_block();
            let end = self.builder.add_block();
            let is_neg = self.builder.test_l(a, 0i64);
            self.builder
                .branch(is_neg, set_minus, (end, [buff_ptr, count]));

            self.builder.select_block(set_minus);
            let buff_ptr = self.builder.index_array(buff_ptr, ITy::I8, -1i64);
            let count = self.builder.add(count, 1u64);
            self.builder.store(buff_ptr, b'-');
            self.builder.jump((end, [buff_ptr, count]));

            self.builder.select_block(end);
            let buff_ptr = self.builder.add_new_block_param(ETy::Ptr);
            let count = self.builder.add_new_block_param(ITy::I64);
            (buff_ptr, count)
        } else {
            (buff_ptr, count)
        };

        assert_eq!(self.sym.target, Target::LINUX_X64); // just handle this one for now
        let count: Value = count.into();
        let buff_ptr: Value = buff_ptr.into();
        let stdout: Value = 1u64.into();
        let write: Value = 1u64.into();

        self.builder
            .syscall_x64_linux(ITy::I64, write, [stdout, buff_ptr, count]);
    }
    fn gen_println_expr(&mut self, a: &Expr) -> Value {
        let ret = self.gen_print_expr(a);
        if a.ty.is_never() {
            return ret;
        }

        assert_eq!(self.sym.target, Target::LINUX_X64); // just handle this one for now

        let newline = self.newline.unwrap();
        let newline = self.builder.set_global_ptr(newline);
        let stdout = Value::Int(1, ITy::I64);
        let write = Value::Int(1, ITy::I64);
        let len = Value::Int(1, ITy::I64);

        self.builder
            .syscall_x64_linux(ITy::I64, write, [stdout, newline.into(), len]);

        ret
    }
    fn convert_int(&mut self, r: Value, from: IntTy, to: IntTy) -> Value {
        let at = to;
        let bt = from;

        let aet = self.make_ir_int_ty(at);

        let r = if self.int_rank(at) > self.int_rank(bt) {
            if bt.signed {
                self.builder.sext(aet, r).into()
            } else {
                self.builder.zext(aet, r).into()
            }
        } else if self.int_rank(at) < self.int_rank(bt) {
            self.builder.trunc(aet, r).into()
        } else {
            r
        };
        r
    }
    fn gen_var_expr(&mut self, var: &Var) -> Value {
        self.vars[&var.id].into()
    }
    fn gen_assign_expr(&mut self, a: &Expr, b: &Expr) -> Value {
        let ptr = self.gen_expr(a).as_reg();
        let value = self.gen_expr(b);

        self.builder.store(ptr, value);

        Value::Void
    }
    fn gen_make_rvalue_expr(&mut self, a: &Expr) -> Value {
        let ptr = self.gen_expr(a).as_reg();
        let ty = self.make_ir_ty(&a.ty);
        self.builder.load(ty, ptr).into()
    }
    fn gen_assign_arith_expr(
        &mut self,
        a: &Expr,
        b: &Expr,
        make: fn(&mut Self, Value, Value) -> RegID,
    ) -> Value {
        let ptr = self.gen_expr(a).as_reg();
        let r = self.gen_expr(b);

        let at = a.ty.as_int();
        let bt = b.ty.as_int();

        let at_ir = self.make_ir_int_ty(at);

        let r = self.convert_int(r, bt, at);
        let l = self.builder.load(at_ir, ptr).into();
        let res = make(self, l, r);
        self.builder.store(ptr, res);

        Value::Void
    }
    fn gen_assign_div_expr(&mut self, a: &Expr, b: &Expr) -> Value {
        let ptr = self.gen_expr(a).as_reg();
        let r = self.gen_expr(b);

        let at = a.ty.as_int();
        let bt = b.ty.as_int();

        let at_ir = self.make_ir_int_ty(at);

        let r = self.convert_int(r, bt, at);
        let l = self.builder.load(at_ir, ptr);
        let res = if at.signed {
            self.builder.idiv(l, r)
        } else {
            self.builder.udiv(l, r)
        };
        self.builder.store(ptr, res);

        Value::Void
    }
    fn gen_assign_mod_expr(&mut self, a: &Expr, b: &Expr) -> Value {
        let ptr = self.gen_expr(a).as_reg();
        let r = self.gen_expr(b);

        let at = a.ty.as_int();
        let bt = b.ty.as_int();

        let at_ir = self.make_ir_int_ty(at);

        let r = self.convert_int(r, bt, at);
        let l = self.builder.load(at_ir, ptr);
        let res = if at.signed {
            self.builder.imod(l, r)
        } else {
            self.builder.umod(l, r)
        };
        self.builder.store(ptr, res);

        Value::Void
    }
    fn gen_while_expr(&mut self, c: &Expr, b: &Expr) -> Value {
        let head = self.builder.add_block();
        let body = self.builder.add_block();
        let end = self.builder.add_block();

        self.builder.jump(head);

        self.builder.select_block(head);
        let c = self.gen_expr(c);
        self.builder.branch(c, body, end);

        self.builder.select_block(body);
        self.gen_expr(b);
        self.builder.jump(head);

        self.builder.select_block(end);

        Value::Void
    }
    fn gen_cmp_expr(
        &mut self,
        a: &Expr,
        b: &Expr,
        bound: bool,
        make: [fn(&mut Builder<'a>, Value, Value) -> RegID; 2],
    ) -> Value {
        let mut l = self.gen_expr(a);
        let mut r = self.gen_expr(b);

        let mut at = a.ty.as_int();
        let mut bt = b.ty.as_int();

        if at == bt && at.signed {
            return make[0](&mut self.builder, l, r).into();
        } else if at == bt {
            return make[1](&mut self.builder, l, r).into();
        }

        let end = self.builder.add_block();

        let ar = self.int_rank(at);
        let br = self.int_rank(bt);

        if at.signed && !bt.signed {
            let is_neg = self.builder.test_l(l, 0);
            let then = self.builder.add_block();
            self.builder
                .branch(is_neg, (end, [Value::from(bound)]), then);
            self.builder.select_block(then);
            at.signed = false;
        } else if !at.signed && bt.signed {
            let is_neg = self.builder.test_l(r, 0);
            let then = self.builder.add_block();
            self.builder
                .branch(is_neg, (end, [Value::from(!bound)]), then);
            self.builder.select_block(then);
            bt.signed = false;
        }

        if ar < br {
            l = self.convert_int(l, at, bt);
            at = bt;
        } else if ar > br {
            r = self.convert_int(r, bt, at);
        }

        let ret = if at.signed {
            make[0](&mut self.builder, l, r)
        } else {
            make[1](&mut self.builder, l, r)
        };

        self.builder.jump((end, [ret]));
        self.builder.select_block(end);
        let ret = self.builder.add_new_block_param(self.builder[ret].ty);
        ret.into()
    }
    fn gen_if_expr(&mut self, c: &Expr, t: &Expr, f: &Expr) -> Value {
        let then_block = self.builder.add_block();
        let else_block = self.builder.add_block();
        let end = self.builder.add_block();

        let c = self.gen_expr(c);
        self.builder.branch(c, then_block, else_block);

        self.builder.select_block(then_block);
        let value = self.gen_expr(t);
        self.builder.jump((end, [value]));

        self.builder.select_block(else_block);
        let value = self.gen_expr(f);
        self.builder.jump((end, [value]));

        self.builder.select_block(end);
        let ty = self.make_ir_ty(&t.ty);
        let ret = self.builder.add_new_block_param(ty);

        ret.into()
    }
    fn gen_cast_never(&mut self, to: &Ty, a: &Expr) -> Value {
        let _ = self.gen_expr(a);
        let ty = self.make_ir_ty(to);
        self.builder.set_poison(ty).into()
    }
    fn gen_equal_expr(&mut self, a: &Expr, b: &Expr, ne: bool) -> Value {
        let l = self.gen_expr(a);
        let r = self.gen_expr(b);

        let op = if ne {
            Builder::test_ne
        } else {
            Builder::test_eq
        };

        match (&a.ty, &b.ty) {
            (Ty::Bool, Ty::Bool) => op(&mut self.builder, l, r).into(),
            (Ty::Int(at), Ty::Int(bt)) if at == bt => op(&mut self.builder, l, r).into(),
            _ => todo!(),
        }
    }
    fn gen_and_expr(&mut self, a: &Expr, b: &Expr) -> Value {
        let eval_b = self.builder.add_block();
        let end = self.builder.add_block();

        let l = self.gen_expr(a);
        self.builder.branch(l, eval_b, (end, [Value::from(false)]));

        self.builder.select_block(eval_b);
        let r = self.gen_expr(b);
        self.builder.jump((end, [r]));

        self.builder.select_block(end);
        let ret = self.builder.add_new_block_param(ETy::Bool);
        ret.into()
    }
    fn gen_or_expr(&mut self, a: &Expr, b: &Expr) -> Value {
        let eval_b = self.builder.add_block();
        let end = self.builder.add_block();

        let l = self.gen_expr(a);
        self.builder.branch(l, (end, [Value::from(true)]), eval_b);

        self.builder.select_block(eval_b);
        let r = self.gen_expr(b);
        self.builder.jump((end, [r]));

        self.builder.select_block(end);
        let ret = self.builder.add_new_block_param(ETy::Bool);
        ret.into()
    }
    fn gen_arr_splat(&mut self, value: &Expr, size: u64) -> Value {
        let value = self.gen_expr(value);
        self.builder.set_array_splat(value, size).into()
    }
    fn gen_index_expr(&mut self, lhs: &Expr, index: &Expr) -> Value {
        let l = self.gen_expr(lhs).as_reg();
        let i = self.gen_expr(index);

        let Ty::Int(from) = index.ty else { panic!() };
        let i = self.convert_int(i, from, IntTy::USIZE);

        let element = match &lhs.ty {
            Ty::Array(arr) => &*arr.element,
            Ty::Slice(slice) => &*slice.element,
            _ => panic!(),
        };
        let element = self.make_ir_ty(element);

        if lhs.vkind == VKind::R {
            self.builder.get_element(l, i).into()
        } else {
            let ptr = l;
            if lhs.ty.has_size() {
                self.builder.index_array(ptr, element, i).into()
            } else {
                todo!()
            }
        }
    }
    fn gen_addr_expr(&mut self, rhs: &Expr) -> Value {
        let b = self.gen_expr(rhs);
        b
    }
    fn gen_deref_expr(&mut self, rhs: &Expr) -> Value {
        let b = self.gen_expr(rhs);
        b
    }
    fn gen_call_expr(&mut self, lhs: &Expr, args: &[Expr]) -> Value {
        let args: Vec<_> = args.iter().map(|a| self.gen_expr(a)).collect();

        if let ExprKind::Fun(fun) = &lhs.kind {
            let fid = self.funs[&fun.id];
            self.builder.call(fid, args).into()
        } else {
            todo!()
        }
    }
    fn gen_cast_int_expr(&mut self, to: &Ty, rhs: &Expr) -> Value {
        let a = self.gen_expr(rhs);
        let to = to.as_int();
        let from = rhs.ty.as_int();
        self.convert_int(a, from, to)
    }
    fn gen_negate_expr(&mut self, rhs: &Expr) -> Value {
        let a = self.gen_expr(rhs);
        self.builder.neg(a).into()
    }
    fn gen_do_while_expr(&mut self, c: &Expr, b: &Expr) -> Value {
        let head = self.builder.add_block();
        let body = self.builder.add_block();
        let end = self.builder.add_block();

        self.builder.jump(body);

        self.builder.select_block(head);
        let c = self.gen_expr(c);
        self.builder.branch(c, body, end);

        self.builder.select_block(body);
        self.gen_expr(b);
        self.builder.jump(head);

        self.builder.select_block(end);
        Value::Void
    }
    fn gen_slice_expr(&mut self, lhs: &Expr, range: &Range) -> Value {
        let ptr = self.gen_expr(lhs).as_reg();
        let ty = self.make_ir_int_ty(range.ty);
        let (old_base, old_length, element) = match &lhs.ty {
            Ty::Slice(sli) => {
                let old_base = self.builder.get_member(ptr, 0);
                let old_length = self.builder.get_member(ptr, 1);
                (old_base, old_length.into(), &sli.element)
            }
            Ty::Array(arr) => {
                let old_base = ptr;
                let old_length = Value::Int(arr.size.cast_signed(), ITy::I64);
                (old_base, old_length, &arr.element)
            }
            _ => panic!(),
        };

        let element = self.make_ir_ty(element);
        let start = range
            .lower
            .as_ref()
            .map(|l| {
                let a = self.gen_expr(l);
                self.convert_int(a, l.ty.as_int(), IntTy::USIZE).into()
            })
            .unwrap_or(Value::Int(0, ty));
        let base = self.builder.index_array(old_base, element, start);

        let length = if let Some(upper) = &range.upper {
            let hi = self.gen_expr(upper);
            let hi = self.convert_int(hi, upper.ty.as_int(), IntTy::USIZE);
            match range.mode {
                RangeMode::Exclusive => self.builder.sub(hi, start).into(),
                RangeMode::Inclusive => {
                    let len = self.builder.sub(hi, start);
                    self.builder.add(len, 1).into()
                }
                RangeMode::Length => hi,
            }
        } else {
            match range.mode {
                RangeMode::Exclusive => self.builder.sub(old_length, start).into(),
                RangeMode::Inclusive => panic!(),
                RangeMode::Length => panic!(),
            }
        };

        self.builder
            .set_record(self.fat_ptr, [base.into(), length])
            .into()
    }
    fn gen_for_expr(&mut self, var: &Rc<Var>, range: &Range, b: &Expr) -> Value {
        let ty = self.make_ir_ty(&var.ty);
        let (start, end) = self.gen_range(range);
        let counter = self.vars[&var.id];

        let cmp = if range.ty.signed {
            Builder::test_l
        } else {
            Builder::test_b
        };

        let head = self.builder.add_block();
        let body = self.builder.add_block();
        let ender = self.builder.add_block();

        self.builder.jump((head, [start]));

        self.builder.select_block(head);
        let i = self.builder.add_new_block_param(ty);
        self.builder.store(counter, i);
        let c = cmp(&mut self.builder, i, end);
        self.builder.branch(c, body, ender);

        self.builder.select_block(body);
        self.gen_expr(b);
        let i = self.builder.add(i, 1);
        self.builder.jump((head, [i]));

        self.builder.select_block(ender);

        Value::Void
    }

    fn gen_range(&mut self, range: &Range) -> (Value, Value) {
        let (min, max) = self.int_min_max(range.ty);
        let ity = self.make_ir_int_ty(range.ty);
        let min = Value::Int(min, ity);
        let max = Value::Int(max, ity);

        let min = range
            .lower
            .as_ref()
            .map(|l| self.gen_expr(l).into())
            .unwrap_or(min);
        let max = range
            .upper
            .as_ref()
            .map(|l| self.gen_expr(l).into())
            .unwrap_or(max);

        let max = match range.mode {
            cle_parser::ast::RangeMode::Exclusive => max,
            cle_parser::ast::RangeMode::Inclusive => self.builder.add(max, 1).into(),
            cle_parser::ast::RangeMode::Length => self.builder.add(min, max).into(),
        };

        (min, max)
    }
    fn int_min_max(&self, ty: IntTy) -> (i64, i64) {
        assert_eq!(self.sym.target, Target::LINUX_X64);

        match ty {
            IntTy::U8 => (u8::MIN as i64, u8::MAX as i64),
            IntTy::U16 => (u16::MIN as i64, u16::MAX as i64),
            IntTy::U32 => (u32::MIN as i64, u32::MAX as i64),
            IntTy::U64 => (u64::MIN as i64, u64::MAX as i64),
            IntTy::USIZE => (u64::MIN as i64, u64::MAX as i64),
            IntTy::UPTR => (u64::MIN as i64, u64::MAX as i64),
            IntTy::I8 => (i8::MIN as i64, i8::MAX as i64),
            IntTy::I16 => (i16::MIN as i64, i16::MAX as i64),
            IntTy::I32 => (i32::MIN as i64, i32::MAX as i64),
            IntTy::I64 => (i64::MIN as i64, i64::MAX as i64),
            IntTy::ISIZE => (i64::MIN as i64, i64::MAX as i64),
            IntTy::IPTR => (i64::MIN as i64, i64::MAX as i64),
        }
    }

    fn make_ir_ty(&mut self, ty: &Ty) -> ETy {
        match ty {
            Ty::Error => ETy::Void,
            Ty::Never => ETy::Void,
            Ty::Unit => ETy::Void,
            Ty::Bool => ETy::Bool,
            &Ty::Int(int_ty) => ETy::Int(self.make_ir_int_ty(int_ty)),
            Ty::Array(arr) => {
                let size = arr.size;
                let element = self.make_ir_ty(&arr.element);
                self.builder.create_arr_ty(element, size).into()
            }
            Ty::Slice(_) => unreachable!(),
            Ty::Ptr(ptr) => {
                if ptr.pointee.has_size() {
                    ETy::Ptr
                } else {
                    self.fat_ptr.into()
                }
            }
            Ty::Fun(_) => ETy::Ptr,
        }
    }
    fn make_ir_int_ty(&self, ty: IntTy) -> ITy {
        match (self.sym.target, ty) {
            (_, IntTy::U8 | IntTy::I8) => ITy::I8,
            (_, IntTy::U16 | IntTy::I16) => ITy::I16,
            (_, IntTy::U32 | IntTy::I32) => ITy::I32,
            (_, IntTy::U64 | IntTy::I64) => ITy::I64,
            (Target::LINUX_X64, IntTy::USIZE | IntTy::ISIZE | IntTy::UPTR | IntTy::IPTR) => {
                ITy::I64
            }
        }
    }
    fn int_rank(&self, int: IntTy) -> u8 {
        match self.make_ir_int_ty(int) {
            ITy::I8 => 1,
            ITy::I16 => 2,
            ITy::I32 => 3,
            ITy::I64 => 4,
        }
    }
    fn mangle_ty(&self, ty: &Ty) -> String {
        let ty = self.mangle_ty_prime(ty);
        format!("TY{ty}")
    }
    fn mangle_ty_prime(&self, ty: &Ty) -> String {
        let str = match &ty {
            Ty::Error => format!("error"),
            Ty::Never => format!("never"),
            Ty::Bool => format!("bool"),
            Ty::Unit => format!("unit"),
            Ty::Int(IntTy::U8) => format!("u8"),
            Ty::Int(IntTy::U16) => format!("u16"),
            Ty::Int(IntTy::U32) => format!("u32"),
            Ty::Int(IntTy::U64) => format!("u64"),
            Ty::Int(IntTy::USIZE) => format!("usize"),
            Ty::Int(IntTy::UPTR) => format!("uptr"),
            Ty::Int(IntTy::I8) => format!("i8"),
            Ty::Int(IntTy::I16) => format!("i16"),
            Ty::Int(IntTy::I32) => format!("i32"),
            Ty::Int(IntTy::I64) => format!("i64"),
            Ty::Int(IntTy::ISIZE) => format!("isize"),
            Ty::Int(IntTy::IPTR) => format!("iptr"),
            Ty::Array(arr) => {
                let element = self.mangle_ty_prime(&arr.element);
                format!("arr{}_{element}", arr.size)
            }
            Ty::Slice(slice) => {
                let element = self.mangle_ty_prime(&slice.element);
                format!("slice_{element}")
            }
            Ty::Ptr(ptr) => {
                let m = if ptr.mutable { "m" } else { "" };
                let pointee = self.mangle_ty_prime(&ptr.pointee);
                format!("ptr{m}_{pointee}")
            }
            Ty::Fun(_fun) => todo!(),
        };
        let len = str.len();
        format!("{len}{str}")
    }

    fn get_print_fun(&mut self, ty: &Ty) -> FunID {
        if let Some(&fid) = self.print_funs.get(ty) {
            return fid;
        }

        let name = self.mangle_ty(ty);
        let fid = self
            .builder
            .create_fun(format!("_CLEprint{name}"), ETy::Void);
        self.builder.set_fun_cc(fid, CallConv::Simple);

        self.print_funs.insert(ty.clone(), fid);
        fid
    }
    fn gen_print_fun(&mut self, ty: &Ty, fid: FunID) {
        self.builder.select_fun(fid);
        let ety = self.make_ir_ty(ty);
        let value = self.builder.add_new_param(ety);

        let entry = self.builder.add_block();
        self.builder.set_entry_point(entry);

        self.builder.select_block(entry);

        match ty {
            &Ty::Int(int) => self.print_int(value, int),
            Ty::Ptr(ptr) => match &*ptr.pointee {
                Ty::Slice(sli) if *sli.element == Ty::Int(IntTy::U8) => {
                    let ptr = self.builder.get_member(value, 0).into();
                    let len = self.builder.get_member(value, 1).into();
                    let stdout = Value::from(1u64);
                    let write = Value::from(1u64);
                    self.builder
                        .syscall_x64_linux(ITy::I64, write, [stdout, ptr, len]);
                }
                _ => todo!(),
            },
            _ => todo!(),
        }

        self.builder.ret(());
    }
}
