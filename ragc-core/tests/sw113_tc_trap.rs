//! sw-113 (issue #45): ragc-side co-run probe mirroring the stock-yaAGC
//! oracle `sw113_oracle/tc_probe.c` for the TCTransient latch
//! (agc_engine.c:2585-2587, :2604-2617, :2836, :2897, :2941, :2970,
//! :3511-3515). One line per retire: "id seq pc A L ch77", emitted when
//! seq < 20 or channel 77 changed. Asserts line-by-line equality against
//! the committed stock fixture in tests/golden/sw113_tc_stock.txt.
//!
//! Vectors (fresh boot Z=02000, A=0, FB=0 -> 02000-03777 window in logical
//! rom bank 0, ch30/31/32/33 default idle-uplink seed from AgcIoSpace):
//!  V1 id11 CS STATE / EXTEND / BZMF 02000: CS transient (:2836) keeps
//!     NoTC cleared every window -> stock SILENT.
//!  V2 id12 INHINT / EXTEND / BZF 02000: INHINT retires right after the
//!     taken BZF -> transient (:2585-2587 + :2604-2611) -> SILENT.
//!  V3 id13 INHINT self-advance into word 0 (TC 0 island): real TCs keep
//!     TCTrap armed -> TC TRAP alarm, ch77 bit 04 latches (control).
//!  V4 id14 TS STATE / EXTEND / BZMF 02000: TS transient (:2941) -> SILENT.
//!  V5 id15 EXTEND / BZMF 02002 / INHINT / EXTEND / BZMF 02000: INHINT
//!     right after a taken BZMF, the TookBZMF-only edge (:2614-2617) ->
//!     SILENT.
//! Pre-fix ragc falsely trips the TC trap on V1/V2/V4/V5 (NoTC survives
//! the window because only CS/TS/branch-taken transients clear it in
//! stock).
use ragc_core::consts::cpu::{REG_A, REG_L, REG_PC, REG_Q};
use ragc_core::consts::{ROM_BANK_NUM_WORDS, ROM_NUM_BANKS};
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

/// AgcRom::read decodes program[BREF[bank]][off] as
/// (u16::from_be(raw) >> 1) & 0x7FFF: pin images store word<<1|parity.
fn enc(w: u16) -> u16 {
    ((w << 1) & 0xFFFE).swap_bytes()
}

/// File/array positions of the logical rom banks (stock rope file order
/// 2,3,0,1,4.. — same table as sw112_engine_audit.rs).
const BREF: [usize; 36] = [
    2, 3, 0, 1, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 28, 29, 30, 31, 32, 33, 34, 35,
];

/// FB = 0 (default): the 02000-03777 window resolves to logical bank 0,
/// which the stock rope loader places at file position BREF[0] = 2.
fn place(prog: &mut [[u16; ROM_BANK_NUM_WORDS]; ROM_NUM_BANKS], log: u16, w: u16) {
    let bank = if (0o2000..=0o3777).contains(&log) {
        0
    } else {
        (log >> 10) as usize
    };
    let off = (log & 0o1777) as usize;
    prog[BREF[bank]][off] = enc(w);
}

fn run(id: u32, words: &[(u16, u16)], n: u32, out: &mut String) {
    let prog: &'static mut [[u16; ROM_BANK_NUM_WORDS]; ROM_NUM_BANKS] =
        Box::leak(Box::new([[0u16; ROM_BANK_NUM_WORDS]; ROM_NUM_BANKS]));
    for (addr, w) in words {
        place(prog, *addr, *w);
    }
    let q: &'static mut heapless::spsc::Queue<u8, 8> =
        Box::leak(Box::new(heapless::spsc::Queue::new()));
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(
        &*prog,
        Box::leak(Box::new(NoPeriph)),
        Box::leak(Box::new(NoPeriph)),
        tx,
    );
    let mut c = AgcCpu::new(mm);
    c.update_pc(0o2000);
    // stock retire gate: emit only on Z-changing steps, first 20 retires
    // plus every channel-77 change.
    let mut prev_z = c.read(REG_PC);
    let mut prev_ch = 0xFFFFu16;
    let mut seq = 0u32;
    let mut steps = 0u32;
    while seq < n {
        let pc = c.read(REG_PC);
        c.step();
        steps += 1;
        if steps >= n * 64 + 40_000 { panic!("vector {id} not finite: seq={seq} z={:o} ir={:o} ec={}", c.read(REG_PC), c.ir, c.ec_flag); }
        let z = c.read(REG_PC);
        if z != prev_z {
            let ch = c.read_io(0o77) & 0o177777;
            if seq < 20 || ch != prev_ch {
                out.push_str(&format!(
                    "{} {} {:05o} {:06o} {:06o} {:06o} {:06o}\n",
                    id,
                    seq,
                    pc & 0o7777,
                    c.read(REG_A) & 0o177777,
                    c.read(REG_L) & 0o177777,
                    c.read(REG_Q) & 0o177777,
                    ch,
                ));
            }
            prev_ch = ch;
            seq += 1;
            prev_z = z;
        }
    }
}

#[test]
fn sw113_tctransient_vs_stock() {
    let mut out = String::new();
    // BZF/BZMF into 02000 carry the address bits in the 7-bit opcode
    // (cases 0112-0117 / 0162-0167 are the EXTEND-context family; every
    // real PAL use is prefixed with EXTEND 000006 — cf. Validation.lst).
    run(11, &[(0o2000, 0o40100), (0o2001, 0o000006), (0o2002, 0o62u16 << 9)], 3732, &mut out);
    run(12, &[(0o2000, 0o000004), (0o2001, 0o000006), (0o2002, 0o12u16 << 9)], 4977, &mut out);
    run(13, &[(0o2000, 0o000004)], 12, &mut out);
    run(14, &[(0o2000, 0o54100), (0o2001, 0o000006), (0o2002, 0o62u16 << 9)], 3732, &mut out);
    run(
        15,
        &[
            (0o2000, 0o000006),
            (0o2001, (0o62u16 << 9) | 0o2),
            (0o2002, 0o000004),
            (0o2003, 0o000006),
            (0o2004, 0o62u16 << 9),
        ],
        4977,
        &mut out,
    );
    let want = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/sw113_tc_stock.txt"
    ))
    .unwrap();
    if out != want {
        // one-line-per-diff report, first 10
        let got: Vec<&str> = out.lines().collect();
        let exp: Vec<&str> = want.lines().collect();
        let mut shown = 0;
        for i in 0..got.len().max(exp.len()) {
            let g = got.get(i).copied().unwrap_or("<eof>");
            let e = exp.get(i).copied().unwrap_or("<eof>");
            if g != e {
                println!("diff @{i}: got [{g}] want [{e}]");
                shown += 1;
                if shown >= 10 {
                    break;
                }
            }
        }
        panic!(
            "TCTransient co-run diverges: got {} lines, stock {} lines",
            got.len(),
            exp.len()
        );
    }
}
