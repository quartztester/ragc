//! sw-113 third-rope parity (umbrella #21): ragc-side retire-stream dump
//! for the Comanche055 (Colossus 2A, Apollo 11 CM) co-run against the
//! stock-yaAGC oracle `sw113_oracle/c055_dump.c` (byte-identical gate to
//! sw111_oracle/rope_dump.c: one line per Z-changing agc_engine call).
//! Format: "pc A L Q EB FB", pc = entry Z & 0o7777, others %05o/%06o.
//! Rope provenance: Comanche055.binsource (public-domain octal listing,
//! bank-checksum-proofed) -> Tools/oct2bin -> Comanche055.bin
//! sha256 2ba31de9291cd10fb351a64d261bae8514a1cb75b4651bfa6a135dfa821a2d79,
//! stored as ragc-ropes/res/COMANCHE055.ROM (same 36-bank file-order
//! layout 2,3,0,1,4.. the stock loader uses, agc_engine.c:172-217).
//! Writes /tmp/c055_ragc.txt. Run:
//!   cargo test -p ragc-core --release --test c055_oracle_dump -- --nocapture
use ragc_core::consts::cpu::{REG_A, REG_L, REG_PC, REG_Q};
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;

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

fn dump(rope: &[[u16; 1024]; 36], n: usize) -> String {
    let mut downrupt = NoPeriph;
    let mut dsky = NoPeriph;
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(rope, &mut downrupt, &mut dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.reset();
    let mut out = String::with_capacity(n * 34);
    // Stock retire gate (sw111_oracle/rope_dump.c): emit only when the
    // step changed Z; non-retire steps neither emit nor count.
    let mut prev_z = cpu.read(REG_PC);
    let mut emitted = 0usize;
    let mut steps = 0usize;
    while emitted < n {
        let pc = cpu.read(REG_PC);
        cpu.step();
        steps += 1;
        assert!(steps < n * 64 + 1000, "dump not finite");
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
        }
    }
    out
}

#[test]
fn dump_c055() {
    const N: usize = 200_000;
    let got = dump(ragc_ropes::COMANCHE055_ROPE, N);
    std::fs::write("/tmp/c055_ragc.txt", &got).unwrap();
    // Permanent third-rope golden tier: the stock-yaAGC retire stream
    // captured by tests/harness/c055_dump.c over the same rope and
    // channel fixture. First divergence must name the retire line.
    let golden = concat!(env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/sw113_c055_yaagc_200k.txt");
    let want = std::fs::read_to_string(golden).unwrap();
    let mut first = None;
    for (i, (a, b)) in got.lines().zip(want.lines()).enumerate() {
        if a != b {
            first = Some((i, a.to_string(), b.to_string()));
            break;
        }
    }
    assert_eq!(got.lines().count(), want.lines().count(), "line count");
    assert!(first.is_none(), "first diff @retire {:o}: ragc {} vs stock {}",
        first.as_ref().map(|x| x.0).unwrap_or(0),
        first.as_ref().map(|x| x.1.clone()).unwrap_or_default(),
        first.as_ref().map(|x| x.2.clone()).unwrap_or_default());
}

/// Retire-indexed instruction-word trace for divergence localization.
#[test]
fn dump_ir_c055() {
    const N: usize = 2300;
    let mut downrupt = NoPeriph;
    let mut dsky = NoPeriph;
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(ragc_ropes::COMANCHE055_ROPE, &mut downrupt, &mut dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.reset();
    let mut out = String::new();
    let mut n_ret = 0usize;
    let mut pz = cpu.read(REG_PC);
    let mut prev8 = [0u16; 8];
    for j in 0..8 { prev8[j] = cpu.read(8 + j); }
    for n in 0..N * 64 {
        let pend = cpu.read(REG_PC);
        cpu.step();
        let z = cpu.read(REG_PC);
        if z != pz {
            n_ret += 1;
            if n_ret > 2150 {
                out.push_str(&format!(
                    "r{} pc{:05o} z{:05o} ir{} c{}",
                    n_ret, pend, z, oct16(cpu.ir), n
                ));
                out.push('\n');
            }
            pz = z;
        }
        for j in 0..8 {
            let c = cpu.read(8 + j);
            if c != prev8[j] {
                out.push_str(&format!("CELL0{:o} {} -> {} nret{}\n", 0o10 + j, oct16(prev8[j]), oct16(c), n_ret));
                prev8[j] = c;
            }
        }
        if n_ret >= N {
            break;
        }
    }
    println!("ir done n_ret={n_ret} len={}", out.lines().count());
    std::fs::write("/tmp/c055_ragc_ir.txt", out).unwrap();
}

fn oct16(v: u16) -> String {
    format!("{:06o}", v)
}
