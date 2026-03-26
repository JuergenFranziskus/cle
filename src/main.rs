use std::{
    io::{self, Write, stdout},
    process::Command,
    rc::Rc,
};

use cle::{code_gen::CodeGen, sym::Sym, ty_check::TyCheck};
use cle_parser::parser::parse;
use eir::{
    backends::x86_64::CodeGenX86_64,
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

struct Splitter<A, B> {
    a: A,
    b: B,
}
impl<A: Write, B: Write> Write for Splitter<A, B> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let wrote_a = self.a.write(buf)?;
        let wrote_b = self.b.write(&buf[0..wrote_a])?;
        if wrote_a != wrote_b {
            Err(io::Error::new(io::ErrorKind::Other, ""))
        } else {
            Ok(wrote_a)
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.a.flush()?;
        self.b.flush()?;
        Ok(())
    }
}
