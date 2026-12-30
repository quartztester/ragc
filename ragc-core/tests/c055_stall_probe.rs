//! c055 stall probe (stall-debug session; ragc/tests/stall_hunt.rs stays
//! as-is): in-process COMANCHE055_ROPE long run with a per-100k-retire
//! event census, to decide between the stall theories:
//!  T1 waitlist-wake: T3/T4 rumps or SVCT3 wake chain dies -> NEWJOB idles.
//!  T2 DOWNRUPT starvation: DOWNRUPT one-shot never re-arms.
//! RAGC_PROBE_WINDOWS=n  -- 100k-retire windows (default 10)
//! RAGC_PROBE_RSET=n     -- inject RSET keypress (ch15 code 0o22, exactly
//!                          what the web DSKY sends via dsky.rs is_interrupt)
//!                          after n retires; 0 = never
//! Run: cargo test --release -p ragc-core --test c055_stall_probe -- --ignored --nocapture
use ragc_core::consts::cpu::REG_PC;
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

static W34: AtomicUsize = AtomicUsize::new(0);
static W35: AtomicUsize = AtomicUsize::new(0);
static KEYQ: OnceLock<Mutex<VecDeque<u16>>> = OnceLock::new();
static KEYPRESS: AtomicUsize = AtomicUsize::new(0);

fn keyq() -> &'static Mutex<VecDeque<u16>> {
    KEYQ.get_or_init(|| Mutex::new(VecDeque::new()))
}

/// downrupt slot: count the CH34/CH35 pair writes that arm the DOWNRUPT
/// one-shot (mem/mod.rs:218-225 -> set_downrupt_flags).
struct CountingPeriph;
impl AgcIoPeriph for CountingPeriph {
    fn read(&self, _c: usize) -> u16 {
        0
    }
    fn write(&mut self, c: usize, _v: u16) {
        match c & 0o377 {
            0o34 => W34.fetch_add(1, Ordering::Relaxed),
            0o35 => W35.fetch_add(1, Ordering::Relaxed),
            _ => 0,
        };
    }
    fn is_interrupt(&mut self) -> u16 {
        0
    }
}

/// dsky slot: serve the ch15 mnemonic register and raise RUPT_KEY1 for
/// queued keypresses, mirroring ragc-periph dsky.rs (is_interrupt pops one
/// queued key; read(0o15) returns keycode & 0o37). RSET = 0o22.
struct DskyLike;
impl AgcIoPeriph for DskyLike {
    fn read(&self, c: usize) -> u16 {
        match c & 0o377 {
            0o15 => (KEYPRESS.load(Ordering::Relaxed) as u16) & 0o37,
            0o30 | 0o31 | 0o32 | 0o33 => 0o77777,
            _ => 0,
        }
    }
    fn write(&mut self, _c: usize, _v: u16) {}
    fn is_interrupt(&mut self) -> u16 {
        if let Some(k) = keyq().lock().unwrap().pop_front() {
            KEYPRESS.store(k as usize, Ordering::Relaxed);
            (1 << ragc_core::consts::cpu::RUPT_KEY1) as u16
        } else {
            0
        }
    }
}

/// Vector entry points (take_rupt_request: 0o4000 + 4*i) + hot fixed-bank
/// routines. A hit counts when Z enters the word or its immediate successor.
#[test]
#[ignore = "long-run c055 event census for the stall debug"]
fn c055_event_census() {
    let windows: usize = std::env::var("RAGC_PROBE_WINDOWS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10);
    let rset_at: usize = std::env::var("RAGC_PROBE_RSET")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let per: usize = std::env::var("RAGC_PROBE_PER")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(100_000);

    let mut downrupt = CountingPeriph;
    let mut dsky = DskyLike;
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(ragc_ropes::COMANCHE055_ROPE, &mut downrupt, &mut dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.reset();
    // Match the CLI power-on (main.rs:325): socket-coupled boot arm.
    cpu.power_on_boot_downrupt();

    let hot: [(u16, &str); 14] = [
        (0o4000, "RESET"),
        (0o4004, "T6"),
        (0o4010, "T5"),
        (0o4014, "T3"),
        (0o4020, "T4"),
        (0o4024, "KEY1"),
        (0o4030, "KEY2"),
        (0o4034, "UP"),
        (0o4040, "DOWN"),
        (0o4044, "RA"),
        (0o4050, "HAND"),
        (0o5306, "SVCT3"),
        (0o3272, "WTLST4"),
        (0o5224, "VARDELAY"),
    ];
    let mut counts = [0usize; 14];
    let mut last_down = 0usize;
    let mut last_rst = 0usize;
    let mut ch10 = 0usize;
    let mut table = 0usize; // Z in 0o2000..0o2200 (restart-table ROM data)
    let mut last_ch10 = 0usize;
    let mut win_ch10_vals: Vec<u16> = Vec::new();
    let mut prev_z = cpu.read(REG_PC);
    let mut retired = 0usize;
    let mut steps = 0usize;
    let mut win = 0usize;
    let mut zr: VecDeque<u16> = VecDeque::new(); // last 40 retire entry Zs
    let mut rset_done = false;
    let mut freeze = false;
    // (mct, kind) event log: 'p' pair completed (armed), 'd' DOWNRUPT fired,
    // 'g' GOJAM/reset vector, 'r' RSET injected.
    let mut ev: Vec<(u32, char)> = Vec::new();
    let mut armed_prev = false;
    let mut ch34_prev = 0usize;

    println!("per-window census (cumulative) + timer snapshot");
    while retired < windows * per {
        let z = cpu.read(REG_PC);
        cpu.step();
        steps += 1;
        assert!(steps < windows * per * 64 + 1000, "run not finite");
        let nz = cpu.read(REG_PC);
        if nz != prev_z {
            retired += 1;
            if rset_at != 0 && retired >= rset_at && !rset_done {
                keyq().lock().unwrap().push_back(0o22);
                rset_done = true;
                println!(">>> RSET key (ch15 0o22) injected @ret {:o}", retired);
            }
            for (i, (hz, _)) in hot.iter().enumerate() {
                if z == *hz || (z > *hz && z - *hz < 2) {
                    counts[i] += 1;
                }
            }
            if (0o2000..0o2200).contains(&z) {
                table += 1;
                if table <= 8 {
                    println!("TABLEZ {:o} (ret {:o}) prev {:?}", z, retired, prev_z);
                }
            }
            for (c, v) in cpu.take_output_events() {
                if c == 0o10 {
                    ch10 += 1;
                    win_ch10_vals.push(v);
                    if win_ch10_vals.len() > 64 {
                        win_ch10_vals.remove(0);
                    }
                }
            }
            {
                let (t3, t4, t5, drv, drt, mct) = cpu.fetch_timers().debug_snapshot();
                let _ = (t3, t4, t5);
                let w = W34.load(Ordering::Relaxed);
                if w != ch34_prev {
                    ch34_prev = w;
                    ev.push((mct, 'p'));
                }
                if counts[8] != last_down {
                    last_down = counts[8];
                    ev.push((mct, 'd'));
                }
                if counts[0] != last_rst {
                    last_rst = counts[0];
                    ev.push((mct, 'g'));
                }
                if drv && !armed_prev {
                    ev.push((mct, 'a'));
                }
                armed_prev = drv;
                let _ = drt;
                if ev.len() > 200000 {
                    ev.truncate(150000);
                }
            }
            zr.push_back(z);
            if zr.len() > 40 {
                zr.pop_front();
            }
            prev_z = nz;
            if retired % per == 0 {
                win += 1;
                let (t3, t4, t5, drv, drt, mct) = cpu.fetch_timers().debug_snapshot();
                println!(
                    "w{} @ret {:>7o}: RST{} T6{} T5{} T3{} T4{} K1{} K2{} UP{} DOWN{} RA{} HA{} SVCT3{} WTL4{} VDLY{} ch10{} ch34{} ch35{} tab{} | t3={:06o} t4={:06o} t5={:06o} drvalid={} drtime{} mct{}",
                    win,
                    retired,
                    counts[0], counts[1], counts[2], counts[3], counts[4], counts[5],
                    counts[6], counts[7], counts[8], counts[9], counts[10], counts[11],
                    counts[12], counts[13],
                    ch10, W34.load(Ordering::Relaxed), W35.load(Ordering::Relaxed), table,
                    t3, t4, t5, drv, drt, mct,
                );
                let mut uniq: Vec<u16> = win_ch10_vals.clone();
                uniq.sort();
                uniq.dedup();
                let vs: Vec<String> = uniq.iter().take(16).map(|v| format!("{:06o}", v)).collect();
                println!("  ch10 last{} writes, {} distinct vals: {}", win_ch10_vals.len(), uniq.len(), vs.join(" "));
                win_ch10_vals.clear();
                if !freeze && win > 2 && ch10 == last_ch10 {
                    freeze = true;
                    println!("FREEZE: ch10 stagnant at {} since window {}", ch10, win - 1);
                    let zs: Vec<String> = zr.iter().map(|z| format!("{:o}", z)).collect();
                    println!("last {} retire Zs (octal): {}", zs.len(), zs.join(" "));
                }
                last_ch10 = ch10;
            }
        }
    }
    // Compressed event timeline: kind run length + start mct.
    let mut ei = 0;
    let mut printed = 0;
    while ei < ev.len() && printed < 140 {
        let k = ev[ei].1;
        let start = ev[ei].0;
        let mut n = 0;
        while ei < ev.len() && ev[ei].1 == k {
            n += 1;
            ei += 1;
        }
        println!("EV {:>10o} {} x{}", start, k, n);
        printed += 1;
    }
    println!(
        "FINAL retires {} ch10 {} ch34 {} ch35 {} tableZ {}",
        retired,
        ch10,
        W34.load(Ordering::Relaxed),
        W35.load(Ordering::Relaxed),
        table
    );
}
