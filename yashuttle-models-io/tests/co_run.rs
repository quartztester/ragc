//! co_run: replay every oracle/probe.c scenario against the Rust port,
//! in a scratch copy outside the ragc workspace, and compare bytes with
//! the committed golden (tests/golden/<scenario>.out).  One #[test] per
//! scenario; every test takes the ENV_LOCK below (env is process-global,
//! the C probe ran one scenario per process), so the suite is serial no
//! matter what --test-threads the runner picks, and each
//! test resets the thread-local model state and the environment knobs,
//! exactly like a fresh probe process.
use std::cell::RefCell;
use std::sync::Mutex;

// scenarios mutate the process env (set_var/clear_env); keep them serial
// and clean, like one probe process per scenario (same lock as
// yashuttle-models-mem/tests/golden.rs)
static ENV_LOCK: Mutex<()> = Mutex::new(());

use yashuttle_models_io::deu::Deu;
use yashuttle_models_io::icc::IccModel;
use yashuttle_models_io::lps;
use yashuttle_models_io::valve;
use yashuttle_models_io::{eiu, mec, Svc, SvcOut};

struct W(String);

impl W {
    fn pd(&mut self, tag: &str, d: f64) {
        self.0.push_str(&format!("{tag} {:016x}\n", d.to_bits()));
    }
    fn pw(&mut self, tag: &str, w: &[u16]) {
        self.0.push_str(tag);
        for x in w {
            self.0.push_str(&format!(" {x:04x}"));
        }
        self.0.push('\n');
    }
    fn pnz(&mut self, tag: &str, w: &[u16]) {
        self.0.push_str(tag);
        for (i, x) in w.iter().enumerate() {
            if *x != 0 {
                self.0.push_str(&format!(" {i}={x:04x}"));
            }
        }
        self.0.push('\n');
    }
    fn pi(&mut self, tag: &str, v: i64) {
        self.0.push_str(&format!("{tag} {v}\n"));
    }
}

fn finish(name: &str, got: &str) {
    let path = format!("{}/tests/golden/{name}.out", env!("CARGO_MANIFEST_DIR"));
    let want = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{name}: read golden {}: {e}", path));
    if got != want {
        // point at the first differing line, both sides shown
        let gl: Vec<&str> = got.lines().collect();
        let wl: Vec<&str> = want.lines().collect();
        for i in 0..gl.len().max(wl.len()) {
            let g = gl.get(i).copied().unwrap_or("<eof>");
            let w = wl.get(i).copied().unwrap_or("<eof>");
            if g != w {
                panic!("{name}: line {} differs\n rust: {g}\n c:    {w}", i + 1);
            }
        }
        panic!("{name}: line count differs (rust {}, c {})", gl.len(), wl.len());
    }
    println!("{name}: {} bytes byte-identical", got.len());
}

fn clear_env() {
    for k in [
        "YAGPC_SSME_FAIL",
        "YAGPC_SSME_K104",
        "YAGPC_EIU_STATUS_LAG_MS",
        "YAGPC_ICC_EXPIRE_US",
        "YAGPC_ICC_TIMEGATE",
        "YAGPC_DEUKEYS",
        "YAGPC_DEUKEYS_AFTER",
        "YAGPC_DEUKEYS_SIMTIME",
        "YAGPC_DEUPRELOADED",
        "YAGPC_DEU_EXTRA_PRELOADED",
        "YAGPC_DEUMF",
    ] {
        std::env::remove_var(k);
    }
}

// ------------------------------------------------------------------- eiu

const EIU_IUA: [u32; 4] = [0, 17, 23, 24];
fn eiu_cmd_word(e: usize) -> u32 {
    (EIU_IUA[e] << 19) | 0x4C001
}
fn eiu_rdw_word(e: usize) -> u32 {
    (EIU_IUA[e] << 19) | 0x04005
}
fn eiu_mfw_word(e: usize) -> u32 {
    (EIU_IUA[e] << 19) | 0x0401F
}

fn eiu_cmd(e: usize, c: u16, t: f64) {
    let w = [c, 0];
    eiu::eiu_command(13 + e as i32, eiu_cmd_word(e), &w, 2, t);
    let z = [0u16, 0]; // the word cleared, as PASS does
    eiu::eiu_command(13 + e as i32, eiu_cmd_word(e), &z, 2, t);
}

fn eiu_status(o: &mut W, tag: &str, bus: i32, e: usize, t: f64) {
    let mut out = [0u16; 6];
    eiu::eiu_reply(bus, eiu_rdw_word(e), 6, &mut out, t);
    o.pw(tag, &out);
    o.pd("pc", eiu::eiu_pc_percent(e as i32, t));
}

#[test]
fn scen_eiu() {
    if !cfg!(target_os = "linux") {
        // goldens are glibc IEEE-bit captures; the Windows CRT misrounds
        // exp/cos inputs by 1 ulp (~1-5% of them), so `pc 400f...` decays
        // differ in the last bit. Bit-exact co-run is a Linux-CI check.
        eprintln!("SKIP scen_eiu: bit-exact glibc oracle (linux-only)");
        return;
    }
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    clear_env();
    std::env::set_var("YAGPC_SSME_FAIL", "2@10");
    std::env::set_var("YAGPC_SSME_K104", "104");
    eiu::reset();
    let mut o = W(String::new());

    o.pi("eng_b14_iua17", eiu::eiu_engine(14, eiu_rdw_word(1)) as i64);
    o.pi("eng_b17_iua23", eiu::eiu_engine(17, eiu_mfw_word(2)) as i64);
    o.pi("eng_b13_iua17", eiu::eiu_engine(13, eiu_rdw_word(1)) as i64);
    o.pi("eng_b18_iua17", eiu::eiu_engine(18, eiu_rdw_word(1)) as i64);
    o.pi("eng_b14_iua18", eiu::eiu_engine(14, (18u32 << 19) | 0x04005) as i64);
    o.pi("rw_hfe_b14", eiu::eiu_read_words(14, eiu_rdw_word(1), 0) as i64);
    o.pi("rw_hfe_b15", eiu::eiu_read_words(15, eiu_rdw_word(1), 0) as i64);
    o.pi("rw_hfe_b17", eiu::eiu_read_words(17, eiu_rdw_word(1), 0) as i64);
    o.pi("rw_mfe_b14", eiu::eiu_read_words(14, eiu_mfw_word(1), 0) as i64);
    o.pi("rw_mfe_b17", eiu::eiu_read_words(17, eiu_mfw_word(1), 0) as i64);
    o.pi("rw_hfe_armed2", eiu::eiu_read_words(14, eiu_rdw_word(1), 2) as i64);
    o.pi("is_cmd", eiu::eiu_is_command(eiu_cmd_word(1)) as i64);
    o.pi("is_rd", eiu::eiu_is_command(eiu_rdw_word(1)) as i64);

    let t_start = [0.0f64, 0.24, 0.12, 0.0]; // C's tStart[e]: e1 at .24, e3 first
    for e in (1..=3).rev() {
        eiu_cmd(e, 0x8F00, t_start[e]);
        eiu_cmd(e, 0x8100, t_start[e]);
    }
    eiu_status(&mut o, "r_start0", 14, 1, 0.0);
    eiu_status(&mut o, "r_start_p20", 14, 1, 0.020);
    eiu_status(&mut o, "r_start_p40", 14, 1, 0.040);
    eiu_status(&mut o, "lagEdge3", 17, 3, 0.020);

    for i in 0..=17 {
        let t = 0.25 * i as f64;
        for e in 1..=3 {
            eiu_status(&mut o, &format!("s{e}"), 13 + e as i32, e, t);
        }
    }
    let t_ign = 6.6;

    let t = t_ign + 9.9;
    for e in 1..=3 {
        eiu_status(&mut o, &format!("pre{e}"), 13 + e as i32, e, t);
    }
    o.pd("pcBefore", eiu::eiu_pc_percent(2, t));
    let t = t_ign + 10.04;
    eiu_status(&mut o, "fail0", 15, 2, t);
    for i in 1..=3 {
        eiu_status(&mut o, &format!("fail{i}"), 15, 2, t + 0.04 * i as f64);
    }
    o.pd("pc_fail_1s", eiu::eiu_pc_percent(2, t_ign + 11.0));
    eiu_status(&mut o, "fail_post", 15, 2, t_ign + 12.6);
    eiu_status(&mut o, "other_post", 14, 1, t_ign + 12.6);

    eiu_cmd(1, ((104 + 6) << 8) as u16, t_ign + 13.0);
    o.pd("pc104", eiu::eiu_pc_percent(1, t_ign + 18.0));
    eiu_cmd(3, ((72 + 6) << 8) as u16, t_ign + 13.0);
    o.pd("pc72", eiu::eiu_pc_percent(3, t_ign + 18.0));
    eiu_cmd(3, ((60 + 6) << 8) as u16, t_ign + 18.5);
    o.pd("pc60clamped", eiu::eiu_pc_percent(3, t_ign + 30.0));
    eiu_cmd(3, ((65 + 6) << 8) as u16, t_ign + 30.1);
    o.pd("pc65clamp67", eiu::eiu_pc_percent(3, t_ign + 35.0));

    eiu_status(&mut o, "noShutPre", 14, 1, t_ign + 20.0);
    eiu_cmd(1, 0x9C00, t_ign + 20.0);
    eiu_status(&mut o, "noShut", 14, 1, t_ign + 20.05);
    eiu_cmd(1, 0x8A00, t_ign + 20.1);
    eiu_cmd(1, 0x9C00, t_ign + 20.1);
    eiu_status(&mut o, "shut1", 14, 1, t_ign + 20.2);
    eiu_status(&mut o, "shut2", 14, 1, t_ign + 20.6);
    eiu_status(&mut o, "shut3", 14, 1, t_ign + 21.5);
    eiu_cmd(1, 0x9100, t_ign + 21.6);
    eiu_status(&mut o, "dumpOk", 14, 1, t_ign + 21.65);
    eiu_cmd(1, 0x9000, t_ign + 21.7);
    eiu_status(&mut o, "term", 14, 1, t_ign + 21.75);
    eiu_cmd(1, 0x7F00, t_ign + 21.8);
    eiu_status(&mut o, "unknown", 14, 1, t_ign + 21.85);
    eiu_cmd(2, 0x8900, t_ign + 22.0);
    eiu_status(&mut o, "limitOn", 15, 2, t_ign + 22.05);
    eiu_cmd(2, 0x8800, t_ign + 22.1);
    eiu_status(&mut o, "limitOff", 15, 2, t_ign + 22.15);
    eiu_status(&mut o, "secPath", 17, 1, t_ign + 22.2);
    eiu_cmd(2, 0x8800, t_ign + 22.3);
    eiu_status(&mut o, "dupCmd", 15, 2, t_ign + 22.35);

    let mut b = vec![0.0f64; 48];
    let n = eiu::eiu_save(&mut b);
    o.pi("saveN", n as i64);
    for (i, v) in b.iter().enumerate() {
        o.pd(&format!("sv{i}"), *v);
    }
    eiu::eiu_load(&b, 47, t_ign); // wrong size: ignored
    eiu::eiu_load(&b, 48, t_ign); // rebased to t - tIgn
    for (i, v) in b.iter().enumerate() {
        o.pd(&format!("ld{i}"), *v);
    }
    eiu_status(&mut o, "rebase", 15, 2, 0.04);
    finish("eiu", &o.0);
}

// ------------------------------------------------------------------- mec

fn mec_cword(iua: u32) -> u32 {
    (iua << 19) | 0x60003
}
fn mec_nword(iua: u32) -> u32 {
    (iua << 19) | 0x22C00
}
fn mec_crit(o: &mut W, iua: u32, w: [u16; 4], t: f64) {
    let _ = o;
    mec::mec_command(if iua == 18 { 14 } else { 15 }, mec_cword(iua), &w, 4, t);
}
fn mec_ncset(iua: u32, v: u16, t: f64) {
    mec::mec_command(if iua == 18 { 14 } else { 15 }, mec_nword(iua), &[v], 1, t);
}
fn mec_state(o: &mut W, tag: &str) {
    o.0.push_str(tag);
    for e in 0..mec::MEC_NEVENTS {
        o.0.push_str(&format!(
            " {}/{}",
            mec::mec_armed(e) as i32,
            (mec::mec_fired_at(e) >= 0.0) as i32
        ));
    }
    o.0.push('\n');
    for e in 0..mec::MEC_NEVENTS {
        o.pd(&format!("fired{e}"), mec::mec_fired_at(e));
    }
}

#[test]
fn scen_mec() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    clear_env();
    mec::reset();
    let mut o = W(String::new());

    o.pi("owns_b14_iua18", mec::mec_owns(14, mec_cword(18)) as i64);
    o.pi("owns_b14_iua20", mec::mec_owns(14, mec_cword(20)) as i64);
    o.pi("owns_b13_iua18", mec::mec_owns(13, mec_cword(18)) as i64);
    o.pi("owns_b14_iua17", mec::mec_owns(14, mec_cword(17)) as i64);
    o.pi("words_crit", mec::mec_words(mec_cword(18)) as i64);
    o.pi("words_ncset", mec::mec_words(mec_nword(18)) as i64);
    o.pi("words_rst", mec::mec_words((18u32 << 19) | 0x21C00) as i64);
    o.pi("words_mrst", mec::mec_words((18u32 << 19) | 0x2C000) as i64);

    mec_state(&mut o, "init");
    mec_crit(&mut o, 18, [0x3EAC, 0, 0, 0], 1.0);
    mec_state(&mut o, "armed_srm");
    mec_ncset(18, 0x1000, 6.6);
    mec_crit(&mut o, 18, [0x3E6A, 0x3E42, 0x3EAC, 0], 6.6);
    mec_state(&mut o, "fired_srm");
    mec_ncset(18, 0x1001, 10.0);
    mec_crit(&mut o, 18, [0xE168, 0xE199, 0, 0], 10.0);
    mec_state(&mut o, "fired_etsep_noarm");
    mec_crit(&mut o, 18, [0xC121, 0, 0, 0], 11.0);
    mec_state(&mut o, "armed_etumb");
    mec::mec_note_command(14, (18u32 << 19) | 0x2C000, 11.5);
    mec_state(&mut o, "after_mrst");
    mec_crit(&mut o, 20, [0xCEDC, 0, 0, 0], 12.0);
    mec_state(&mut o, "mec2_armed_t0");
    mec_ncset(20, 0x0100, 125.5);
    mec_crit(&mut o, 20, [0x316A, 0x319B, 0x3154, 0], 125.5);
    mec_state(&mut o, "mec2_fired_srb");

    let mut b = vec![0.0f64; 10];
    let n = mec::mec_save(&mut b);
    o.pi("saveN", n as i64);
    for (i, v) in b.iter().enumerate() {
        o.pd(&format!("sv{i}"), *v);
    }
    mec::mec_load(&b, 9, 0.0); // wrong size: ignored
    mec::mec_load(&b, 10, 5.0); // fired times rebased -5 s
    mec_state(&mut o, "after_load");

    mec::mec_command(14, mec_cword(18), &[], 0, 130.0);
    mec_state(&mut o, "ncset_no_words");
    finish("mec", &o.0);
}

// ------------------------------------------------------------------- icc

fn icc_xmit(o: &mut W, m: &mut IccModel, bus: i32, from: i32, svc: Svc, word: u32) {
    let r = m.iccmodel_service(from, svc, bus, word);
    o.pi("xok", r.ok as i64);
}
fn icc_poll(m: &mut IccModel, bus: i32, rx: i32) -> bool {
    m.iccmodel_service(rx, Svc::RecvPoll, bus, 0).available
}
fn icc_recv(m: &mut IccModel, bus: i32, rx: i32) -> Option<u32> {
    let r = m.iccmodel_service(rx, Svc::RecvWord, bus, 0);
    if r.available {
        Some(r.word)
    } else {
        None
    }
}

#[test]
fn scen_icc() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    clear_env();
    let bus: i32 = 1; // YAGPC_ICC_BUS_FIRST
    let queue = 2048usize;
    let extra = 500usize;
    let total = queue + extra;
    let mut o = W(String::new());

    // (a) overflow drops the OLDEST words; no shared clock.
    let mut m = IccModel::iccmodel_create();
    o.pi("empty_poll", icc_poll(&mut m, bus, 2) as i64);
    icc_xmit(&mut o, &mut m, bus, 1, Svc::XmitCmd, 0x28007b);
    for i in 0..total {
        icc_xmit(&mut o, &mut m, bus, 1, Svc::XmitWord, i as u32);
    }
    let mut held = 0usize;
    let mut first = 0u32;
    let mut last = 0u32;
    while let Some(w) = icc_recv(&mut m, bus, 2) {
        if held == 0 {
            first = w;
        }
        last = w;
        held += 1;
        if held > total + 8 {
            break;
        }
    }
    o.pi("held", held as i64);
    o.0.push_str(&format!("first {first:08x} last {last:08x}\n"));
    icc_xmit(&mut o, &mut m, bus, 1, Svc::XmitWord, 0xbeef);
    match icc_recv(&mut m, bus, 2) {
        Some(w) => o.0.push_str(&format!("recover 1 {w:08x}\n")),
        None => o.0.push_str("recover 0 00000000\n"),
    }
    icc_xmit(&mut o, &mut m, bus, 1, Svc::XmitWord, 1);
    o.pi("cleared", m.iccmodel_clear_input(2) as i64);
    o.pi("after_clear", icc_poll(&mut m, bus, 2) as i64);
    drop(m);

    // (b) presence; (c) the shared clock: time gate and expiry.
    let mut m = IccModel::iccmodel_create();
    icc_xmit(&mut o, &mut m, 1, 1, Svc::XmitCmd, 0x28007b);
    icc_xmit(&mut o, &mut m, 1, 1, Svc::XmitWord, 0x111);
    o.pi("unannounced_poll", icc_poll(&mut m, 1, 3) as i64);
    o.pi("unannounced_recv", icc_recv(&mut m, 1, 3).is_some() as i64);
    icc_poll(&mut m, 1, 2); // GPC2 announces
    icc_xmit(&mut o, &mut m, 1, 1, Svc::XmitCmd, 0x28007b);
    for k in 0..5u32 {
        icc_xmit(&mut o, &mut m, 1, 1, Svc::XmitWord, 0x200 + k);
    }
    while let Some(w) = icc_recv(&mut m, 1, 2) {
        o.0.push_str(&format!("rx2 {w:08x}\n"));
    }
    o.pi("sender_self", icc_poll(&mut m, 1, 1) as i64);
    icc_xmit(&mut o, &mut m, 2, 2, Svc::XmitCmd, 0x28007b);
    while let Some(w) = icc_recv(&mut m, 2, 1) {
        o.0.push_str(&format!("b1_rx1 {w:08x}\n"));
    }

    m.iccmodel_note_shared_us(1, 0.0);
    m.iccmodel_note_shared_us(2, 0.0);
    icc_xmit(&mut o, &mut m, 1, 1, Svc::XmitCmd, 0x28007b); // len 124
    icc_xmit(&mut o, &mut m, 1, 1, Svc::XmitWord, 0x333);
    m.iccmodel_note_shared_us(2, 5000.0); // 5 ms later, within 10 ms
    o.pi("due5ms_poll", icc_poll(&mut m, 1, 2) as i64);
    while let Some(w) = icc_recv(&mut m, 1, 2) {
        o.0.push_str(&format!("clock_rx {w:08x}\n"));
    }
    m.iccmodel_note_shared_us(1, 10000.0);
    icc_xmit(&mut o, &mut m, 1, 1, Svc::XmitCmd, 0x28007b);
    icc_xmit(&mut o, &mut m, 1, 1, Svc::XmitWord, 0x444);
    m.iccmodel_note_shared_us(2, 25000.0); // 15 ms old: expired
    o.pi("expired_poll", icc_poll(&mut m, 1, 2) as i64);
    o.pi("expired_recv", icc_recv(&mut m, 1, 2).is_some() as i64);
    m.iccmodel_note_shared_us(1, 40000.0);
    m.iccmodel_note_shared_us(2, 39000.0); // reader clock BEFORE send
    icc_xmit(&mut o, &mut m, 1, 1, Svc::XmitCmd, 0x28007b);
    m.iccmodel_note_shared_us(2, 39500.0);
    o.pi("gate_poll", icc_poll(&mut m, 1, 2) as i64); // not due yet
    m.iccmodel_note_shared_us(2, 40000.0);
    o.pi("gate_due", icc_poll(&mut m, 1, 2) as i64);
    while let Some(w) = icc_recv(&mut m, 1, 2) {
        o.0.push_str(&format!("gate_rx {w:08x}\n"));
    }
    finish("icc", &o.0);
}

#[test]
fn scen_iccdump() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    clear_env();
    let bus: i32 = 1;
    let mut m = IccModel::iccmodel_create();
    let mut o = W(String::new());
    icc_poll(&mut m, bus, 2);
    m.iccmodel_note_shared_us(1, 100.0);
    m.iccmodel_note_shared_us(2, 100.0);
    icc_xmit(&mut o, &mut m, bus, 1, Svc::XmitCmd, 0x28007b); // 124 words
    for k in 0..5u32 {
        icc_xmit(&mut o, &mut m, bus, 1, Svc::XmitWord, 0x500 + k);
    }
    m.iccmodel_note_shared_us(2, 300.5);
    let _ = icc_recv(&mut m, bus, 2);
    let _ = icc_recv(&mut m, bus, 2);
    m.iccmodel_note_shared_us(2, 400.0);
    icc_xmit(&mut o, &mut m, bus, 1, Svc::XmitCmd, 0x28007b);
    o.pi("dump", 1); // the C probe printed the file-write verdict; the
                     // golden's JSON below is the actual comparison.
    o.0.push_str(&m.iccmodel_dump(1000.0, 0x6));
    finish("iccdump", &o.0);
}

// ------------------------------------------------------------------- deu

fn deu_recv_all(o: &mut W, d: &mut Deu, tag: &str) {
    if !d.deumodel_service(Svc::RecvPoll, 6, 0).available {
        o.0.push_str(&format!("{tag} none\n"));
        return;
    }
    o.0.push_str(tag);
    let mut n = 0;
    loop {
        let r = d.deumodel_service(Svc::RecvWord, 6, 0);
        if !r.available {
            break;
        }
        o.0.push_str(&format!(" {:04x}", r.word & 0xffff));
        n += 1;
        if n > 80 {
            break;
        }
    }
    o.0.push('\n');
}

fn mkcmd(func: u32, count: u32) -> u32 {
    (10 << 19) | (func << 9) | count
}
fn deu_cmdw(d: &mut Deu, func: u32, count: u32) {
    d.deumodel_service(Svc::XmitCmd, 6, mkcmd(func, count));
}
fn deu_word(d: &mut Deu, w: u16) {
    d.deumodel_service(Svc::XmitWord, 6, w as u32);
}

#[test]
fn scen_deu() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    clear_env();
    let mut d = Deu::deumodel_create(6);
    let mut o = W(String::new());

    deu_cmdw(&mut d, 0x010, 0);
    deu_recv_all(&mut o, &mut d, "poll0");
    deu_cmdw(&mut d, 0x040, 0);
    deu_recv_all(&mut o, &mut d, "bite0");

    deu_cmdw(&mut d, 0x38c, 4);
    for w in [2u16, 0x10, 0xcabc, 0xcacd] {
        deu_word(&mut d, w);
    }
    deu_cmdw(&mut d, 0x010, 0);
    deu_recv_all(&mut o, &mut d, "poll_iplrunning");

    deu_cmdw(&mut d, 0x38c, 5);
    for w in [99u16, 0, 1, 2, 3] {
        deu_word(&mut d, w);
    }

    deu_cmdw(&mut d, 0x380, 7);
    for w in [0x4000u16, 0, 0, 0x2000, 0, 0, 0x0007] {
        deu_word(&mut d, w);
    }

    deu_cmdw(&mut d, 0x398, 100);
    for i in 0..100u16 {
        deu_word(&mut d, 0xA000 + i);
    }

    deu_cmdw(&mut d, 0x38c, 10);
    for w in [8u16, 0, 1] {
        deu_word(&mut d, w);
    }
    o.pi("in_transfer", d.deumodel_in_transfer() as i64);
    deu_cmdw(&mut d, 0x010, 0);
    o.pi("in_transfer_after", d.deumodel_in_transfer() as i64);
    deu_recv_all(&mut o, &mut d, "poll_abandoned");

    deu_cmdw(&mut d, 0x38c, 252);
    deu_word(&mut d, 250);
    deu_word(&mut d, 0x10);
    for i in 0..250u16 {
        deu_word(&mut d, (0x4000 + 7 * i) as u16);
    }
    deu_cmdw(&mut d, 0x010, 0);
    deu_recv_all(&mut o, &mut d, "poll_ipled");
    deu_cmdw(&mut d, 0x040, 0);
    deu_recv_all(&mut o, &mut d, "bite_ipled");
    deu_cmdw(&mut d, 0x080, 0);
    deu_cmdw(&mut d, 0x394, 4);
    for w in [2u16, 0x800, 0xc0de, 0xf00d] {
        deu_word(&mut d, w);
    }
    deu_cmdw(&mut d, 0x010, 0);
    deu_recv_all(&mut o, &mut d, "poll_after_fmt");

    deu_cmdw(&mut d, 0x0FF, 0);
    deu_recv_all(&mut o, &mut d, "poll_unknown");

    let r = d.deumodel_service(Svc::RecvPoll, 7, 0);
    o.pi("otherbus_poll", r.available as i64);
    let r = d.deumodel_service(Svc::XmitCmd, 7, mkcmd(0x010, 0));
    o.pi("otherbus_cmd_ok", r.ok as i64);

    d.deumodel_service_as(1, Svc::XmitCmd, 6, mkcmd(0x010, 0));
    let r = d.deumodel_service_as(2, Svc::RecvPoll, 6, 0);
    o.pi("l_poll", r.available as i64);
    let r = d.deumodel_service_as(2, Svc::RecvWord, 6, 0);
    o.0.push_str(&format!("l_echo {:08x}\n", r.word));
    let r = d.deumodel_service_as(2, Svc::RecvWord, 6, 0);
    o.0.push_str(&format!("l_w0 {:04x}\n", r.word & 0xffff));
    let r = d.deumodel_service_as(1, Svc::RecvWord, 6, 0);
    o.0.push_str(&format!("c_w0 {:04x}\n", r.word & 0xffff));
    finish("deu", &o.0);
}

#[test]
fn scen_deukeys() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    clear_env();
    std::env::set_var("YAGPC_DEUKEYS", "ITEM,1,EXEC;NOPE,EXEC");
    std::env::set_var("YAGPC_DEUKEYS_AFTER", "2");
    let mut d = Deu::deumodel_create(6);
    let mut o = W(String::new());
    for i in 1..=4 {
        deu_cmdw(&mut d, 0x010, 0);
        deu_recv_all(&mut o, &mut d, &format!("kp{i}"));
    }
    finish("deukeys", &o.0);
}

// ----------------------------------------------------------------- valve

thread_local! {
    static OW: RefCell<[[[[u16; 3]; 16]; 5]; 2]> =
        RefCell::new([[[[0; 3]; 16]; 5]; 2]);
}

fn osrc(mdm: u8, unit: i32, card: u32, ch: u32) -> u16 {
    if unit < 1 || unit > 4 || card >= 16 || ch >= 3 {
        return 0;
    }
    OW.with(|o| o.borrow()[if mdm == b'F' { 0 } else { 1 }][unit as usize][card as usize][ch as usize])
}
fn oset(mdm: u8, unit: usize, card: usize, ch: usize, mask: u16) {
    OW.with(|o| {
        let i = if mdm == b'F' { 0 } else { 1 };
        o.borrow_mut()[i][unit][card][ch] |= mask;
    });
}
fn oclr(mdm: u8, unit: usize, card: usize, ch: usize, mask: u16) {
    OW.with(|o| {
        let i = if mdm == b'F' { 0 } else { 1 };
        o.borrow_mut()[i][unit][card][ch] &= !mask;
    });
}

fn valve_fracs(o: &mut W, tag: &str) {
    for name in valve::valve_names() {
        o.pd(&format!("{tag}/{name}"), valve::valve_open_fraction(name));
    }
}
fn valve_print_inputs(o: &mut W, tag: &str) {
    for u in 1..=4 {
        let mut a = [0u16; 54];
        valve::valve_inputs(b'A', u, &mut a);
        o.pnz(&format!("{tag}/A{u}"), &a);
        let mut f = [0u16; 13];
        valve::valve_inputs(b'F', u, &mut f);
        o.pnz(&format!("{tag}/F{u}"), &f);
    }
}
/// drive the LPS to GO FOR AUTO SEQUENCE over the bus protocol
fn lps_give_auto() {
    let cmd_i: u32 = (17 << 19) | (0x3 << 15); // INTERROGATE
    lps::lps_command_line("go_auto");
    lps::lps_read_words(cmd_i, 0);
    let mut out = [0u16; 1];
    lps::lps_reply(cmd_i, 1, &mut out);
    let cmd_g: u32 = (17 << 19) | (0x5 << 15); // GO-AHEAD
    let n = lps::lps_read_words(cmd_g, 0);
    let mut msg = [0u16; 32];
    lps::lps_reply(cmd_g, n.max(0) as usize, &mut msg);
}

#[test]
fn scen_valve() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    clear_env();
    valve::reset();
    lps::reset();
    OW.with(|o| *o.borrow_mut() = [[[[0u16; 3]; 16]; 5]; 2]);
    valve::valve_set_output_source(osrc);
    let mut o = W(String::new());
    valve::valve_update(0.0); // first call only pins the clock
    valve_fracs(&mut o, "pad");
    valve_print_inputs(&mut o, "in_pad");
    o.pi("lps_auto_before", lps::lps_auto_sequence_given() as i64);
    valve::valve_update(0.5);
    valve_fracs(&mut o, "preAuto");
    lps_give_auto();
    o.pi("lps_auto_after", lps::lps_auto_sequence_given() as i64);

    valve::valve_update(1.0);
    valve_fracs(&mut o, "t1");
    valve_print_inputs(&mut o, "in_t1");

    oset(b'F', 2, 2, 0, 0x4000);
    let mut t = 2.0f64;
    while t < 7.5 {
        valve::valve_update(t);
        valve_fracs(&mut o, &format!("t{}", t as i32)); // %.0f of exact ints
        t += 1.0;
    }
    valve_print_inputs(&mut o, "in_doors_open");
    oset(b'F', 2, 10, 0, 0x8000);
    valve::valve_update(8.0);
    valve_fracs(&mut o, "hold");
    oclr(b'F', 2, 2, 0, 0x4000);
    valve::valve_update(9.0);
    valve_fracs(&mut o, "close1s");

    oset(b'A', 1, 7, 0, 0x0040);
    valve::valve_update(10.0);
    valve::valve_update(11.0);
    valve_fracs(&mut o, "lh2open");
    valve_print_inputs(&mut o, "in_lh2");

    oset(b'A', 1, 7, 0, 0x0080);
    valve::valve_update(12.0);
    valve::valve_update(13.0);
    valve_fracs(&mut o, "lo2close");
    valve_print_inputs(&mut o, "in_lo2");

    oset(b'A', 2, 12, 1, 0x0600);
    valve::valve_update(13.5);
    valve_fracs(&mut o, "latch_half");
    valve::valve_update(14.5);
    valve_fracs(&mut o, "latch_open");
    valve_print_inputs(&mut o, "in_latch");

    oset(b'A', 2, 12, 0, 0x4000);
    valve::valve_update(15.0);
    valve_fracs(&mut o, "pv19");

    let mut b = vec![0.0f64; 64];
    let n = valve::valve_save(&mut b);
    o.pi("saveN", n as i64);
    for i in 0..n {
        o.pd(&format!("sv{i}"), b[i]);
    }
    valve::valve_load(&[0.25, 0.5, 0.75], 3);
    valve_fracs(&mut o, "shortload");
    o.pi("unknown_valve_neg", (valve::valve_open_fraction("NOPE") == -1.0) as i64);
    finish("valve", &o.0);
}

// ------------------------------------------------------------------- lps

fn ldb_cmd(op: u32, count: u32) -> u32 {
    (17 << 19) | (op << 15) | count
}
fn lps_interrogate(o: &mut W) {
    let c = ldb_cmd(0x3, 0);
    let n = lps::lps_read_words(c, 0);
    let mut out = [0u16; 1];
    lps::lps_reply(c, if n > 0 { n as usize } else { 1 }, &mut out);
    o.pi("itg_words", n as i64);
    o.pw("itg", &out);
}
fn lps_deliver(o: &mut W, tag: &str) {
    let c = ldb_cmd(0x5, 0);
    let n = lps::lps_read_words(c, 0);
    let mut msg = [0u16; 32];
    let ok = lps::lps_reply(c, n.max(0) as usize, &mut msg);
    o.0.push_str(&format!("{tag} ok={} n={}", ok as i32, n));
    for i in 0..n.max(0) as usize {
        o.0.push_str(&format!(" {:04x}", msg[i]));
    }
    o.0.push('\n');
}

fn gmt_fixed() -> f64 {
    123456.75
}
fn gmt_none() -> f64 {
    -1.0
}

#[test]
fn scen_lps() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    clear_env();
    lps::reset();
    let mut o = W(String::new());

    o.pi("owns_b12", lps::lps_owns(12, ldb_cmd(0x3, 0)) as i64);
    o.pi("owns_b13", lps::lps_owns(13, ldb_cmd(0x3, 0)) as i64);
    o.pi("owns_b11", lps::lps_owns(11, ldb_cmd(0x3, 0)) as i64);
    o.pi("owns_iua16", lps::lps_owns(12, (16 << 19) | (0x3 << 15)) as i64);

    lps_interrogate(&mut o);

    lps::lps_set_gmt_source(gmt_fixed);
    lps::lps_command_line("hold");
    lps::lps_command_line("gmtlo +10");
    lps::lps_command_line("gmtlo=99999");
    lps::lps_command_line("code 7 1234 abcd");
    lps::lps_command_line("bypass_a");
    lps::lps_command_line("GO_AUTO");
    lps::lps_command_line("nonsense");

    lps_interrogate(&mut o);
    for i in 1..=6 {
        lps_deliver(&mut o, &format!("m{i}"));
    }
    o.pi("auto_seq", lps::lps_auto_sequence_given() as i64);
    lps_interrogate(&mut o);

    {
        let c = ldb_cmd(0xD, 0);
        o.pi("intdata_words", lps::lps_read_words(c, 0) as i64);
        let mut out = [0u16; 1];
        lps::lps_reply(c, 1, &mut out);
        o.pw("intdata", &out);
        let c = ldb_cmd(0x2, 0);
        o.pi("statreq_words", lps::lps_read_words(c, 0) as i64);
        let mut out = [0u16; 1];
        lps::lps_reply(c, 1, &mut out);
        o.pw("statreq", &out);
    }
    lps::lps_command_line("resume");
    {
        let c = ldb_cmd(0x5, 0);
        o.pi("ga_armed4", lps::lps_read_words(c, 4) as i64);
        let mut msg = [0u16; 4];
        lps::lps_reply(c, 4, &mut msg);
        o.pw("ga4", &msg);
    }
    {
        let c = ldb_cmd(0x5, 0);
        o.pi("ga_empty", lps::lps_read_words(c, 0) as i64);
    }

    for _ in 0..20 {
        lps::lps_command_line("hold");
    }
    let mut nd = 0;
    loop {
        let c = ldb_cmd(0x5, 0);
        let n = lps::lps_read_words(c, 0);
        if n <= 0 {
            break;
        }
        let mut msg = [0u16; 32];
        lps::lps_reply(c, n as usize, &mut msg);
        nd += 1;
    }
    o.pi("overflow_delivered", nd);
    lps::lps_command_line("resume");
    lps_deliver(&mut o, "after_overflow");

    lps::lps_set_gmt_source(gmt_none);
    lps::lps_command_line("gmtlo +5");
    lps_interrogate(&mut o);
    lps::lps_command_line("gmtlo=55");
    lps_deliver(&mut o, "gmt_abs");

    {
        let c = ldb_cmd(0x9, 4);
        o.pi("is_tx", lps::lps_is_transmit(c) as i64);
        o.pi("tx_words", lps::lps_transmit_words(c) as i64);
        let mut resp: [u16; 5] = [((6 << 11) | 7) as u16, 1, 0, 1000, 0];
        let mut s: u32 = 0;
        for x in resp.iter().take(4) {
            s += *x as u32;
        }
        resp[4] = s as u16;
        lps::lps_write(c, &resp, 5);
        o.pi("not_tx", lps::lps_is_transmit(ldb_cmd(0x3, 0)) as i64);
    }

    let mut b = [0.0f64; 2];
    o.pi("saveN", lps::lps_save(&mut b, 2) as i64);
    o.pd("saved0", b[0]);
    o.pd("saved1", b[1]);
    lps::lps_load(&b, 2);
    let mut z = [0.0f64; 2];
    o.pi("loaded_save", lps::lps_save(&mut z, 2) as i64);
    o.pd("loaded0", z[0]);
    o.pd("loaded1", z[1]);
    lps::lps_load(&z, 1); // n=1: only the flag moves
    let mut z2 = [0.0f64; 2];
    lps::lps_save(&mut z2, 2);
    o.pd("after_n1", z2[1]);
    finish("lps", &o.0);
}
