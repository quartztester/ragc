//! Golden twin (differential tier b): keystrokes synthesized by the
//! dsky-rs headless core — as real wire bytes — drive ragc-core exactly
//! where the existing DSKY campaign harness (`tests/harness/script_dump.c`
//! / `l131_scripted_dump.rs`) injects its C-side `K`/`R` actions. The
//! engine-visible result must match the EXISTING stock-yaAGC golden
//! (`sw116_l131_scripted_yaagc_200k.txt`) line for line over the DSKY
//! window. dsky-rs keystrokes == harness keystrokes == same AGC-visible
//! result, proven through the byte-level protocol path a real DSKY uses.

use dsky_rs::keys::{press_frames, Key};
use dsky_rs::wire::parse_io_packet;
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

/// Same single-register keyboard model as the parent scripted-dump test.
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

/// Apply one campaign key event the way a real DSKY does it: keycode ->
/// dsky-rs press frames (wire bytes) -> socket-parse -> engine input.
/// Mirrors stock SocketAPI ChannelInput (CpuWriteIO + KEYRUPT) and the
/// AGC-side release (WriteIO(15,0) after the keyrupt read).
fn apply_dsky_key(cpu: &mut AgcCpu<'static>, kc: u16) {
    let key = Key::from_keycode(kc).expect("campaign keycode is a DSKY key");
    let frames = press_frames(key, false);
    assert_eq!(frames.len(), 4, "one ch15 packet per press");
    let (ch, val, _u) = parse_io_packet(frames[..4].try_into().unwrap()).unwrap();
    // What the AGC socket layer sees must equal the campaign's raw K args.
    assert_eq!((ch, val), (0o15, kc), "dsky frame vs campaign keycode");
    cpu.write_io(ch as usize, val);
    cpu.raise_rupt(5);
}

struct Ev {
    retire: usize,
    act: u8,
    a1: u16,
    a2: u16,
}

fn load_campaign() -> Vec<Ev> {
    let path = format!(
        "{}/../ragc-core/tests/golden/sw116_campaign.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut ev = Vec::new();
    for line in std::fs::read_to_string(&path).expect("campaign file").lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        ev.push(Ev {
            retire: f[0].parse().unwrap(),
            act: f[1].as_bytes()[0],
            a1: f.get(2).map(|s| u16::from_str_radix(s, 8).unwrap()).unwrap_or(0),
            a2: f.get(3).map(|s| u16::from_str_radix(s, 8).unwrap()).unwrap_or(0),
        });
    }
    ev.sort_by_key(|e| e.retire);
    ev
}

fn apply(cpu: &mut AgcCpu<'static>, e: &Ev) {
    match e.act {
        // DSKY keypress goes through the dsky-rs protocol path (the twin).
        b'K' => apply_dsky_key(cpu, e.a1),
        // key release: AGC-side clear (stock CpuWriteIO(15,0) in SocketAPI;
        // stock yaDSKY sends no frame on key release, so no dsky-rs bytes).
        b'R' => cpu.write_io(0o15, 0),
        b'U' => {
            cpu.write(0o45, e.a1);
            cpu.raise_rupt(7);
        }
        b'C' => {
            cpu.write_io(0o34, 0);
            cpu.write_io(0o35, 0);
        }
        b'I' => {
            let v = (cpu.read(e.a1 as usize) + 1) & 0o77777;
            cpu.write(e.a1 as usize, v);
        }
        b'N' => cpu.raise_rupt(e.a1 as u8),
        b'B' => cpu.inject_input_channel(e.a1 as usize, e.a2),
        _ => panic!("unknown campaign action {}", e.act as char),
    }
}

#[test]
fn dsky_rs_key_strokes_reproduce_l131_scripted_golden() {
    const N: usize = 60_000; // covers campaign Phase A (DSKY keys, retire 50000-52600)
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
        assert!(steps < N * 64 + 1000, "dump not finite");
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
            while enext < campaign.len() && campaign[enext].retire <= emitted {
                apply(&mut cpu, &campaign[enext]);
                enext += 1;
            }
        }
    }

    let golden_path = format!(
        "{}/../ragc-core/tests/golden/sw116_l131_scripted_yaagc_200k.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    let golden = std::fs::read_to_string(&golden_path).expect("existing sw116 golden");
    let mut first_diff = None;
    for (i, (a, b)) in out.lines().zip(golden.lines()).enumerate() {
        if a != b {
            first_diff = Some((i + 1, a.to_string(), b.to_string()));
            break;
        }
    }
    assert!(
        first_diff.is_none(),
        "dsky-rs keystroke path diverges from stock golden: first_diff={:?}",
        first_diff
    );
    assert_eq!(emitted, N);
}
