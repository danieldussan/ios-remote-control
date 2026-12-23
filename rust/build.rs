fn main() {
    // The panel is embedded: a new panel build must rebuild the binary.
    println!("cargo:rerun-if-changed=../panel/build");
    println!("cargo:rerun-if-changed=build.rs");
}
