//! UUOB's version lives in one place, crates/uuob-app/Cargo.toml (the Mac and
//! Android builds and docker/release.sh read it there too); the program
//! without a window is the same release, so it takes the version from there.

fn main() {
    let path = "../uuob-app/Cargo.toml";
    println!("cargo:rerun-if-changed={path}");
    let text = std::fs::read_to_string(path).expect("crates/uuob-app/Cargo.toml");
    let version = text
        .lines()
        .find_map(|l| l.strip_prefix("version = \"")?.strip_suffix('"'))
        .expect("a version in crates/uuob-app/Cargo.toml");
    println!("cargo:rustc-env=UUOB_VERSION={version}");
}
