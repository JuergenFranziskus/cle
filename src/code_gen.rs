use std::{collections::HashMap, rc::Rc};

use eir::{
    frontend::{
        builder::{Builder, Value},
        function::{CallConv, FunID},
        global::GlobalID,
        module::Module,
        register::{RegID, VarID},
        types::{ITy, Ty as ETy},
    },
    target::Target,
};

use crate::{
    etree::{BinOp, ETree, Expr, ExprKind, FunDef},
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
}
impl<'a> CodeGen<'a> {
    pub fn new(sym: Rc<Sym>, module: &'a mut Module) -> Self {
        Self {
            sym,
            builder: Builder::new(module),
            funs: HashMap::new(),
            newline: None,
            print_buffer: None,
            vars: HashMap::new(),
            print_funs: HashMap::new(),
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
                ITy::I64 => ret,
                _ => self.builder.sext(ITy::I64, ret),
            }
        } else {
            self.builder.set(0i64)
        };
        let code = self.builder.set(60i64);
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

        self.register_vars(fun);

        let value = self.gen_expr(&fun.body);
        self.builder.ret(value);
    }
    fn register_vars(&mut self, fun: &FunDef) {
        let vars = fun.fun.vars();
        for var in vars.iter() {
            let ty = self.make_ir_ty(&var.ty);
            let vid = self.builder.add_var(ty);
            let ptr = self.builder.set_var_ptr(vid);
            self.vars.insert(var.id, ptr);
        }
    }

    fn gen_expr(&mut self, expr: &Expr) -> RegID {
        match &expr.kind {
            ExprKind::Unit => self.builder.set(()),
            ExprKind::Error => {
                let ty = self.make_ir_ty(&expr.ty);
                self.builder.set_poison(ty)
            }
            &ExprKind::Int(value) => {
                let Ty::Int(int) = expr.ty else {
                    unreachable!()
                };
                let ty = self.make_ir_int_ty(int);
                let value = Value::Int(value as i64, ty);
                self.builder.set(value)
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
                self.gen_assign_arith_expr(a, b, |c, a, b| c.builder.add(a, b))
            }
            ExprKind::Binary(BinOp::AssignMul, a, b) => {
                self.gen_assign_arith_expr(a, b, |c, a, b| c.builder.add(a, b))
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
            or => todo!("cannot compile {or:?}"),
        }
    }
    fn gen_arith_expr(
        &mut self,
        a: &Expr,
        b: &Expr,
        make: fn(&mut Self, RegID, RegID) -> RegID,
    ) -> RegID {
        let l = self.gen_expr(a);
        let r = self.gen_expr(b);

        if a.ty.is_never() || b.ty.is_never() {
            return self.make_never_value();
        }

        let at = a.ty.as_int();
        let bt = b.ty.as_int();

        let r = self.convert_int(r, bt, at);

        make(self, l, r)
    }
    fn gen_div_expr(&mut self, a: &Expr, b: &Expr) -> RegID {
        let l = self.gen_expr(a);
        let r = self.gen_expr(b);

        if a.ty.is_never() || b.ty.is_never() {
            return self.make_never_value();
        }

        let at = a.ty.as_int();
        let bt = b.ty.as_int();

        let r = self.convert_int(r, bt, at);

        if at.signed {
            self.builder.idiv(l, r)
        } else {
            self.builder.udiv(l, r)
        }
    }
    fn gen_mod_expr(&mut self, a: &Expr, b: &Expr) -> RegID {
        let l = self.gen_expr(a);
        let r = self.gen_expr(b);

        if a.ty.is_never() || b.ty.is_never() {
            return self.make_never_value();
        }

        let at = a.ty.as_int();
        let bt = b.ty.as_int();

        let r = self.convert_int(r, bt, at);

        if at.signed {
            self.builder.imod(l, r)
        } else {
            self.builder.umod(l, r)
        }
    }
    fn gen_print_expr(&mut self, a: &Expr) -> RegID {
        let value = self.gen_expr(a);
        if a.ty.is_never() {
            return self.make_never_value();
        }

        let fun = self.get_print_fun(&a.ty);
        self.builder.call(fun, [value]);

        self.builder.set(())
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
        let count = self.builder.set(0u64);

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

        self.builder.jump((gen_digits, [abs_a, buff_ptr, count]));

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
        let stdout = self.builder.set(1u64);
        let write = self.builder.set(1u64);

        self.builder
            .syscall_x64_linux(ITy::I64, write, [stdout, buff_ptr, count]);
    }
    fn gen_println_expr(&mut self, a: &Expr) -> RegID {
        let ret = self.gen_print_expr(a);
        if a.ty.is_never() {
            return ret;
        }

        assert_eq!(self.sym.target, Target::LINUX_X64); // just handle this one for now

        let newline = self.newline.unwrap();
        let newline = self.builder.set_global_ptr(newline);
        let stdout = self.builder.set(1u64);
        let len = self.builder.set(1u64);
        let write = self.builder.set(1u64);

        self.builder
            .syscall_x64_linux(ITy::I64, write, [stdout, newline, len]);

        ret
    }
    fn convert_int(&mut self, r: RegID, from: IntTy, to: IntTy) -> RegID {
        let at = to;
        let bt = from;

        let aet = self.make_ir_int_ty(at);

        let r = if self.int_rank(at) > self.int_rank(bt) {
            if bt.signed {
                self.builder.sext(aet, r)
            } else {
                self.builder.zext(aet, r)
            }
        } else if self.int_rank(at) < self.int_rank(bt) {
            self.builder.trunc(aet, r)
        } else {
            r
        };
        r
    }
    fn make_never_value(&mut self) -> RegID {
        self.builder.set_poison(ETy::Void)
    }
    fn gen_var_expr(&mut self, var: &Var) -> RegID {
        self.vars[&var.id]
    }
    fn gen_assign_expr(&mut self, a: &Expr, b: &Expr) -> RegID {
        let ptr = self.gen_expr(a);
        let value = self.gen_expr(b);

        if a.ty.is_never() || b.ty.is_never() {
            return self.make_never_value();
        }

        self.builder.store(ptr, value);

        self.builder.set(())
    }
    fn gen_make_rvalue_expr(&mut self, a: &Expr) -> RegID {
        let ptr = self.gen_expr(a);
        let ty = self.make_ir_ty(&a.ty);
        self.builder.load(ty, ptr)
    }
    fn gen_assign_arith_expr(
        &mut self,
        a: &Expr,
        b: &Expr,
        make: fn(&mut Self, RegID, RegID) -> RegID,
    ) -> RegID {
        let ptr = self.gen_expr(a);
        let r = self.gen_expr(b);

        if a.ty.is_never() || b.ty.is_never() {
            return self.make_never_value();
        }

        let at = a.ty.as_int();
        let bt = b.ty.as_int();

        let at_ir = self.make_ir_int_ty(at);

        let r = self.convert_int(r, bt, at);
        let l = self.builder.load(at_ir, ptr);
        let res = make(self, l, r);
        self.builder.store(ptr, res);

        self.builder.set(())
    }
    fn gen_assign_div_expr(&mut self, a: &Expr, b: &Expr) -> RegID {
        let ptr = self.gen_expr(a);
        let r = self.gen_expr(b);

        if a.ty.is_never() || b.ty.is_never() {
            return self.make_never_value();
        }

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

        self.builder.set(())
    }
    fn gen_assign_mod_expr(&mut self, a: &Expr, b: &Expr) -> RegID {
        let ptr = self.gen_expr(a);
        let r = self.gen_expr(b);

        if a.ty.is_never() || b.ty.is_never() {
            return self.make_never_value();
        }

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

        self.builder.set(())
    }
    fn gen_while_expr(&mut self, c: &Expr, b: &Expr) -> RegID {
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
        self.builder.set(())
    }
    fn gen_cmp_expr(
        &mut self,
        a: &Expr,
        b: &Expr,
        bound: bool,
        make: [fn(&mut Builder<'a>, RegID, RegID) -> RegID; 2],
    ) -> RegID {
        let mut l = self.gen_expr(a);
        let mut r = self.gen_expr(b);

        if a.ty.is_never() || b.ty.is_never() {
            return self.make_never_value();
        }

        let mut at = a.ty.as_int();
        let mut bt = b.ty.as_int();

        if at == bt && at.signed {
            return make[0](&mut self.builder, l, r);
        } else if at == bt {
            return make[1](&mut self.builder, l, r);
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
        ret
    }
    fn gen_if_expr(&mut self, c: &Expr, t: &Expr, f: &Expr) -> RegID {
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

        ret
    }
    fn gen_cast_never(&mut self, to: &Ty, a: &Expr) -> RegID {
        let _ = self.gen_expr(a);
        let ty = self.make_ir_ty(to);
        self.builder.set_poison(ty)
    }
    fn gen_equal_expr(&mut self, a: &Expr, b: &Expr, ne: bool) -> RegID {
        let l = self.gen_expr(a);
        let r = self.gen_expr(b);

        let op = if ne {
            Builder::test_ne
        } else {
            Builder::test_eq
        };

        if a.ty.is_never() || b.ty.is_never() {
            return self.make_never_value();
        }

        match (&a.ty, &b.ty) {
            (Ty::Bool, Ty::Bool) => op(&mut self.builder, l, r),
            (Ty::Int(at), Ty::Int(bt)) if at == bt => op(&mut self.builder, l, r),
            _ => todo!(),
        }
    }
    fn gen_and_expr(&mut self, a: &Expr, b: &Expr) -> RegID {
        let eval_b = self.builder.add_block();
        let end = self.builder.add_block();

        let l = self.gen_expr(a);
        self.builder.branch(l, eval_b, (end, [Value::from(false)]));

        self.builder.select_block(eval_b);
        let r = self.gen_expr(b);
        self.builder.jump((end, [r]));

        self.builder.select_block(end);
        let ret = self.builder.add_new_block_param(ETy::Bool);
        ret
    }
    fn gen_or_expr(&mut self, a: &Expr, b: &Expr) -> RegID {
        let eval_b = self.builder.add_block();
        let end = self.builder.add_block();

        let l = self.gen_expr(a);
        self.builder.branch(l, (end, [Value::from(true)]), eval_b);

        self.builder.select_block(eval_b);
        let r = self.gen_expr(b);
        self.builder.jump((end, [r]));

        self.builder.select_block(end);
        let ret = self.builder.add_new_block_param(ETy::Bool);
        ret
    }

    fn make_ir_ty(&self, ty: &Ty) -> ETy {
        match ty {
            Ty::Error => ETy::Void,
            Ty::Never => ETy::Void,
            Ty::Unit => ETy::Void,
            Ty::Bool => ETy::Bool,
            &Ty::Int(int_ty) => ETy::Int(self.make_ir_int_ty(int_ty)),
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
        match ty {
            Ty::Error => format!("TYerror"),
            Ty::Never => format!("TYnever"),
            Ty::Bool => format!("TYbool"),
            Ty::Unit => format!("TYunit"),
            Ty::Int(IntTy::U8) => format!("TYu8"),
            Ty::Int(IntTy::U16) => format!("TYu16"),
            Ty::Int(IntTy::U32) => format!("TYu32"),
            Ty::Int(IntTy::U64) => format!("TYu64"),
            Ty::Int(IntTy::USIZE) => format!("TYusize"),
            Ty::Int(IntTy::UPTR) => format!("TYuptr"),
            Ty::Int(IntTy::I8) => format!("TYi8"),
            Ty::Int(IntTy::I16) => format!("TYi16"),
            Ty::Int(IntTy::I32) => format!("TYi32"),
            Ty::Int(IntTy::I64) => format!("TYi64"),
            Ty::Int(IntTy::ISIZE) => format!("TYisize"),
            Ty::Int(IntTy::IPTR) => format!("TYiptr"),
        }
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
            _ => todo!(),
        }

        self.builder.ret(());
    }
}
