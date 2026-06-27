use std::path::PathBuf;

use super::parser::Err as ParseErr;
use crate::frontend::{ast::Ast, token::Token};

#[derive(Debug)]
pub struct SourceFile {
    pub path: PathBuf,
    pub src: String,
    pub tokens: Vec<Token>,
    pub ast: Ast,
    pub parse_errs: Vec<ParseErr>,
}
impl SourceFile {
    pub fn new(
        path: PathBuf,
        src: String,
        tokens: Vec<Token>,
        ast: Ast,
        parse_errs: Vec<ParseErr>,
    ) -> Self {
        Self {
            path,
            src,
            tokens,
            ast,
            parse_errs,
        }
    }
}
