
const SRC_FILE: &str = "cle_package/main.cle";

fn main() -> Result<(), ()> {
    let src = std::fs::read_to_string(SRC_FILE).unwrap();

    Ok(())
}
