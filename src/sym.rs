use std::ops::{Index, IndexMut};

use crate::{sym::target::Target, tys::Ty};

pub mod target;

pub struct Sym {
    target: Target,
    funs: Vec<Fun>,
}
impl Sym {
    pub fn new(target: Target) -> Self {
        Self {
            target,
            funs: Vec::new(),
        }
    }

    pub fn target(&self) -> Target {
        self.target
    }

    pub fn add_fun(&mut self, name: String, ret_ty: Ty) -> FunID {
        let id = FunID(self.funs.len());
        self.funs.push(Fun::new(id, name, ret_ty));
        id
    }
}
impl Index<FunID> for Sym {
    type Output = Fun;
    fn index(&self, index: FunID) -> &Self::Output {
        &self.funs[index.0]
    }
}
impl IndexMut<FunID> for Sym {
    fn index_mut(&mut self, index: FunID) -> &mut Self::Output {
        &mut self.funs[index.0]
    }
}

pub struct Fun {
    id: FunID,
    name: String,
    ret_ty: Ty,
    entry: bool,
}
impl Fun {
    fn new(id: FunID, name: String, ret_ty: Ty) -> Self {
        Self {
            id,
            name,
            ret_ty,
            entry: false,
        }
    }

    pub fn id(&self) -> FunID {
        self.id
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn ret_ty(&self) -> Ty {
        self.ret_ty
    }

    pub fn set_entry(&mut self) {
        self.entry = true;
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct FunID(usize);
