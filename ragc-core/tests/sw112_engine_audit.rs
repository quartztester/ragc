//! sw-112 (issues #19/#20): ragc-side co-run probe mirroring
//! sw112_oracle/sw112_probe3.c on stock yaAGC. One line per retire:
//!   id seq oldZ newZ A L c100 c101 c102 c700 c1370 c1371 c1372 c1373 p4755
//! Writes /tmp/sw112_ragc.txt. Run:
//!   cargo test -p ragc-core --release --test sw112_engine_audit -- --nocapture
use ragc_core::consts::cpu::{REG_A, REG_FB, REG_L, REG_PC};
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;
use ragc_core::consts::{ROM_BANK_NUM_WORDS, ROM_NUM_BANKS};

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

const BREF: [usize; 36] = [
    2, 3, 0, 1, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 28, 29, 30, 31, 32, 33, 34, 35,
];

/// FB register = 2<<10 everywhere: window (02000-03777) and 04000-05777 both
/// resolve to physical rom bank 2 (same as stock Fixed[2]).
fn place(prog: &mut [[u16; ROM_BANK_NUM_WORDS]; ROM_NUM_BANKS], log: u16, w: u16) {
    let bank = if (0o2000..=0o3777).contains(&log) {
        2
    } else {
        (log >> 10) as usize
    };
    let off = (log & 0o1777) as usize;
    prog[BREF[bank]][off] = enc(w);
}

/// Fresh cpu with a private (leaked) ROM; caller must place all words
/// BEFORE cpu creation (ROM is immutably borrowed afterwards), then
/// update_pc (which latches ir from the ROM).
fn cpu_with(prog: &'static mut [[u16; ROM_BANK_NUM_WORDS]; ROM_NUM_BANKS]) -> AgcCpu<'static> {
    let q: &'static mut heapless::spsc::Queue<u8, 8> =
        Box::leak(Box::new(heapless::spsc::Queue::new()));
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(
        &*prog,
        Box::leak(Box::new(NoPeriph)),
        Box::leak(Box::new(NoPeriph)),
        tx,
    );
    AgcCpu::new(mm)
}

#[allow(clippy::too_many_arguments)]
fn run(
    out: &mut String,
    id: u32,
    entry: u16,
    a_in: u16,
    words: &[(u16, u16)],
    cells: &[(usize, u16)],
    n: u32,
) {
    let prog: &'static mut [[u16; ROM_BANK_NUM_WORDS]; ROM_NUM_BANKS] =
        Box::leak(Box::new([[0u16; ROM_BANK_NUM_WORDS]; ROM_NUM_BANKS]));
    for (addr, w) in words {
        place(prog, *addr, *w);
    }
    let mut c = cpu_with(prog);
    c.write(REG_FB as usize, 2 << 10);
    for (cell, v) in cells {
        c.write(*cell, *v);
    }
    c.write(REG_A as usize, a_in);
    c.update_pc(entry);
    let mut prev_z = c.read(REG_PC);
    let mut seq = 0u32;
    let mut steps = 0u32;
    while seq < n {
        let pc = c.read(REG_PC);
        c.step();
        steps += 1;
        assert!(steps < n * 64 + 2000, "vector {id} not finite");
        let z = c.read(REG_PC);
        if z != prev_z {
            out.push_str(&format!(
                "{} {:02} {:05o} {:05o} {:06o} {:06o} {:06o} {:06o} {:06o} {:06o} {:06o} {:06o} {:06o} {:06o} {:06o}\n",
                id, seq, pc & 0o7777, z & 0o7777,
                c.read(REG_A) & 0o177777, c.read(REG_L) & 0o177777,
                c.read(0o100) & 0o77777, c.read(0o101) & 0o77777,
                c.read(0o102) & 0o77777, c.read(0o700) & 0o77777,
                c.read(0o1370) & 0o77777, c.read(0o1371) & 0o77777,
                c.read(0o1372) & 0o77777, c.read(0o1373) & 0o77777,
                c.read(0o4755) & 0o77777,
            ));
            prev_z = z;
            seq += 1;
        }
    }
}

#[test]
fn sw112_vectors() {
    let mut out = String::new();

    // V1: TS 0100 memory: clamp/skip/store
    let av: [u16; 8] = [0o000000, 0o000005, 0o000001, 0o040000, 0o100000, 0o140000, 0o177777, 0o077777];
    for (k, a) in av.iter().enumerate() {
        run(&mut out, 1100 + k as u32, 0o4000, *a,
            &[(0o4000, 0o54100), (0o4001, 0o000004)],
            &[(0o100, 0o000040)], 1);
    }
    // V2: TS 0 (OVSK)
    for (k, a) in [0o100000u16, 0o040000].iter().enumerate() {
        run(&mut out, 1200 + k as u32, 0o4000, *a,
            &[(0o4000, 0o54000), (0o4001, 0o000004)],
            &[(0o100, 0o000040)], 1);
    }
    // V3: TC 4 with overflow
    run(&mut out, 1300, 0o4000, 0o100001, &[(0o4000, 0o000004), (0o4001, 0o000004)], &[], 1);
    // V4: INDEX fold before decode (cell 0700 = index value)
    let fv: [u16; 8] = [0o000006, 0o50700, 0o55371, 0o55372, 0o55373, 0o61372, 0o61373, 0o000004];
    let iv: [u16; 5] = [0o000001, 0o077777, 0o000002, 0o000777, 0o077776];
    for (k, idx) in iv.iter().enumerate() {
        let words: Vec<(u16, u16)> = fv.iter().enumerate().map(|(j, w)| (0o4001 + j as u16, *w)).collect();
        run(&mut out, 1400 + k as u32, 0o4001, 0o000002, &words, &[(0o700, *idx)], 3);
    }
    // V4b: plain INDEX 051700, operand 01700
    let fv2: [u16; 7] = [0o51700, 0o55371, 0o55372, 0o55373, 0o61372, 0o61373, 0o000004];
    for (k, idx) in iv.iter().enumerate() {
        let words: Vec<(u16, u16)> = fv2.iter().enumerate().map(|(j, w)| (0o4001 + j as u16, *w)).collect();
        run(&mut out, 1420 + k as u32, 0o4001, 0o000002, &words, &[(0o1700, *idx)], 3);
    }
    // V4c: fold pushes TS word into AD opcode space (re-decode as AD)
    let fv3: [u16; 3] = [0o51700, 0o55360, 0o000004];
    for (k, idx) in [0o004407u16, 0o004406].iter().enumerate() {
        let words: Vec<(u16, u16)> = fv3.iter().enumerate().map(|(j, w)| (0o4001 + j as u16, *w)).collect();
        run(&mut out, 1440 + k as u32, 0o4001, 0o000002, &words,
            &[(0o1700, *idx), (0o1767, 0o000010), (0o1766, 0o000010)], 2);
    }
    // V5: ADSUM/TSCS cascade island @03610 (sweep16 word list)
    let adsum: [u16; 9] = [0o55372, 0o61371, 0o55371, 0o34755, 0o61371, 0o55371, 0o41372, 0o61373, 0o00002];
    let adv: [u16; 7] = [0o000002, 0o000001, 0o077777, 0o100001, 0o100000, 0o140000, 0o177777];
    for (k, a) in adv.iter().enumerate() {
        let words: Vec<(u16, u16)> = adsum.iter().enumerate().map(|(j, w)| (0o3610 + j as u16, *w)).collect();
        run(&mut out, 1500 + k as u32, 0o3610, *a, &words, &[], 9);
    }

    std::fs::write("/tmp/sw112_ragc.txt", &out).unwrap();
    println!("wrote /tmp/sw112_ragc.txt ({} lines)", out.lines().count());
}

#[test]
fn disasm_probe() {
    for w in [0o51700u16, 0o50700, 0o15700, 0o55371, 0o61371, 0o000006,
              0x8000|0o50700, 0x8000|0o51700, 0o60700, 0o70700] {
        match ragc_core::disasm::disasm(0o4000, w) {
            Ok(i) => println!("{:06o} -> {:?} extrabits={:?}", w, i.mnem, i.extrabits),
            Err(e) => println!("{:06o} -> ERR {}", w, e),
        }
    }
}

#[test]
fn dbg_index_fold() {
    let prog: &'static mut [[u16; ROM_BANK_NUM_WORDS]; ROM_NUM_BANKS] =
        Box::leak(Box::new([[0u16; ROM_BANK_NUM_WORDS]; ROM_NUM_BANKS]));
    place(prog, 0o4000, 0o51700); // INDEX 0700 (plain)
    place(prog, 0o4001, 0o55371); // TS 1371
    let mut c = cpu_with(prog);
    c.write(REG_FB as usize, 2 << 10);
    c.write(0o1700, 1); // INDEX 051700 operand = 01700
    c.write(0o1372, 0o000040);
    c.write(REG_A as usize, 2);
    c.update_pc(0o4000);
    for i in 0..6 {
        c.step();
        let ir = c.ir;
        let idx = c.idx_val;
        let ec = c.ec_flag;
        let (pc, a) = (c.read(REG_PC), c.read(REG_A));
        let (c1, c2) = (c.read(0o1371), c.read(0o1372));
        println!("cyc{} pc={:05o} A={:06o} ir={:06o} idx={:06o} c1371={:06o} c1372={:06o} ec={}",
            i, pc, a, ir, idx, c1, c2, ec);
    }
}
