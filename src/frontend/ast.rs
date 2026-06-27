use crate::frontend::{span::Span, token::Token};

#[derive(Clone, Debug)]
pub struct Ast {
    pub imports: Vec<Import>,
    pub members: Vec<FileMember>,
}

#[derive(Clone, Debug)]
pub struct Import {
    pub import_keyword: Token,
    pub semicolon: Token,
    pub path: SymbolPath,
    pub alias: Option<ImportAlias>,
}

#[derive(Clone, Debug)]
pub struct SymbolPath {
    pub members: Vec<SymbolPathMember>,
}

#[derive(Clone, Debug)]
pub struct SymbolPathMember {
    pub slash: Option<Token>,
    pub name: Token,
}

#[derive(Clone, Debug)]
pub struct ImportAlias {
    pub as_keyword: Token,
    pub name: Token,
}

#[derive(Clone, Debug)]
pub enum FileMember {
    Function(Function),
}

#[derive(Clone, Debug)]
pub struct Function {
    pub name: Token,
    pub double_colon: Token,
    pub pub_keyword: Option<Token>,
    pub fun_keyword: Token,
    pub entry_keyword: Option<Token>,
    pub open_paren: Token,
    pub params: Vec<FuncParam>,
    pub close_paren: Token,
    pub ret_ty: Option<TyExpr>,
    pub body: BlockExpr,
}

#[derive(Clone, Debug)]
pub struct FuncParam {
    pub name: Token,
    pub ty: TyExpr,
    pub comma: Option<Token>,
}

#[derive(Clone, Debug)]
pub enum Expr {
    Bool(Token),
    Integer(Token, IntEncoding, Option<IntSuffix>),
    Identifier(Token),
    AtIdentifier(Token),
    String(Token),
    Block(BlockExpr),
    Member(MemberExpr),
    Binary(BinaryExpr),
    Index(IndexExpr),
    Slice(SliceExpr),
    Call(CallExpr),
    Prefix(PrefixExpr),
    Decl(DeclExpr),
    Cast(CastExpr),
    Paren(ParenExpr),
    If(IfExpr),
    While(WhileExpr),
    For(ForExpr),
    Print(PrintExpr),
    Array(ArrExpr),
    ArraySplat(ArrSplatExpr),
}
impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::Bool(token) => token.span,
            Expr::Integer(token, _int_encoding, _int_suffix) => token.span,
            Expr::Identifier(token) => token.span,
            Expr::AtIdentifier(token) => token.span,
            Expr::String(token) => token.span,
            Expr::Block(block_expr) => block_expr.span(),
            Expr::Member(_member_expr) => todo!(),
            Expr::Binary(binary_expr) => Span::merge(binary_expr.lhs.span(), binary_expr.rhs.span()),
            Expr::Index(_index_expr) => todo!(),
            Expr::Slice(_slice_expr) => todo!(),
            Expr::Call(_call_expr) => todo!(),
            Expr::Prefix(_prefix_expr) => todo!(),
            Expr::Decl(_decl_expr) => todo!(),
            Expr::Cast(cast_expr) => Span::merge(cast_expr.cast_keyword.span, cast_expr.close_paren.span),
            Expr::Paren(_paren_expr) => todo!(),
            Expr::If(_if_expr) => todo!(),
            Expr::While(_while_expr) => todo!(),
            Expr::For(_for_expr) => todo!(),
            Expr::Print(_print_expr) => todo!(),
            Expr::Array(_arr_expr) => todo!(),
            Expr::ArraySplat(_arr_splat_expr) => todo!(),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum IntEncoding {
    Decimal,
    Binary,
    Hex,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum IntSuffix {
    U8,
    I8,
    U16,
    I16,
    U32,
    I32,
    U64,
    I64,
    USize,
    ISize,
    UPtr,
    IPtr,
}

#[derive(Clone, Debug)]
pub struct BlockExpr {
    pub open_curly: Token,
    pub statements: Vec<Statement>,
    pub value: Option<Box<Expr>>,
    pub close_curly: Token,
}
impl BlockExpr {
    pub fn span(&self) -> Span {
        Span::merge(self.open_curly.span, self.close_curly.span)
    }
}

#[derive(Clone, Debug)]
pub struct Statement {
    pub expr: Expr,
    pub semicolon: Option<Token>,
}

#[derive(Clone, Debug)]
pub struct MemberExpr {
    pub lhs: Box<Expr>,
    pub dot: Token,
    pub name: Token,
}

#[derive(Clone, Debug)]
pub struct BinaryExpr {
    pub lhs: Box<Expr>,
    pub rhs: Box<Expr>,
    pub operator: Token,
    pub kind: BinaryExprKind,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum BinaryExprKind {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Shl,
    Shr,
    ShlTrunc,
    ShrTrunc,

    Assign,
    AssignAdd,
    AssignSub,
    AssignMul,
    AssignDiv,
    AssignMod,
    AssignAnd,
    AssignOr,
    AssignXor,

    And,
    Or,

    BitAnd,
    BitOr,
    BitXor,

    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

#[derive(Clone, Debug)]
pub struct IndexExpr {
    pub lhs: Box<Expr>,
    pub open_square: Token,
    pub index: Box<Expr>,
    pub close_square: Token,
}

#[derive(Clone, Debug)]
pub struct SliceExpr {
    pub lhs: Box<Expr>,
    pub open_square: Token,
    pub range: RangeExpr,
    pub close_square: Token,
}

#[derive(Clone, Debug)]
pub struct RangeExpr {
    pub lo: Option<Box<Expr>>,
    pub kind: RangeKind,
}

#[derive(Clone, Debug)]
pub enum RangeKind {
    Exclusive(Option<Box<Expr>>),
    Inclusive(Box<Expr>),
    Length(Box<Expr>),
}

#[derive(Clone, Debug)]
pub struct CallExpr {
    pub lhs: Box<Expr>,
    pub open_paren: Token,
    pub args: Vec<CallArg>,
    pub close_paren: Token,
}

#[derive(Clone, Debug)]
pub struct CallArg {
    pub value: Expr,
    pub comma: Option<Token>,
}

#[derive(Clone, Debug)]
pub struct PrefixExpr {
    pub rhs: Box<Expr>,
    pub operator: Token,
    pub kind: PrefixExprKind,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum PrefixExprKind {
    Addr,
    AddrMut,
    Deref,
    Not,
    Minus,
}

#[derive(Clone, Debug)]
pub struct DeclExpr {
    pub mutable: bool,
    pub decl_symbol: Option<Token>,
    pub name: Token,
    pub ty: Option<DeclTy>,
}

#[derive(Clone, Debug)]
pub struct DeclTy {
    pub colon: Token,
    pub ty: TyExpr,
}

#[derive(Clone, Debug)]
pub struct CastExpr {
    pub cast_keyword: Token,
    pub open_paren: Token,
    pub value: Box<Expr>,
    pub ty: Option<CastTy>,
    pub close_paren: Token,
}

#[derive(Clone, Debug)]
pub struct CastTy {
    pub comma: Token,
    pub ty: TyExpr,
}

#[derive(Clone, Debug)]
pub struct ParenExpr {
    pub open_paren: Token,
    pub value: Box<Expr>,
    pub close_paren: Token,
}

#[derive(Clone, Debug)]
pub struct IfExpr {
    pub if_keyword: Token,
    pub condition: Box<Expr>,
    pub then_body: BlockExpr,
    pub else_body: Option<Else>,
}

#[derive(Clone, Debug)]
pub struct Else {
    pub else_keyword: Token,
    pub body: Box<Expr>,
}

#[derive(Clone, Debug)]
pub struct WhileExpr {
    pub while_keyword: Token,
    pub is_do_while: bool,
    pub condition: Box<Expr>,
    pub body: BlockExpr,
}

#[derive(Clone, Debug)]
pub struct ForExpr {
    pub for_keyword: Token,
    pub var: DeclExpr,
    pub in_keyword: Token,
    pub start: Box<Expr>,
    pub comma0: Token,
    pub condition: Box<Expr>,
    pub comma1: Token,
    pub step: Box<Expr>,
    pub body: BlockExpr,
}

#[derive(Clone, Debug)]
pub struct PrintExpr {
    pub print_keyword: Token,
    pub is_println: bool,
    pub value: Box<Expr>,
}

#[derive(Clone, Debug)]
pub struct ArrExpr {
    pub open_square: Token,
    pub elements: Vec<ArrElement>,
    pub close_square: Token,
}

#[derive(Clone, Debug)]
pub struct ArrElement {
    pub value: Expr,
    pub comma: Option<Token>,
}

#[derive(Clone, Debug)]
pub struct ArrSplatExpr {
    pub open_square: Token,
    pub element: Box<Expr>,
    pub semicolon: Token,
    pub length: Box<Expr>,
    pub close_square: Token,
}

#[derive(Clone, Debug)]
pub enum TyExpr {
    Never(Token),
    Name(Token),
    Ptr(PtrTyExpr),
    Arr(ArrTyExpr),
}

#[derive(Clone, Debug)]
pub struct PtrTyExpr {
    pub mutable: bool,
    pub ptr_symbol: Token,
    pub pointee: Box<TyExpr>,
}

#[derive(Clone, Debug)]
pub struct ArrTyExpr {
    pub open_square: Token,
    pub size: Option<Box<Expr>>,
    pub close_square: Token,
    pub element: Box<TyExpr>,
}
