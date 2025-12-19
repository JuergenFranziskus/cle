use crate::{
    symbols::{FuncID, VarID},
    types::Ty,
};

#[derive(Clone, Debug)]
pub struct ExprTree {
    pub funcs: Vec<Func>,
}

#[derive(Clone, Debug)]
pub struct Func {
    pub id: FuncID,
    pub body: Expr,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub ty: Ty,
    pub vkind: ValueKind,
    pub kind: ExprKind,
}
impl Expr {
    pub fn unit() -> Expr {
        Self {
            ty: Ty::Unit,
            vkind: ValueKind::RValue,
            kind: ExprKind::Unit,
        }
    }

    pub fn err() -> Expr {
        Self {
            ty: Ty::Never,
            vkind: ValueKind::RValue,
            kind: ExprKind::Error,
        }
    }
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Assign(Box<Expr>, Box<Expr>),
    Block {
        statements: Vec<Expr>,
        value: Box<Expr>,
    },
    Call(Box<Expr>, Vec<Expr>),
    Decimal(i128),
    MakeRValue(Box<Expr>),
    MakePtr(Box<Expr>),
    Deref(Box<Expr>),
    Unit,

    SignExtend(Box<Expr>),
    ZeroExtend(Box<Expr>),
    Truncate(Box<Expr>),
    MakeSigned(Box<Expr>),
    MakeUnsigned(Box<Expr>),

    Add(Box<Expr>, Box<Expr>),
    Subtract(Box<Expr>, Box<Expr>),
    Multiply(Box<Expr>, Box<Expr>),
    Divide(Box<Expr>, Box<Expr>),

    Negate(Box<Expr>),

    DeclareVar(VarID),
    Var(VarID),

    Error,
    Func(FuncID),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ValueKind {
    RValue,
    LValue(bool),
}
