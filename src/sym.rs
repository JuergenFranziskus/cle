use std::{
    cell::{Ref, RefCell},
    rc::{Rc, Weak},
};

use eir::target::Target;

use crate::ty::Ty;

#[derive(Clone, Debug)]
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
    pub fn add_fun(&self, name: String, ret_ty: Ty) -> Rc<Fun> {
        let mut funs = self.funs.borrow_mut();
        let id = funs.len();
        let fun = Rc::new(Fun::new(id, name, ret_ty));
        funs.push(Rc::clone(&fun));
        fun
    }
    pub fn add_var(&self, fun: &Rc<Fun>, name: String, ty: Ty, mutable: bool) -> Rc<Var> {
        let mut vars = self.vars.borrow_mut();

        let id = vars.len();
        let var = Rc::new(Var::new(id, Rc::downgrade(fun), name, ty, mutable));
        fun.vars.borrow_mut().push(Rc::clone(&var));
        vars.push(Rc::clone(&var));

        var
    }
    pub fn add_param(&self, fun: &Rc<Fun>, name: String, ty: Ty, mutable: bool) -> Rc<Var> {
        let var = self.add_var(fun, name, ty, mutable);

        fun.params.borrow_mut().push(Rc::clone(&var));
        var
    }
}

#[derive(Clone, Debug)]
pub struct Fun {
    pub id: usize,
    pub name: String,
    pub ret_ty: Ty,
    vars: RefCell<Vec<Rc<Var>>>,
    params: RefCell<Vec<Rc<Var>>>,
}
impl Fun {
    fn new(id: usize, name: String, ret_ty: Ty) -> Self {
        Self {
            id,
            name,
            ret_ty,
            vars: RefCell::new(Vec::new()),
            params: RefCell::new(Vec::new()),
        }
    }

    pub fn vars(&self) -> Ref<Vec<Rc<Var>>> {
        self.vars.borrow()
    }
    pub fn params(&self) -> Ref<Vec<Rc<Var>>> {
        self.params.borrow()
    }
}

#[derive(Clone, Debug)]
pub struct Var {
    pub id: usize,
    pub fun: Weak<Fun>,
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
}
impl Var {
    fn new(id: usize, fun: Weak<Fun>, name: String, ty: Ty, mutable: bool) -> Self {
        Self {
            id,
            fun,
            name,
            ty,
            mutable,
        }
    }
}
