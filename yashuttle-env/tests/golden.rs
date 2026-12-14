//! Byte-golden replay: each `tests/fixtures/NN-name.in` scenario script is
//! executed against the Rust port with the same scripted fake clock, CPU
//! stubs and env (`.env` sidecar) the stock C probe used to record
//! `tests/golden/NN-name.golden` (see `oracle/run_goldens.sh`). Any byte
//! of the transcript differing — state dumps, stub echoes, stderr lines —
//! fails the test with a diff of the two.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use yashuttle_env::cfmt;
use yashuttle_env::rtpacer::{PaceResult, PacedCpu, PacerHost, Rtpacer};

#[derive(Default)]
struct World {
    now: f64,
    sim: f64,
    wait: bool,
    can_wake: bool,
    wake_on_adv: bool,
    lines: Vec<String>,
    env: HashMap<String, String>,
    rate_path: Option<PathBuf>,
}

struct Host(Rc<RefCell<World>>);
struct Cpu(Rc<RefCell<World>>);

impl PacerHost for Host {
    fn now_seconds(&mut self) -> f64 {
        self.0.borrow().now
    }
    fn sleep_seconds(&mut self, seconds: f64) {
        // mirrors oracle/clockstub.c: echo bits, advance fake clock exactly
        self.0.borrow_mut().lines.push(format!(">SLEEP {:016x}", seconds.to_bits()));
        self.0.borrow_mut().now += seconds;
    }
    fn env_var(&mut self, name: &str) -> Option<String> {
        self.0.borrow().env.get(name).cloned()
    }
    fn stderr_line(&mut self, line: &str) {
        self.0.borrow_mut().lines.push(line.to_string());
    }
    fn read_rate_file(&mut self) -> Option<Vec<u8>> {
        std::fs::read(self.0.borrow().rate_path.as_ref()?).ok()
    }
}

impl PacedCpu for Cpu {
    fn elapsed_time_us(&self) -> f64 {
        self.0.borrow().sim
    }
    fn wait_state(&self) -> bool {
        self.0.borrow().wait
    }
    fn can_wake(&mut self) -> bool {
        let mut w = self.0.borrow_mut();
        let v = w.can_wake;
        w.lines.push(format!(">CANWAKE {}", v as i32));
        v
    }
    fn advance_idle_ns(&mut self, ns: f64) {
        let mut w = self.0.borrow_mut();
        w.lines.push(format!(">ADV {:016x}", ns.to_bits()));
        w.sim += ns / 1000.0;
        if w.wake_on_adv {
            w.wait = false;
        }
    }
}

fn bits(tok: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(tok, 16).unwrap())
}

fn push(w: &Rc<RefCell<World>>, s: impl Into<String>) {
    w.borrow_mut().lines.push(s.into());
}

fn replay(fixture: &Path, env: &HashMap<String, String>) -> String {
    let dir = std::env::temp_dir().join(format!("yashuttle-env-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut w = World::default();
    w.can_wake = true; // stub default, matches cpustub.c initialisers
    w.env = env.clone();
    w.rate_path = env.get("YAGPC_RATE_FILE").cloned().map(|p| dir.join(p));
    if let Some(p) = &w.rate_path {
        let _ = std::fs::remove_file(p); // stale file from a previous run
    }
    let w = Rc::new(RefCell::new(w));
    let mut host = Host(w.clone());
    let mut cpu = Cpu(w.clone());
    let mut pacer: Option<Rtpacer> = None;

    let script = std::fs::read_to_string(fixture).unwrap();
    for line in script.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut it = line.split(' ');
        let op = it.next().unwrap();
        let arg = |i: usize| -> String {
            line.split(' ').nth(i).unwrap_or("").to_string()
        };
        match op {
            "T" => { w.borrow_mut().now = bits(&arg(1)); push(&w, "T"); }
            "SIM" => { w.borrow_mut().sim = bits(&arg(1)); push(&w, "SIM"); }
            "WAIT" => { let v = arg(1) != "0"; w.borrow_mut().wait = v; push(&w, format!("WAIT {}", v as i32)); }
            "CANWAKE" => { let v = arg(1) != "0"; w.borrow_mut().can_wake = v; push(&w, format!("CANWAKE {}", v as i32)); }
            "WAKEONADV" => { let v = arg(1) != "0"; w.borrow_mut().wake_on_adv = v; push(&w, format!("WAKEONADV {}", v as i32)); }
            "INIT" => {
                let f = bits(&arg(1));
                let t = bits(&arg(2));
                match pacer.as_mut() {
                    // 2nd+ INIT is the stock rtpacer_init re-call on the same
                    // struct (paused/gpcId/knob memos survive).
                    Some(p) => p.init(&mut host, &mut cpu, f, t),
                    None => pacer = Some(Rtpacer::new(&mut host, &mut cpu, f, t)),
                }
                push(&w, "INIT");
            }
            "GPCID" => { let v: i32 = arg(1).parse().unwrap(); w.borrow_mut().lines.push(format!("GPCID {v}")); pacer.as_mut().unwrap().gpc_id = v; }
            "AHEAD" => {
                push(&w, "AHEAD");
                let v = pacer.as_mut().unwrap().ahead_ms(&mut host, &mut cpu);
                push(&w, format!("AHEADMS {:016x}", v.to_bits()));
            }
            "PACE" => { push(&w, "PACE-OP"); pacer.as_mut().unwrap().pace(&mut host, &mut cpu); }
            "WALLMS" => {
                push(&w, "WALLMS");
                let v = pacer.as_mut().unwrap().wall_ms(&mut host);
                push(&w, format!("WALLMSV {:016x}", v.to_bits()));
            }
            "PAUSED" => push(&w, format!("PAUSED {}", pacer.as_ref().unwrap().paused() as i32)),
            "PAUSEPOLL" => { push(&w, "PAUSEPOLL"); pacer.as_mut().unwrap().pause_poll(&mut host, &mut cpu); }
            "REBASE" => {
                push(&w, "REBASE");
                use yashuttle_env::rtpacer::RebaseWhy;
                let why = [RebaseWhy::Pace, RebaseWhy::Wake, RebaseWhy::Peer, RebaseWhy::Resync][arg(1).parse::<usize>().unwrap()];
                pacer.as_mut().unwrap().rebase(&mut host, &mut cpu, why);
            }
            "RESYNC" => { push(&w, "RESYNC"); pacer.as_mut().unwrap().resync(&mut host, &mut cpu); }
            "ENTERIDLE" => { push(&w, "ENTERIDLE"); pacer.as_mut().unwrap().enter_idle(&mut host, &mut cpu); }
            "ADVANCE" => {
                push(&w, "ADVANCE");
                let r = pacer.as_mut().unwrap().advance_idle(&mut host, &mut cpu);
                let (n, name) = match r {
                    PaceResult::Resumed => (0, "resumed"),
                    PaceResult::Masked => (1, "masked"),
                    PaceResult::Timeout => (2, "timeout"),
                    PaceResult::Waiting => (3, "waiting"),
                };
                push(&w, format!("RES {n} {name}"));
            }
            "RESNAME" => {
                // stock switch: named arms + default -> "waiting" (probe may pass any int)
                let name = match arg(1).parse::<i32>().unwrap() {
                    0 => PaceResult::Resumed.name(),
                    1 => PaceResult::Masked.name(),
                    2 => PaceResult::Timeout.name(),
                    _ => PaceResult::Waiting.name(),
                };
                push(&w, format!("RESNAME {name}"));
            }
            "SETCAP" => { push(&w, "SETCAP"); pacer.as_mut().unwrap().set_idle_cap_ns(bits(&arg(1))); }
            "NOTELOOP" => { push(&w, "NOTELOOP"); pacer.as_mut().unwrap().note_idle_loop(bits(&arg(1)), bits(&arg(2))); }
            "NOTEPEER" => { push(&w, "NOTEPEER"); pacer.as_mut().unwrap().note_peer_hold(bits(&arg(1)), arg(2) != "0"); }
            "NOTEBUS" => { push(&w, "NOTEBUS"); pacer.as_mut().unwrap().note_bus_service(bits(&arg(1))); }
            "NOTEEXEC" => { push(&w, "NOTEEXEC"); pacer.as_mut().unwrap().note_exec(bits(&arg(1))); }
            "RATEFILE" => {
                push(&w, "RATEFILE");
                let content = if line == "RATEFILE" { String::new() } else { line["RATEFILE ".len()..].to_string() };
                let path = w.borrow().rate_path.clone();
                if let Some(path) = path {
                    std::fs::write(path, content).unwrap();
                }
            }
            "GPRINT" => { let v = bits(&arg(1)); push(&w, format!("GPRINT {}", cfmt::g(v))); }
            "DUMP" => dump(&w, pacer.as_mut().unwrap()),
            other => panic!("unknown op {other}"),
        }
    }
    push(&w, "END");
    let out = std::mem::take(&mut w.borrow_mut().lines).join("\n") + "\n";
    out
}

fn dump(w: &Rc<RefCell<World>>, p: &mut Rtpacer) {
    macro_rules! d { ($name:expr, $v:expr) => { push(w, format!("  {} {:016x}", $name, $v.to_bits())); }; }
    let (clock_now, sim, wait) = {
        let world = w.borrow();
        (world.now, world.sim, world.wait)
    };
    push(w, "DUMP");
    d!("factor", p.factor);
    d!("rateCheckSeconds", p.rate_check_seconds);
    push(w, format!("  paused {}", p.paused as i32));
    d!("idleTimeoutMs", p.idle_timeout_ms);
    d!("minSleepMs", p.min_sleep_ms);
    d!("idlePollSeconds", p.idle_poll_seconds);
    d!("wallStartSeconds", p.wall_start_seconds);
    d!("simStartUs", p.sim_start_us);
    d!("wallBirthSeconds", p.wall_birth_seconds);
    d!("idleStartWallSeconds", p.idle_start_wall_seconds);
    d!("idleStartSimUs", p.idle_start_sim_us);
    d!("statLastReportSeconds", p.stat_last_report_seconds);
    d!("statIdleWallSeconds", p.stat_idle_wall_seconds);
    d!("statSleepSeconds", p.stat_sleep_seconds);
    push(w, format!("  statIdleCalls {}", p.stat_idle_calls));
    push(w, format!("  statCappedCalls {}", p.stat_capped_calls));
    d!("statCappedLostMs", p.stat_capped_lost_ms);
    push(w, format!("  statRebaseCalls {}", p.stat_rebase_calls));
    d!("statRebaseLostMs", p.stat_rebase_lost_ms);
    for i in 0..4 {
        push(w, format!("  whyCalls{i} {}", p.stat_rebase_why_calls[i]));
        d!(format!("whyMs{i}").as_str(), p.stat_rebase_why_ms[i]);
    }
    d!("statIdleLoopWallS", p.stat_idle_loop_wall_s);
    d!("statIdleLoopSimS", p.stat_idle_loop_sim_s);
    d!("statFlushWallS", p.stat_flush_wall_s);
    push(w, format!("  statFlushCalls {}", p.stat_flush_calls));
    d!("statExecWallS", p.stat_exec_wall_s);
    push(w, format!("  statExecCalls {}", p.stat_exec_calls));
    d!("statHoldWallS", p.stat_hold_wall_s);
    push(w, format!("  statHoldCalls {}", p.stat_hold_calls));
    push(w, format!("  statHoldGot {}", p.stat_hold_got));
    push(w, format!("  gpcId {}", p.gpc_id));
    d!("clock", clock_now);
    push(w, format!("  cpu sim={:016x} wait={}", sim.to_bits(), wait as i32));
}

fn run_fixture(name: &str) {
    let fx = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut env = HashMap::new();
    if let Ok(side) = std::fs::read_to_string(fx.join(format!("{name}.env"))) {
        for l in side.lines().filter(|l| !l.is_empty()) {
            let (k, v) = l.split_once('=').unwrap();
            env.insert(k.to_string(), v.to_string());
        }
    }
    if env.contains_key("YAGPC_RATE_FILE") {
        env.insert("YAGPC_RATE_FILE".into(), format!("rate-{name}"));
    }
    let got = replay(&fx.join(format!("{name}.in")), &env);
    let golden = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(format!("{name}.golden")),
    )
    .unwrap();
    if got != golden {
        let g: Vec<_> = got.lines().collect();
        let e: Vec<_> = golden.lines().collect();
        let mut msg = format!("golden mismatch for {name} (rust vs stock-C):\n");
        for i in 0..g.len().max(e.len()) {
            let a = g.get(i).copied().unwrap_or("<eof>");
            let b = e.get(i).copied().unwrap_or("<eof>");
            if a != b {
                msg.push_str(&format!("line {}:\n  rust:  {a}\n  stock: {b}\n", i + 1));
            }
        }
        panic!("{msg}");
    }
}

#[test]
fn goldens() {
    let mut names: Vec<String> = std::fs::read_dir(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"),
    )
    .unwrap()
    .filter_map(|e| {
        let n = e.unwrap().file_name().into_string().unwrap();
        n.strip_suffix(".in").map(|s| s.to_string())
    })
    .collect();
    names.sort();
    assert!(names.len() >= 20, "expected the full fixture set, found {names:?}");
    for n in names {
        run_fixture(&n);
    }
}

// ---- cparse/cfmt self-checks (edges not every golden reaches) ----

#[test]
fn cparse_edges() {
    use yashuttle_env::cparse::{fscanf_f64, strtod_full};
    assert_eq!(strtod_full("1.5"), Some(1.5));
    assert_eq!(strtod_full(" 1.5"), Some(1.5)); // leading space fine
    assert_eq!(strtod_full("1.5 "), None); // trailing space: end != NUL
    assert_eq!(strtod_full("4.5e"), None); // dangling e does not consume
    assert_eq!(fscanf_f64(b"4.5e"), Some(4.5)); // prefix backtrack
    assert_eq!(fscanf_f64(b"abc"), None);
    assert_eq!(fscanf_f64(b""), None);
    assert_eq!(fscanf_f64(b"-0"), Some(-0.0f64));
    assert_eq!(fscanf_f64(b"0x1.8p1"), Some(3.0)); // glibc strtod hex form
    assert_eq!(fscanf_f64(b"0x1p"), Some(1.0)); // backtrack to 0x1
    assert_eq!(strtod_full("inf"), Some(f64::INFINITY));
    assert_eq!(strtod_full("INFINITY"), Some(f64::INFINITY));
    assert!(strtod_full("nan").unwrap().is_nan());
    assert_eq!(strtod_full("1e999"), Some(f64::INFINITY));
    assert_eq!(fscanf_f64(b"1e-999"), Some(0.0)); // glibc underflow -> 0
}

#[test]
fn cfmt_edges() {
    assert_eq!(cfmt::g(0.0), "0");
    assert_eq!(cfmt::g(-0.0), "-0");
    assert_eq!(cfmt::g(f64::NAN), "nan");
    assert_eq!(cfmt::g(f64::NEG_INFINITY), "-inf");
    assert_eq!(cfmt::g(2.0), "2");
    assert_eq!(cfmt::g(0.5), "0.5");
    assert_eq!(cfmt::g(1e-4), "0.0001");
    assert_eq!(cfmt::g(1e-5), "1e-05");
    assert_eq!(cfmt::g(99999.95), "99999.9"); // binary value < .95 tie; glibc golden agrees
    assert_eq!(cfmt::g(1234567.0), "1.23457e+06");
    assert_eq!(cfmt::g(-123456.7), "-123457");
    assert_eq!(cfmt::g(1e20), "1e+20");
}
