#![allow(mismatched_lifetime_syntaxes)]

use std::{
    io::{self, stdout}, path::{Path, PathBuf}, process::Command, rc::Rc
};

use eir::{backends::x86_64::CodeGenX86_64, frontend::printer::Printer, target::Target};
use eir::frontend::module::Module as EModule;

use crate::{
    frontend::{
        code_gen::CodeGen, expr_tree::ExprTree, parser::parse, resolve_imports::{find_compilation_order, resolve_imports}, source_file::SourceFile, sym::{Module, Sym}, ty_check::{TyCheck, TyErr}
    },
    semver::SemVer,
};

pub mod frontend;
pub mod semver;

const TARGET: Target = Target::LINUX_X64;

pub fn compile(
    package_name: &str,
    author_name: &str,
    version: SemVer,
    src_dir: &Path,
    out_dir: &Path,
) -> Result<(), ()> {
    let (sym, etrees) = do_frontend(package_name, author_name, version, src_dir, out_dir)?;
    let lib_asm = gen_lib(&sym, &etrees, author_name, package_name, out_dir)?;
    let exes_asm = gen_exes(&sym, &etrees, out_dir)?;

    let lib_o = assemble(&lib_asm).unwrap();
    let exes_o: Vec<_> = exes_asm.iter().map(|p| assemble(p).unwrap()).collect();

    let exes: Vec<_> = exes_o.iter().map(|e| link_executable(e, &lib_o).unwrap()).collect();


    if exes.len() == 1 {
        println!("Single executable generated. Executing...");
        println!("--------------------------------------------------------------------");
        let status = Command::new(&exes[0]).status().unwrap();
        println!("--------------------------------------------------------------------");
        if let Some(code) = status.code() {
            println!("Executable returned {code}");
        }
        else if !status.success() {
            println!("Executable returned abnormally");
        }
        else {
            println!("Executable returned successfully without status code(?)");
        }
    }

    Ok(())
}

fn is_valid_package_name(name: &str) -> bool {
    let first = name.chars().next().unwrap();
    if !first.is_ascii_alphabetic() || first == '_' {
        return false;
    }

    for c in name.chars() {
        if !c.is_ascii_alphanumeric() && c != '_' {
            return false;
        }
    }

    true
}
fn collect_src_files(src_dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    collect_src_files_prime(src_dir, &mut files)?;
    Ok(files)
}
fn collect_src_files_prime(dir: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in dir.read_dir()? {
        let entry = entry?.path();
        if entry.is_dir() {
            collect_src_files_prime(&entry, files)?;
        } else if let Some(ext) = entry.extension()
            && let Some(ext) = ext.to_str()
            && ext == "cle"
        {
            files.push(entry);
        }
    }

    Ok(())
}

fn parse_files(files: &[PathBuf]) -> io::Result<Vec<SourceFile>> {
    let mut out = Vec::with_capacity(files.len());
    for path in files {
        let path = path.clone();
        let src = std::fs::read_to_string(&path)?;
        let (tokens, ast, parse_errs) = parse(&src);
        out.push(SourceFile::new(path, src, tokens, ast, parse_errs))
    }

    Ok(out)
}
fn check_tys(modules: &[Rc<Module>], sym: &Rc<Sym>) -> (Vec<ExprTree>, Vec<TyErr>) {
    let mut errs = Vec::new();
    let mut trees = Vec::with_capacity(modules.len());

    for module in modules {
        let (tree, err) = TyCheck::check_tys(module, sym);
        trees.push(tree);
        errs.extend(err);
    }

    (trees, errs)
}

fn do_frontend(
    package_name: &str,
    author_name: &str,
    _version: SemVer,
    src_dir: &Path,
    out_dir: &Path,
) -> Result<(Rc<Sym>, Vec<ExprTree>), ()> {
        assert!(src_dir.is_dir());
    if !out_dir.exists() {
        if let Err(err) = std::fs::create_dir_all(out_dir) {
            eprintln!("Failed to create output directory: {err}");
            return Err(());
        };
    } else {
        assert!(out_dir.is_dir());
    }
    assert!(is_valid_package_name(package_name));
    assert!(is_valid_package_name(author_name));

    let files = match collect_src_files(src_dir) {
        Ok(files) => files,
        Err(err) => {
            eprintln!("Failed to collect all source files: {err}");
            return Err(());
        }
    };
    println!("Collected {} src files:", files.len());
    for file in &files {
        println!("  {}", file.display());
    }
    let parsed = match parse_files(&files) {
        Ok(parsed) => parsed,
        Err(err) => {
            eprintln!("Failed to read source files: {err}");
            return Err(());
        }
    };

    let mut is_err = false;
    for file in &parsed {
        if file.parse_errs.len() == 0 {
            continue;
        }
        is_err = true;
        eprintln!(
            "Found {} parse errors in {}:",
            file.parse_errs.len(),
            file.path.display()
        );
        for err in &file.parse_errs {
            eprintln!("  {:?}: {:?}", err.at, err.kind);
        }
    }
    if is_err {
        return Err(());
    }

    let mut sym = Rc::new(Sym::new(TARGET));
    let main_package = sym.add_package(package_name.to_string(), author_name.to_string());
    let (modules, import_errs) = resolve_imports(&main_package, parsed, &mut sym);
    for err in import_errs {
        is_err = true;
        let name = &err.module.full_name;
        eprintln!(
            "Failed to resolve the {}th import in \"{name}\": {:?}",
            err.import_i, err.kind
        );
    }
    if is_err {
        return Err(());
    }

    let modules = find_compilation_order(modules, &sym);
    println!("Found compilation order:");
    for (i, module) in modules.iter().enumerate() {
        println!("  {i}: {}", module.full_name);
    }

    let (etrees, ty_errs) = check_tys(&modules, &sym);
    for ty_err in ty_errs {
        print!("Found type error in {} at {:?}: ", ty_err.module.full_name, ty_err.at);
        println!("{:?}", ty_err.kind);
        is_err = true;
    }
    if is_err {
        return Err(());
    }

    Ok((sym, etrees))
}
fn gen_lib(sym: &Rc<Sym>, etrees: &[ExprTree], author_name: &str, package_name: &str, out_dir: &Path) -> Result<PathBuf, ()> {
    let mut lib_module = EModule::new(TARGET);
    CodeGen::new(&mut lib_module, &sym).gen_lib(&etrees);
    println!("--------------------------------------------------------------------");
    Printer::new(stdout(), &lib_module).print().unwrap();
    println!("--------------------------------------------------------------------");

    let lib_asm_file_name = format!("lib{author_name}-{package_name}.s");
    let mut lib_asm_file_path = out_dir.to_path_buf();
    lib_asm_file_path.push(lib_asm_file_name);

    let mut asm_buf: Vec<u8> = Vec::new();
    eir::backends::x86_64::CodeGenX86_64::new(&mut asm_buf, &lib_module).gen_code().unwrap();
    let asm = String::from_utf8(asm_buf).unwrap();
    print!("{asm}");
    println!("--------------------------------------------------------------------");

    std::fs::write(&lib_asm_file_path, &asm).unwrap();

    Ok(lib_asm_file_path)
}
fn gen_exes(sym: &Rc<Sym>, etrees: &[ExprTree], out_dir: &Path) -> Result<Vec<PathBuf>, ()> {
    let mut paths = Vec::new();

    for i in 0.. {
        let mut exe_module = EModule::new(TARGET);
        let name = CodeGen::new(&mut exe_module, sym).gen_exe(etrees, i);
        let Some(name) = name else { break };

        let file_name = format!("{name}.s");
        let mut path = out_dir.to_path_buf();
        path.push(file_name);
        
        let mut asm_buf: Vec<u8> = Vec::new();
        CodeGenX86_64::new(&mut asm_buf, &exe_module).gen_code().unwrap();
        let asm = String::from_utf8(asm_buf).unwrap();
        print!("{asm}");
        println!("--------------------------------------------------------------------");
        
        std::fs::write(&path, &asm).unwrap();
        paths.push(path);
    }

    Ok(paths)
}

fn assemble(path: &Path) -> io::Result<PathBuf> {
    let mut out = path.to_path_buf();
    out.set_extension("o");
    println!("Running nasm on {}", path.display());
    let status = Command::new("nasm")
        .arg("-felf64")
        .arg("-o").arg(&out)
        .arg(path)
        .status()?;
    println!("--------------------------------------------------------------------");
    
    if !status.success() {
        eprintln!("Nasm returned error");
    }


    Ok(out)
}

fn link_executable(exe_o: &Path, lib_o: &Path) -> io::Result<PathBuf> {
    let mut exe = exe_o.to_path_buf();
    exe.set_extension("");
    
    println!("Linking executable {}", exe.display());

    let status = Command::new("ld")
        .arg("-o").arg(&exe)
        .arg(&exe_o)
        .arg(&lib_o)
        .status()?;
    println!("--------------------------------------------------------------------");
    
    if !status.success() {
        eprintln!("Ld returned error");
    }


    Ok(exe)
}
