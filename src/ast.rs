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
    pub close_paren: Token,
    pub ret_ty: Option<TyExpr>,
    pub body: BlockExpr,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expr {
    pub span: Span,
    pub kind: ExprKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExprKind {
    Decimal,
    Block(BlockExpr),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockExpr {
    pub span: Span,
    pub open_brace: Token,
    pub close_brace: Token,
    pub statements: Vec<(Expr, Token)>,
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
}
