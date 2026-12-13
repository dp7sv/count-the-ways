use std::path::{Path, PathBuf};

// Collects the .txt files under a directory, in name order.
fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|e| e == "txt") {
            out.push(path);
        }
    }
}

// Writes the list of poems in poems/ so the library can carry them.
fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("poems");
    let mut files = Vec::new();
    collect(&root, &mut files);
    let items: Vec<String> = files.iter().map(|f| format!("({:?}, include_str!({:?}))", f.file_stem().unwrap().to_string_lossy(), f)).collect();
    let code = format!("pub const POEMS: &[(&str, &str)] = &[{}];\n", items.join(", "));
    std::fs::write(PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("poems.rs"), code).unwrap();
    println!("cargo:rerun-if-changed=poems");
}
