//! Shared by the build scripts of the Tray and the plugin.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc_exe() -> PathBuf {
    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut versions: Vec<PathBuf> = fs::read_dir(kits_bin)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok().map(|entry| entry.path().join(r"x64\rc.exe")))
        .filter(|rc_exe| rc_exe.is_file())
        .collect();
    versions.sort();
    // Without an SDK in the default place, leave the search to PATH.
    versions.pop().unwrap_or_else(|| PathBuf::from("rc.exe"))
}

/// Compiles `rc_file` to `res_file`. Relative paths inside the script are
/// resolved against `include_dir`.
pub fn compile(rc_file: &Path, include_dir: &Path, res_file: &Path) {
    let rc_exe = find_rc_exe();
    let status = Command::new(&rc_exe)
        .arg("/nologo")
        .arg("/i")
        .arg(include_dir)
        .arg("/fo")
        .arg(res_file)
        .arg(rc_file)
        .status()
        .unwrap_or_else(|e| panic!("Failed to run {}: {e}", rc_exe.display()));
    assert!(status.success(), "rc.exe failed with exit status: {status}");
}
