use crate::{sym::FunID, tys::Ty};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ETree {
    pub functions: Vec<Function>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    pub id: FunID,
    pub body: Expr,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expr {
    pub ty: Ty,
    pub kind: ExprKind,
    pub value: ValueKind,
}
impl Expr {
    pub fn error() -> Expr {
        Self {
            ty: Ty::Error,
            kind: ExprKind::Error,
            value: ValueKind::R,
        }
    }

    pub fn unit() -> Expr {
        Expr {
            ty: Ty::Unit,
            kind: ExprKind::Unit,
            value: ValueKind::R,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExprKind {
    Integer(i128),
    Block(Vec<Expr>, Box<Expr>),
    MakeRValue(Box<Expr>),
    Error,
    Unit,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ValueKind {
    R,
    L(bool),
    I,
}
