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

    Ok(())
}
