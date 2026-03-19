use std::{io::stdout, rc::Rc};

use cle::{code_gen::CodeGen, sym::Sym, ty_check::TyCheck};
use cle_parser::parser::parse;
use eir::{
    frontend::{module::Module, printer::Printer},
    target::Target,
};

const SRC_FILE: &str = "cle_package/main.cle";
const TARGET: Target = Target::LINUX_X64;

fn main() -> Result<(), ()> {
    let src = std::fs::read_to_string(SRC_FILE).unwrap();
    let ast = match parse(&src, true) {
        Ok(ast) => ast,
        Err(err) => {
            eprintln!("{err}");
            return Err(());
        }
    };

    let sym = Rc::new(Sym::new(TARGET));
    let (etree, ty_errs) = TyCheck::new(&src, Rc::clone(&sym)).check(&ast);
    for ty_err in &ty_errs {
        eprintln!("Type error at {:?}: {}", ty_err.span, ty_err.message);
    }
    if !ty_errs.is_empty() {
        return Err(());
    }

    let mut module = Module::new(TARGET);
    CodeGen::new(Rc::clone(&sym), &mut module).gen_code(&etree);

    println!("--------------------------------------------------------");
    Printer::new(stdout(), &module).print().unwrap();
    println!("--------------------------------------------------------");

    Ok(())
}
