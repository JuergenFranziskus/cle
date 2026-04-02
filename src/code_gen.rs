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
    etree::{BinaryOp, ETree, Expr, ExprKind, FunDef},
    sym::{Sym, Var},
    ty::{IntTy, Ty},
};

pub struct CodeGen<'a> {
    sym: Rc<Sym>,
    builder: Builder<'a>,
    funs: HashMap<usize, FunID>,
    newline: Option<GlobalID>,
    print_buffer: Option<GlobalID>,
    vars: HashMap<usize, VarID>,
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
        }
    }

    pub fn gen_code(&mut self, etree: &ETree) {
        self.init_globals();
        self.register_funs(etree);
        self.gen_funs(etree);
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

        self.register_vars(fun);

        let entry = self.builder.add_block();
        self.builder.set_entry_point(entry);
        self.builder.select_block(entry);

        let value = self.gen_expr(&fun.body);
        self.builder.ret(value);
    }
    fn register_vars(&mut self, fun: &FunDef) {
        let vars = fun.fun.vars();
        for var in vars.iter() {
            let ty = self.make_ir_ty(&var.ty);
            let vid = self.builder.add_var(ty);
            self.vars.insert(var.id, vid);
        }
    }

    fn gen_expr(&mut self, expr: &Expr) -> RegID {
        match &expr.kind {
            ExprKind::Unit => self.builder.set(()),
            ExprKind::Error => {
                let ty = self.make_ir_ty(&expr.ty);
                self.builder.set_poison(ty)
            }
            ExprKind::CastNever(inner) => {
                let _ = self.gen_expr(inner);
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
            ExprKind::Binary(BinaryOp::Add, a, b) => {
                self.gen_arith_expr(a, b, |s, a, b| s.builder.add(a, b))
            }
            ExprKind::Binary(BinaryOp::Sub, a, b) => {
                self.gen_arith_expr(a, b, |s, a, b| s.builder.sub(a, b))
            }
            ExprKind::Binary(BinaryOp::Mul, a, b) => {
                self.gen_arith_expr(a, b, |s, a, b| s.builder.mul(a, b))
            }
            ExprKind::Binary(BinaryOp::Div, a, b) => self.gen_div_expr(a, b),
            ExprKind::Binary(BinaryOp::Mod, a, b) => self.gen_mod_expr(a, b),
            ExprKind::Print(a) => self.gen_print_expr(a),
            ExprKind::Println(a) => self.gen_println_expr(a),
            ExprKind::Var(var) => self.gen_var_expr(var),
            ExprKind::Binary(BinaryOp::Assign, a, b) => self.gen_assign_expr(a, b),
            ExprKind::MakeRValue(a) => self.gen_make_rvalue_expr(a),
            ExprKind::Binary(BinaryOp::AssignAdd, a, b) => {
                self.gen_assign_arith_expr(a, b, |c, a, b| c.builder.add(a, b))
            }
            ExprKind::Binary(BinaryOp::AssignSub, a, b) => {
                self.gen_assign_arith_expr(a, b, |c, a, b| c.builder.add(a, b))
            }
            ExprKind::Binary(BinaryOp::AssignMul, a, b) => {
                self.gen_assign_arith_expr(a, b, |c, a, b| c.builder.add(a, b))
            }
            ExprKind::Binary(BinaryOp::AssignDiv, a, b) => self.gen_assign_div_expr(a, b),
            ExprKind::Binary(BinaryOp::AssignMod, a, b) => self.gen_assign_mod_expr(a, b),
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
        match a.ty {
            Ty::Int(ty) => self.print_int(value, ty),
            _ => todo!(),
        }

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
        let vid = self.vars[&var.id];
        self.builder.set_var_ptr(vid)
    }
    fn gen_assign_expr(&mut self, a: &Expr, b: &Expr) -> RegID {
        let ptr = self.gen_expr(a);
        let value = self.gen_expr(b);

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

    fn make_ir_ty(&self, ty: &Ty) -> ETy {
        match ty {
            Ty::Error => ETy::Void,
            Ty::Never => ETy::Void,
            Ty::Unit => ETy::Void,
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
}
