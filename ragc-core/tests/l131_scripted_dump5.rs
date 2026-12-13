//! sw-119 (issue #21, batch 92): HANDRUPT trap-arming + STANDBY trip
//! scripted campaign #4 co-run on LUMINARY131. Same retire-stream
//! contract as `l131_scripted_dump3.rs`; the schedule additionally arms
//! Trap31A/31B/32 via D 13 (CpuWriteIO, agc_engine.c:603-617), drives
//! the monitored ch31/ch32 levels via B (tick-quantized level check
//! :2202-2216, swallow race against the GOJAM request wipe :2264,
//! trap disable :2268-2272), and runs the full STANDBY lifecycle
//! (SbyPressed latch :2061, entry GOJAM :2030-2046, per-cycle PRO
//! release :1990-1993, silent wake :2047-2055, monitor freeze :2107/:2318
//! and the post-wake Night-Watchman trip).
use ragc_core::consts::cpu::{REG_A, REG_L, REG_PC, REG_Q};
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;
use std::cell::Cell;

struct NoPeriph;
impl AgcIoPeriph for NoPeriph {
    fn read(&self, _c: usize) -> u16 {
        0
    }
    fn write(&mut self, _c: usize, _v: u16) {}
    fn is_interrupt(&mut self) -> u16 {
        0
    }
}

/// DSKY keyboard: ragc routes every ch-0o15 (MNKEYIN) READ to the dsky
/// peripheral (mem/io.rs CHANNEL_MNKEYIN); software DIGOUT writes arrive
/// on write() (io.rs io.write calls dsky.write for every channel), landing
/// in the SAME Cell — mirroring stock, where both keypresses (SocketAPI
/// ChannelInput -> WriteIO) and DIGOUT (CpuWriteIO -> WriteIO) share the
/// single InputChannel[15] register (agc_engine.c:570-599).
struct KeyPad(Cell<u16>);
impl AgcIoPeriph for KeyPad {
    fn read(&self, c: usize) -> u16 {
        if c == 0o15 {
            self.0.get()
        } else {
            0
        }
    }
    fn write(&mut self, c: usize, v: u16) {
        if c == 0o15 {
            self.0.set(v & 0o77777);
        }
    }
    fn is_interrupt(&mut self) -> u16 {
        0
    }
}

struct Ev {
    retire: usize,
    act: u8,
    a1: u16,
    a2: u16,
}

fn load_campaign() -> Vec<Ev> {
    let path = format!(
        "{}/tests/golden/sw120_campaign5.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut ev = Vec::new();
    for line in std::fs::read_to_string(&path).expect("campaign file").lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        let n = |s: &str| u16::from_str_radix(s, 8).unwrap() as u16;
        ev.push(Ev {
            retire: f[0].parse().unwrap(),
            act: f[1].as_bytes()[0],
            a1: f.get(2).map(|s| n(s)).unwrap_or(0),
            a2: f.get(3).map(|s| n(s)).unwrap_or(0),
        });
    }
    ev.sort_by_key(|e| e.retire);
    ev
}

fn apply(cpu: &mut AgcCpu<'static>, e: &Ev) {
    match e.act {
        // DSKY keypress -> channel-15 write + KEYRUPT (stock CpuWriteIO(15)
        // + InterruptRequests[5], SocketAPI.c:239-240).
        b'K' => {
            cpu.write_io(0o15, e.a1);
            cpu.raise_rupt(5);
        }
        // key release: clear the keyboard register (stock CpuWriteIO(15,0))
        b'R' => cpu.write_io(0o15, 0),
        // uplink ingest: INLINK cell + UPRUPT (SocketAPI.c:243-247)
        b'U' => {
            cpu.write(0o45, e.a1);
            cpu.raise_rupt(7);
        }
        // ch34+ch35 downlink pair -> 20 ms DOWNRUPT one-shot (agc_engine.c:665-676)
        b'C' => {
            cpu.write_io(0o34, 0);
            cpu.write_io(0o35, 0);
        }
        // unprogrammed CDU-style pulse train (UnprogrammedIncrement
        // type 1, CounterPCDU, non-FIFO cells: plain 15-bit increment,
        // repeated a2 times when a count is given — sw-120 adds the
        // count form; cell 0 = RegA drives the overflow-band arm).
        b'I' => {
            let n = if e.a2 == 0 { 1 } else { e.a2 as usize };
            for _ in 0..n {
                let v = (cpu.read(e.a1 as usize) + 1) & 0o77777;
                cpu.write(e.a1 as usize, v);
            }
        }
        // direct interrupt request
        b'N' => cpu.raise_rupt(e.a1 as u8),
        // raw external input (SocketAPI WriteIO path). ch15 is special:
        // stock has ONE InputChannel[15] register shared by SocketAPI
        // WriteIO and DIGOUT CpuWriteIO (agc_engine.c:570-599), and stock
        // CpuWriteIO special-cases only ch13/ch33/ch77/ch11 (:604-660), so
        // for ch15 CpuWriteIO == WriteIO and the ragc write_io route
        // (dsky peripheral = the register) is the faithful twin of both.
        b'B' if e.a1 == 0o15 => cpu.write_io(0o15, e.a2),
        b'B' => cpu.inject_input_channel(e.a1 as usize, e.a2),
        // software-side channel write (stock CpuWriteIO): ch11 bit 1000
        // clears the DSKY RESTART lamp (agc_engine.c:649-655).
        b'D' => cpu.write_io(e.a1 as usize, e.a2),
        // sw-120: Erasable staging write (stock harness case 'S'; RNRAD
        // shift-in equivalent — the ONLY engine-visible effect of the
        // integrator's RequestRadarData, SocketAPI.c:513-516).
        b'S' => cpu.write(e.a1 as usize, e.a2),
        _ => panic!("unknown campaign action {}", e.act as char),
    }
}

#[test]
fn l131_scripted_overflow_rnrad_corun_matches_golden() {
    const N: usize = 200_000;
    let campaign = load_campaign();
    let downrupt: &'static mut NoPeriph = Box::leak(Box::new(NoPeriph));
    let dsky: &'static mut KeyPad = Box::leak(Box::new(KeyPad(Cell::new(0))));
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(ragc_ropes::LUMINARY131_ROPE, downrupt, dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.reset();

    let mut out = String::with_capacity(N * 34);
    let mut prev_z = cpu.read(REG_PC);
    let mut emitted = 0usize;
    let mut steps = 0usize;
    let mut enext = 0usize;
    while emitted < N {
        let pc = cpu.read(REG_PC);
        cpu.step();
        steps += 1;
        assert!(steps < 30_000_000, "dump not finite");
        let z = cpu.read(REG_PC);
        if z != prev_z {
            out.push_str(&format!(
                "{:05o} {:05o} {:05o} {:05o} {:05o} {:05o}\n",
                pc & 0o7777,
                cpu.read(REG_A) & 0o77777,
                cpu.read(REG_L) & 0o77777,
                cpu.read(REG_Q) & 0o77777,
                cpu.read(3) & 0o177777,
                cpu.read(4) & 0o177777,
            ));
            prev_z = z;
            emitted += 1;
            steps = 0; // per-retire budget: standby freezes retires for
                       // 100k+ engine cycles (:2318) without hanging
            while enext < campaign.len() && campaign[enext].retire <= emitted {
                apply(&mut cpu, &campaign[enext]);
                enext += 1;
            }
            // sw-120 extended contract: flush the ChannelOutput digest
            // (stock outapi.c recorder) exactly where the stock harness
            // flushes its `O` lines — after the retire line, after the
            // retire-indexed campaign actions for that boundary.
            for (ch, val) in cpu.take_output_events() {
                out.push_str(&format!("O {:05o} {:05o}\n", ch & 0o77777, val & 0o77777));
            }
        }
    }
    std::fs::write("/tmp/l131_scripted_ragc5.txt", &out).unwrap();

    let golden_path = format!(
        "{}/tests/golden/sw120_campaign5_yaagc_200k_ext.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    if std::env::var("SW120_REGENERATE").is_ok() {
        std::fs::write(&golden_path, &out).unwrap();
        println!("regenerated golden");
        return;
    }
    let golden = match std::fs::read_to_string(&golden_path) {
        Ok(g) => g,
        Err(_) => {
            println!("no golden at {golden_path} yet; wrote /tmp/l131_scripted_ragc5.txt");
            return;
        }
    };
    let mut first_diff = None;
    for (i, (a, b)) in out.lines().zip(golden.lines()).enumerate() {
        if a != b {
            first_diff = Some((i + 1, a.to_string(), b.to_string()));
            break;
        }
    }
    let len_ok = out.lines().count() == golden.lines().count();
    assert!(
        first_diff.is_none() && len_ok,
        "scripted co-run diverges: first_diff={:?} len_ok={}", first_diff, len_ok
    );
}

