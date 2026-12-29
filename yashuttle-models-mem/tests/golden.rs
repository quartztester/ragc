//! Byte-diff goldens: each fixture stream runs through the Rust driver
//! (in-process, same code as the `probe` bin) and must match the stock-C
//! oracle transcript in tests/golden/<name>.out byte for byte.
use std::sync::Mutex;
use yashuttle_models_mem::driver;

// fixtures mutate the process env (ENV commands); keep them serial and clean
static ENV_LOCK: Mutex<()> = Mutex::new(());

fn run_fixture(name: &str) {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let saved: Vec<(String, String)> = std::env::vars().collect();
    for (k, _) in std::env::vars() {
        std::env::remove_var(k);
    }
    struct Restore(Vec<(String, String)>);
    impl Drop for Restore {
        fn drop(&mut self) {
            for (k, _) in std::env::vars() {
                std::env::remove_var(k);
            }
            for (k, v) in &self.0 {
                std::env::set_var(k, v);
            }
        }
    }
    let _restore = Restore(saved);
    let crate_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture = crate_dir.join("tests/fixtures").join(format!("{}.stream", name));
    let golden = crate_dir.join("tests/golden").join(format!("{}.out", name));
    let model = if name.contains("mmu") { "mmu" } else { "mtu" };
    // CARGO_TARGET_TMPDIR, not temp_dir(): this fixture wipes the
    // environment first, and Windows temp_dir() then falls back to
    // C:\Windows (mkdir: access denied).
    let ws = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("yamm-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_dir_all(&ws);
    std::fs::create_dir_all(&ws).unwrap();
    let prev_cwd = std::env::current_dir().unwrap();
    std::env::set_current_dir(&ws).unwrap();
    let input = std::fs::read(&fixture).unwrap();
    let mut got: Vec<u8> = Vec::new();
    let rc = driver::run_io(model, ".", std::io::Cursor::new(input), &mut got);
    std::env::set_current_dir(&prev_cwd).unwrap();
    rc.unwrap();
    let want = std::fs::read(&golden).unwrap();
    let _ = std::fs::remove_dir_all(&ws);
    if got != want {
        let g = String::from_utf8_lossy(&got);
        let w = String::from_utf8_lossy(&want);
        for (i, (a, b)) in g.lines().zip(w.lines()).enumerate() {
            if a != b {
                panic!("{}: golden mismatch at line {}:\n got: {}\nwant: {}", name, i + 1, a, b);
            }
        }
        panic!("{}: golden length mismatch: got {} lines, want {}", name, g.lines().count(), w.lines().count());
    }
}

macro_rules! golden {
    ($n:ident) => {
        #[test]
        fn $n() {
            run_fixture(stringify!($n));
        }
    };
}
golden!(mmu_gtg_taps);
golden!(mmu_overrun_wp);
golden!(mmu_position_read);
golden!(mmu_volume_dump_load);
golden!(mmu_write_stream);
golden!(mtu_echo_carry);
golden!(mtu_echo_stale);
golden!(mtu_echo_short);
golden!(mtu_carry_fill);
golden!(mtu_pacing);
golden!(mtu_time_read);
golden!(mtu_wirelog);
golden!(mtu_envswitch);
