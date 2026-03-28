use crate::span::Span;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ast {
    pub span: Span,
    pub members: Vec<FileMember>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileMember {
    Fun(FunDef),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunDef {
    pub span: Span,
    pub name: Span,
    pub ret_ty: Option<TyExpr>,
    pub body: Expr,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expr {
    pub span: Span,
    pub kind: ExprKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExprKind {
    Int(IntLiteral),
    Block {
        statements: Vec<Expr>,
        value: Option<Box<Expr>>,
    },
    Binary(BinaryExpr, Box<Expr>, Box<Expr>),
    Print(Box<Expr>),
    Println(Box<Expr>),
    Declaration(bool, Span, Option<TyExpr>),
    Name,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BinaryExpr {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Assign,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct IntLiteral {
    pub span: Span,
    pub src: Span,
    pub encoding: IntEncoding,
    pub suffix: Option<IntSuffix>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum IntEncoding {
    Decimal,
    Hex,
    Bin,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum IntSuffix {
    I8,
    I16,
    I32,
    I64,
    ISize,
    IPtr,
    U8,
    U16,
    U32,
    U64,
    USize,
    UPtr,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TyExpr {
    pub span: Span,
    pub kind: TyExprKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TyExprKind {
    Ident,
}
