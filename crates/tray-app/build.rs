use std::env;
use std::path::PathBuf;

#[path = "../build-support/rc_compiler.rs"]
mod rc_compiler;

fn main() {
    println!("cargo:rerun-if-changed=../build-support/rc_compiler.rs");
    println!("cargo:rerun-if-changed=resources/app.rc");
    println!("cargo:rerun-if-changed=assets/app_icon.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let rc_file = manifest_dir.join("resources").join("app.rc");
    let res_file = out_dir.join("app.res");
    rc_compiler::compile(&rc_file, &manifest_dir, &res_file);

    println!("cargo:rustc-link-arg-bins={}", res_file.display());
}
