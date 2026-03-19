use std::rc::Rc;

use cle::{sym::Sym, ty_check::TyCheck};
use cle_parser::parser::parse;

const SRC_FILE: &str = "cle_package/main.cle";

fn main() -> Result<(), ()> {
    let src = std::fs::read_to_string(SRC_FILE).unwrap();
    let ast = match parse(&src, true) {
        Ok(ast) => ast,
        Err(err) => {
            eprintln!("{err}");
            return Err(());
        }
    };

    let sym = Rc::new(Sym::new());
    let (etree, ty_errs) = TyCheck::new(&src, Rc::clone(&sym)).check(&ast);
    for ty_err in &ty_errs {
        eprintln!("Type error at {:?}: {}", ty_err.span, ty_err.message);
    }
    if !ty_errs.is_empty() {
        return Err(());
    }

    Ok(())
}
