use core::ffi::c_void;
use core::ptr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use xfi_shared_ipc::shm::ShmClient;
use xfi_shared_ipc::{ActiveState, ControlMode, ENV_SHM_NAME};

const EFF_CLOSE: i32 = 1;
const EFF_SET_SAMPLE_RATE: i32 = 10;
const EFF_GET_VENDOR_VERSION: i32 = 49;

type DispatcherProc = Option<
    extern "C" fn(
        effect: *mut AEffect,
        opcode: i32,
        index: i32,
        value: isize,
        ptr: *mut c_void,
        opt: f32,
    ) -> isize,
>;

type ProcessProc = Option<
    extern "C" fn(
        effect: *mut AEffect,
        inputs: *const *const f32,
        outputs: *const *mut f32,
        sample_frames: i32,
    ),
>;

#[repr(C)]
struct AEffect {
    magic: i32,
    dispatcher: DispatcherProc,
    process: ProcessProc,
    set_parameter: *const c_void,
    get_parameter: *const c_void,
    num_programs: i32,
    num_params: i32,
    num_inputs: i32,
    num_outputs: i32,
    flags: i32,
    resvd1: isize,
    resvd2: isize,
    initial_delay: i32,
    real_qualities: i32,
    off_qualities: i32,
    io_ratio: f32,
    object: *mut c_void,
    user: *mut c_void,
    unique_id: i32,
    version: i32,
    process_replacing: ProcessProc,
    process_double_replacing: *const c_void,
    future: [u8; 56],
}

type VstPluginMainFn = extern "C" fn(*const c_void) -> *mut AEffect;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(lp_lib_file_name: *const u16) -> *mut c_void;
    fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *mut c_void;
    fn FreeLibrary(h_lib_module: *mut c_void) -> i32;
}

fn build_test_dll() -> PathBuf {
    let exe = std::env::current_exe().expect("current_exe");
    let profile_dir = exe
        .parent()
        .and_then(|deps| deps.parent())
        .expect("test profile directory");
    let target = profile_dir.join("vst-abi-fixture");
    // Cargo does not build the cdylib for an integration test on a clean
    // target. Use a separate target directory to avoid its parent build lock.
    let build = std::process::Command::new(env!("CARGO"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["build", "--locked", "--offline", "--lib", "--target-dir"])
        .arg(&target)
        .output()
        .expect("build VST fixture");
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    target.join("debug").join("xfi_smart_51_71.dll")
}

fn make_buffers(frames: usize) -> Vec<Vec<f32>> {
    (0..8).map(|_| vec![0.0f32; frames]).collect()
}

/// The plugin reports 1.2.3 as 1230.
fn vst_version(crate_version: &str) -> isize {
    crate_version
        .split('.')
        .map(|part| part.parse::<isize>().unwrap())
        .fold(0, |version, part| version * 10 + part)
        * 10
}

#[test]
fn vst_abi_real_dll_isolated_shm_modes_inplace_and_accumulating() {
    let dll_path = build_test_dll();
    assert!(
        dll_path.is_file(),
        "Built DLL not found at {}",
        dll_path.display()
    );

    let shm_name = format!("Local\\JA_XFi_ABI_E2E_{}", std::process::id());
    std::env::set_var(ENV_SHM_NAME, &shm_name);

    let wide: Vec<u16> = dll_path
        .as_os_str()
        .encode_wide()
        .chain(core::iter::once(0))
        .collect();

    unsafe {
        let hmod = LoadLibraryW(wide.as_ptr());
        assert!(
            !hmod.is_null(),
            "LoadLibraryW failed for {}",
            dll_path.display()
        );

        let sym = GetProcAddress(hmod, c"VSTPluginMain".as_ptr() as *const u8);
        assert!(!sym.is_null(), "VSTPluginMain export missing");
        let main_fn: VstPluginMainFn = core::mem::transmute(sym);

        let effect = main_fn(ptr::null());
        assert!(!effect.is_null());
        assert_eq!((*effect).magic, 0x5673_7450);
        assert_eq!((*effect).initial_delay, 0);

        let disp = (*effect).dispatcher.unwrap();
        let proc_rep = (*effect).process_replacing.unwrap();
        let proc_acc = (*effect).process.unwrap();

        assert_eq!(
            disp(effect, EFF_GET_VENDOR_VERSION, 0, 0, ptr::null_mut(), 0.0),
            vst_version(env!("CARGO_PKG_VERSION"))
        );
        disp(effect, EFF_SET_SAMPLE_RATE, 0, 0, ptr::null_mut(), 48_000.0);

        let client = ShmClient::open_named_for_test(&shm_name).expect("open isolated shm");

        // Ignore the machine's persisted mode and let the first fade settle.
        client.state().apply_control(ControlMode::Auto, 2500, -720);
        let priming_in = make_buffers(1200);
        let mut priming_out = make_buffers(1200);
        let pin: [*const f32; 8] = core::array::from_fn(|ch| priming_in[ch].as_ptr());
        let pout: [*mut f32; 8] = core::array::from_fn(|ch| priming_out[ch].as_mut_ptr());
        proc_rep(effect, pin.as_ptr(), pout.as_ptr(), 1200);

        let stereo = [0.5_f32, -0.5, 0.0, 0.0, -0.0, 0.0, -0.0, 0.0];
        let mut stereo_in = stereo;
        let stereo_io: [*mut f32; 8] = stereo_in.each_mut().map(|sample| sample as *mut f32);
        let stereo_src = stereo_io.map(|p| p as *const f32);
        proc_rep(effect, stereo_src.as_ptr(), stereo_io.as_ptr(), 1);
        assert_eq!(stereo_in.map(f32::to_bits), stereo.map(f32::to_bits));

        // 1. In-place processing on varying block sizes (1, 13, 480)
        for bs in [1usize, 13, 480] {
            let mut buf = make_buffers(bs);
            buf[4].fill(0.5);
            buf[5].fill(-0.4);
            let in_ptrs: [*const f32; 8] = core::array::from_fn(|ch| buf[ch].as_ptr());
            let out_ptrs: [*mut f32; 8] = core::array::from_fn(|ch| buf[ch].as_mut_ptr());
            proc_rep(effect, in_ptrs.as_ptr(), out_ptrs.as_ptr(), bs as i32);
            assert_eq!(buf[4][bs - 1], 0.0);
            assert_eq!(buf[5][bs - 1], 0.0);
            assert!((buf[6][bs - 1] - 0.5).abs() < 1e-6);
            assert!((buf[7][bs - 1] - (-0.4)).abs() < 1e-6);
        }

        // 2. Headroom in Force 5.1 with overlapping Rear 0.90 + Side 0.50
        client
            .state()
            .apply_control(ControlMode::Force51ToSide, 2500, -720);
        let mut inp = make_buffers(64);
        let mut out = make_buffers(64);
        inp[4].fill(0.90);
        inp[6].fill(0.50);
        let in_ptrs: [*const f32; 8] = core::array::from_fn(|ch| inp[ch].as_ptr());
        let out_ptrs: [*mut f32; 8] = core::array::from_fn(|ch| out[ch].as_mut_ptr());
        proc_rep(effect, in_ptrs.as_ptr(), out_ptrs.as_ptr(), 64);
        assert!(out[6][63] <= 1.0 && out[6][63] > 0.95);
        assert_eq!(
            client.state().read_snapshot().active_state,
            ActiveState::Force51ToSide
        );

        // 3. process_accumulating measures REAL accumulated output (0.25 + 0.30 = 0.55)
        client
            .state()
            .apply_control(ControlMode::Bypass, 2500, -720);
        let z_in = make_buffers(1200);
        let mut z_out = make_buffers(1200);
        let zin_p: [*const f32; 8] = core::array::from_fn(|ch| z_in[ch].as_ptr());
        let zout_p: [*mut f32; 8] = core::array::from_fn(|ch| z_out[ch].as_mut_ptr());
        proc_rep(effect, zin_p.as_ptr(), zout_p.as_ptr(), 1200);

        let bypass = [0.125_f32, -0.25, -0.0, 0.5, -0.75, -0.0, 0.5, -0.25];
        let mut bypass_in = bypass;
        let bypass_io: [*mut f32; 8] = bypass_in.each_mut().map(|sample| sample as *mut f32);
        let bypass_src = bypass_io.map(|p| p as *const f32);
        proc_rep(effect, bypass_src.as_ptr(), bypass_io.as_ptr(), 1);
        assert_eq!(bypass_in.map(f32::to_bits), bypass.map(f32::to_bits));

        let mut acc_in = make_buffers(64);
        let mut acc_out = make_buffers(64);
        acc_in[0].fill(0.30);
        acc_out[0].fill(0.25);
        let ain_p: [*const f32; 8] = core::array::from_fn(|ch| acc_in[ch].as_ptr());
        let aout_p: [*mut f32; 8] = core::array::from_fn(|ch| acc_out[ch].as_mut_ptr());
        proc_acc(effect, ain_p.as_ptr(), aout_p.as_ptr(), 64);
        assert!((acc_out[0][0] - 0.55).abs() < 1e-6);
        let snap = client.state().read_snapshot();
        assert!((snap.out_peak[0] - 0.55).abs() < 1e-4);
        assert!((snap.in_peak[0] - 0.30).abs() < 1e-4);

        // 4. Auto names what it passes through, and changes no sample of it
        client.state().apply_control(ControlMode::Auto, 2500, -720);
        for (rear_gain, expected) in [
            (0.0_f32, ActiveState::Auto51Native),
            (0.5, ActiveState::Auto71Latched),
        ] {
            const FRAMES: usize = 4_800;
            let tone = |frame: usize| {
                0.3 * (core::f32::consts::TAU * 440.0 * (frame as f32) / 48_000.0).sin()
            };
            let mut film = make_buffers(FRAMES);
            film[2].fill(0.2);
            for (ch, gain) in [(4, rear_gain), (5, rear_gain), (6, 1.0), (7, -1.0)] {
                film[ch] = (0..FRAMES).map(|frame| gain * tone(frame)).collect();
            }
            let mut played = make_buffers(FRAMES);
            let film_p: [*const f32; 8] = core::array::from_fn(|ch| film[ch].as_ptr());
            let played_p: [*mut f32; 8] = core::array::from_fn(|ch| played[ch].as_mut_ptr());
            proc_rep(effect, film_p.as_ptr(), played_p.as_ptr(), FRAMES as i32);
            let snap = client.state().read_snapshot();
            assert_eq!(snap.active_state, expected);
            assert!(snap.latched_71);
            assert!(played == film, "{expected:?} changed the audio");
        }

        // 5. The first instance owns telemetry but stops processing, like a host
        // that was killed. The second one must take over within its own callback.
        let second = main_fn(ptr::null());
        assert!(!second.is_null());
        let second_disp = (*second).dispatcher.unwrap();
        second_disp(second, EFF_SET_SAMPLE_RATE, 0, 0, ptr::null_mut(), 48_000.0);
        let heartbeat = || client.state().read_snapshot().heartbeat;
        let block_in = make_buffers(480);
        let mut block_out = make_buffers(480);
        let bin_p: [*const f32; 8] = core::array::from_fn(|ch| block_in[ch].as_ptr());
        let bout_p: [*mut f32; 8] = core::array::from_fn(|ch| block_out[ch].as_mut_ptr());
        for process in [
            (*second).process_replacing.unwrap(),
            (*second).process.unwrap(),
        ] {
            let stopped_at = heartbeat();
            for _ in 0..20 {
                process(second, bin_p.as_ptr(), bout_p.as_ptr(), 480);
            }
            assert_eq!(heartbeat(), stopped_at, "took over from a short pause");
            for _ in 0..20 {
                process(second, bin_p.as_ptr(), bout_p.as_ptr(), 480);
            }
            assert!(heartbeat() > stopped_at, "nobody publishes telemetry");
            // Hand telemetry back, so the other callback starts from the same state.
            for _ in 0..40 {
                proc_rep(effect, bin_p.as_ptr(), bout_p.as_ptr(), 480);
            }
        }

        second_disp(second, EFF_CLOSE, 0, 0, ptr::null_mut(), 0.0);
        disp(effect, EFF_CLOSE, 0, 0, ptr::null_mut(), 0.0);
        FreeLibrary(hmod);
    }

    std::env::remove_var(ENV_SHM_NAME);
}
