use std::ops::Index;

use crate::{
    sym::{Sym, target::LINUX_X64},
    tys::{int_tys::IntTy, layout::TyLayout},
    util::intern::Intern,
};

pub mod int_tys;
pub mod layout;

pub struct Tys {
    funs: Intern<FunTy>,
}
impl Tys {
    pub fn new() -> Self {
        Self {
            funs: Intern::new(),
        }
    }

    pub fn add_fun(&mut self, fun_ty: FunTy) -> FunTyID {
        let index = self.funs.insert(fun_ty);
        FunTyID(index)
    }
}
impl Index<FunTyID> for Tys {
    type Output = FunTy;
    fn index(&self, index: FunTyID) -> &Self::Output {
        &self.funs[index.0]
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    Error,
    Never,
    Unit,
    Int(IntTy),
    Fun(FunTyID),
}
impl Ty {
    pub fn layout(self, sym: &Sym, tys: &Tys) -> TyLayout {
        match self {
            Self::Error => TyLayout::new(0, 1),
            Self::Never => TyLayout::new(0, 1),
            Self::Unit => TyLayout::new(0, 1),
            Self::Int(int) => int.layout(sym.target()),
            Self::Fun(id) => tys[id].layout(sym, tys),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FunTy {
    pub params: Vec<Ty>,
    pub ret: Ty,
}
impl FunTy {
    pub fn new(params: Vec<Ty>, ret: Ty) -> Self {
        Self { params, ret }
    }
    pub fn layout(&self, sym: &Sym, _tys: &Tys) -> TyLayout {
        assert_eq!(sym.target(), LINUX_X64);
        TyLayout::new(8, 8)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct FunTyID(usize);
