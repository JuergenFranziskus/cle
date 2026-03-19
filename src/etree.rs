use crate::{sym::Fun, ty::Ty};
use std::rc::Rc;

pub struct ETree {
    pub funs: Vec<FunDef>,
}
impl ETree {
    pub fn new() -> Self {
        Self { funs: Vec::new() }
    }
}

pub struct FunDef {
    pub fun: Rc<Fun>,
    pub body: Expr,
}

pub struct Expr {
    pub ty: Ty,
    pub vkind: VKind,
    pub kind: ExprKind,
}
impl Expr {
    pub fn unit() -> Self {
        Self {
            ty: Ty::Unit,
            vkind: VKind::R,
            kind: ExprKind::Unit,
        }
    }
    pub fn error() -> Self {
        Self {
            ty: Ty::Error,
            vkind: VKind::R,
            kind: ExprKind::Error,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum VKind {
    R,
    L(bool),
}

pub enum ExprKind {
    Error,
    CastNever(Box<Expr>),
    Unit,
    Block(Vec<Expr>, Box<Expr>),
    Int(i128),
}
