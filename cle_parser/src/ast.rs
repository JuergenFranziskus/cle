use crate::{span::Span, token::Token};
#[derive(Clone, Debug)]
pub struct Ast<'a> {
    pub entries: Vec<AstEntry<'a>>,
}

#[derive(Clone, Debug)]
pub enum AstEntry<'a> {
    Function(Function<'a>),
}

#[derive(Clone, Debug)]
pub struct Function<'a> {
    pub span: Span,
    pub name: Token<'a>,
    pub double_colon: Token<'a>,
    pub fun_keyword: Token<'a>,
    pub open_paren: Token<'a>,
    pub close_paren: Token<'a>,
    pub ret_ty: Option<TyExpr<'a>>,
    pub body: Expr<'a>,
}

#[derive(Clone, Debug)]
pub struct Expr<'a> {
    pub span: Span,
    pub kind: ExprKind<'a>,
}
impl Expr<'_> {
    pub fn needs_semicolon(&self) -> bool {
        match &self.kind {
            ExprKind::Block { .. } => false,
            ExprKind::Int(_) => true,
            ExprKind::Binary(_, _, _) => true,
            ExprKind::Name(_) => true,
            ExprKind::Print(_) => true,
            ExprKind::Println(_) => true,
            ExprKind::Declaration { .. } => true,
            ExprKind::Unary(_, _) => true,
        }
    }
}

#[derive(Clone, Debug)]
pub enum ExprKind<'a> {
    Block {
        open_curly: Token<'a>,
        statements: Vec<Statement<'a>>,
        value: Option<Box<Expr<'a>>>,
        close_curly: Token<'a>,
    },
    Int(Int<'a>),
    Binary((Token<'a>, BinaryExpr), Box<Expr<'a>>, Box<Expr<'a>>),
    Name(Token<'a>),
    Print(Box<Expr<'a>>),
    Println(Box<Expr<'a>>),
    Declaration {
        symbol: Token<'a>,
        mutable: bool,
        name: Token<'a>,
        ty: Option<TyExpr<'a>>,
    },
    Unary((Token<'a>, UnaryExpr), Box<Expr<'a>>),
}

#[derive(Clone, Debug)]
pub struct Statement<'a> {
    pub span: Span,
    pub expr: Expr<'a>,
    pub semicolon: Option<Token<'a>>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BinaryExpr {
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
    AssignAnd,
    AssignOr,
    AssignXor,
    AssignShiftLeft,
    AssignShiftRight,
    ShiftLeft,
    ShiftRight,
    BitAnd,
    BitOr,
    Xor,
    Equal,
    NotEqual,
    Less,
    Greater,
    LessEqual,
    GreaterEqual,
    And,
    Or,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum UnaryExpr {
    Negate,
    Not,
    Deref,
    Addr,
    AddrMut,
}

#[derive(Clone, Debug)]
pub struct TyExpr<'a> {
    pub span: Span,
    pub kind: TyExprKind<'a>,
}

#[derive(Clone, Debug)]
pub enum TyExprKind<'a> {
    Name(Token<'a>),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Int<'a> {
    pub span: Span,
    pub src: &'a str,
    pub encoding: IntEncoding,
    pub suffix: Option<(Token<'a>, IntSuffix)>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum IntEncoding {
    Bin,
    Dec,
    Hex,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum IntSuffix {
    U8,
    U16,
    U32,
    U64,
    USize,
    UPtr,
    I8,
    I16,
    I32,
    I64,
    ISize,
    IPtr,
}
