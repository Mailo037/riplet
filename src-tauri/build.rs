fn main() {
    // Rebuild when the icon changes; it is stored inside the program.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build();
}
