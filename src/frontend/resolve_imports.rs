use std::{
    collections::HashSet,
    error::Error,
    fmt::Display,
    ops::{Index, IndexMut}, rc::Rc,
};

use crate::frontend::{
    ast::{Import, SymbolPathMember},
    source_file::SourceFile,
    sym::{Module, Package, Sym},
};

pub fn resolve_imports(
    package: &Rc<Package>,
    src: Vec<SourceFile>,
    sym: &Rc<Sym>,
) -> (Vec<Rc<Module>>, Vec<ImportErr>) {
    let mut packs = Packs::new();
    let modules = register_modules(package, src, &mut packs, sym);
    let modules = find_imports(modules, &packs, sym);

    modules
}
fn register_modules(
    package: &Rc<Package>,
    src: Vec<SourceFile>,
    packs: &mut Packs,
    sym: &Rc<Sym>,
) -> Vec<(usize, Rc<Module>)> {
    let root = packs.add_pack("<root>".to_string());
    let mut out = Vec::new();

    for file in src {
        let mut name_components = Vec::new();
        let name = file.path.file_stem().unwrap().to_str().unwrap().to_string();
        let mut parts = file.path.parent().unwrap().components();
        parts.next().unwrap(); // skip the root
        let parts: Vec<_> = parts
            .map(|part| part.as_os_str().to_str().unwrap().to_string())
            .collect();

        let mut pack = root;
        for part in parts {
            name_components.push(part.clone());

            let subs = &packs[pack].subpacks;
            let i = subs.iter().find(|&&s| packs[s].name == part);
            let new_parent = pack;
            pack = match i {
                Some(&i) => i,
                None => {
                    let pack = packs.add_pack(part);
                    pack
                }
            };

            packs[new_parent].subpacks.push(pack);
        }

        let id = sym.add_module(package, name, name_components, Some(file));
        packs[pack].modules.push(Rc::clone(&id));
        out.push((pack, id));
    }

    out
}
fn find_imports(
    modules: Vec<(usize, Rc<Module>)>,
    packs: &Packs,
    sym: &Rc<Sym>,
) -> (Vec<Rc<Module>>, Vec<ImportErr>) {
    let mut errs = Vec::new();
    let mut out = Vec::with_capacity(modules.len());

    for (pack, module) in modules {
        let ast = module.src.as_ref().unwrap().ast.clone();
        let src = module.src.as_ref().unwrap().src.clone();

        for (i, import) in ast.imports.iter().enumerate() {
            match resolve_import(&src, pack, &module, i, import, sym, packs) {
                Err(err) => errs.push(err),
                Ok(id) => {
                    module.add_import(
                        &id,
                        import.alias.as_ref().map(|a| src[a.name.span].to_string()),
                    );
                }
            }
        }

        out.push(module);
    }

    (out, errs)
}
fn resolve_import(
    src: &str,
    pack: usize,
    module: &Rc<Module>,
    import_i: usize,
    import: &Import,
    sym: &Sym,
    packs: &Packs,
) -> Result<Rc<Module>, ImportErr> {
    let mut matches = Vec::new();

    resolve_import_prime(pack, src, &import.path.members, packs, sym, &mut matches);

    if matches.len() == 1 {
        Ok(Rc::clone(&matches[0]))
    } else if matches.len() == 0 {
        Err(ImportErr {
            module: Rc::clone(module),
            import_i,
            kind: ImportErrKind::NotFound,
        })
    } else {
        Err(ImportErr {
            module: Rc::clone(module),
            import_i,
            kind: ImportErrKind::Ambiguous,
        })
    }
}
fn resolve_import_prime(
    pack: usize,
    src: &str,
    parts: &[SymbolPathMember],
    packs: &Packs,
    sym: &Sym,
    matches: &mut Vec<Rc<Module>>,
) {
    let part = &parts[0];
    let name = &src[part.name.span];
    if parts.len() == 1 {
        for module in &packs[pack].modules {
            if module.name == name && matches.iter().find(|&id| id.id == module.id).is_none() {
                matches.push(Rc::clone(module));
            }
        }
    } else {
        for &sub in &packs[pack].subpacks {
            if packs[sub].name == name {
                resolve_import_prime(sub, src, &parts[1..], packs, sym, matches);
            }
        }
    }
}

pub fn find_compilation_order(modules: Vec<Rc<Module>>, sym: &Sym) -> Vec<Rc<Module>> {
    let all: HashSet<_> = modules.iter().map(|m| m.id).collect();
    let mut queue = Vec::new();
    let mut done = HashSet::new();
    let mut processing = HashSet::new();

    for module in modules {
        find_comp_order_prime(&module, &all, &mut queue, &mut done, &mut processing, sym);
    }

    queue
}
fn find_comp_order_prime(
    module: &Rc<Module>,
    all: &HashSet<usize>,
    queue: &mut Vec<Rc<Module>>,
    done: &mut HashSet<usize>,
    processing: &mut HashSet<usize>,
    sym: &Sym,
) {
    if !all.contains(&module.id) {
        return;
    }
    if done.contains(&module.id) {
        return;
    }
    if processing.contains(&module.id) {
        todo!("recursive imports");
    }

    processing.insert(module.id);

    let imports = module.imports();
    for (import, _) in imports.iter() {
        let import = import.upgrade().unwrap();
        find_comp_order_prime(&import, all, queue, done, processing, sym);
    }
    processing.remove(&module.id);
    done.insert(module.id);
    queue.push(Rc::clone(module));
}

#[derive(Clone, Debug)]
pub struct ImportErr {
    pub module: Rc<Module>,
    pub import_i: usize,
    pub kind: ImportErrKind,
}
impl Display for ImportErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl Error for ImportErr {}

#[derive(Clone, Debug)]
pub enum ImportErrKind {
    NotFound,
    Ambiguous,
}

#[derive(Debug)]
struct Packs {
    packs: Vec<Pack>,
}
impl Packs {
    fn new() -> Self {
        Self { packs: Vec::new() }
    }

    fn add_pack(&mut self, name: String) -> usize {
        let id = self.packs.len();
        self.packs.push(Pack {
            name,
            subpacks: Vec::new(),
            modules: Vec::new(),
        });

        id
    }
}
impl Index<usize> for Packs {
    type Output = Pack;
    fn index(&self, index: usize) -> &Self::Output {
        &self.packs[index]
    }
}
impl IndexMut<usize> for Packs {
    fn index_mut(&mut self, index: usize) -> &mut Self::Output {
        &mut self.packs[index]
    }
}

#[derive(Debug)]
struct Pack {
    name: String,
    subpacks: Vec<usize>,
    modules: Vec<Rc<Module>>,
}
