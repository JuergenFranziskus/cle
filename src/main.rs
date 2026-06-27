use std::path::Path;

use cle::{compile, semver::SemVer};

const SRC_DIR: &str = "cle_test";

fn main() {
    compile(
        "cle_test",
        "emma",
        SemVer::new(1, 0, 0),
        &Path::new(SRC_DIR),
        &Path::new("cle_target"),
    )
    .unwrap();
}
