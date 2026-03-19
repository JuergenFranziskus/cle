use std::{cell::RefCell, rc::Rc};

use crate::ty::Ty;

pub struct Sym {
    funs: RefCell<Vec<Rc<Fun>>>,
}
impl Sym {
    pub fn new() -> Self {
        Self {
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
