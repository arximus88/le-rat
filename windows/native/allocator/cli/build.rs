//! A build id from the contents, as crates/antt/build.rs asks for: AnTT's cache tells builds apart by it.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-link-arg-bins=/Brepro");
}
