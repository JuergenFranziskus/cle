use std::{cell::{Ref, RefCell}, rc::{Rc, Weak}};

use eir::target::Target;

use crate::frontend::{source_file::SourceFile, ty::{FunTy, Ty}};


#[derive(Debug)]
pub struct Sym {
    pub target: Target,
    packages: RefCell<Vec<Rc<Package>>>,
    modules: RefCell<Vec<Rc<Module>>>,
    functions: RefCell<Vec<Rc<Function>>>,
    vars: RefCell<Vec<Rc<Var>>>,
}
impl Sym {
    pub fn new(target: Target) -> Self {
        Self {
            target,
            packages: Default::default(),
            modules: Default::default(),
            functions: Default::default(),
            vars: Default::default(),
        }
    }

    pub fn add_package(self: &Rc<Self>, name: String, author: String) -> Rc<Package> {
        let mut packages = self.packages.borrow_mut();
        let id = packages.len();
        let sym = Rc::downgrade(self);
        let package = Rc::new(Package {
            sym,
            id,
            full_name: format!("{author}/{name}"),
            name,
            author,
            modules: RefCell::new(Vec::new()),
        });
        packages.push(Rc::clone(&package));
        package
    }
    pub fn add_module(self: &Rc<Self>, package: &Rc<Package>, name: String, name_components: Vec<String>, src: Option<SourceFile>) -> Rc<Module> {
        let mut full_name = format!("{}::", package.full_name.clone());
        for name_component in &name_components {
            full_name = format!("{full_name}{name_component}/");
        }

        full_name = format!("{full_name}{name}");

        let mut modules = self.modules.borrow_mut();
        let id = modules.len();
        let module = Rc::new(Module {
            package: Rc::downgrade(package),
            name_components,
            full_name,
            name,
            id,
            src,
            imports: RefCell::new(Vec::new()),
            functions: RefCell::new(Vec::new()),
        });
        package.modules.borrow_mut().push(Rc::clone(&module));
        modules.push(Rc::clone(&module));
        module
    }
    pub fn add_function(self: &Rc<Self>, module: &Rc<Module>, name: String, ret_ty: Ty) -> Rc<Function> {
        let mut functions = self.functions.borrow_mut();
        let id = functions.len();
        let function = Rc::new(Function {
            module: Rc::downgrade(module),
            id,
            full_name: format!("{}.{name}", module.full_name),
            name,
            ret_ty,
            params: Default::default(),
            vars: Default::default(),
            is_entry: RefCell::new(false),
        });
        functions.push(Rc::clone(&function));
        module.functions.borrow_mut().push(Rc::clone(&function));
        function
    }
    pub fn add_var(self: &Rc<Self>, function: &Rc<Function>, name: String, ty: Ty, mutable: bool) -> Rc<Var> {
        let mut vars = self.vars.borrow_mut();
        let id = vars.len();
        let var = Rc::new(Var {
            id,
            function: Rc::downgrade(function),
            ty,
            mutable,
            name,
        });
        function.vars.borrow_mut().push(Rc::clone(&var));
        vars.push(Rc::clone(&var));
        var
    }
}

#[derive(Clone, Debug)]
pub struct Package {
    pub sym: Weak<Sym>,
    pub id: usize,
    pub name: String,
    pub author: String,
    pub full_name: String,

    modules: RefCell<Vec<Rc<Module>>>,
}

#[derive(Debug)]
pub struct Module {
    pub package: Weak<Package>,
    pub id: usize,
    pub name: String,
    pub full_name: String,
    pub name_components: Vec<String>,
    pub src: Option<SourceFile>,

    imports: RefCell<Vec<(Weak<Module>, String)>>,
    functions: RefCell<Vec<Rc<Function>>>,
}
impl Module {
    pub fn add_import(&self, import: &Rc<Module>, alias: Option<String>) {
        let name = alias.unwrap_or(import.name.clone());
        self.imports.borrow_mut().push((Rc::downgrade(import), name));
    }

    pub fn imports(&self) -> Ref<Vec<(Weak<Module>, String)>> {
        self.imports.borrow()
    }
    pub fn functions(&self) -> Ref<Vec<Rc<Function>>> {
        self.functions.borrow()
    }
}

#[derive(Clone, Debug)]
pub struct Function {
    pub module: Weak<Module>,
    pub id: usize,
    pub name: String,
    pub full_name: String,
    pub ret_ty: Ty,
    params: RefCell<Vec<Rc<Var>>>,
    vars: RefCell<Vec<Rc<Var>>>,
    is_entry: RefCell<bool>,
}
impl Function {
    pub fn set_is_entry(&self) {
        *self.is_entry.borrow_mut() = true;
    }
    pub fn is_entry(&self) -> bool {
        *self.is_entry.borrow()
    }

    pub fn params(&self) -> Ref<Vec<Rc<Var>>> {
        self.params.borrow()
    }
    pub fn vars(&self) ->Ref<Vec<Rc<Var>>> {
        self.vars.borrow()
    }

    pub fn fun_ty(&self) -> FunTy {
        let ret = self.ret_ty.clone();
        let params = self.params.borrow().iter().map(|p| p.ty.clone()).collect();
        FunTy { ret, params }
    }
}

#[derive(Clone, Debug)]
pub struct Var {
    pub function: Weak<Function>,
    pub id: usize,
    pub ty: Ty,
    pub mutable: bool,
    pub name: String,
}
impl Var {
    pub fn make_param(self: &Rc<Self>) {
        let fun = self.function.upgrade().unwrap();
        fun.params.borrow_mut().push(Rc::clone(self));
    }
}
