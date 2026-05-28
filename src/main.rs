use std::{
    io::{self, Write, stdout},
    process::Command,
    rc::Rc,
};

use cle::{code_gen::CodeGen, sym::Sym, ty_check::TyCheck};
use cle_parser::parser::parse;
use cle_parser::parser::{Err as ParseErr, ErrKind as ParseErrKind, Expected};
use eir::{
    backends::x86_64::CodeGenX86_64,
    frontend::{module::Module, printer::Printer},
    target::Target,
};

const SRC_FILE: &str = "cle_package/main.cle";
const TARGET: Target = Target::LINUX_X64;

fn main() -> Result<(), ()> {
    let src = std::fs::read_to_string(SRC_FILE).unwrap();
    let (ast, errs) = parse(&src);
    for err in &errs {
        display_parse_err(err, &src);
    }
    if errs.len() != 0 {
        return Err(());
    }

    println!("{ast:#?}");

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

    println!("-----------------------------------------------------------------------------------");
    Printer::new(stdout(), &module).print().unwrap();
    println!("-----------------------------------------------------------------------------------");

    let nasm_file = std::fs::File::create("target/main.nasm").unwrap();
    let splitter = Splitter {
        a: nasm_file,
        b: stdout(),
    };
    CodeGenX86_64::new(splitter, &module).gen_code().unwrap();
    println!("-----------------------------------------------------------------------------------");
    println!("Running nasm");
    let status = Command::new("nasm")
        .arg("-felf64")
        .arg("-otarget/main.o")
        .arg("target/main.nasm")
        .status()
        .unwrap();
    println!();
    if !status.success() {
        eprintln!("nasm terminated abnormally. Terminating...");
        return Err(());
    }

    println!("Running ld");
    let status = Command::new("ld")
        .arg("-otarget/main")
        .arg("target/main.o")
        .status()
        .unwrap();
    println!();
    if !status.success() {
        eprintln!("ld terminated abnormally. Terminating...");
        return Err(());
    }

    println!("Compilation and linking successful. Running generated program:");
    println!("-----------------------------------------------------------------------------------");
    let status = Command::new("./target/main").status().unwrap();
    println!("-----------------------------------------------------------------------------------");

    if let Some(code) = status.code() {
        println!("Exited with code {code}");
    } else if status.success() {
        println!("Exited successfully without exit code (can this happen?)");
    } else {
        println!("Exited abnormally");
    }

    Ok(())
}

fn display_parse_err(err: &ParseErr, src: &str) {
    let (line, char) = get_line_char(err.at.span.start(), src);
    let line_src = src.lines().skip(line).next().unwrap();

    let line_str = format!("{}", line + 1);
    let char_str = format!("{}", char + 1);
    eprintln!("{line_str}:{char_str} \"{line_src}\"");
    for _ in 0..(char + line_str.len() + char_str.len() + 2) {
        eprint!(" ");
    }
    eprintln!("^");

    match err.kind {
        ParseErrKind::Expected(expected) => {
            eprint!("found {}, expected ", err.at.src);
            match expected {
                Expected::Token(token_kind) => eprint!("{token_kind:?}"),
                Expected::Keyword(word) => eprint!("keyword \"{word}\""),
                Expected::AtKeyword(word) => eprint!("keyword \"{word}\""),
                Expected::TyExpr => eprint!("type expression"),
                Expected::Int => eprint!("integer literal"),
                Expected::LeafExpr => eprint!("expression"),
                Expected::AstEntry => eprint!("top level file member"),
                Expected::Declaration => eprint!("declaration expression"),
            }
            eprintln!();
        }
    }
}

fn get_line_char(offset: usize, src: &str) -> (usize, usize) {
    let mut line = 0;
    let mut char = 0;
    let mut bytes = 0;

    while bytes < offset {
        let c = src[bytes..].chars().next().unwrap();
        bytes += c.len_utf8();
        if c == '\n' {
            line += 1;
            char = 1;
        } else {
            char += 1;
        }
    }

    (line, char)
}

const PRINT_ASSEMBLY: bool = true;

struct Splitter<A, B> {
    a: A,
    b: B,
}
impl<A: Write, B: Write> Write for Splitter<A, B> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if PRINT_ASSEMBLY {
            let wrote_a = self.a.write(buf)?;
            let wrote_b = self.b.write(&buf[0..wrote_a])?;
            if wrote_a != wrote_b {
                Err(io::Error::new(io::ErrorKind::Other, ""))
            } else {
                Ok(wrote_a)
            }
        } else {
            self.a.write(buf)
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.a.flush()?;
        if PRINT_ASSEMBLY {
            self.b.flush()?;
        }
        Ok(())
    }
}
