use cle_parser::ast::RangeMode;

use crate::{
    sym::{Fun, Var},
    ty::{IntTy, Ty},
};
use std::rc::Rc;

#[derive(Clone, Debug)]
pub struct ETree {
    pub funs: Vec<FunDef>,
}
impl ETree {
    pub fn new() -> Self {
        Self { funs: Vec::new() }
    }
}

#[derive(Clone, Debug)]
pub struct FunDef {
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

#[derive(Clone, Debug)]
pub enum ExprKind {
    Error,
    CastNever(Box<Expr>),
    Unit,
    Block(Vec<Expr>, Box<Expr>),
    Int(i128),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Print(Box<Expr>),
    Println(Box<Expr>),
    Var(Rc<Var>),
    MakeRValue(Box<Expr>),
    If(Box<Expr>, Box<Expr>, Box<Expr>),
    While(Box<Expr>, Box<Expr>),
    ArraySplat(Box<Expr>, u64),
    Index(Box<Expr>, Box<Expr>),
    Addr(Box<Expr>),
    Deref(Box<Expr>),
    Call(Box<Expr>, Vec<Expr>),
    Fun(Rc<Fun>),
    CastInt(Box<Expr>),
    Negate(Box<Expr>),
    DoWhile(Box<Expr>, Box<Expr>),
    Slice(Box<Expr>, Box<Range>),
    For(Rc<Var>, Box<Range>, Box<Expr>),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Assign,
    AssignAdd,
    AssignSub,
    AssignMul,
    AssignDiv,
    AssignMod,
    Equal,
    NotEqual,
    Less,
    Greater,
    LessEqual,
    GreaterEqual,
    And,
    Or,
}

#[derive(Clone, Debug)]
pub struct Range {
    pub ty: IntTy,
    pub lower: Option<Expr>,
    pub upper: Option<Expr>,
    pub mode: RangeMode,
}
