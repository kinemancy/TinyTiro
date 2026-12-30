use std::env;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest_dir.parent().unwrap().to_path_buf();
    let join_c = root.join("shared").join("tinyasr_join.c");
    let join_dir = root.join("shared");
    println!("cargo:rerun-if-changed={}", join_c.display());
    println!("cargo:rerun-if-changed=catalog/manifest.json");
    cc::Build::new()
        .file(&join_c)
        .include(&join_dir)
        .warnings(true)
        .compile("tinyasr_join");

    let lib_dir = env::var("TINYASR_LIB_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| root.join("tinyasr").join("target").join("release"));
    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    println!("cargo:rustc-link-lib=static=tinyasr");
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "macos" || target_os == "ios" {
        println!("cargo:rustc-link-lib=c++");
        println!("cargo:rustc-link-lib=framework=Foundation");
    }
    if target_os != "windows" {
        println!("cargo:rustc-link-lib=m");
        println!("cargo:rustc-link-lib=pthread");
        println!("cargo:rustc-link-lib=dl");
    }
}
