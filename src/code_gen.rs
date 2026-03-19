use std::{collections::HashMap, rc::Rc};

use eir::{
    frontend::{
        builder::{Builder, Value},
        function::{CallConv, FunID},
        module::Module,
        register::RegID,
        types::{ITy, Ty as ETy},
    },
    target::Target,
};

use crate::{
    etree::{ETree, Expr, ExprKind, FunDef},
    sym::Sym,
    ty::{IntTy, Ty},
};

pub struct CodeGen<'a> {
    sym: Rc<Sym>,
    builder: Builder<'a>,
    funs: HashMap<usize, FunID>,
}
impl<'a> CodeGen<'a> {
    pub fn new(sym: Rc<Sym>, module: &'a mut Module) -> Self {
        Self {
            sym,
            builder: Builder::new(module),
            funs: HashMap::new(),
        }
    }

    pub fn gen_code(&mut self, etree: &ETree) {
        self.register_funs(etree);
        self.gen_funs(etree);
        self.gen_entry_point(etree);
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
        let fid = self.funs[&fun.fun.id];
        self.builder.select_fun(fid);
        self.builder.set_cc(CallConv::Simple);
        let entry = self.builder.add_block();
        self.builder.set_entry_point(entry);
        self.builder.select_block(entry);

        let value = self.gen_expr(&fun.body);
        self.builder.ret(value);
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
        }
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
}
