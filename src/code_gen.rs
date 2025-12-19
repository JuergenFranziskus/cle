use std::{
    collections::HashMap,
    io::{self},
    ops::{Index, Range},
};

use x86_writer::{
    memory::Mem,
    operand::OperandSize,
    register::{AL, AX, EAX, EDI, EDX, RAX, RBP, RBX, RDI, RDX, RSP, Reg, RegName, RegSize},
    writer::X86Writer,
};

use crate::{
    expr_tree::{Expr, ExprKind, ExprTree, Func, ValueKind},
    symbols::{FuncID, Symbols, VarID},
    target::LINUX_X86_64,
    types::{Align, FuncTy, IntKind, IntTy, Layout, Ty},
};

pub struct CodeGen<O> {
    out: O,
    main_entry_point: Option<FuncID>,

    rsp_offset: i64,
    stack_slots: HashMap<i64, i64>,
    free_ranges: Vec<Range<i64>>,

    vars: HashMap<VarID, Mem<'static>>,
}
impl<O: X86Writer> CodeGen<O> {
    pub fn new(out: O) -> Self {
        Self {
            out,
            main_entry_point: None,

            rsp_offset: 0,
            stack_slots: HashMap::new(),
            free_ranges: Vec::new(),

            vars: HashMap::new(),
        }
    }

    pub fn gen_code(&mut self, tree: &ExprTree, sym: &Symbols) -> io::Result<()> {
        self.out.emit_preamble()?;

        self.out.text_section()?;
        for func in &tree.funcs {
            self.gen_func(func, sym)?;
        }
        self.gen_entry_point(sym)?;

        Ok(())
    }

    fn gen_entry_point(&mut self, sym: &Symbols) -> io::Result<()> {
        self.out.spacing()?;
        self.init_new_func();
        let fid = self.main_entry_point.unwrap();

        self.out.global("_start")?;
        self.out.label("_start")?;
        self.out.push(0)?;
        self.out.mov(RBP, 0)?;
        self.emit_prolog()?;

        let function = Expr {
            ty: sym.func_ty(fid),
            vkind: ValueKind::RValue,
            kind: ExprKind::Func(fid),
        };
        let call = Expr {
            ty: sym[fid].ret_ty.clone(),
            vkind: ValueKind::RValue,
            kind: ExprKind::Call(Box::new(function), Vec::new()),
        };

        if let Ty::Int(_t) = sym[fid].ret_ty {
            self.gen_expr(&call, sym, Tgt::Reg(RegName::DI))?;
        } else {
            self.gen_expr(&call, sym, Tgt::Void)?;
            self.out.xor(EDI, EDI)?;
        }

        self.out.mov(EAX, 60)?;
        self.out.syscall()?;

        Ok(())
    }

    fn gen_func(&mut self, f: &Func, sym: &Symbols) -> io::Result<()> {
        self.out.spacing()?;
        self.init_new_func();

        let fid = f.id;
        let func = &sym[fid];
        if func.is_entry && func.name == "main" {
            self.main_entry_point = Some(fid);
        }

        let name = self.mangle_func_name(fid, sym);
        self.out.global(&name)?;
        self.out.label(&name)?;

        self.emit_prolog()?;
        self.register_parameters(fid, sym);
        self.alloc_vars(fid, sym)?;

        let ret = RDI.mem();
        self.gen_expr(&f.body, sym, Tgt::Mem(ret))?;

        self.emit_epilog()?;

        Ok(())
    }
    fn init_new_func(&mut self) {
        self.stack_slots.clear();
        self.free_ranges.clear();
        self.rsp_offset = 0;

        self.vars.clear();
    }
    fn emit_prolog(&mut self) -> io::Result<()> {
        self.out.push(RBP)?;
        self.out.mov(RBP, RSP)?;
        Ok(())
    }
    fn register_parameters(&mut self, fid: FuncID, sym: &Symbols) {
        let Ty::Func(func_ty) = sym.func_ty(fid) else {
            unreachable!()
        };
        let (_layout, offsets) = self.get_staging_layout(&func_ty, sym);

        let func = &sym[fid];
        for (param, &offset) in func.params.iter().zip(&offsets) {
            self.vars.insert(param.var, RDI.mem() + offset);
        }
    }
    fn alloc_vars(&mut self, fid: FuncID, sym: &Symbols) -> io::Result<()> {
        for &var in &sym[fid].vars {
            if self.vars.contains_key(&var) {
                continue;
            } // The parameters have already been registers in Self::register_parameters

            let layout = sym[var].ty.layout(sym);
            self.out
                .comment(&format!("Allocate space for variable {}", sym[var].name))?;
            let offset = self.alloca(layout)?;
            self.vars.insert(var, offset);

            self.out.spacing()?;
        }

        Ok(())
    }
    fn emit_epilog(&mut self) -> io::Result<()> {
        self.out.mov(RSP, RBP)?;
        self.out.pop(RBP)?;
        self.out.ret()?;
        Ok(())
    }

    fn gen_expr(&mut self, expr: &Expr, sym: &Symbols, tgt: Tgt) -> io::Result<()> {
        match &expr.kind {
            &ExprKind::Decimal(value) => self.gen_decimal_expr(&expr.ty, value, sym, tgt),
            ExprKind::Block { statements, value } => {
                self.gen_block_expr(statements, value, sym, tgt)
            }
            ExprKind::Call(lhs, args) => self.gen_call_expr(lhs, args, sym, tgt),
            &ExprKind::Var(vid) => self.gen_var_expr(vid, sym, tgt),
            ExprKind::MakeRValue(expr) => self.gen_make_rvalue_expr(expr, sym, tgt),
            ExprKind::Add(lhs, rhs) => self.gen_add_expr(lhs, rhs, sym, tgt),
            ExprKind::Subtract(lhs, rhs) => self.gen_subtract_expr(lhs, rhs, sym, tgt),
            ExprKind::Multiply(lhs, rhs) => self.gen_multiply_expr(lhs, rhs, sym, tgt),
            _ => todo!(),
        }
    }
    fn gen_decimal_expr(
        &mut self,
        ty: &Ty,
        value: i128,
        _sym: &Symbols,
        tgt: Tgt,
    ) -> io::Result<()> {
        let value: i64 = value.try_into().unwrap();
        let &Ty::Int(t) = ty else { unreachable!() };
        let size = size_for_int(t);
        match tgt {
            Tgt::Void => (),
            Tgt::Reg(reg) => self.out.mov(reg.with_size(size), value)?,
            Tgt::Mem(mem) => {
                if size != RegSize::QWord {
                    self.out.mov(mem, value)?;
                } else {
                    self.out.mov(RAX, value)?;
                    self.out.mov(mem, RAX)?;
                }
            }
        }

        Ok(())
    }
    fn gen_block_expr(
        &mut self,
        statements: &[Expr],
        value: &Expr,
        sym: &Symbols,
        tgt: Tgt,
    ) -> io::Result<()> {
        for statement in statements {
            self.gen_expr(statement, sym, Tgt::Void)?;
        }
        self.gen_expr(value, sym, tgt)?;

        Ok(())
    }
    fn gen_call_expr(
        &mut self,
        lhs: &Expr,
        args: &[Expr],
        sym: &Symbols,
        tgt: Tgt,
    ) -> io::Result<()> {
        let Ty::Func(func_ty) = &lhs.ty else {
            unreachable!()
        };
        let (layout, offsets) = self.get_staging_layout(func_ty, sym);
        let staging = self.alloca(layout)?;
        let save_rdi = self.alloca(Layout::new(8, 8))?;

        for (arg, offset) in args.iter().zip(offsets) {
            self.gen_expr(arg, sym, Tgt::Mem(staging + offset))?;
        }

        match lhs.kind {
            ExprKind::Func(fid) => {
                let name = self.mangle_func_name(fid, sym);
                self.out.mov(save_rdi, RDI)?;
                self.out.lea(RDI, staging)?;
                self.out.call(&name)?;
                self.out.mov(RDI, save_rdi)?;
            }
            _ => {
                self.gen_expr(lhs, sym, Tgt::Reg(RegName::A))?;
                self.out.mov(save_rdi, RDI)?;
                self.out.lea(RDI, staging)?;
                self.out.call(RAX)?;
                self.out.mov(RDI, save_rdi)?;
            }
        }

        let ret_layout = func_ty.ret_ty.layout(sym);
        self.mov_mem_to(tgt, staging, ret_layout)?;

        self.dealloca(save_rdi);
        self.dealloca(staging);

        Ok(())
    }
    fn gen_var_expr(&mut self, vid: VarID, _sym: &Symbols, tgt: Tgt) -> io::Result<()> {
        let mem = self.vars[&vid];

        match tgt {
            Tgt::Void => (),
            Tgt::Reg(reg) => {
                self.out.lea(reg.with_size(RegSize::QWord), mem)?;
            }
            Tgt::Mem(to) => {
                self.memcpy(to, mem, Layout::new(8, 8))?;
            }
        }

        Ok(())
    }
    fn gen_make_rvalue_expr(&mut self, expr: &Expr, sym: &Symbols, tgt: Tgt) -> io::Result<()> {
        self.gen_expr(expr, sym, Tgt::Reg(RegName::A))?;

        let layout = expr.ty.layout(sym);
        self.mov_mem_to(tgt, RAX.mem(), layout)?;

        Ok(())
    }
    fn gen_add_expr(&mut self, lhs: &Expr, rhs: &Expr, sym: &Symbols, tgt: Tgt) -> io::Result<()> {
        let right = self.alloca(rhs.ty.layout(sym))?;
        self.gen_expr(rhs, sym, Tgt::Mem(right))?;

        self.gen_expr(lhs, sym, Tgt::Reg(RegName::A))?;

        let Ty::Int(t) = lhs.ty else { unreachable!() };
        let size = size_for_int(t);

        let a = RAX.with_size(size);
        self.out.add(a, right)?;

        self.mov_reg_to(tgt, a)?;

        self.dealloca(right);

        Ok(())
    }
    fn gen_subtract_expr(
        &mut self,
        lhs: &Expr,
        rhs: &Expr,
        sym: &Symbols,
        tgt: Tgt,
    ) -> io::Result<()> {
        let right = self.alloca(rhs.ty.layout(sym))?;
        self.gen_expr(rhs, sym, Tgt::Mem(right))?;

        self.gen_expr(lhs, sym, Tgt::Reg(RegName::A))?;

        let Ty::Int(t) = lhs.ty else { unreachable!() };
        let size = size_for_int(t);

        let a = RAX.with_size(size);
        self.out.sub(a, right)?;

        self.mov_reg_to(tgt, a)?;

        self.dealloca(right);

        Ok(())
    }
    fn gen_multiply_expr(
        &mut self,
        lhs: &Expr,
        rhs: &Expr,
        sym: &Symbols,
        tgt: Tgt,
    ) -> io::Result<()> {
        let Ty::Int(t) = lhs.ty else { unreachable!() };
        let size = size_for_int(t);

        if size == RegSize::Byte {
            return self.gen_multiply_byte_expr(lhs, rhs, sym, tgt);
        }

        let right = self.alloca(rhs.ty.layout(sym))?;
        self.gen_expr(rhs, sym, Tgt::Mem(right))?;

        self.gen_expr(lhs, sym, Tgt::Reg(RegName::A))?;

        let a = RAX.with_size(size);
        self.out.imul(a, right)?;

        self.mov_reg_to(tgt, a)?;

        self.dealloca(right);

        Ok(())
    }
    fn gen_multiply_byte_expr(
        &mut self,
        lhs: &Expr,
        rhs: &Expr,
        sym: &Symbols,
        tgt: Tgt,
    ) -> io::Result<()> {
        let divisor = self.alloca(Layout::new(1, 1))?;
        self.gen_expr(rhs, sym, Tgt::Mem(divisor))?;
        self.gen_expr(lhs, sym, Tgt::Reg(RegName::A))?;

        self.out.imul1(divisor + OperandSize::Byte)?;
        self.mov_reg_to(tgt, AL)?;

        self.dealloca(divisor);

        Ok(())
    }

    fn get_staging_layout(&self, func_ty: &FuncTy, sym: &Symbols) -> (Layout, Vec<i64>) {
        let ret_layout = func_ty.ret_ty.layout(sym);
        let mut total_size = ret_layout.size.unwrap().bytes();
        let mut max_align = ret_layout.align.bytes().max(16);

        let mut offsets = Vec::new();
        for param in &func_ty.param_tys {
            let var_layout = param.layout(sym);
            let var_size = var_layout.size.unwrap().bytes();
            let var_align = var_layout.align.bytes();

            max_align = max_align.max(var_align);
            while total_size % var_align != 0 {
                total_size += 1;
            }

            let offset = total_size;
            total_size += var_size;
            offsets.push(offset);
        }

        while total_size % max_align != 0 {
            total_size += 1;
        }
        let layout = Layout::new(total_size, max_align);

        (layout, offsets)
    }
    fn mangle_func_name(&self, fid: FuncID, sym: &Symbols) -> String {
        let name = &sym[fid].name;
        let size = name.len();
        format!("_CLE{size}{name}")
    }

    fn mov_mem_to(&mut self, to: Tgt, from: Mem, layout: Layout) -> io::Result<()> {
        match to {
            Tgt::Void => (),
            Tgt::Reg(reg) => {
                let size = size_for_layout(layout);
                self.out.mov(reg.with_size(size), from)?;
            }
            Tgt::Mem(mem) if mem != from => {
                self.memcpy(mem, from, layout)?;
            }
            _ => (),
        }

        Ok(())
    }
    fn mov_reg_to(&mut self, to: Tgt, from: Reg) -> io::Result<()> {
        match to {
            Tgt::Void => (),
            Tgt::Reg(reg) if reg != from.name() => {
                let to = reg.with_size(from.size());
                self.out.mov(to, from)?;
            }
            Tgt::Mem(mem) => {
                self.out.mov(mem, from)?;
            }
            _ => (),
        }

        Ok(())
    }

    fn alloca(&mut self, layout: Layout) -> io::Result<Mem<'static>> {
        let size = layout.size.unwrap().bytes();
        let align = layout.align.bytes();

        for (i, range) in self.free_ranges.iter().enumerate() {
            for offset in range.clone() {
                let is_aligned = offset % align == 0;
                let remaining_size = range.end - offset;
                let is_big_enough = remaining_size >= size;

                if is_aligned && is_big_enough {
                    let head = range.start..offset;
                    let tail = offset + size..range.end;

                    self.free_ranges.remove(i);
                    if head.start != head.end {
                        self.free_ranges.push(head);
                    }
                    if tail.start != tail.end {
                        self.free_ranges.push(tail);
                    }

                    self.sort_and_merge_free_ranges();

                    self.stack_slots.insert(offset, size);
                    return Ok(RBP.mem() + offset);
                }
            }
        }

        let mut total_size = size;
        while (self.rsp_offset - total_size) % align != 0 {
            total_size += 1;
        }

        self.rsp_offset -= total_size;
        self.out.add(RSP, -total_size)?;
        self.stack_slots.insert(self.rsp_offset, total_size);

        Ok(RBP.mem() + self.rsp_offset)
    }
    fn sort_and_merge_free_ranges(&mut self) {
        self.free_ranges.sort_by_key(|r| r.start);
        let mut i = 0;
        while i < self.free_ranges.len() - 1 {
            let j = i + 1;

            if self.free_ranges[i].end == self.free_ranges[j].end {
                let end = self.free_ranges[j].end;
                self.free_ranges.remove(j);
                self.free_ranges[i].end = end;
            }

            i += 1;
        }
    }
    fn dealloca(&mut self, mem: Mem) {
        let Some(RBP) = mem.base else { panic!() };
        let None = mem.index else { panic!() };
        let None = mem.label else { panic!() };

        let offset = mem.offset;
        let size = self.stack_slots.remove(&offset).unwrap();
        self.free_ranges.push(offset..offset + size);
        self.sort_and_merge_free_ranges();
    }
    fn memcpy(&mut self, to: Mem, from: Mem, layout: Layout) -> io::Result<()> {
        let size = layout.size.unwrap().bytes();
        let align = layout.align.bytes();

        let (reg, stride) = match align {
            1 => (AL, 1),
            2 => (AX, 2),
            4 => (EAX, 4),
            8.. => (RAX, 8),
            _ => unreachable!(),
        };

        for offset in (0..size).step_by(stride) {
            self.out.mov(reg, from + offset)?;
            self.out.mov(to + offset, reg)?;
        }

        Ok(())
    }
}

fn size_for_int(t: IntTy) -> RegSize {
    match t.kind {
        IntKind::Byte => RegSize::Byte,
        IntKind::TwoByte => RegSize::Word,
        IntKind::FourByte => RegSize::DWord,
        IntKind::EightByte => RegSize::QWord,
        IntKind::Size => RegSize::QWord,
        IntKind::Pointer => RegSize::QWord,
    }
}
fn size_for_layout(layout: Layout) -> RegSize {
    match (layout.size.unwrap().bytes(), layout.align.bytes()) {
        (1, 1) => RegSize::Byte,
        (2, 2) => RegSize::Word,
        (4, 4) => RegSize::DWord,
        (8, 8) => RegSize::QWord,
        _ => unreachable!(),
    }
}
fn fits_32_bit(value: i64) -> bool {
    let min = i32::MIN as i64;
    let max = i32::MAX as i64;
    let umax = u32::MAX as i64;

    (min <= value && value <= max) || (0 <= value && value <= umax)
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Tgt {
    Reg(RegName),
    Mem(Mem<'static>),
    Void,
}
