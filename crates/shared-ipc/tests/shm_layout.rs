//! `scripts/vm_test/vm_plugin.ps1` reads the mapping from PowerShell, where the compiler
//! cannot notice a moved field. Update that script whenever one of these values changes.

use std::mem::{offset_of, size_of};
use xfi_shared_ipc::{SharedState, SHM_NAME_GLOBAL};

#[test]
fn layout_read_by_the_vm_test_kit() {
    assert_eq!(SHM_NAME_GLOBAL, r"Global\JA_XFi_Smart_51_71_SHM_V2");
    assert_eq!(size_of::<SharedState>(), 320);
    assert_eq!(offset_of!(SharedState, header.version), 4);
    assert_eq!(offset_of!(SharedState, header.publisher), 24);
    assert_eq!(offset_of!(SharedState, state.heartbeat), 128);
}
