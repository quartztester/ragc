//! THROWAWAY (#[ignore], issue #61 final-front): in-process MIRROR of the
//! product boot — the real `DskyDisplay` + `DownruptPeriph` peripherals fed
//! through the real DSKY TCP socket exactly the way `ragc/src/main.rs` +
//! `webdsky` do (yaAGC key frames -> `handle_stream_input` -> keypress
//! queue + inject queue -> engine-loop drain -> `inject_input_channel`).
//!
//! The control arm (RAGC_MIRROR_STATIC=1) runs the SAME script through the
//! StaticDsky/Null rig from `c055_pro_start.rs` (the known-clean boot).
//!
//! Instrumentation at the same points on both arms:
//!   KEYRUPT1 vector retires (PC 04024), Z0 re-entries by source PC, PC
//!   bank histogram, panel lamps per phase.
//! Run:
//!   cargo test --release -p ragc --test c055_product_mirror -- --ignored --nocapture
//!   RAGC_MIRROR_STATIC=1 cargo test --release -p ragc --test c055_product_mirror -- --ignored --nocapture
use ragc_core::consts::cpu::REG_PC;
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;
use std::collections::{BTreeMap, VecDeque};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::Mutex;

// ---------------- static control rig (verbatim from c055_pro_start.rs) ----
static QUEUE: Mutex<VecDeque<u16>> = Mutex::new(VecDeque::new());
static CH15: AtomicU16 = AtomicU16::new(0);
struct StaticDsky;
impl AgcIoPeriph for StaticDsky {
    fn read(&self, channel_idx: usize) -> u16 {
        match channel_idx {
            ragc_core::consts::io::CHANNEL_MNKEYIN => CH15.load(Ordering::Relaxed),
            _ => 0o77777,
        }
    }
    fn write(&mut self, _channel_idx: usize, _value: u16) {}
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

/// c055_oracle_dump.rs `keys_campaign` KeyDsky twin: feeds ch77=0 (Night
/// Watchman never asserted), ch15=key code, ch30=037777, ch31..33=077777,
/// every other channel 0. Isolates "stock-harness channel feed + NW-off"
/// from the real DskyDisplay/DownruptPeriph feeds. RAGC_MIRROR_TWIN=1 only.
struct TwinDsky;
impl AgcIoPeriph for TwinDsky {
    fn read(&self, c: usize) -> u16 {
        match c {
            0o77 => 0,
            ragc_core::consts::io::CHANNEL_MNKEYIN => CH15.load(Ordering::Relaxed),
            0o30 => 0o37777,
            0o31 | 0o32 | 0o33 => 0o77777,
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

/// Active-SDU model (arm 3): a DOWNRUPT request pulse every ~15 ms of
/// engine time once the ROM has armed the downlink (first ch034 write).
/// Poll-granular: `is_interrupt` is called once per instruction by
/// cpu.rs, and 15 ms = 0.015 s x 85470 MCT/s ~= 1282 MCT ~= 1282
/// instructions at the 1 instr/MCT average the engine steps at.
struct SduDownrupt<'a> {
    inner: &'a mut dyn AgcIoPeriph,
    polls: u64,
    armed: bool,
}
impl AgcIoPeriph for SduDownrupt<'_> {
    fn read(&self, c: usize) -> u16 {
        self.inner.read(c)
    }
    fn write(&mut self, c: usize, v: u16) {
        if c == 0o34 {
            self.armed = true;
        }
        self.inner.write(c, v);
    }
    fn is_interrupt(&mut self) -> u16 {
        self.polls += 1;
        let i = self.inner.is_interrupt();
        if self.armed && self.polls % 1282 == 0 {
            i | (1 << ragc_core::consts::cpu::RUPT_DOWNRUPT) as u16
        } else {
            i
        }
    }
}

// ---------------- instrumentation -----------------------------------------
#[derive(Default)]
struct Tap {
    z0: usize,
    z0_from: BTreeMap<u16, usize>,
    keyrupt: usize, // retires at the KEYRUPT1 vector 04024
    bank: BTreeMap<u16, usize>,
    /// Last `N` retires (pc, A, L, Q, EB, FB, word) for storm forensics.
    ring: VecDeque<(u16, u16, u16, u16, u16, u16, u16)>,
    traced: BTreeMap<u16, usize>,
}
impl Tap {
    fn report(&mut self, tag: &str, face: &dsky_rs::display::Dsky) {
        let mut zf: Vec<(String, usize)> = self
            .z0_from
            .iter()
            .map(|(p, c)| (format!("{:05o}", p), *c))
            .collect();
        zf.sort_by_key(|e| std::cmp::Reverse(e.1));
        let mut bk: Vec<(String, usize)> = self
            .bank
            .iter()
            .map(|(b, c)| (format!("{:02o}", b), *c))
            .collect();
        bk.sort_by_key(|e| std::cmp::Reverse(e.1));
        println!(
            "PM {} z0={} z0from={:?} keyrupt={} bank={:?} lamps={:?} v/n={:?}",
            tag,
            self.z0,
            zf.iter().take(5).collect::<Vec<_>>(),
            self.keyrupt,
            bk.iter().take(6).collect::<Vec<_>>(),
            face.lit_lamps(),
            (face.vn_flash, &face.vd, &face.nd),
        );
        *self = Tap::default();
    }
}

/// Retire `n` instructions in 4096-retire batches, mirroring main.rs's
/// per-batch drains (inject queue -> latch; output events -> panel face).
fn run(
    cpu: &mut AgcCpu,
    n: usize,
    face: &mut dsky_rs::display::Dsky,
    tap: &mut Tap,
    inject: Option<&crossbeam_channel::Receiver<(u16, u16)>>,
    mut sock: Option<&mut TcpStream>,
) {
    // Throwaway attribution probe: neutralize the Night-Watchman exactly
    // the way the stock c055_key_harness.c `feed_watchman()` does every
    // retire (clear the ch77 NW latch bit + the NightWatchmanTripped
    // mirror). RAGC_MIRROR_NONW=1 only.
    let nonw = std::env::var_os("RAGC_MIRROR_NONW").is_some();
    // Raw ch10 display-write trace (RAGC_MIRROR_CH10=1): every ch10
    // output-event value, for line-for-line comparison against the stock
    // harness's "CH10 <val>" change events in keys_stock.txt.
    let ch10dump = std::env::var_os("RAGC_MIRROR_CH10").is_some();
    let mut prev = cpu.read(REG_PC);
    let mut got = 0;
    let mut guard = 0;
    while got < n {
        guard += 1;
        assert!(guard < n * 64 + 100_000, "runaway at pc={:o}", prev);
        let p = cpu.read(REG_PC);
        let word = cpu.read(p as usize);
        cpu.step();
        let z = cpu.read(REG_PC);
        if z != prev {
            got += 1;
            tap.ring.push_back((
                p,
                cpu.read(ragc_core::consts::cpu::REG_A),
                cpu.read(ragc_core::consts::cpu::REG_L),
                cpu.read(ragc_core::consts::cpu::REG_Q),
                cpu.read(ragc_core::consts::cpu::REG_EB),
                cpu.read(ragc_core::consts::cpu::REG_FB),
                word,
            ));
            while tap.ring.len() > 60 {
                tap.ring.pop_front();
            }
            *tap.bank.entry(z >> 9).or_default() += 1;
            if z == 0 {
                tap.z0 += 1;
                *tap.z0_from.entry(prev).or_default() += 1;
                let t = tap.traced.entry(prev).or_default();
                if *t < 2 {
                    *t += 1;
                    println!("PM STORMSRC {:05o} entry {} ring (pc A L Q EB FB word):", prev, *t);
                    for (p, a, l, q, eb, fb, w) in tap.ring.iter().rev().take(40) {
                        let opc = ragc_core::disasm::disasm(*p, *w)
                            .map(|i| format!("{:?} {:05o}", i.mnem, i.get_data_bits()))
                            .unwrap_or_else(|_| "??".into());
                        println!(
                            "  {:05o} {:05o} {:05o} {:05o} EB {:05o} FB {:06o} [{}] W {:05o}",
                            p, a, l, q, eb, fb, opc, w
                        );
                    }
                }
            }
            if z == 0o4024 {
                tap.keyrupt += 1;
            }
            if nonw {
                let v = cpu.read_io(0o77) & !ragc_core::consts::io::CH77_NIGHT_WATCHMAN;
                cpu.inject_input_channel(0o77, v);
                cpu.fetch_timers().set_nw_tripped(false);
            }
            for (ch, v) in cpu.take_output_events() {
                if ch10dump && ch == 0o10 {
                    println!("PM CH10 {:05o}", v);
                }
                if ch == 0o10 || ch == 0o11 || ch == 0o163 {
                    face.act_on_io(ch as u16, v);
                }
            }
            prev = z;
            if got % 4096 == 0 {
                if let Some(rx) = inject {
                    while let Ok((c, v)) = rx.try_recv() {
                        cpu.inject_input_channel(c as usize, v);
                    }
                }
                if let Some(ref mut s) = sock {
                    let mut b = [0u8; 8192];
                    while let Ok(m) = s.read(&mut b) {
                        if m == 0 {
                            break;
                        }
                    }
                }
            }
        }
    }
}

#[test]
#[ignore = "throwaway issue #61 product-mirror wedge probe"]
fn c055_product_mirror() {
    let static_arm = std::env::var_os("RAGC_MIRROR_STATIC").is_some();
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mut face = dsky_rs::display::Dsky::new();
    let mut tap = Tap::default();

    // Shared script: boot 200k -> ch30=17377 10k -> VERB 3 7 NOUN 0 1 (30k
    // each) -> PRO press 30k -> release. dsky-rs keycodes: VERB=17, NOUN=31,
    // digit 0=16. PRO rides ch32 bit14 (T4RUPT_PROGRAM.agc:160-186), not ch15.
    let keys: [u16; 6] = [17, 3, 7, 31, 16, 1];

    if std::env::var_os("RAGC_MIRROR_ARM").is_some() {
        println!("PM arm=STATIC+BOOTARM (control rig + power_on_boot_downrupt one-shot)");
        let mut real =
            ragc_periph::downrupt::DownruptPeriph::new_with_addr("127.0.0.1:0");
        let mut dsky = StaticDsky;
        let mm = AgcMemoryMap::new(ragc_ropes::COMANCHE055_ROPE, &mut real, &mut dsky, tx);
        let mut cpu = AgcCpu::new(mm);
        cpu.reset();
        cpu.socket_channel_output(false);
        cpu.power_on_boot_downrupt();
        run(&mut cpu, 200_000, &mut face, &mut tap, None, None);
        tap.report("boot200k", &face);
        cpu.inject_input_channel(0o30, 0o17377);
        run(&mut cpu, 10_000, &mut face, &mut tap, None, None);
        tap.report("imu", &face);
        for kc in keys {
            QUEUE.lock().unwrap().push_back(kc);
            run(&mut cpu, 30_000, &mut face, &mut tap, None, None);
            tap.report(&format!("key{:03o}", kc), &face);
        }
        cpu.inject_input_channel(0o32, 0);
        run(&mut cpu, 30_000, &mut face, &mut tap, None, None);
        tap.report("PRO-press", &face);
        cpu.inject_input_channel(0o32, 0o20000);
        run(&mut cpu, 1_000_000, &mut face, &mut tap, None, None);
        println!(
            "PM MODECADR end {:05o} {:05o} {:05o}",
            cpu.read_erasable_flat(0o1602),
            cpu.read_erasable_flat(0o1603),
            cpu.read_erasable_flat(0o1604)
        );
        tap.report("PRO-release", &face);
        return;
    }

    if std::env::var_os("RAGC_MIRROR_TWIN").is_some() {
        println!("PM arm=TWIN (StaticDsky feed + Null downrupt, no NW, keys+PRO)");
        let mut downrupt = Null;
        let mut dsky = TwinDsky;
        let mm = AgcMemoryMap::new(ragc_ropes::COMANCHE055_ROPE, &mut downrupt, &mut dsky, tx);
        let mut cpu = AgcCpu::new(mm);
        cpu.reset();
        cpu.socket_channel_output(false);
        run(&mut cpu, 200_000, &mut face, &mut tap, None, None);
        tap.report("boot200k", &face);
        cpu.inject_input_channel(0o30, 0o17377);
        run(&mut cpu, 10_000, &mut face, &mut tap, None, None);
        tap.report("imu", &face);
        for kc in [17u16, 3, 7, 28, 16, 1, 28] {
            QUEUE.lock().unwrap().push_back(kc);
            run(&mut cpu, 30_000, &mut face, &mut tap, None, None);
            tap.report(&format!("key{:03o}", kc), &face);
        }
        cpu.inject_input_channel(0o32, 0); // press = bit14 clear
        run(&mut cpu, 30_000, &mut face, &mut tap, None, None);
        tap.report("PRO-press", &face);
        cpu.inject_input_channel(0o32, 0o20000); // release = bit14 set
        run(&mut cpu, 100_000, &mut face, &mut tap, None, None);
        println!(
            "PM MODECADR end {:05o} {:05o} {:05o}",
            cpu.read_erasable_flat(0o1602),
            cpu.read_erasable_flat(0o1603),
            cpu.read_erasable_flat(0o1604)
        );
        tap.report("PRO-release", &face);
        return;
    }

    if std::env::var_os("RAGC_MIRROR_SDU").is_some() {
        println!("PM arm=STATIC+SDU (control rig + 15 ms DOWNRUPT cadence)");
        let mut real =
            ragc_periph::downrupt::DownruptPeriph::new_with_addr("127.0.0.1:0");
        // Real pad: the SDU free-runs its 15 ms downlink request from
        // power-on, independent of the ROM's arming writes (which only
        // select the CONTENTS of the next frame).
        let mut downrupt =
            SduDownrupt { inner: &mut real, polls: 0, armed: true };
        let mut dsky = StaticDsky;
        let mm = AgcMemoryMap::new(ragc_ropes::COMANCHE055_ROPE, &mut downrupt, &mut dsky, tx);
        let mut cpu = AgcCpu::new(mm);
        cpu.reset();
        cpu.socket_channel_output(false);
        run(&mut cpu, 200_000, &mut face, &mut tap, None, None);
        tap.report("boot200k", &face);
        cpu.inject_input_channel(0o30, 0o17377);
        run(&mut cpu, 10_000, &mut face, &mut tap, None, None);
        tap.report("imu", &face);
        for kc in keys {
            QUEUE.lock().unwrap().push_back(kc);
            run(&mut cpu, 30_000, &mut face, &mut tap, None, None);
            tap.report(&format!("key{:03o}", kc), &face);
        }
        cpu.inject_input_channel(0o32, 0); // press = bit14 clear (PROCKEY on 1->0 edge)
        run(&mut cpu, 30_000, &mut face, &mut tap, None, None);
        tap.report("PRO-press", &face);
        cpu.inject_input_channel(0o32, 0o20000); // release = bit14 set
        run(&mut cpu, 1_000_000, &mut face, &mut tap, None, None);
        println!(
            "PM MODECADR end {:05o} {:05o} {:05o}",
            cpu.read_erasable_flat(0o1602),
            cpu.read_erasable_flat(0o1603),
            cpu.read_erasable_flat(0o1604)
        );
        tap.report("PRO-release", &face);
        return;
    }

    if static_arm {
        println!("PM arm=STATIC control (c055_pro_start rig)");
        let mut downrupt = Null;
        let mut dsky = StaticDsky;
        let mm = AgcMemoryMap::new(ragc_ropes::COMANCHE055_ROPE, &mut downrupt, &mut dsky, tx);
        let mut cpu = AgcCpu::new(mm);
        cpu.reset();
        cpu.socket_channel_output(false);
        run(&mut cpu, 200_000, &mut face, &mut tap, None, None);
        tap.report("boot200k", &face);
        cpu.inject_input_channel(0o30, 0o17377);
        run(&mut cpu, 10_000, &mut face, &mut tap, None, None);
        tap.report("imu", &face);
        for kc in keys {
            QUEUE.lock().unwrap().push_back(kc);
            run(&mut cpu, 30_000, &mut face, &mut tap, None, None);
            tap.report(&format!("key{:03o}", kc), &face);
        }
        cpu.inject_input_channel(0o32, 0); // press = bit14 clear
        println!(
            "PM MODECADR at PRO-press {:05o} {:05o} {:05o}",
            cpu.read_erasable_flat(0o1602),
            cpu.read_erasable_flat(0o1603),
            cpu.read_erasable_flat(0o1604)
        );
        run(&mut cpu, 30_000, &mut face, &mut tap, None, None);
        tap.report("PRO-press", &face);
        cpu.inject_input_channel(0o32, 0o20000); // release = bit14 set
        run(&mut cpu, 100_000, &mut face, &mut tap, None, None);
        println!(
            "PM MODECADR end {:05o} {:05o} {:05o}",
            cpu.read_erasable_flat(0o1602),
            cpu.read_erasable_flat(0o1603),
            cpu.read_erasable_flat(0o1604)
        );
        tap.report("PRO-release", &face);
        return;
    }

    // ---- product mirror arm -------------------------------------------
    // Real DSKY peripheral on its own port; real DownruptPeriph (port 0).
    std::env::set_var("RAGC_DSKY_PORT", "24799");
    let mut dsky = ragc_periph::dsky::DskyDisplay::new();
    let mut downrupt = ragc_periph::downrupt::DownruptPeriph::new_with_addr("127.0.0.1:0");
    let inject_rx = dsky.take_inject_rx().expect("once");
    let mm = AgcMemoryMap::new(ragc_ropes::COMANCHE055_ROPE, &mut downrupt, &mut dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.reset();
    cpu.socket_channel_output(false);

    // The web bridge's role: a yaAGC-protocol client on the DSKY socket.
    let mut sock = loop {
        match TcpStream::connect("127.0.0.1:24799") {
            Ok(s) => break s,
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
        }
    };
    sock.set_nonblocking(true).unwrap();
    println!("PM arm=PRODUCT mirror (real DskyDisplay + DownruptPeriph + socket)");

    run(&mut cpu, 200_000, &mut face, &mut tap, Some(&inject_rx), Some(&mut sock));
    tap.report("boot200k", &face);
    // Product feeds ch30 through launchsim; mirror the same latch write.
    cpu.inject_input_channel(0o30, 0o17377);
    run(&mut cpu, 10_000, &mut face, &mut tap, Some(&inject_rx), Some(&mut sock));
    tap.report("imu", &face);
    for kc in keys {
        // Exactly webdsky's uplink_frames(): press_frames -> one ch015 IO
        // packet onto the socket -> handle_stream_input.
        let key = dsky_rs::dsky2::key_by_name(match kc {
            17 => "verb",
            3 => "three",
            7 => "seven",
            31 => "noun",
            16 => "zero",
            1 => "one",
            _ => unreachable!(),
        })
        .unwrap();
        sock.write_all(&dsky_rs::keys::press_frames(key, false)).unwrap();
        sock.flush().unwrap();
        run(&mut cpu, 30_000, &mut face, &mut tap, Some(&inject_rx), Some(&mut sock));
        tap.report(&format!("key{:03o}", kc), &face);
    }
    sock.write_all(&dsky_rs::keys::pro_frames(false)).unwrap(); // PRO press
    sock.flush().unwrap();
    println!(
        "PM MODECADR at PRO-press {:05o} {:05o} {:05o}",
        cpu.read_erasable_flat(0o1602),
        cpu.read_erasable_flat(0o1603),
        cpu.read_erasable_flat(0o1604)
    );
    run(&mut cpu, 30_000, &mut face, &mut tap, Some(&inject_rx), Some(&mut sock));
    tap.report("PRO-press", &face);
    sock.write_all(&dsky_rs::keys::pro_frames(true)).unwrap(); // release
    sock.flush().unwrap();
    run(&mut cpu, 100_000, &mut face, &mut tap, Some(&inject_rx), Some(&mut sock));
    println!(
        "PM MODECADR end {:05o} {:05o} {:05o}",
        cpu.read_erasable_flat(0o1602),
        cpu.read_erasable_flat(0o1603),
        cpu.read_erasable_flat(0o1604)
    );
    tap.report("PRO-release", &face);
}
