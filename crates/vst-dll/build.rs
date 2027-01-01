use std::env;
use std::fs;
use std::path::PathBuf;

#[path = "../build-support/rc_compiler.rs"]
mod rc_compiler;

/// The numbers come from Cargo.toml, so the resource cannot fall behind the
/// crate version. The packager compares them with the version it is given.
fn version_resource() -> String {
    let part = |name: &str| env::var(name).unwrap_or_else(|e| panic!("{name}: {e}"));
    let numbers = [
        part("CARGO_PKG_VERSION_MAJOR"),
        part("CARGO_PKG_VERSION_MINOR"),
        part("CARGO_PKG_VERSION_PATCH"),
        "0".to_string(),
    ];
    let (commas, dots) = (numbers.join(","), numbers.join("."));
    format!(
        r#"1 VERSIONINFO
FILEVERSION {commas}
PRODUCTVERSION {commas}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x2L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "CompanyName", "JA-Tech"
            VALUE "FileDescription", "JA X-Fi Smart 5.1/7.1 VST Plugin"
            VALUE "FileVersion", "{dots}"
            VALUE "InternalName", "xfi_smart_51_71"
            VALUE "OriginalFilename", "xfi_smart_51_71.dll"
            VALUE "ProductName", "JA X-Fi Smart 5.1/7.1"
            VALUE "ProductVersion", "{dots}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#
    )
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../build-support/rc_compiler.rs");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let rc_file = out_dir.join("version.rc");
    let res_file = out_dir.join("version.res");
    fs::write(&rc_file, version_resource())
        .unwrap_or_else(|e| panic!("Cannot write {}: {e}", rc_file.display()));
    rc_compiler::compile(&rc_file, &out_dir, &res_file);

    println!("cargo:rustc-link-arg-cdylib={}", res_file.display());
}
