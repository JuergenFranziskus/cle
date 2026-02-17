use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

use crate::{
    sym::target::Target,
    ty::{FunTy, Ty},
};

pub mod target;

pub struct Sym {
    pub target: Target,

    funs: RefCell<Vec<Rc<Fun>>>,
    vars: RefCell<Vec<Rc<Var>>>,
}
impl Sym {
    pub fn new(target: Target) -> Self {
        Self {
            target,
            funs: RefCell::new(Vec::new()),
            vars: RefCell::new(Vec::new()),
        }
    }

    pub fn add_fun(&self, name: String, ret_ty: Ty, is_entry: bool) -> Rc<Fun> {
        let mut funs = self.funs.borrow_mut();
        let id = funs.len();
        let fun = Rc::new(Fun::new(id, name, ret_ty, is_entry));
        funs.push(Rc::clone(&fun));
        fun
    }
    pub fn add_var(&self, name: String, ty: Ty, mutable: bool, fun: Rc<Fun>) -> Rc<Var> {
        let mut vars = self.vars.borrow_mut();
        let id = vars.len();
        let var = Rc::new(Var::new(id, name, ty, mutable, Rc::downgrade(&fun)));
        vars.push(Rc::clone(&var));
        fun.vars.borrow_mut().push(Rc::clone(&var));

        var
    }
}

#[derive(Clone, Debug)]
pub struct Fun {
    pub id: usize,
    pub name: String,
    pub ret_ty: Ty,
    pub is_entry: bool,
    pub params: RefCell<Vec<Rc<Var>>>,
    pub vars: RefCell<Vec<Rc<Var>>>,
}
impl Fun {
    fn new(id: usize, name: String, ret_ty: Ty, is_entry: bool) -> Self {
        Self {
            id,
            name,
            ret_ty,
            is_entry,
            params: RefCell::new(Vec::new()),
            vars: RefCell::new(Vec::new()),
        }
    }

    pub fn fun_ty(&self) -> FunTy {
        let ret_ty = self.ret_ty.clone();
        let param_tys = self.params.borrow().iter().map(|p| p.ty.clone()).collect();
        FunTy::new(param_tys, ret_ty)
    }
}

#[derive(Clone, Debug)]
pub struct Var {
    pub id: usize,
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
    pub fun: Weak<Fun>,
}
impl Var {
    fn new(id: usize, name: String, ty: Ty, mutable: bool, fun: Weak<Fun>) -> Self {
        Self {
            id,
            name,
            ty,
            mutable,
            fun,
        }
    }
}
