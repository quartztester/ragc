//! sw-114 fourth-rope parity (umbrella #21): ragc-side retire-stream dump
//! for the Luminary099 (Apollo 11 LM, Luminary 1E) co-run against the
//! stock-yaAGC oracle `tests/harness/l099_dump.c` (same gate as
//! c055_dump.c: one line per Z-changing agc_engine call).
//! Format: "pc A L Q EB FB", pc = entry Z & 0o7777, others %05o/%06o.
//! Rope provenance: Luminary099.binsource (public-domain octal listing of
//! the Luminary 099 executable, pages 1590-1733; all 36 bank checksums
//! verified by Tools/oct2bin; octally identical to the independently
//! OCR'd + fully proofed AP11ROPE.binsource) -> oct2bin ->
//! Luminary099.bin sha256 1f5326e038de5b741b2f27b01ec949dbd688cf1906994e997402587c8628f40e,
//! stored as ragc-ropes/res/LUMINARY099.ROM (36-bank file-order layout
//! 2,3,0,1,4.. per agc_engine.c:172-217). Writes /tmp/l099_ragc.txt. Run:
//!   cargo test -p ragc-core --release --test l099_oracle_dump -- --nocapture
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
    // Stock retire gate (harness/c055_dump.c): emit only when the step
    // changed Z; non-retire steps neither emit nor count.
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
fn dump_l099() {
    const N: usize = 200_000;
    let got = dump(ragc_ropes::LUMINARY099_ROPE, N);
    std::fs::write("/tmp/l099_ragc.txt", &got).unwrap();
    // Permanent fourth-rope golden tier: the stock-yaAGC retire stream
    // captured by tests/harness/l099_dump.c over the same rope and
    // channel fixture. First divergence must name the retire line.
    let golden = concat!(env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/sw114_l099_yaagc_200k.txt");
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

