use crate::{span::Span, token::Token};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ast {
    pub members: Vec<AstMember>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AstMember {
    Function(Function),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    pub span: Span,
    pub name: Token,
    pub double_colon: Token,
    pub fun_keyword: Token,
    pub entry_keyword: Option<Token>,
    pub open_paren: Token,
    pub params: Vec<FuncParameter>,
    pub close_paren: Token,
    pub ret_ty: Option<TyExpr>,
    pub body: BlockExpr,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FuncParameter {
    pub span: Span,
    pub exclaim: Option<Token>,
    pub name: Token,
    pub ty: TyExpr,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expr {
    pub span: Span,
    pub kind: ExprKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExprKind {
    Assign(Box<Expr>, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>),
    Decimal,
    Declaration(bool, Token),
    Block(BlockExpr),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    Parenthesized(Token, Box<Expr>, Token),
    Println(Box<Expr>),
    Name,
    While(Box<Expr>, Box<Expr>),
    AddrOf(bool, Box<Expr>),
    Dereference(Box<Expr>),
    Array(Vec<Expr>),
    ArraySplat(Box<Expr>, Box<Expr>),
    Index(Box<Expr>, Box<Expr>),
}
impl ExprKind {
    pub fn needs_semicolon(&self) -> bool {
        match self {
            ExprKind::Block(_) => false,
            ExprKind::While(_, _) => false,
            _ => true,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Modulo,

    Equal,
    NotEqual,
    Greater,
    GreaterEqual,
    Less,
    LessEqual,

    LogicalAnd,
    LogicalOr,
}
impl BinaryOp {
    pub fn binding_power(self) -> (i16, i16) {
        use BinaryOp::*;
        match self {
            LogicalOr => (-20, -19),
            LogicalAnd => (-10, -9),
            Equal | NotEqual | Greater | GreaterEqual | Less | LessEqual => (0, 1),
            Add | Subtract => (10, 11),
            Multiply | Divide | Modulo => (20, 21),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockExpr {
    pub span: Span,
    pub open_brace: Token,
    pub close_brace: Token,
    pub statements: Vec<Expr>,
    pub value: Option<Box<Expr>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TyExpr {
    pub span: Span,
    pub kind: TyExprKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TyExprKind {
    Named,
    Ptr(bool, Box<TyExpr>),
    Array(Expr, Box<TyExpr>),
}
