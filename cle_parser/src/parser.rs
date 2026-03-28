use pest::{
    Parser,
    iterators::{Pair, Pairs},
};
use pest_derive::Parser;

use crate::{
    ast::{
        Ast, BinaryExpr, Expr, ExprKind, FileMember, FunDef, IntEncoding, IntLiteral, IntSuffix,
        TyExpr, TyExprKind,
    },
    span::Span,
};

#[derive(Parser)]
#[grammar = "cle.pest"]
pub struct CleParser;

pub fn parse(src: &str, print: bool) -> Result<Ast, pest::error::Error<Rule>> {
    let mut pairs = CleParser::parse(Rule::file, src)?;
    if print {
        println!();
        print_pairs(pairs.clone(), "");
    }
    let file = pairs.next().unwrap();
    let ast = make_file(file);
    Ok(ast)
}
fn print_pairs(pairs: Pairs<Rule>, indent: &str) {
    let new_indent = format!("{indent}  ");
    for pair in pairs {
        println!("{indent}{:?}", pair.as_rule());
        print_pairs(pair.into_inner(), &new_indent);
    }
}

fn make_file(pair: Pair<Rule>) -> Ast {
    assert_eq!(pair.as_rule(), Rule::file);
    let span = make_span(&pair);
    let pairs = pair.into_inner();
    let mut members = Vec::new();
    for pair in pairs {
        match pair.as_rule() {
            Rule::EOI => (),
            Rule::file_member => members.push(make_file_member(pair)),
            _ => unreachable!(),
        }
    }

    Ast { span, members }
}
fn make_file_member(pair: Pair<Rule>) -> FileMember {
    let pair = pair.into_inner().next().unwrap();
    match pair.as_rule() {
        Rule::fun_def => FileMember::Fun(make_fun_def(pair)),
        _ => unreachable!(),
    }
}
fn make_fun_def(pair: Pair<Rule>) -> FunDef {
    let span = make_span(&pair);
    assert_eq!(pair.as_rule(), Rule::fun_def);
    let mut pairs = pair.into_inner();
    let name = make_span(&pairs.next().unwrap());

    let ret_ty = if pairs.peek().unwrap().as_rule() == Rule::ty_expr {
        let pair = pairs.next().unwrap();
        Some(make_ty_expr(pair))
    } else {
        None
    };

    let body = make_expr(pairs.next().unwrap());

    FunDef {
        span,
        name,
        ret_ty,
        body,
    }
}

fn make_expr(pair: Pair<Rule>) -> Expr {
    let span = make_span(&pair);
    let rule = pair.as_rule();
    let kind = match rule {
        Rule::expr => return make_expr(pair.into_inner().next().unwrap()),
        Rule::leaf_expr => return make_expr(pair.into_inner().next().unwrap()),
        Rule::int => ExprKind::Int(make_int(pair)),
        Rule::block_expr => {
            let mut pairs = pair.into_inner();
            let statements = pairs
                .next()
                .unwrap()
                .into_inner()
                .map(|r| make_expr(r))
                .collect();
            let value = pairs.next().map(|r| make_expr(r)).map(Box::new);

            ExprKind::Block { statements, value }
        }
        Rule::add_expr => {
            let inner = pair.into_inner();
            return extract_binary_expr(inner, |op| match op {
                "+" => BinaryExpr::Add,
                "-" => BinaryExpr::Sub,
                _ => unreachable!(),
            });
        }
        Rule::mul_expr => {
            let inner = pair.into_inner();
            return extract_binary_expr(inner, |op| match op {
                "*" => BinaryExpr::Mul,
                "/" => BinaryExpr::Div,
                "%" => BinaryExpr::Mod,
                _ => unreachable!(),
            });
        }
        Rule::print_expr => {
            let value = make_expr(pair.into_inner().next().unwrap());
            ExprKind::Print(Box::new(value))
        }
        Rule::println_expr => {
            let value = make_expr(pair.into_inner().next().unwrap());
            ExprKind::Println(Box::new(value))
        }
        Rule::decl_expr => {
            let mut inner = pair.into_inner();
            let op = inner.next().unwrap();
            let name = inner.next().unwrap();

            let mutable = match op.as_str() {
                "/" => false,
                "|" => true,
                _ => unreachable!(),
            };
            let name = make_span(&name);
            let ty = inner.next().map(|p| make_ty_expr(p));

            ExprKind::Declaration(mutable, name, ty)
        }
        Rule::ident => ExprKind::Name,
        Rule::assign_expr => {
            let mut inner = pair.into_inner();
            let lhs = make_expr(inner.next().unwrap());

            if let Some(op) = inner.next() {
                let rhs = make_expr(inner.next().unwrap());
                let op = match op.as_str() {
                    "=" => BinaryExpr::Assign,
                    _ => unreachable!(),
                };
                ExprKind::Binary(op, Box::new(lhs), Box::new(rhs))
            } else {
                return lhs;
            }
        }
        _ => unreachable!(),
    };

    Expr { span, kind }
}
fn extract_binary_expr(mut inner: Pairs<Rule>, make_op: fn(&str) -> BinaryExpr) -> Expr {
    let mut lhs = make_expr(inner.next().unwrap());

    loop {
        let Some(op) = inner.next() else { break };
        let right = inner.next().unwrap();
        let rhs = make_expr(right);
        let op = make_op(op.as_str());

        lhs = Expr {
            span: Span::merge(lhs.span, rhs.span),
            kind: ExprKind::Binary(op, Box::new(lhs), Box::new(rhs)),
        }
    }

    return lhs;
}
fn make_int(pair: Pair<Rule>) -> IntLiteral {
    assert_eq!(pair.as_rule(), Rule::int);
    let span = make_span(&pair);
    let mut pairs = pair.into_inner();
    let int = pairs.next().unwrap();
    let suffix = pairs.next().map(|s| match s.as_str() {
        "i8" => IntSuffix::I8,
        "i16" => IntSuffix::I16,
        "i32" => IntSuffix::I32,
        "i64" => IntSuffix::I64,
        "isize" => IntSuffix::ISize,
        "iptr" => IntSuffix::IPtr,
        "u8" => IntSuffix::U8,
        "u16" => IntSuffix::U16,
        "u32" => IntSuffix::U32,
        "u64" => IntSuffix::U64,
        "usize" => IntSuffix::USize,
        "uptr" => IntSuffix::UPtr,
        _ => unreachable!(),
    });

    let encoding = match int.as_rule() {
        Rule::decimal => IntEncoding::Decimal,
        Rule::hex => IntEncoding::Hex,
        Rule::bin => IntEncoding::Bin,
        _ => unreachable!(),
    };

    let src = make_span(&int);

    IntLiteral {
        span,
        src,
        encoding,
        suffix,
    }
}

fn make_ty_expr(pair: Pair<Rule>) -> TyExpr {
    let span = make_span(&pair);
    let kind = match pair.as_rule() {
        Rule::leaf_ty_expr => return make_ty_expr(pair.into_inner().next().unwrap()),
        Rule::ty_expr => return make_ty_expr(pair.into_inner().next().unwrap()),
        Rule::ident => TyExprKind::Ident,
        _ => unreachable!(),
    };

    TyExpr { span, kind }
}

fn make_span(pair: &Pair<Rule>) -> Span {
    let span = pair.as_span();
    Span::from_points(span.start(), span.end())
}
