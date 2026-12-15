//! co_run — replay every oracle/probe.c scenario against the Rust port
//! and compare the masked stderr transcript with the committed golden,
//! byte for byte, line by line.  The models are per-process statics in
//! scenario; each scenario is its own #[test] with a cleared environment
//! and takes the ENV_LOCK below (env is process-global, the C probe ran
//! one scenario per process), so the suite is serial no matter what
//! --test-threads the runner picks.

use std::path::PathBuf;
use std::sync::Mutex;

// scenarios mutate the process env (set_var/remove_var); keep them serial
// and clean, like one probe process per scenario (same lock as
// yashuttle-models-mem/tests/golden.rs)
static ENV_LOCK: Mutex<()> = Mutex::new(());

use yashuttle_models_io2::deu::Deu;
use yashuttle_models_io2::hostlog;
use yashuttle_models_io2::icc::IccModel;
use yashuttle_models_io2::{getenv, Svc};

fn clear_env() {
    let keys: Vec<String> = std::env::vars()
        .map(|(k, _)| k)
        .filter(|k| k.starts_with("YAGPC") || k == "PROBE_TMP")
        .collect();
    for k in keys {
        std::env::remove_var(k);
    }
    std::env::remove_var("YAGPC_ICC_EXPIRE_US");
}

/// The host-volatile fields masked exactly as oracle/build.sh masks the
/// golden: monotonic `t=` on the four preview tags, `hostGMT=`, `wall=`.
fn mask(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for line in s.lines() {
        let mut l = line.to_string();
        for tag in ["ICCCMD ", "ICCSEQ ", "ICCMSG-READ ", "ICCMSG "] {
            if let Some(rest) = l.strip_prefix(&format!("{tag}t=")) {
                let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(rest.len());
                l = format!("{tag}t=T{}", &rest[end..]);
                break;
            }
        }
        if let Some(i) = l.find("hostGMT=") {
            let rest = &l[i + "hostGMT=".len()..];
            let end = rest.find(' ').unwrap_or(rest.len());
            l = format!("{}hostGMT=T{}", &l[..i], &rest[end..]);
        }
        if let Some(i) = l.find("wall=") {
            let rest = &l[i + "wall=".len()..];
            if let Some(j) = rest.find(" s") {
                let head = rest[..j].chars().take_while(|c| c.is_ascii_digit() || *c == '.').count();
                if head == j {
                    l = format!("{}wall=T{}", &l[..i], &rest[j..]);
                }
            }
        }
        out.push_str(&l);
        out.push('\n');
    }
    out
}

fn finish(name: &str, got: String) {
    let got = mask(&got);
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{name}.err"));
    let want = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{name}: read golden {}: {e}", path.display()));
    let (g, w): (Vec<&str>, Vec<&str>) = (got.lines().collect(), want.lines().collect());
    for i in 0..g.len().max(w.len()) {
        let gl = g.get(i).copied().unwrap_or("<eof>");
        let wl = w.get(i).copied().unwrap_or("<eof>");
        assert_eq!(gl, wl, "{name}: transcript differs at line {} (rust | gold)", i + 1);
    }
    assert_eq!(g.len(), w.len(), "{name}: line count");
}

// ------------------------------------------------------------------ icc

fn note(m: &mut IccModel, gpc: i32, t: f64) {
    m.iccmodel_note_shared_us(gpc, t);
}
fn drain_icc(m: &mut IccModel, gpc: i32, bus: i32) -> i32 {
    let mut n = 0;
    loop {
        if !m.iccmodel_service(gpc, Svc::RecvPoll, bus, 0).available {
            break;
        }
        m.iccmodel_service(gpc, Svc::RecvWord, bus, 0);
        n += 1;
    }
    n
}
fn svc_icc(m: &mut IccModel, gpc: i32, s: Svc, bus: i32, w: u32) {
    m.iccmodel_service(gpc, s, bus, w);
}

fn ssip_icc(m: &mut IccModel, bus: i32, from: i32, msg_len: u16, msg: &[u16]) {
    svc_icc(m, from, Svc::XmitCmd, bus, 0x28007B); // &0x1ff = 123
    for i in 1..=124u32 {
        let mut w = 0u32;
        if i == 8 {
            w = msg_len as u32;
        } else if i >= 74 && i < 74 + msg.len() as u32 {
            w = msg[(i - 74) as usize] as u32;
        }
        svc_icc(m, from, Svc::XmitWord, bus, w);
    }
}

#[test]
fn icc1() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    clear_env();
    std::env::set_var("YAGPC_ICCTRACE", "1");
    std::env::set_var("YAGPC_ICCTRACE_MAX", "5");
    std::env::set_var("YAGPC_ICCSEQ", "1");
    std::env::set_var("YAGPC_ICCLAG", "1");
    std::env::set_var("YAGPC_ICCORDER", "1");
    std::env::set_var("YAGPC_ICC_EXPIRE_US", "100000");
    hostlog::capture(true);
    let mut m = IccModel::iccmodel_create();
    svc_icc(&mut m, 2, Svc::RecvPoll, 1, 0);
    svc_icc(&mut m, 3, Svc::RecvPoll, 1, 0);
    svc_icc(&mut m, 4, Svc::RecvPoll, 4, 0);
    note(&mut m, 1, 0.0);
    note(&mut m, 2, 0.0);
    note(&mut m, 3, 0.0);
    note(&mut m, 4, 0.0);

    let lags = [0.0, 1000.0, 50000.0, 100000.0, 150000.0, 200000.0, 1000000.0, 2000000.0];
    for i in 0..8usize {
        let s = 1e6 * (i as f64 + 1.0);
        note(&mut m, 1, s);
        svc_icc(&mut m, 1, Svc::XmitCmd, 4, 0x280001);
        svc_icc(&mut m, 1, Svc::XmitWord, 4, 0xA0 + i as u32);
        svc_icc(&mut m, 1, Svc::XmitWord, 4, 0xB0 + i as u32);
        note(&mut m, 4, s + lags[i]);
        drain_icc(&mut m, 4, 4);
    }
    note(&mut m, 1, 9e6);
    svc_icc(&mut m, 1, Svc::XmitCmd, 4, 0x280001);
    note(&mut m, 1, 9.1e6);
    svc_icc(&mut m, 1, Svc::XmitCmd, 4, 0x280001);
    svc_icc(&mut m, 1, Svc::XmitWord, 4, 0xC3);
    note(&mut m, 1, 9.3e6);
    svc_icc(&mut m, 1, Svc::XmitCmd, 4, 0x280001);
    note(&mut m, 4, 9.4e6);
    drain_icc(&mut m, 4, 4);

    svc_icc(&mut m, 5, Svc::RecvPoll, 1, 0);
    note(&mut m, 2, 150000.0);
    svc_icc(&mut m, 5, Svc::XmitCmd, 1, 0x280002);
    svc_icc(&mut m, 5, Svc::XmitWord, 1, 0x11);
    svc_icc(&mut m, 5, Svc::XmitWord, 1, 0x22);
    drain_icc(&mut m, 2, 1);

    note(&mut m, 3, 50000.0);
    svc_icc(&mut m, 3, Svc::XmitCmd, 1, 0x280002);
    svc_icc(&mut m, 3, Svc::XmitWord, 1, 0x31);
    svc_icc(&mut m, 3, Svc::XmitWord, 1, 0x32);
    svc_icc(&mut m, 2, Svc::RecvPoll, 1, 0);
    svc_icc(&mut m, 2, Svc::RecvWord, 1, 0);
    svc_icc(&mut m, 2, Svc::RecvWord, 1, 0);
    note(&mut m, 3, 210000.0);
    svc_icc(&mut m, 3, Svc::XmitWord, 1, 0x33);
    note(&mut m, 3, 50000.0);
    svc_icc(&mut m, 3, Svc::XmitWord, 1, 0x34);
    note(&mut m, 3, 210000.0);
    svc_icc(&mut m, 3, Svc::XmitWord, 1, 0x35);
    note(&mut m, 2, 210000.0);
    drain_icc(&mut m, 2, 1);

    note(&mut m, 3, 400000.0);
    svc_icc(&mut m, 3, Svc::XmitCmd, 1, 0x280002);
    svc_icc(&mut m, 3, Svc::XmitWord, 1, 0x41);
    note(&mut m, 2, 400000.0);
    svc_icc(&mut m, 2, Svc::RecvPoll, 1, 0);
    svc_icc(&mut m, 2, Svc::RecvWord, 1, 0);
    svc_icc(&mut m, 2, Svc::RecvWord, 1, 0);
    svc_icc(&mut m, 3, Svc::XmitCmd, 1, 0x280001);
    note(&mut m, 3, 530000.0);
    svc_icc(&mut m, 3, Svc::XmitWord, 1, 0x51);
    svc_icc(&mut m, 3, Svc::XmitWord, 1, 0x52);
    note(&mut m, 2, 530000.0);
    drain_icc(&mut m, 2, 1);

    note(&mut m, 3, 450000.0);
    svc_icc(&mut m, 3, Svc::XmitCmd, 2, 0x280001);
    svc_icc(&mut m, 3, Svc::XmitWord, 2, 0x61);
    svc_icc(&mut m, 3, Svc::XmitWord, 2, 0x62);
    note(&mut m, 2, 530000.0);
    drain_icc(&mut m, 2, 2);

    note(&mut m, 1, 390000.0);
    svc_icc(&mut m, 1, Svc::XmitCmd, 5, 0x280001);
    svc_icc(&mut m, 1, Svc::XmitWord, 5, 0x71);
    svc_icc(&mut m, 1, Svc::XmitWord, 5, 0x72);
    note(&mut m, 3, 395000.0);
    drain_icc(&mut m, 3, 5);
    note(&mut m, 1, 400000.0);
    svc_icc(&mut m, 1, Svc::XmitCmd, 5, 0x28007B);
    for i in 1..=2046u32 {
        svc_icc(&mut m, 1, Svc::XmitWord, 5, i);
    }
    note(&mut m, 1, 410000.0);
    svc_icc(&mut m, 1, Svc::XmitWord, 5, 0xF001);
    svc_icc(&mut m, 1, Svc::XmitWord, 5, 0xF002);
    svc_icc(&mut m, 1, Svc::XmitWord, 5, 0xF003);
    note(&mut m, 3, 420000.0);
    svc_icc(&mut m, 3, Svc::RecvPoll, 5, 0);

    svc_icc(&mut m, 5, Svc::RecvPoll, 3, 0);
    note(&mut m, 1, 500000.0);
    svc_icc(&mut m, 1, Svc::XmitCmd, 3, 0x280001);
    svc_icc(&mut m, 1, Svc::XmitWord, 3, 0x81);
    svc_icc(&mut m, 1, Svc::XmitWord, 3, 0x82);
    drain_icc(&mut m, 5, 3);

    m.iccmodel_report();
    let cleared = m.iccmodel_clear_input(2);
    hostlog::emit(std::format_args!("cleared {}\n", cleared));
    m.iccmodel_report();
    finish("icc1", hostlog::take());
    hostlog::capture(false);
    clear_env();
}

#[test]
fn icc2() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    clear_env();
    std::env::set_var("YAGPC_ICCMSG", "4142,ffff");
    std::env::set_var("YAGPC_ICC_EXPIRE_US", "0");
    hostlog::capture(true);
    let mut m = IccModel::iccmodel_create();
    note(&mut m, 1, 1000.0);
    note(&mut m, 2, 1000.0);
    svc_icc(&mut m, 2, Svc::RecvPoll, 1, 0);
    let msg: [u16; 6] = [0x4142, 0x0001, 0x0002, 0x0003, 0x0004, 0x0005];
    ssip_icc(&mut m, 1, 1, 6, &msg);
    drain_icc(&mut m, 2, 1);
    ssip_icc(&mut m, 1, 1, 6, &msg);
    drain_icc(&mut m, 2, 1);
    let msg2: [u16; 6] = [0x2222, 1, 2, 3, 4, 5];
    ssip_icc(&mut m, 1, 1, 6, &msg2);
    drain_icc(&mut m, 2, 1);
    let msg3: [u16; 1] = [0xFFFF];
    ssip_icc(&mut m, 1, 1, 1, &msg3);
    drain_icc(&mut m, 2, 1);
    let mut msgl = [0u16; 50];
    for i in 0..50 {
        msgl[i] = (0x100 + i) as u16;
    }
    msgl[0] = 0x4142;
    ssip_icc(&mut m, 1, 1, 60, &msgl);
    drain_icc(&mut m, 2, 1);
    m.iccmodel_report();
    let cleared = m.iccmodel_clear_input(2);
    hostlog::emit(std::format_args!("cleared {}\n", cleared));
    finish("icc2", hostlog::take());
    hostlog::capture(false);
    clear_env();
}

#[test]
fn icc3() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    clear_env();
    std::env::set_var("YAGPC_ICCMSG", "");
    hostlog::capture(true);
    let mut m = IccModel::iccmodel_create();
    note(&mut m, 1, 1000.0);
    note(&mut m, 2, 1000.0);
    svc_icc(&mut m, 2, Svc::RecvPoll, 1, 0);
    let a: [u16; 4] = [0x1111, 2, 3, 4];
    ssip_icc(&mut m, 1, 1, 4, &a);
    ssip_icc(&mut m, 1, 1, 4, &a);
    let b: [u16; 4] = [0x9999, 2, 3, 4];
    ssip_icc(&mut m, 1, 1, 4, &b);
    let c: [u16; 5] = [0x9999, 2, 3, 4, 5];
    ssip_icc(&mut m, 1, 1, 5, &c);
    let z: [u16; 1] = [0x9999];
    ssip_icc(&mut m, 1, 1, 0, &z);
    ssip_icc(&mut m, 1, 1, 0, &z);
    m.iccmodel_report();
    finish("icc3", hostlog::take());
    hostlog::capture(false);
    clear_env();
}

#[test]
fn icc4() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    clear_env();
    std::env::set_var("YAGPC_ICC_TIMEGATE", "0");
    std::env::set_var("YAGPC_ICCLAG", "1");
    hostlog::capture(true);
    let mut m = IccModel::iccmodel_create();
    svc_icc(&mut m, 2, Svc::RecvPoll, 1, 0);
    note(&mut m, 1, 300000.0);
    svc_icc(&mut m, 1, Svc::XmitCmd, 1, 0x280001);
    svc_icc(&mut m, 1, Svc::XmitWord, 1, 0x91);
    svc_icc(&mut m, 1, Svc::XmitWord, 1, 0x92);
    note(&mut m, 2, 100000.0);
    drain_icc(&mut m, 2, 1);
    m.iccmodel_report();
    finish("icc4", hostlog::take());
    hostlog::capture(false);
    clear_env();
}

// ------------------------------------------------------------------ deu

struct DD {
    d: Deu,
    cmdn: i64,
}
impl DD {
    fn dcmd(&mut self, func: u32, count: u32) {
        self.d
            .deumodel_service_as(0, Svc::XmitCmd, 6, (10 << 19) | (func << 9) | count);
        self.cmdn += 1;
    }
    fn dword(&mut self, w: u32) {
        self.d.deumodel_service_as(0, Svc::XmitWord, 6, w);
    }
    fn ddrain(&mut self, gpc: i32) {
        loop {
            if !self.d.deumodel_service_as(gpc, Svc::RecvPoll, 6, 0).available {
                break;
            }
            self.d.deumodel_service_as(gpc, Svc::RecvWord, 6, 0);
        }
    }
}

fn ibm48(v: f64) -> [u16; 3] {
    let sign = v < 0.0;
    let mut v = if sign { -v } else { v };
    let mut ex = 0i32;
    while v >= 1.0 {
        v /= 16.0;
        ex += 1;
    }
    let frac = (v * 1099511627776.0 + 0.5) as u64;
    [
        ((if sign { 0x8000u16 } else { 0 })
            | (((64 + ex) as u16) << 8)
            | ((frac >> 32) & 0xff) as u16),
        (frac >> 16) as u16,
        frac as u16,
    ]
}

fn fnv1a64(b: &[u8]) -> u64 {
    let mut h: u64 = 1469598103934665603;
    for x in b {
        h ^= *x as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}

#[test]
fn deu1() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    clear_env();
    std::env::set_var("YAGPC_DEUMF", "2");
    std::env::set_var("YAGPC_DEUTRACE", "1");
    std::env::set_var("YAGPC_TIMEFILL", "1");
    std::env::set_var("YAGPC_DEUIMAGE", "1");
    let tmp = format!("{}/io2-deu1-{}", std::env::temp_dir().display(), std::process::id());
    std::fs::create_dir_all(&tmp).unwrap();
    let pfx = format!("{tmp}/deuimg");
    std::env::set_var("YAGPC_DEUDUMP", &pfx);
    let _ = std::fs::remove_file(format!("{pfx}-bus6.bin"));
    std::env::set_var("YAGPC_DEUKEYS", "ITEM,BOGUS,EXEC");
    std::env::set_var("YAGPC_DEUKEYS_AFTER", "1");

    hostlog::capture(true);
    let mut x = DD { d: Deu::deumodel_create(6), cmdn: 0 };
    x.dcmd(0x010, 0);
    x.ddrain(0);
    x.dcmd(0x38c, 3);
    for w in [5u32, 0x100, 0x200] {
        x.dword(w);
    }
    x.dcmd(0x38c, 5);
    for w in [3u32, 0x100, 0xc9fb, 0xc6c6, 0x1234] {
        x.dword(w);
    }
    x.dcmd(0x010, 0);
    x.ddrain(0);
    for k in 0..24i32 {
        let m = ibm48(100.0 + 0.5 * k as f64);
        let e = ibm48(100.25 + 0.5 * k as f64);
        x.dcmd(0x380, 7);
        for w in m.iter().chain(e.iter()) {
            x.dword(*w as u32);
        }
        x.dword(0x1234 + k as u32);
    }
    x.dcmd(0x380, 5);
    for w in [1u32, 2, 3, 4, 5] {
        x.dword(w);
    }
    x.dcmd(0x394, 4);
    for w in [2u32, 0x200, 0xD3C3, 0xC9FB] {
        x.dword(w);
    }
    let mut pl = [0xc9fbu16; 252];
    pl[0] = 250;
    pl[1] = 0x1c;
    pl[2 + 1] = 0x0042;
    pl[2 + 5] = 0xc6c6;
    pl[2 + 10] = 0x0000;
    pl[2 + 11] = 0x0001;
    pl[2 + 12] = 0xC1C2;
    pl[2 + 13] = 0xC3C4;
    pl[2 + 14] = 0xC082;
    pl[2 + 15] = 0x0000;
    pl[2 + 20] = 0x0000;
    pl[2 + 21] = 0x4001;
    pl[2 + 22] = 0xC001;
    pl[2 + 23] = 0x0000;
    pl[2 + 24] = 0x3FFF;
    pl[2 + 25] = 0x0000;
    x.dcmd(0x3a0, 252);
    for w in pl.iter() {
        x.dword(*w as u32);
    }
    x.dcmd(0x040, 0);
    x.ddrain(0);
    x.dcmd(0x398, 100);
    for i in 0..100u32 {
        x.dword(0xE000 + i);
    }
    x.dcmd(0x123, 0);
    x.dcmd(0x080, 0);
    x.dcmd(0x38c, 6);
    for w in [4u32, 0x300, 1] {
        x.dword(w);
    }
    x.dcmd(0x124, 0);
    x.d
        .deumodel_service_as(1, Svc::XmitCmd, 6, (10 << 19) | (0x040 << 9));
    x.cmdn += 1;
    x.d.deumodel_service_as(2, Svc::RecvPoll, 6, 0);
    for _ in 0..8 {
        x.d.deumodel_service_as(2, Svc::RecvWord, 6, 0);
    }
    while x.cmdn < 199 {
        x.dcmd(0x1ff, 0);
    }
    x.dcmd(0x1ff, 0);
    x.dcmd(0x1ff, 0);
    x.d.deumodel_report();
    let bytes = std::fs::read(format!("{pfx}-bus6.bin")).expect("dump file");
    hostlog::emit(std::format_args!(
        "dump deuimg-bus6.bin size={} fnv={:016x}\n",
        bytes.len(),
        fnv1a64(&bytes)
    ));
    finish("deu1", hostlog::take());
    hostlog::capture(false);
    let _ = std::fs::remove_dir_all(&tmp);
    clear_env();
}

#[test]
fn deu2() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    clear_env();
    std::env::set_var("YAGPC_DEUPRELOADED", "1");
    std::env::set_var("YAGPC_DEU_EXTRA_PRELOADED", "1");
    hostlog::capture(true);
    let d6 = Deu::deumodel_create(6);
    d6.deumodel_report();
    let mut x = DD { d: Deu::deumodel_create(7), cmdn: 0 };
    x.d.deumodel_report();
    x.dcmd(0x010, 0);
    x.ddrain(0);
    x.d.deumodel_report();
    finish("deu2", hostlog::take());
    hostlog::capture(false);
    clear_env();
}

#[test]
fn knobs_do_not_leak() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // guards the harness itself: clear_env must remove everything set
    clear_env();
    assert!(getenv("YAGPC_ICCMSG").is_none());
    assert!(getenv("YAGPC_DEUDUMP").is_none());
}
