use std::{
    collections::HashSet,
    ops::{Index, IndexMut},
};

use crate::{
    target::Target,
    types::{FuncTy, Ty},
};

pub struct Symbols {
    target: Target,
    funcs: Vec<Function>,
    vars: Vec<Variable>,
}
impl Symbols {
    pub fn new(target: Target) -> Self {
        Self {
            target,
            funcs: Vec::new(),
            vars: Vec::new(),
        }
    }

    pub fn target(&self) -> Target {
        self.target
    }

    pub fn func_ty(&self, fid: FuncID) -> Ty {
        let ret_ty = self[fid].ret_ty.clone();
        let param_tys = self[fid]
            .params
            .iter()
            .map(|p| self[p.var].ty.clone())
            .collect();
        Ty::Func(FuncTy {
            ret_ty: Box::new(ret_ty),
            param_tys,
        })
    }

    pub fn add_function(&mut self, name: impl Into<String>, ret_ty: impl Into<Ty>) -> FuncID {
        let id = FuncID(self.funcs.len());
        self.funcs.push(Function::new(id, name, ret_ty));
        id
    }
    pub fn add_var(&mut self, func: FuncID, name: impl Into<String>, ty: impl Into<Ty>) -> VarID {
        let id = VarID(self.vars.len());
        self.vars.push(Variable::new(id, func, name, ty));
        self[func].vars.insert(id);
        id
    }
}
impl Index<FuncID> for Symbols {
    type Output = Function;
    fn index(&self, index: FuncID) -> &Self::Output {
        &self.funcs[index.0]
    }
}
impl IndexMut<FuncID> for Symbols {
    fn index_mut(&mut self, index: FuncID) -> &mut Self::Output {
        &mut self.funcs[index.0]
    }
}
impl Index<VarID> for Symbols {
    type Output = Variable;
    fn index(&self, index: VarID) -> &Self::Output {
        &self.vars[index.0]
    }
}
impl IndexMut<VarID> for Symbols {
    fn index_mut(&mut self, index: VarID) -> &mut Self::Output {
        &mut self.vars[index.0]
    }
}

pub struct Function {
    pub id: FuncID,
    pub name: String,
    pub ret_ty: Ty,
    pub is_entry: bool,
    pub vars: HashSet<VarID>,
    pub params: Vec<FuncParam>,
}
impl Function {
    fn new(id: FuncID, name: impl Into<String>, ret_ty: impl Into<Ty>) -> Self {
        Self {
            id,
            name: name.into(),
            ret_ty: ret_ty.into(),
            is_entry: false,
            vars: HashSet::new(),
            params: Vec::new(),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct FuncID(usize);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FuncParam {
    pub func: FuncID,
    pub var: VarID,
}

pub struct Variable {
    pub id: VarID,
    pub function: FuncID,
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
}
impl Variable {
    fn new(id: VarID, function: FuncID, name: impl Into<String>, ty: impl Into<Ty>) -> Self {
        Self {
            id,
            function,
            name: name.into(),
            ty: ty.into(),
            mutable: false,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct VarID(usize);
