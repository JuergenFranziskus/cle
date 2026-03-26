use std::{cell::RefCell, rc::Rc};

use eir::target::Target;

use crate::ty::Ty;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sym {
    pub target: Target,
    funs: RefCell<Vec<Rc<Fun>>>,
}
impl Sym {
    pub fn new(target: Target) -> Self {
        Self {
            target,
            funs: RefCell::new(Vec::new()),
        }
    }
    pub fn add_fun(&self, name: String, ret_ty: Ty) -> Rc<Fun> {
        let mut funs = self.funs.borrow_mut();
        let id = funs.len();
        let fun = Rc::new(Fun::new(id, name, ret_ty));
        funs.push(Rc::clone(&fun));
        fun
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fun {
    pub id: usize,
    pub name: String,
    pub ret_ty: Ty,
}
impl Fun {
    fn new(id: usize, name: String, ret_ty: Ty) -> Self {
        Self { id, name, ret_ty }
    }
}
