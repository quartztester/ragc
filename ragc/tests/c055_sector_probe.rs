//! THROWAWAY (#[ignore]): instrumented CM sector-I/O wedge probe (issue #61).
//! Same campaign + engine config as c055_p01_headless (StaticDsky queue ->
//! KEYRUPT, ch7-inert tier, launchsim CM pump mirrored inline), but with:
//!  - a retire-watch on the MODECADR/sector machinery entry points
//!    (STALL/MODESLP/GOMANUR/TRANSANG/IMUCAL/IMUTEST/ALWAYSG/KALCMAN3/
//!    POODOO/ALARM/GOTOPOOH/ABORT/GOPROG/DOFSTART/JOBSLEEP/JOBWAKE),
//!    each hit counted and the first occurrence traced with 60-retire
//!    prehistory,
//!  - era-residue fetch watch (PC < 0o177 executed as instruction),
//!  - per-tick CM state window: MODECADR block (0o1322-0o1327),
//!    IMODES30/33, ATTCADR, LGYRO, GYROCTR, CDU cmd + counters, PIPAs,
//!    NEWJOB/PRIORITY/MODE, plus the DSKY render whenever it changes.
//! Run: cargo test --release -p ragc --test c055_sector_probe -- --ignored --nocapture
use ragc_core::consts::cpu::{REG_A, REG_EB, REG_FB, REG_L, REG_PC, REG_Q};
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicU16, AtomicUsize, Ordering};
use std::sync::Mutex;

static QUEUE: Mutex<VecDeque<u16>> = Mutex::new(VecDeque::new());
static CH15: AtomicU16 = AtomicU16::new(0);
static LASTFB: AtomicU16 = AtomicU16::new(0);
static LAST177: AtomicU16 = AtomicU16::new(0);
/// Retirement count (Z-changing steps), for log correlation.
static RET: AtomicUsize = AtomicUsize::new(0);
/// Retire ring (pc, true word via CPU fetch window, FB, A, Q).
static RING: Mutex<VecDeque<(u16, u16, u16, u16, u16)>> = Mutex::new(VecDeque::new());
/// Watch hits by label.
static WATCH: Mutex<BTreeMap<&'static str, usize>> = Mutex::new(BTreeMap::new());
/// After PRO, log every ch10/11/12/163 output event with retire stamp.
static POST_PRO: AtomicUsize = AtomicUsize::new(usize::MAX);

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
            ragc_core::consts::io::CHANNEL_CHAN33 => 0,
            _ => 0o77777,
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

/// (pc, required-FB or None) -> label. FBs: MODESW bank 7 = 0o16000,
/// IMUCAL bank 27 = 0o66000, KALCMANU bank 0o22 = 0o44000? (see watch dump).
const WATCHPC: [(&str, u16, u16); 16] = [
    ("POODOO", 0o5721, u16::MAX),
    ("ALARM", 0o5650, u16::MAX),
    ("GOTOPOOH", 0o4106, u16::MAX),
    ("ABORT", 0o5773, u16::MAX),
    ("GOPROG", 0o2526, u16::MAX),
    ("DOFSTART", 0o2365, u16::MAX),
    ("STALL", 0o3600, 0o16000),
    ("MODESLP", 0o3616, 0o16000),
    ("GOMANUR", 0o3627, 0o16000),
    ("TRANSANG", 0o2441, 0o16000),
    ("IMUCAL", 0o2000, 0o66000),
    ("IMUTEST", 0o2004, 0o66000),
    ("ALWAYSG", 0o3210, 0o66000),
    ("JOBSLEEP", 0o5175, u16::MAX),
    ("JOBWAKE", 0o5201, u16::MAX),
    ("KALCMAN3", 0o2000, 0o44000),
];

#[test]
#[ignore = "throwaway CM sector-I/O wedge probe (issue #61)"]
fn c055_sector_probe() {
    let mut downrupt = Null;
    let mut dsky = StaticDsky;
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(ragc_ropes::COMANCHE055_ROPE, &mut downrupt, &mut dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.reset();
    // No power-on DOWNRUPT arm (stock oracle = plain agc_engine_init).
    cpu.socket_channel_output(false);

    const CDU_CPD: f64 = 32768.0 / 360.0;
    let mut plat = [0.0f64; 3];
    let mut datum = [0.0f64; 3];
    let mut last_cell = [0u16; 3];
    let mut preloaded = false;
    let dt = 30_000.0 * 3.0 / 85_470.0;

    let mut face = dsky_rs::display::Dsky::new();
    let mut last_render = String::new();

    // Baseline idle + IMU on + compass era-load.
    cpu.inject_input_channel(0o30, 0o37777);
    for _ in 0..7 {
        step(&mut cpu, 30_000);
    }
    cpu.inject_input_channel(0o30, 0o17377);
    for _ in 0..7 {
        step(&mut cpu, 30_000);
    }
    for kc in [17u16, 3, 7, 28, 16, 1, 28] {
        QUEUE.lock().unwrap().push_back(kc);
        step(&mut cpu, 30_000);
    }
    cpu.inject_input_channel(0o32, 0); // PRO press
    step(&mut cpu, 30_000);
    cpu.inject_input_channel(0o32, 0o20000); // release
    step(&mut cpu, 30_000);
    POST_PRO.store(RET.load(Ordering::Relaxed), Ordering::Relaxed);
    println!("SP after-PRO PC {:05o} @retire {}", cpu.read(REG_PC), RET.load(Ordering::Relaxed));

    for tick in 0..300u32 {
        step(&mut cpu, 30_000);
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
        let ctr = cpu.read_erasable_flat(0o47);
        if ch14 & 0o1000 != 0 && ctr != 0 {
            let n = ((dt * 3200.0) as u16).min(ctr);
            cpu.write_erasable_flat(0o47, ctr - n);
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
            let cmd = s16(cpu.read_erasable_flat(0o50 + i));
            if cmd == 0 {
                continue;
            }
            let step_n = (cmd.signum() as i32) * ((dt * 320.0) as i32).min(cmd.abs() as i32);
            let rest = cmd as i32 - step_n;
            cpu.write_erasable_flat(0o50 + i, c15(rest as f64));
            plat[i] += step_n as f64 / CDU_CPD;
            if rest == 0 {
                ch14 &= !bit;
                cpu.inject_input_channel(0o14, ch14);
            }
        }
        for i in 0..3 {
            let cur = cpu.read_erasable_flat(0o32 + i);
            if cur != last_cell[i] {
                datum[i] = plat[i];
            }
            let want = c15((plat[i] - datum[i]) * CDU_CPD);
            cpu.write_erasable_flat(0o32 + i, want);
            last_cell[i] = want;
        }
        // ---- per-tick state window ----
        let pc = cpu.read(REG_PC);
        let fb = cpu.read(REG_FB);
        let w67 = cpu.read_erasable_flat(0o67) as u16;
        let mode = cpu.read_erasable_flat(0o163) as u16;
        let mc: Vec<String> = (0o1320..=0o1327)
            .map(|c| format!("{:05o}", cpu.read_erasable_flat(c) as u16))
            .collect();
        let att: Vec<String> = (0o1330..=0o1333)
            .map(|c| format!("{:05o}", cpu.read_erasable_flat(c) as u16))
            .collect();
        let lgyro = cpu.read_erasable_flat(0o1304) as u16;        let g = cpu.read_erasable_flat(0o47) as u16;
        let cmd: Vec<String> = (0o50..=0o52)
            .map(|c| format!("{:05o}", cpu.read_erasable_flat(c) as u16))
            .collect();
        let cdu: Vec<String> = (0o32..=0o34)
            .map(|c| format!("{:05o}", cpu.read_erasable_flat(c) as u16))
            .collect();
        let pipa: Vec<String> = (0o37..=0o41)
            .map(|c| format!("{:05o}", cpu.read_erasable_flat(c) as u16))
            .collect();
        let render = dsky_rs::render::dump(&face);
        let dsp_changed = render != last_render;
        if dsp_changed {
            last_render = render.clone();
        }
        println!(
            "SP t{tick} {:>9} Z {pc:05o} FB {fb:06o} W67 {w67:06o} MODE {mode:05o} IM30 {} {} MCA {} ATTC {} LG {lgyro:05o} G {g:05o} CMD {} CDU {} PIPA {} plat {:.2} {:.2} {:.2}",
            src_label(pc, fb),
            mc[0], mc[1],
            mc[2..8].join(" "),
            att.join(" "),
            cmd.join(" "),
            cdu.join(" "),
            pipa.join(" "),
            plat[0], plat[1], plat[2],
        );
        if dsp_changed {
            println!("SP t{tick} DSKY:\n{render}");
        }
    }
    println!("SP done @retire {}", RET.load(Ordering::Relaxed));
    let w = WATCH.lock().unwrap();
    let mut v: Vec<(&str, usize)> = w.iter().map(|(k, n)| (*k, *n)).collect();
    v.sort_by_key(|e| std::cmp::Reverse(e.1));
    for (k, n) in v {
        println!("SPWATCH {k:10} {n}");
    }
    println!("SP alarms [ruptlock norupt tctrap notc nw standby warn] = {:?}", cpu.alarm_counters());
    println!("SP rupts(1..10) = {:?}", cpu.rupt_counters());
}

/// Retire `n` Z-changing steps, with watch + era-fetch detection.
fn step(cpu: &mut AgcCpu, n: usize) {
    let mut prev = cpu.read(REG_PC);
    let mut got = 0;
    let mut guard = 0;
    while got < n {
        let pc = cpu.read(REG_PC);
        cpu.step();
        guard += 1;
        assert!(guard < n * 64 + 10_000, "runaway at pc={pc:o}");
        let z = cpu.read(REG_PC);
        if z != prev {
            got += 1;
            let p = prev;
            prev = z;
            let r = RET.fetch_add(1, Ordering::Relaxed);
            let fb = cpu.read(REG_FB);
            if (575..=615).contains(&r) || (795..=815).contains(&r) {
                println!("SPR {} p {:05o} W {:06o} C2 {:06o} FB {:06o} A {:05o} Q {:05o} -> Z {:05o}",
                    r, p, cpu.read(p as usize), cpu.read(2), fb, cpu.read(REG_A), cpu.read(REG_Q), z);
            }
            {
                let mut ring = RING.lock().unwrap();
                ring.push_back((p, cpu.read(p as usize), fb, cpu.read(REG_A), cpu.read(REG_Q)));
                if ring.len() > 1400 {
                    ring.pop_front();
                }
            }
            // Track every change of era 0o177 (interpretive return cell).
            {
                let v177 = cpu.read_erasable_flat(0o177) as u16;
                let last = LAST177.swap(v177, Ordering::Relaxed);
                if v177 != last {
                    let mut w = WATCH.lock().unwrap();
                    let c = w.entry("E177CHG").or_insert(0);
                    *c += 1;
                    let n = *c;
                    drop(w);
                    if n <= 20 {
                        println!("SP E177 {:05o}->{:05o} by PC {:05o} FB {:06o} @{r}", last, v177, p, fb);
                    }
                }
            }
            // Era-instruction fetch: PC below 0o177 (hardware-register
            // cells) being executed as an instruction is always bogus.
            if p < 0o177 {
                let mut w = WATCH.lock().unwrap();
                let c = w.entry("ERAFETCH").or_insert(0);
                *c += 1;
                if *c <= 10 {
                    println!("SPEra FETCH @{p:05o} W {:06o} FB {fb:06o} @{r}", cpu.read(p as usize));
                    dump_ring(40);
                }
            }
            // LOW7 word (fixed-3 06043 = OCT 177) executed as instruction:
            // normal = never; as part of storm = repeatedly. Trace first 6.
            if (p == 0o6043) {
                let mut w = WATCH.lock().unwrap();
                let c = w.entry("LOW7EXEC").or_insert(0);
                *c += 1;
                let n = *c;
                drop(w);
                if n <= 6 {
                    println!("SPLow7 EXEC #{} @{} Q {:05o} A {:05o} LOC {} PRIORITY+10 {}",
                        n, r, cpu.read(REG_Q), cpu.read(REG_A),
                        format!("{:05o}", cpu.read_erasable_flat(0o164) as u16),
                        format!("{:05o}", cpu.read_erasable_flat(0o177) as u16));
                    dump_ring(150);
                }
            }
            // DOFSTART era-init just executed (TS 177 at Z 02361): snapshot
            // the interpretive-return cells at the first few fresh starts.
            if p == 0o6006 {
                // INTPRET entry: dump interpretive state + stream words.
                let loc = cpu.read_erasable_flat(0o164) as u16;
                let stream: Vec<String> = (0..6)
                    .map(|i| format!("{:06o}", cpu.read(loc as usize + i)))
                    .collect();
                let mut w = WATCH.lock().unwrap();
                let c = w.entry("INTPRET").or_insert(0);
                *c += 1;
                let n = *c;
                drop(w);
                if n <= 8 || (loc < 0o2000) {
                    println!("SPINTPRET #{} @{} LOC {:05o} FB {:06o} EB {:05o} LST {:?} LOC+1w(165) {:05o} BANKSET(166) {:05o} BUF2 {:05o},{:05o} E176 {:05o} E177 {:05o}",
                        n, r, loc, cpu.read(REG_FB), cpu.read(REG_EB), stream,
                        cpu.read_erasable_flat(0o165) as u16,
                        cpu.read_erasable_flat(0o166) as u16,
                        cpu.read_erasable_flat(0o132) as u16,
                        cpu.read_erasable_flat(0o133) as u16,
                        cpu.read_erasable_flat(0o176) as u16,
                        cpu.read_erasable_flat(0o177) as u16);
                    if n <= 3 {
                        dump_ring(40);
                    }
                    if n == 4 {
                        dump_ring(1400);
                    }
                }
            }
            if p == 0o2362 {
                let mut w = WATCH.lock().unwrap();
                let c = w.entry("DOFINIT").or_insert(0);
                *c += 1;
                let n = *c;
                drop(w);
                if n <= 4 {
                    let e = [0o21, 0o132, 0o133, 0o163, 0o164, 0o165, 0o176, 0o177]
                        .map(|a| cpu.read_erasable_flat(a) as u16);
                    println!("SPDOFINIT #{} @{} E021 {:05o} E132 {:05o} E133 {:05o} E163 {:05o} E164 {:05o} E165 {:05o} E176 {:05o} E177 {:05o}",
                        n, r, e[0], e[1], e[2], e[3], e[4], e[5], e[6], e[7]);
                }
            }
            for (lab, wpc, wfb) in WATCHPC {
                if p == wpc && (wfb == u16::MAX || fb == wfb) {
                    let mut w = WATCH.lock().unwrap();
                    let c = w.entry(lab).or_insert(0);
                    *c += 1;
                    let first = *c == 1;
                    let mid = lab == "GOPROG" && (*c == 2 || *c == 3 || *c == 5000);
                    drop(w);
                    if first || mid {
                        println!("SPWATCH-HIT {}{} @{p:05o} FB {fb:06o} EB {:05o} A {:05o} Q {:05o} @{r}",
                            if mid { "MID " } else { "" }, lab,
                            cpu.read(REG_EB), cpu.read(REG_A), cpu.read(REG_Q));
                        dump_ring(60);
                    }
                }
            }
            for (ch, v) in cpu.take_output_events() {
                if r >= POST_PRO.load(Ordering::Relaxed) && matches!(ch, 0o10 | 0o11 | 0o12 | 0o14 | 0o163) {
                    println!("SPD @{r} CH{ch:o} < {v:05o}");
                }
            }
            let pfb = LASTFB.swap(fb, Ordering::Relaxed);
            let _ = pfb;
        }
    }
}

fn dump_ring(k: usize) {
    let r = RING.lock().unwrap();
    let start = r.len().saturating_sub(k);
    println!("  -- ring (oldest first, {} retires) --", r.len() - start);
    for (i, (pcx, irw, fbx, ax, qx)) in r.iter().enumerate() {
        if i < start {
            continue;
        }
        let s = ragc_core::disasm::disasm(*pcx, *irw)
            .map(|i| format!("{:?} {:05o}", i.mnem, i.get_data_bits()))
            .unwrap_or_else(|_| "??".into());
        println!("  {:>3} {:05o} {:06o} FB {:06o} A {:05o} Q {:05o} {:20} {}", i, pcx, irw, fbx, ax, qx, src_label(*pcx, *fbx), s);
    }
}
