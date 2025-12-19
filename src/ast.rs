use crate::span::Span;

#[derive(Clone, Debug)]
pub struct Ast {
    pub members: Vec<AstMember>,
}
#[derive(Clone, Debug)]
pub enum AstMember {
    Function(Func),
}

#[derive(Clone, Debug)]
pub struct Func {
    pub span: Span,
    pub name: String,
    pub entry: Option<Span>,
    pub ret_ty: Option<TyExpr>,
    pub params: Vec<FuncParam>,
    pub body: Expr,
}

#[derive(Clone, Debug)]
pub struct FuncParam {
    pub span: Span,
    pub name: String,
    pub ty: TyExpr,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Block {
        statements: Vec<Expr>,
        value: Option<Box<Expr>>,
    },
    Call(Box<Expr>, Vec<Expr>),
    DeclareVar(String, bool),
    Name(String),
    Decimal(i128),
    Unary(UnOp, Box<Expr>),
}

#[derive(Copy, Clone, Debug)]
pub enum BinOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Assign,
}
impl BinOp {
    pub fn binding_power(self) -> (i8, i8) {
        use BinOp::*;
        match self {
            Assign => (-9, -10),
            Add | Subtract => (0, 1),
            Multiply | Divide => (10, 11),
        }
    }
}

#[derive(Copy, Clone, Debug)]
pub enum UnOp {
    Negate,
    AddrOf,
    AddrOfMut,
    Dereference,
}

#[derive(Clone, Debug)]
pub struct TyExpr {
    pub kind: TyExprKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum TyExprKind {
    Named(String),
    Pointer(Box<TyExpr>, bool),
}
