use std::rc::Rc;

use crate::{
    sym::{Fun, Var},
    ty::Ty,
};

#[derive(Clone, Debug)]
pub struct ETree {
    pub functions: Vec<Function>,
}
impl ETree {
    pub fn new() -> Self {
        Self {
            functions: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Function {
    pub fun: Rc<Fun>,
    pub body: Expr,
}

#[derive(Clone, Debug)]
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

    pub fn error() -> Expr {
        Expr {
            ty: Ty::Error,
            vkind: VKind::R,
            kind: ExprKind::Error,
        }
    }

    pub fn could_access(&self, var: &Var) -> bool {
        use ExprKind::*;
        match &self.kind {
            Error => false,
            Unit => false,
            Bool(_) => false,
            Integer(_) => false,
            Assign(_, _) => true,
            Index(_, _) => true,
            Deref(_) => true,
            Call(_, _) => true,
            Add(lhs, rhs) | Subtract(lhs, rhs) | Multiply(lhs, rhs) | Divide(lhs, rhs) | Modulo(lhs, rhs)
                | Equal(lhs, rhs) | NotEqual(lhs, rhs) | Greater(lhs, rhs) | Less(lhs, rhs)
                | GreaterEqual(lhs, rhs) | LessEqual(lhs, rhs) 
                | LogicalAnd(lhs, rhs) | LogicalOr(lhs, rhs)
                => lhs.could_access(var) || rhs.could_access(var),
            Truncate(rhs) | Extend(rhs) | ChangeSigned(rhs) | MakeRValue(rhs) | AddrOf(rhs) | Println(rhs) => rhs.could_access(var),
            Block(s, v) => v.could_access(var) || s.iter().any(|s| s.could_access(var)),
            While(c, b) => c.could_access(var) || b.could_access(var),
            Variable(v) => v.id == var.id,
            Function(_) => false,
            Array(v) => v.iter().any(|v| v.could_access(var)),
            ArraySplat(_, v) => v.could_access(var),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum VKind {
    R,
    L(bool),
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Error,
    Unit,
    Bool(bool),
    Integer(i128),
    Add(Box<Expr>, Box<Expr>),
    Subtract(Box<Expr>, Box<Expr>),
    Multiply(Box<Expr>, Box<Expr>),
    Divide(Box<Expr>, Box<Expr>),
    Modulo(Box<Expr>, Box<Expr>),
    Block(Vec<Expr>, Box<Expr>),
    Truncate(Box<Expr>),
    Extend(Box<Expr>),
    ChangeSigned(Box<Expr>),
    Variable(Rc<Var>),
    Assign(Box<Expr>, Box<Expr>),
    MakeRValue(Box<Expr>),
    AddrOf(Box<Expr>),
    Function(Rc<Fun>),
    Call(Box<Expr>, Vec<Expr>),
    Println(Box<Expr>),

    Equal(Box<Expr>, Box<Expr>),
    NotEqual(Box<Expr>, Box<Expr>),
    Greater(Box<Expr>, Box<Expr>),
    Less(Box<Expr>, Box<Expr>),
    GreaterEqual(Box<Expr>, Box<Expr>),
    LessEqual(Box<Expr>, Box<Expr>),

    LogicalAnd(Box<Expr>, Box<Expr>),
    LogicalOr(Box<Expr>, Box<Expr>),

    While(Box<Expr>, Box<Expr>),
    Deref(Box<Expr>),

    Array(Vec<Expr>),
    ArraySplat(u64, Box<Expr>),
    Index(Box<Expr>, Box<Expr>),
}
