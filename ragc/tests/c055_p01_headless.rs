//! THROWAWAY (#[ignore]): headless Comanche055 PROG 01 driver. Same engine
//! config as c055_pro_start (StaticDsky queue -> KEYRUPT, ch7-inert tier),
//! plus the LaunchSim CM environment modeled inline: ch30 pad words, one-time
//! compass era-load, gyro-GYROCTR torquing + CDU-drive bursts + counter
//! write-back (mirrors launchsim.rs pump, the stock NASSP agc_engine.c laws).
//! Prints DSKY snapshot + MODECADR window every tick. Evidence for issue #61.
//! Run: cargo test --release -p ragc --test c055_p01_headless -- --ignored --nocapture
use ragc_core::consts::cpu::{REG_A, REG_EB, REG_FB, REG_L, REG_PC, REG_Q};
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::Mutex;

static QUEUE: Mutex<VecDeque<u16>> = Mutex::new(VecDeque::new());
static CH15: AtomicU16 = AtomicU16::new(0);
static LASTFB: AtomicU16 = AtomicU16::new(0);
static GOJCNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// Full retire-transition graph (from,to)->count and one wedge-time trace.
static TRANS: Mutex<std::collections::BTreeMap<(u16, u16), usize>> =
    Mutex::new(std::collections::BTreeMap::new());
static RING: Mutex<std::collections::VecDeque<(u16, u16, u16, u16, u16)>> =
    Mutex::new(std::collections::VecDeque::new());
static TRACED: AtomicU16 = AtomicU16::new(0);
static STEPQ: Mutex<std::collections::VecDeque<(u16, u16)>> =
    Mutex::new(std::collections::VecDeque::new());
static INPCNT: AtomicU16 = AtomicU16::new(0);
/// Product-contract retire stream ("pc A L Q EB FB", c055_prod_harness.c
/// format) + trap tally, for per-instruction diff vs the stock run.
static STREAM: std::sync::OnceLock<
    Mutex<std::io::BufWriter<std::fs::File>>,
> = std::sync::OnceLock::new();
static T6043: AtomicU16 = AtomicU16::new(0);
static P177: AtomicU16 = AtomicU16::new(0);
static RETIRED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static LAST_SC1: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0xFFFF);
static LASTTRAP: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
fn stream() -> &'static Mutex<std::io::BufWriter<std::fs::File>> {
    STREAM.get_or_init(|| {
        let f = std::fs::File::create(
            "C:\\Users\\erikc\\AppData\\Local\\Temp\\opencode\\hl_stream.txt",
        )
        .unwrap();
        Mutex::new(std::io::BufWriter::with_capacity(1 << 20, f))
    })
}
/// Bank-33 (PROG 01 link+IMU code) PC hotspots, and all-bank hotspot maps.
static HOT: Mutex<[BTreeMap<u16, usize>; 3]> =
    Mutex::new([BTreeMap::new(), BTreeMap::new(), BTreeMap::new()]);

/// yaYUL listing symbols (FF,ADDR -> label) for labeled traces (issue #61).
/// Vendored copy (see header for provenance) so CI builds on any host.
static SYM: &str = include_str!("data/symmap_c055.txt");
struct SymTab {
    fixed: Vec<BTreeMap<u16, String>>,
    era: BTreeMap<u16, String>,
}
fn symtab() -> &'static SymTab {
    static S: std::sync::OnceLock<SymTab> = std::sync::OnceLock::new();
    S.get_or_init(|| {
        let mut fixed = vec![BTreeMap::new(); 36];
        let mut era = BTreeMap::new();
        for line in SYM.lines() {
            let mut it = line.splitn(4, ' ');
            match (it.next(), it.next(), it.next(), it.next()) {
                (Some("F"), Some(f), Some(a), Some(l)) => {
                    if let (Ok(f), Ok(a)) = (f.parse::<usize>(), a.parse::<u16>()) {
                        if f < 36 {
                            fixed[f].entry(a).or_insert_with(|| l.to_string());
                        }
                    }
                }
                (Some("E"), Some(a), Some(l), _) => {
                    if let Ok(a) = a.parse::<u16>() {
                        era.entry(a).or_insert_with(|| l.to_string());
                    }
                }
                _ => {}
            }
        }
        SymTab { fixed, era }
    })
}
fn src_label(pc: u16, fb: u16) -> String {
    let s = symtab();
    let mp = if (pc as usize) < 0o2000 {
        &s.era
    } else if (pc as usize) < 0o4000 {
        &s.fixed[((fb >> 10) as usize).min(35)]
    } else if (pc as usize) < 0o6000 {
        &s.fixed[2]
    } else {
        &s.fixed[3]
    };
    match mp.range(..=pc).next_back() {
        Some((a, l)) => {
            let off = pc - a;
            if off == 0 {
                l.clone()
            } else {
                format!("{l}+{off:o}")
            }
        }
        None => format!("{pc:05o}"),
    }
}

struct StaticDsky;
impl AgcIoPeriph for StaticDsky {
    fn read(&self, channel_idx: usize) -> u16 {
        match channel_idx {
            ragc_core::consts::io::CHANNEL_MNKEYIN => CH15.load(Ordering::Relaxed),
            // ch33 bit15 = OSC FAIL. GOPROG (restart lead-in, reached by a
            // VERB 37 PROG start) fresh-starts via DOFSTART when it is set.
            ragc_core::consts::io::CHANNEL_CHAN33 => 0,
            _ => 0,
        }
    }
    fn write(&mut self, _c: usize, _v: u16) {}
    fn is_interrupt(&mut self) -> u16 {
        match QUEUE.lock().unwrap().pop_front() {
            Some(code) => {
                CH15.store(code, Ordering::Relaxed);
                (1 << ragc_core::consts::cpu::RUPT_KEY1) as u16
            }
            None => 0,
        }
    }
}
struct Null;
impl AgcIoPeriph for Null {
    fn read(&self, _c: usize) -> u16 {
        0
    }
    fn write(&mut self, _c: usize, _v: u16) {}
    fn is_interrupt(&mut self) -> u16 {
        0
    }
}

fn c15(v: f64) -> u16 {
    ((v.round() as i64) & 0o77777) as u16
}
fn s16(c: u16) -> i16 {
    let v = c & 0o77777;
    if v & 0o40000 != 0 {
        ((v | !0o77777) as i32) as i16
    } else {
        v as i16
    }
}

#[test]
#[ignore = "throwaway headless PROG 01 drive (issue #61)"]
fn c055_p01_headless() {
    let _ = env_logger::builder().is_test(true).filter_level(log::LevelFilter::Error).try_init();
    let mut downrupt = Null;
    let mut dsky = StaticDsky;
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(ragc_ropes::COMANCHE055_ROPE, &mut downrupt, &mut dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.reset();
    // No power-on DOWNRUPT arm (stock oracle = plain agc_engine_init).
    cpu.socket_channel_output(false);

    // Environment state (mirrors launchsim::LaunchSim, CM branch).
    const CDU_CPD: f64 = 32768.0 / 360.0;
    let _ = CDU_CPD;
    let mut plat = [0.0f64; 3];
    let mut preloaded = false;
    // Engine-seconds per tick: 30k instructions ~ 3 cycles/instr ~ 90k MCT /
    // 85470 MCT/s.
    let dt = 30_000.0 * 3.0 / 85_470.0;

    let mut face = dsky_rs::display::Dsky::new();

    // Baseline idle + IMU on + compass era-load. Pulse-granular CM env
    // (post issue #61 core port): feed runs every 3000 retires inside
    // step_f, chasing plat through the mechanical CDU FIFO + PIPA dither.
    // Platform starts at the pad attitude the old fixed targets encoded
    // (X=+45deg, Y=0, Z=+90deg); gyro torquing moves plat -> pulses follow.
    plat = [45.0f64, 0.0, 90.0];
    let mut pipa_ph = 0u32;
    cpu.inject_input_channel(0o30, 0o37777);
    cpu.inject_input_channel(0o33, 0); // CM alarm latches cold (c055_prod_harness.c seed)
    for _ in 0..7 {
        step_f(&mut cpu, 30_000, &mut face, &mut |c| env_subfeed(c, &plat, &mut pipa_ph));
    }
    cpu.inject_input_channel(0o30, 0o17377);
    for _ in 0..7 {
        step_f(&mut cpu, 30_000, &mut face, &mut |c| env_subfeed(c, &plat, &mut pipa_ph));
    }
    // V37E01E, then PRO.
    for kc in [17u16, 3, 7, 28, 16, 1, 28] {
        QUEUE.lock().unwrap().push_back(kc);
        step_f(&mut cpu, 30_000, &mut face, &mut |c| env_subfeed(c, &plat, &mut pipa_ph));
    }
    cpu.inject_input_channel(0o32, 0); // PRO press
    step_f(&mut cpu, 30_000, &mut face, &mut |c| env_subfeed(c, &plat, &mut pipa_ph));
    cpu.inject_input_channel(0o32, 0o20000); // release
    step_f(&mut cpu, 30_000, &mut face, &mut |c| env_subfeed(c, &plat, &mut pipa_ph));
    println!("HL after-PRO PC {:05o}", cpu.read(REG_PC));

    for tick in 0..200u32 {
        step_f(&mut cpu, 30_000, &mut face, &mut |c| env_subfeed(c, &plat, &mut pipa_ph));
        // ---- CM environment tick (launchsim pump CM block, same laws) ----
        if !preloaded {
            let put = |cpu: &mut AgcCpu, cell: usize, rev: f64| {
                let hi = rev.trunc();
                cpu.write_erasable_flat(cell, c15(hi));
                cpu.write_erasable_flat(cell + 1, c15((rev - hi) * 32768.0));
            };
            put(&mut cpu, 0o2403, 28.608 / 360.0); // LATITUDE
            put(&mut cpu, 0o2401, 74.05 / 360.0); // AZIMUTH
            preloaded = true;
        }
        let mut ch14 = cpu.read_io(0o14);
        let ctr = cpu.read(0o47);
        if ch14 & 0o1000 != 0 && ctr != 0 {
            let n = ((dt * 3200.0) as u16).min(ctr);
            cpu.write(0o47, ctr - n);
            let mut deg = n as f64 * 360.0 / (32768.0 * 64.0);
            if ch14 & 0o400 != 0 {
                deg = -deg;
            }
            let axis = match (ch14 & 0o200 != 0, ch14 & 0o100 != 0) {
                (true, true) => Some(2),
                (true, false) => Some(1),
                (false, true) => Some(0),
                _ => None,
            };
            if let Some(a) = axis {
                plat[a] += deg;
            }
            if ctr - n == 0 {
                ch14 &= !0o1000;
                cpu.inject_input_channel(0o14, ch14);
            }
        }
        for i in 0..3 {
            let bit = match i {
                0 => 0o40000,
                1 => 0o20000,
                _ => 0o10000,
            };
            if ch14 & bit == 0 {
                continue;
            }
            let cmd = s16(cpu.read(0o50 + i));
            if cmd == 0 {
                continue;
            }
            let step_n = (cmd.signum() as i32) * ((dt * 320.0) as i32).min(cmd.abs() as i32);
            let rest = cmd as i32 - step_n;
            cpu.write(0o50 + i, c15(rest as f64));
            plat[i] += step_n as f64 / CDU_CPD;
            if rest == 0 {
                ch14 &= !bit;
                cpu.inject_input_channel(0o14, ch14);
            }
        }
        if tick % 2 == 1 || tick < 5 || tick > 190 {
            let pc = cpu.read(REG_PC);
            let eb = cpu.read(REG_EB);
            let fb = cpu.read(REG_FB);
            let ra = cpu.read(REG_A);
            let rl = cpu.read(REG_L);
            let rq = cpu.read(REG_Q);
            let ch = cpu.read_io(0o14);
            let g = cpu.read(0o47);
            let k0 = cpu.read(0o50);
            let k1 = cpu.read(0o51);
            let k2 = cpu.read(0o52);
            let u0 = cpu.read(0o32);
            let u1 = cpu.read(0o33);
            let u2 = cpu.read(0o34);
            // MODECADR window per ERASABLE_ASSIGNMENTS (IMUCADR etc. are
            // aliases); dump a small neighborhood.
            let m2 = cpu.read_erasable_flat(0o1602);
            let m3 = cpu.read_erasable_flat(0o1603);
            let m4 = cpu.read_erasable_flat(0o1604);
            // Live opcode under the PC through the CPU's own ROM window.
            let wfix = cpu.read(pc as usize);
            let _ = wfix;
            let opc = ragc_core::disasm::disasm(pc, wfix)
                .map(|i| format!("{:?} {:05o}", i.mnem, i.get_data_bits()))
                .unwrap_or_else(|_| "??".into());
            println!(
                "HL t{tick} Z {pc:05o} FB {fb:06o} EB {eb:05o} W [{opc}] A {ra:05o} L {rl:05o} Q {rq:05o} CH14 {ch:05o} GYRO {g:05o} CMD {k0:05o} {k1:05o} {k2:05o} CDU {u0:05o} {u1:05o} {u2:05o} MODE {m2:05o} {m3:05o} {m4:05o} plat {:.2} {:.2} {:.2} lamps={:?}",
                plat[0], plat[1], plat[2],
                face.lit_lamps()
            );
        }
    }
    {
        use std::io::Write;
        let _ = stream().lock().unwrap().flush();
    }
    println!(
        "HL tally retired={} trap6043={} pc177={} lasttrap={}",
        RETIRED.load(Ordering::Relaxed),
        T6043.load(Ordering::Relaxed),
        P177.load(Ordering::Relaxed),
        LASTTRAP.load(Ordering::Relaxed)
    );
    println!("HL done");
    // Where does the wedge jump word live? Decode every physical block the
    // way AgcRom::read does and report logical/physical locations.
    const REF: [usize; 36] = [2, 3, 0, 1, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
        16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35];
    for logical in 0..36usize {
        let phys = REF[logical];
        for (o, w) in ragc_ropes::COMANCHE055_ROPE[phys].iter().enumerate() {
            let d = (u16::from_be(*w) >> 1) & 0x7fff;
            if d == 0o000177 {
                println!("  HLWORD 000177 logical bank {logical:02} offset {o:04o} (phys {phys:02})");
            }
        }
    }
    {
        let mut t: Vec<((u16, u16), usize)> =
            TRANS.lock().unwrap().iter().map(|(k, v)| (*k, *v)).collect();
        t.sort_by_key(|e| std::cmp::Reverse(e.1));
        println!("HL top retire transitions:");
        for ((a, b), n) in t.iter().take(40) {
            println!("  {a:05o} -> {b:05o} : {n}");
        }
    }
    println!("HL alarms [ruptlock norupt tctrap notc nw standby warn] = {:?}", cpu.alarm_counters());
    println!("HL rupts(1..10) = {:?}", cpu.rupt_counters());
    let h = HOT.lock().unwrap();
    for (name, i) in [("B33", 0), ("B6", 1), ("B5", 2)] {
        let mut v: Vec<(usize, &usize)> = h[i].iter().map(|(k, c)| (*k as usize, c)).collect();
        v.sort_by(|a, b| b.1.cmp(a.1));
        println!("== {name} top ==");
        for (k, c) in v.iter().take(30) {
            println!("{k:05o} {c}");
        }
    }
}

/// Bank label for a retire PC given current FB (0=fixed, else logical bank).
fn bank_of(_z: u16, fb: u16) -> Option<usize> {
    if (0o2000..0o4000).contains(&fb) {
        None
    } else {
        Some((fb >> 10) as usize)
    }
}

/// Per-250-retire (~750 MCT ~ 0.0088 s engine time) environment feed:
/// CDU pulses chasing the platform through the mechanical FIFO and
/// quiescent PIPA dither pulses (PINC/MINC, one per sub-window ~ stock
/// 50 pps was bursty-continuous; 750 MCT spacing approximates it).
/// c055_prod_harness.c env_subfeed, law-for-law (this harness is the
/// stock-diff mirror; the PRODUCT pump law lives in launchsim.rs).
fn env_subfeed(cpu: &mut AgcCpu, plat: &[f64; 3], pipa_ph: &mut u32) {
    const CPD: f64 = 32768.0 / 360.0;
    for i in 0..3 {
        let cur0 = cpu.read(0o32 + i) as i32;
        let cur = if cur0 >= 0o40000 { cur0 - 0o100000 } else { cur0 };
        let x = plat[i] * CPD;
        let tgt = if x < 0.0 { (x - 0.5).trunc() } else { (x + 0.5).trunc() } as i32;
        let d = (tgt - cur).clamp(-2, 2);
        for _ in 0..d.abs() {
            cpu.unprogrammed_increment(0o32 + i, if d > 0 { 1 } else { 3 });
        }
    }
    let ax = *pipa_ph % 3;
    let it = if *pipa_ph & 1 == 1 { 2 } else { 0 };
    cpu.unprogrammed_increment(0o37 + ax as usize, it);
    *pipa_ph += 1;
}

/// Retire `n` Z-changing steps, feeding the panel face + tracing (issue #61).
static W67: AtomicU16 = AtomicU16::new(0);
static LOCDBG: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static DANZCNT: AtomicU16 = AtomicU16::new(0);
static GOPCNT: AtomicU16 = AtomicU16::new(0);
fn step_f(
    cpu: &mut AgcCpu,
    n: usize,
    face: &mut dsky_rs::display::Dsky,
    feed: &mut dyn FnMut(&mut AgcCpu),
) {
    let mut prev = cpu.read(REG_PC);
    let mut w67 = cpu.read_erasable_flat(0o67) as u16;
    let mut got = 0;
    let mut guard = 0;
    let mut ev: Vec<String> = Vec::new();
    while got < n {
        let pc = cpu.read(REG_PC);
        cpu.step();
        if std::env::var_os("RAGC_PROBE").is_some()
            && ((64028..=64031).contains(&RETIRED.load(Ordering::Relaxed))
                || (895..=915).contains(&(cpu.total_cycles & 0x0000_FFFF_FFFF_FFFF)))
        {
            let z0 = cpu.read(REG_PC);
            let q0 = cpu.read(REG_Q) & 0o77777;
            let (t1, t3, t4) = (cpu.read(0o25), cpu.read(0o26), cpu.read(0o27));
            let sct = cpu.probe_scaler_ticks();
            let sc = sct & 0o37;
            let sc1 = sct & 0o7777;
            let ac = cpu.alarm_counters();
            let (r0, g0, e0) = (cpu.rupt, cpu.gint, cpu.ec_flag);
            println!(
                "S {} {:05o}->{:05o} RUPT {:05o} AI {} EC {} Q {:05o} T134 {:05o} {:05o} {:05o} SC {:03o} AC {:?} SC1 {:05o} CYC {} CH77 {:05o}",
                RETIRED.load(Ordering::Relaxed),
                pc,
                z0,
                r0,
                g0,
                e0,
                q0,
                t1,
                t3,
                t4,
                sc,
                ac,
                sc1,
                cpu.total_cycles & 0x0000_FFFF_FFFF_FFFF,
                cpu.read_io(0o77)
            );
        }
        // PRODUCT ch33 = StaticDsky bus drive: always 0 (mirrors the
        // per-retire `St.InputChannel[033] = 0` pin in c055_prod_harness.c,
        // the diff oracle).
        cpu.inject_input_channel(0o33, 0);
        {
            let z0 = cpu.read(REG_PC);
            let mut q = STEPQ.lock().unwrap();
            q.push_back((pc, z0));
            if q.len() > 140 {
                q.pop_front();
            }
        }
        let nv = cpu.read_erasable_flat(0o67) as u16;
        if nv != w67 {
            let k = W67.fetch_add(1, Ordering::Relaxed);
            if k < 40 {
                let fbb = cpu.read(REG_FB);
                println!(
                    "  HLW67#{k} {:06o}->{:06o} @{:05o} [{}] FB {:06o} EB {:05o}",
                    w67, nv, prev, src_label(prev, fbb), fbb, cpu.read(REG_EB)
                );
            }
            if k == 0 {
                let r = RING.lock().unwrap();
                println!("  HLW67 run-in (120 retires, oldest first):");
                for (i, (pcx, irw, fbx, ax, qx)) in r.iter().enumerate() {
                    let s = ragc_core::disasm::disasm(*pcx, *irw)
                        .map(|i| format!("{:?} {:05o}", i.mnem, i.get_data_bits()))
                        .unwrap_or_else(|_| "??".into());
                    println!("    {:>3} {:05o} {:06o} FB {:06o} A {:05o} Q {:05o} {:24} {}", i, pcx, irw, fbx, ax, qx, src_label(*pcx, *fbx), s);
                }
            }
            w67 = nv;
        }
        guard += 1;
        assert!(guard < n * 64 + 10_000, "runaway at pc={pc:o}");
        let z = cpu.read(REG_PC);
        if z != prev {
            got += 1;
            let tot = RETIRED.fetch_add(1, Ordering::Relaxed) + 1;
            if std::env::var_os("RAGC_SC1R").is_some() {
                let sc1 = (cpu.probe_scaler_ticks() & 0o7777) as u16;
                let p = LAST_SC1.swap(sc1, Ordering::Relaxed);
                if p != sc1 {
                    println!("SCR {tot} {sc1:05o}");
                }
            }
            if std::env::var_os("RAGC_W453").is_some()
                && ((453230..=453280).contains(&(tot - 1)))
            {
                if (0o6214..=0o6230).contains(&prev) {
                    let w = cpu.read(prev as usize);
                    let s = ragc_core::disasm::disasm(prev as u16, w)
                        .map(|i| format!("{:?} {:05o}", i.mnem, i.get_data_bits()))
                        .unwrap_or_else(|_| format!("w{:06o}", w));
                    println!("W453IN {prev:05o} {w:06o} {s}");
                }
                let idxv = cpu.idx_val;
                let t4 = cpu.read(0o27);
                let sc_mcts = cpu.fetch_timers().scaler_mcts;
                let sc = cpu.fetch_timers().read_scalar();
                let sc1 = (cpu.probe_scaler_ticks() & 0o7777) as u16;
                let ch77 = cpu.read_io(0o77);
                println!(
                    "W453 {} PC {:05o} CYC {} WPC {:06o} T4 {:05o} SC {:05o} SC1 {:05o} CH77 {:05o} C0 {:05o} C1 {:05o} C2 {:05o} C3 {:05o} A {:05o} LOC {:05o} IDX {:05o} W3306 {:05o} SCm {:03o}",
                    tot - 1,
                    prev,
                    cpu.total_cycles & 0x0000_FFFF_FFFF_FFFF,
                    cpu.read(prev as usize),
                    t4,
                    sc & 0o37,
                    sc1,
                    ch77,
                    cpu.read(0),
                    cpu.read(1),
                    cpu.read(2),
                    cpu.read(3),
                    cpu.read(REG_A),
                    cpu.read(0o164),
                    idxv,
                    cpu.read(0o3306),
                    sc_mcts
                );
            }
            if std::env::var_os("RAGC_CT").is_some()
                && (tot - 1) <= 64040
            {
                println!(
                    "CT {} {} {:05o} INFL {:?}",
                    tot - 1,
                    cpu.total_cycles & 0x0000_FFFF_FFFF_FFFF,
                    z,
                    cpu.cdu_inflight()
                );
                if (0o7660..=0o7710).contains(&prev) || (0o6214..=0o6230).contains(&prev) {
                    let w = cpu.read(prev as usize);
                    let s = ragc_core::disasm::disasm(prev as u16, w)
                        .map(|i| format!("{:?} {:05o}", i.mnem, i.get_data_bits()))
                        .unwrap_or_else(|_| format!("w{:06o}", w));
                    println!("IN {prev:05o} {s}");
                }
            }
            {
                use std::io::Write;
                let mut w = stream().lock().unwrap();
                let _ = writeln!(
                    w,
                    "{:05o} {:05o} {:05o} {:05o} {:05o} {:05o}",
                    prev,
                    cpu.read(REG_A) & 0o77777,
                    cpu.read(REG_L) & 0o77777,
                    cpu.read(REG_Q) & 0o77777,
                    cpu.read(REG_EB),
                    cpu.read(REG_FB)
                );
            }
            if prev == 0o6043 {
                T6043.fetch_add(1, Ordering::Relaxed);
                LASTTRAP.store(tot, Ordering::Relaxed);
            }
            if prev == 0o0177 {
                P177.fetch_add(1, Ordering::Relaxed);
            }
            if std::env::var_os("RAGC_PROBE").is_some() && (64020..=64036).contains(&tot) {
                let (pa, pl, pq, peb, pfb) = (
                    cpu.read(REG_A) & 0o77777,
                    cpu.read(REG_L) & 0o77777,
                    cpu.read(REG_Q) & 0o77777,
                    cpu.read(REG_EB),
                    cpu.read(REG_FB),
                );
                let pidx = cpu.idx_val as i16;
                let ploc = cpu.read_erasable_flat(0o164) & 0o7777;
                let pec = cpu.ec_flag;
                let pe = cpu.read_io(0o33);
                let ir247 = cpu.read_erasable_flat(0o247);
                let (t1, t3, t4, t5, t6) = (
                    cpu.read_erasable_flat(0o1), cpu.read_erasable_flat(0o3),
                    cpu.read_erasable_flat(0o4), cpu.read_erasable_flat(0o5),
                    cpu.read_erasable_flat(0o6),
                );
                let d163 = cpu.read_io(0o163);
                let in11 = cpu.read_io(0o11);
                let e177 = cpu.read_erasable_flat(0o177);
                let irq = cpu.read(0o12);
                let irp = cpu.read(0o13);
                let ruptv = cpu.rupt;
                let aig = cpu.gint;
                println!(
                    "R {} PC {:05o} A {:05o} L {:05o} Q {:05o} EB {:05o} FB {:06o} IDX {} LOC {:05o} EC {} C33 {:05o} RUPT {:05o} AI {} IR247 {:06o} T1 {:05o} T3 {:05o} T4 {:05o} T5 {:05o} T6 {:05o} D163 {:05o} IN11 {:05o} E177 {:05o} IRQ {:05o} IRP {:05o}",
                    tot, prev, pa, pl, pq, peb, pfb, pidx, ploc, pec, pe,
                    ruptv, aig, ir247, t1, t3, t4, t5, t6, d163, in11, e177, irq, irp
                );
            }
            if std::env::var_os("RAGC_PROBE").is_some() && tot >= 64036 {
                break;
            }
            if got % 250 == 0 {
                feed(cpu);
            }
            let p = prev;
            prev = z;
            if p == 0o6040 || p == 0o6041 {
                let cnt = LOCDBG.fetch_add(1, Ordering::Relaxed);
                if cnt < 10 {
                    let loc = cpu.read_erasable_flat(0o164) as u16;
                    let w = cpu.read(loc as usize);
                    println!(
                        "  HLLOCDBG#{cnt} after p {p:05o} LOC {loc:05o} C(LOC) {w:06o} A {:05o} FB {:06o}",
                        cpu.read(REG_A), cpu.read(REG_FB)
                    );
                }
            }
            if z == 0o4000 && p != 0o4000 {
                let n = GOJCNT.fetch_add(1, Ordering::Relaxed);
                if n < 200 {
                    let e = cpu.read(REG_EB);
                    let f = cpu.read(REG_FB);
                    let a = cpu.read(REG_A);
                    let q = cpu.read(REG_Q);
                    println!("  HLGOJAM#{n} entry from {p:05o} EB {e:05o} FB {f:06o} A {a:05o} Q {q:05o}");
                }
            }
            // Retire ring; dump the 120 retires on the FIRST retirement at
            // Z 06043 (the TC 0177 landing). Entry = (pc, true word via the
            // CPU's own fetch window, LOC cell).
            {
                let mut r = RING.lock().unwrap();
                r.push_back((
                    p,
                    cpu.read(p as usize),
                    cpu.read(REG_FB),
                    cpu.read(REG_A),
                    cpu.read(REG_Q),
                ));
                if r.len() > 800 {
                    r.pop_front();
                }
            }
            // First DANZIG CCS NEWJOB (Z 06034) ever: dump deep context.
            // First entry into GOPROG (05,2526) by ANY route: what raised it.
            if z == 0o2526 && GOPCNT.fetch_add(1, Ordering::Relaxed) < 3 {
                let g = GOPCNT.load(Ordering::Relaxed);
                let r = RING.lock().unwrap();
                println!("  HLRST#{g} prehistory ({} retires, oldest first):", r.len());
                for (i, (pcx, irw, fbx, ax, qx)) in r.iter().enumerate() {
                    if i + 70 < r.len() {
                        continue;
                    }
                    let s = ragc_core::disasm::disasm(*pcx, *irw)
                        .map(|i| format!("{:?} {:05o}", i.mnem, i.get_data_bits()))
                        .unwrap_or_else(|_| "??".into());
                    println!("    {:>3} {:05o} {:06o} FB {:06o} A {:05o} Q {:05o} {:24} {}", i, pcx, irw, fbx, ax, qx, src_label(*pcx, *fbx), s);
                }
                println!("  HLRST rupt_counters {:?}", cpu.rupt_counters());
            }
            if p == 0o6034 && DANZCNT.fetch_add(1, Ordering::Relaxed) == 0 {
                let r = RING.lock().unwrap();
                println!("  HLDANZ run-in ({} retires, oldest first):", r.len());
                for (i, (pcx, irw, fbx, ax, qx)) in r.iter().enumerate() {
                    let s = ragc_core::disasm::disasm(*pcx, *irw)
                        .map(|i| format!("{:?} {:05o}", i.mnem, i.get_data_bits()))
                        .unwrap_or_else(|_| "??".into());
                    println!("    {:>3} {:05o} {:06o} FB {:06o} A {:05o} Q {:05o} {:24} {}", i, pcx, irw, fbx, ax, qx, src_label(*pcx, *fbx), s);
                }
                let mut c = |o: usize| cpu.read_erasable_flat(o) as u16;
                println!(
                    "  HLDANZ NEWJOB {:06o} PRIORITY {:06o} {:06o} {:06o} {:06o} {:06o} {:06o} {:06o} LOC {:05o} EDOP {:05o} MODE {:05o} MODECADR {:05o} {:05o} BUF2 {:05o} FIXLOC {:05o} LOCCTR {:05o} NEWPRIO {:05o}",
                    c(0o67), c(0o167), c(0o203), c(0o217), c(0o233), c(0o247), c(0o263), c(0o277),
                    c(0o164), c(0o23), c(0o163), c(0o1322), c(0o1323), c(0o133), c(0o120), c(0o62), c(0o63)
                );
            }
            if p == 0o6006 {
                let n = INPCNT.fetch_add(1, Ordering::Relaxed);
                if n < 60 {
                    let loc = cpu.read_erasable_flat(0o164) as u16;
                    let rq = cpu.read(REG_Q);
                    let f = cpu.read(REG_FB);
                    let lw = cpu.read(loc as usize);
                    println!("  HLINTPRET#{n} LOC {loc:05o} [{}] W {lw:06o} Q {rq:05o} [{}] FB {f:06o}", src_label(loc, f), src_label(rq, f));
                }
            }
            if p == 0o6043 && TRACED.swap(1, Ordering::Relaxed) == 0 {
                let r = RING.lock().unwrap();
                println!("  HLT177 run-in (120 retires, oldest first):");
                for (i, (pcx, irw, fbx, ax, qx)) in r.iter().enumerate() {
                    let s = ragc_core::disasm::disasm(*pcx, *irw)
                        .map(|i| format!("{:?} {:05o}", i.mnem, i.get_data_bits()))
                        .unwrap_or_else(|_| "??".into());
                    println!("    {:>3} {:05o} {:06o} FB {:06o} A {:05o} Q {:05o} {:24} {}", i, pcx, irw, fbx, ax, qx, src_label(*pcx, *fbx), s);
                }
                let e = cpu.read(REG_EB);
                let f = cpu.read(REG_FB);
                let a = cpu.read(REG_A);
                let q = cpu.read(REG_Q);
                let l = cpu.read(REG_L);
                let mut c = |o: usize| cpu.read_erasable_flat(o) as u16;
                println!(
                    "  HLT177 EB {e:05o} FB {f:06o} A {a:05o} L {l:05o} Q {q:05o} | LOC {:05o} 0177 {:05o} CYR {:05o} EDOP {:05o} BUF2 {:05o} {:05o} MODECADR {:05o} {:05o} 0044/45 {:05o} {:05o} 3260/61 {:05o} {:05o} BANKSET {:05o} EBANK {:05o} NEWPRIO {:05o} LOCCTR {:05o}",
                    c(0o164), c(0o177), c(0o20), c(0o23), c(0o133), c(0o134),
                    c(0o1322), c(0o1323), c(0o44), c(0o45), c(0o3260), c(0o3261),
                    c(0o117), c(0o12), c(0o63), c(0o62)
                );
                let q = STEPQ.lock().unwrap();
                println!("  HLT177 steps ({} pc_before->pc_after, oldest first):", q.len());
                for (i, (b, a)) in q.iter().enumerate() {
                    println!("    {:>3} {:05o} -> {:05o}", i, b, a);
                }
            }
            *TRANS.lock().unwrap().entry((p, z)).or_insert(0) += 1;
            let fb = cpu.read(REG_FB);
            if fb == 0o66000 {
                HOT.lock().unwrap()[0].entry(z).and_modify(|c| *c += 1).or_insert(1);
            } else if fb == 0o14000 {
                HOT.lock().unwrap()[1].entry(z).and_modify(|c| *c += 1).or_insert(1);
            } else if fb == 0o12000 {
                HOT.lock().unwrap()[2].entry(z).and_modify(|c| *c += 1).or_insert(1);
            }
            let pfb = LASTFB.swap(fb, Ordering::Relaxed);
            if pfb != fb {
                if ev.len() < 400 {
                    ev.push(format!("\n  HLFB {pfb:06o}->{fb:06o} @{z:05o}"));
                }
            }
            for (ch, v) in cpu.take_output_events() {
                if ch == 0o10 || ch == 0o11 || ch == 0o163 {
                    if ch == 0o11 {
                        ev.push(format!("\n  HLLAMPS {v:05o}"));
                    }
                    face.act_on_io(ch as u16, v);
                }
                if matches!(ch, 0o12 | 0o14) && v != 0 && ev.len() < 400 {
                    ev.push(format!(" HLCH{ch:o}<{v:05o}"));
                }
            }
        }
    }
    if !ev.is_empty() {
        println!("{}", ev.join(""));
    }
    let _ = bank_of;
}
