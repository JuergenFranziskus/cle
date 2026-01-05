use cle::{
    parser::Parser,
    sym::{Sym, target::LINUX_X64},
    token::lex,
    ty_check::TyCheck,
    tys::Tys,
};

const SRC_FILE: &str = "cle_package/main.cle";

fn main() -> Result<(), ()> {
    let src = std::fs::read_to_string(SRC_FILE).unwrap();
    let tokens = lex(&src);
    let (ast, parse_errs) = Parser::new(&src, &tokens).parse();
    for parse_err in &parse_errs {
        eprintln!("Parse err at {:?}: {:?}", parse_err.at, parse_err.kind);
    }
    if parse_errs.len() != 0 {
        return Err(());
    }

    let mut sym = Sym::new(LINUX_X64);
    let mut ty = Tys::new();
    let (etree, ty_errs) = TyCheck::new(&src).check(&ast, &mut sym, &mut ty);
    for ty_err in &ty_errs {
        eprintln!("Type error at {:?}: {}", ty_err.span, ty_err.message);
    }
    if ty_errs.len() != 0 {
        return Err(());
    }

    println!("{etree:#?}");

    Ok(())
}
