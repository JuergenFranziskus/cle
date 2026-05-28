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
    pub params: Vec<Declaration<'a>>,
    pub close_paren: Token<'a>,
    pub ret_ty: Option<TyExpr<'a>>,
    pub body: Expr<'a>,
}

#[derive(Clone, Debug)]
pub struct FunParam<'a> {
    pub span: Span,
    pub mutable: bool,
    pub name: Token<'a>,
    pub ty: TyExpr<'a>,
}

#[derive(Clone, Debug)]
pub struct Expr<'a> {
    pub span: Span,
    pub kind: ExprKind<'a>,
}
impl Expr<'_> {
    pub fn needs_semicolon(&self) -> bool {
        match &self.kind {
            ExprKind::Block(_) => false,
            ExprKind::Int(_) => true,
            ExprKind::Binary(..) => true,
            ExprKind::Name(_) => true,
            ExprKind::Print(_) => true,
            ExprKind::Println(_) => true,
            ExprKind::Declaration { .. } => true,
            ExprKind::Unary(..) => true,
            ExprKind::If(_) => false,
            ExprKind::While(_) => false,
            ExprKind::ArraySplat(..) => true,
            ExprKind::Index(..) => true,
            ExprKind::Call(..) => true,
            ExprKind::Slice(..) => true,
            ExprKind::Cast(..) => true,
            ExprKind::DoWhile(..) => false,
            ExprKind::For(..) => false,
        }
    }
}

#[derive(Clone, Debug)]
pub enum ExprKind<'a> {
    Block(BlockExpr<'a>),
    Int(Int<'a>),
    Binary((Token<'a>, BinaryOp), Box<Expr<'a>>, Box<Expr<'a>>),
    Name(Token<'a>),
    Print(Box<Expr<'a>>),
    Println(Box<Expr<'a>>),
    Declaration(Declaration<'a>),
    Unary((Token<'a>, UnaryOp), Box<Expr<'a>>),
    If(IfExpr<'a>),
    While(WhileExpr<'a>),
    ArraySplat(Box<Expr<'a>>, Box<Expr<'a>>),
    Index(Box<Expr<'a>>, Box<Expr<'a>>),
    Call(Box<Expr<'a>>, Vec<Expr<'a>>),
    Slice(Box<Expr<'a>>, Box<Range<'a>>),
    Cast(TyExpr<'a>, Box<Expr<'a>>),
    DoWhile(DoWhileExpr<'a>),
    For(ForExpr<'a>),
}

#[derive(Clone, Debug)]
pub struct Statement<'a> {
    pub span: Span,
    pub expr: Expr<'a>,
    pub semicolon: Option<Token<'a>>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BinaryOp {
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
pub enum UnaryOp {
    Negate,
    Not,
    Deref,
    Addr,
    AddrMut,
}

#[derive(Clone, Debug)]
pub struct BlockExpr<'a> {
    pub span: Span,
    pub open_curly: Token<'a>,
    pub statements: Vec<Statement<'a>>,
    pub value: Option<Box<Expr<'a>>>,
    pub close_curly: Token<'a>,
}

#[derive(Clone, Debug)]
pub struct IfExpr<'a> {
    pub span: Span,
    pub if_keyword: Token<'a>,
    pub condition: Box<Expr<'a>>,
    pub then_body: Box<Expr<'a>>,
    pub else_body: Option<(Token<'a>, Box<Expr<'a>>)>,
}

#[derive(Clone, Debug)]
pub struct WhileExpr<'a> {
    pub span: Span,
    pub while_keyword: Token<'a>,
    pub condition: Box<Expr<'a>>,
    pub body: Box<Expr<'a>>,
}

#[derive(Clone, Debug)]
pub struct DoWhileExpr<'a> {
    pub span: Span,
    pub do_while_keyword: Token<'a>,
    pub condition: Box<Expr<'a>>,
    pub body: Box<Expr<'a>>,
}

#[derive(Clone, Debug)]
pub struct ForExpr<'a> {
    pub span: Span,
    pub for_keyword: Token<'a>,
    pub declaration: Declaration<'a>,
    pub range: Box<Range<'a>>,
    pub body: Box<Expr<'a>>,
}

#[derive(Clone, Debug)]
pub struct Declaration<'a> {
    pub span: Span,
    pub mutable: bool,
    pub name: Token<'a>,
    pub ty: Option<TyExpr<'a>>,
}

#[derive(Clone, Debug)]
pub struct Range<'a> {
    pub span: Span,
    pub lower: Option<Expr<'a>>,
    pub upper: Option<Expr<'a>>,
    pub mode: RangeMode,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RangeMode {
    Exclusive,
    Inclusive,
    Length,
}

#[derive(Clone, Debug)]
pub struct TyExpr<'a> {
    pub span: Span,
    pub kind: TyExprKind<'a>,
}

#[derive(Clone, Debug)]
pub enum TyExprKind<'a> {
    Name(Token<'a>),
    Array(ArrTyExpr<'a>),
    Ptr(Box<TyExpr<'a>>, bool),
}

#[derive(Clone, Debug)]
pub struct ArrTyExpr<'a> {
    pub span: Span,
    pub open_square: Token<'a>,
    pub size: Option<Box<Expr<'a>>>,
    pub close_square: Token<'a>,
    pub element: Box<TyExpr<'a>>,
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
