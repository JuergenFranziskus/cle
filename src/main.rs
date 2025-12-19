use std::process::Command;

use cle::{
    code_gen::CodeGen,
    parser::Parser,
    symbols::Symbols,
    target::{LINUX_X86_64, Target},
    token::lex,
    type_check::TyCheck,
};
use x86_writer::nasm_writer::NasmWriter;

const SRC_FILE: &str = "cle_program/main.cle";
const TARGET: Target = LINUX_X86_64;

fn main() {
    let src = std::fs::read_to_string(SRC_FILE).unwrap();
    let tokens = lex(&src);
    let (ast, parse_errs) = Parser::new(&tokens, &src).parse();
    for err in &parse_errs {
        eprintln!("Parse error: {err:?}");
    }
    if !parse_errs.is_empty() {
        eprintln!("Encountered parse errors, terminating");
        return;
    }

    let mut sym = Symbols::new(TARGET);
    let (expr_tree, ty_errs) = TyCheck::new().type_check(&ast, &mut sym);
    for err in &ty_errs {
        eprintln!("Type Error: {err:?}");
    }
    if !ty_errs.is_empty() {
        eprintln!("Encountered type errors, terminating");
        return;
    }

    let mut out = Vec::new();
    let writer = NasmWriter::new(&mut out);
    CodeGen::new(writer).gen_code(&expr_tree, &sym).unwrap();
    let code = String::from_utf8(out).unwrap();

    println!("----------------------------------------------------------------");
    print!("{code}");
    println!("----------------------------------------------------------------");

    std::fs::write("target/main.nasm", &code).unwrap();

    let out = Command::new("nasm")
        .arg("-felf64")
        .arg("-g")
        .arg("-otarget/main.o")
        .arg("target/main.nasm")
        .output()
        .unwrap();
    if !out.status.success() {
        eprintln!("nasm exited abnormally:");
        let stderr = String::from_utf8_lossy(&out.stderr);
        eprintln!("{stderr}");
        return;
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    println!("nasm exited normally:");
    print!("{stdout}");

    let out = Command::new("ld")
        .arg("-otarget/main")
        .arg("target/main.o")
        .output()
        .unwrap();
    if !out.status.success() {
        eprintln!("ld exited abnormally:");
        let stderr = String::from_utf8_lossy(&out.stderr);
        eprintln!("{stderr}");
        return;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    println!("ld exited normally:");
    print!("{stdout}");

    println!("Running generated program:");
    println!("----------------------------------------------------------------");
    let status = Command::new("target/main").status().unwrap();
    println!("----------------------------------------------------------------");
    println!("Program exited with code {}", status.code().unwrap());
}
