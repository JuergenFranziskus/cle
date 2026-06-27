use std::rc::Rc;

use crate::frontend::{
    ast::{BinaryExprKind, PrefixExprKind}, sym::{Function, Var}, ty::Ty
};

#[derive(Debug)]
pub struct ExprTree {
    pub functions: Vec<Fun>,
}

#[derive(Debug)]
pub struct Fun {
    pub fun: Rc<Function>,
    pub body: Expr,
}

#[derive(Debug)]
pub struct Expr {
    pub ty: Ty,
    pub vkind: VKind,
    pub kind: ExprKind,
}
impl Expr {
    pub fn err(ty: Ty, kind: ExprKind) -> Self {
        Self {
            ty,
            vkind: VKind::R,
            kind,
        }
    }

    pub fn unit() -> Self {
        Self {
            ty: Ty::Unit,
            vkind: VKind::R,
            kind: ExprKind::Unit,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum VKind {
    R,
    L { mutable: bool, addressable: bool },
}
impl VKind {
    pub fn is_assignable(self) -> bool {
        matches!(self, Self::L { mutable: true, .. })
    }

    pub const IMMUTABLE: Self = Self::L {
        mutable: false,
        addressable: true,
    };
    pub const MUTABLE: Self = Self::L {
        mutable: true,
        addressable: true,
    };
    pub const DECL: Self = Self::L {
        mutable: true,
        addressable: false,
    };

    pub fn is_addressable(&self) -> bool {
        matches!(
            self,
            Self::L {
                addressable: true,
                ..
            }
        )
    }
}

#[derive(Debug)]
pub enum ExprKind {
    Error,
    Unit,
    Bool(bool),
    Int(i128),
    String(String),
    Block(Vec<Expr>, Box<Expr>),
    Cast(Box<Expr>),
    Binary(Box<Expr>, Box<Expr>, BinaryExprKind),
    Slice(Box<Expr>, Range),
    Index(Box<Expr>, Box<Expr>),
    MakeRValue(Box<Expr>),
    MakeLValue(Box<Expr>),
    Var(Rc<Var>),
    Fun(Rc<Function>),
    Call(Box<Expr>, Vec<Expr>),
    Prefix(Box<Expr>, PrefixExprKind),
    If(Box<Expr>, Box<Expr>, Box<Expr>),
    While(bool, Box<Expr>, Box<Expr>),
    For {
        var: Rc<Var>,
        start: Box<Expr>,
        condition: Box<Expr>,
        step: Box<Expr>,
        body: Box<Expr>,
    },
    Print(bool, Box<Expr>),
    ArraySplat(Box<Expr>),
    Array(Vec<Expr>),
}

#[derive(Debug)]
pub struct Range {
    pub lo: Option<Box<Expr>>,
    pub kind: RangeKind,
}

#[derive(Debug)]
pub enum RangeKind {
    Exclusive(Option<Box<Expr>>),
    Inclusive(Box<Expr>),
    Length(Box<Expr>),
}
