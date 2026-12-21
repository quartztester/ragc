//! sw-178 demo-rope tier: TicTacToe (upstream `TicTacToe/`, Neil Fraser &
//! Lena Ku game) co-run vs the stock yaAGC retire-stream oracle
//! `tests/harness/ttt_dump.c` (same dump gate as l099_dump.c: one line
//! per Z-changing agc_engine call, "pc A L Q EB FB").
//!
//! Rope provenance: MAIN.agc assembled by the stock C yaYUL at pinned
//! upstream commit 357ffb6:
//!   yaYUL --unpound-page MAIN.agc >MAIN.agc.lst   (rc=0, no extra flags)
//! -> MAIN.agc.bin, sha256
//! 75ac8b91d75fe6536327c905942fccaba2bdc79130c7f9113df0938c3bb5ec2e
//! (73,728 B, 36 banks x 1024 BE words, lsb = parity, file order
//! 2,3,0,1,4.. per agc_engine_init.c agc_load_binfile — yul already
//! writes that order, so the .ROM is the yul output byte-verbatim),
//! stored as ragc-ropes/res/TICTACTOE.ROM.
//!
//! The source places its vector table at 04000 ("Power up: TCF START"),
//! so the harness starts fresh at Z=04000 exactly like the l099/c055
//! harnesses.  The game boots, initializes the board and DSKY animation,
//! and parks in its RAND9 countdown/idle poll loop.
//!
//! Window = the maximal byte-exact prefix, 12225 retires (decimal).  At
//! retire index 12225 (0-dec, first divergent line) a periodic RUPT is
//! granted: stock delivers it at the fetch boundary after pc=04162
//! (ZRUPT/QRUPT backup shows 04164), ragc one retire boundary later
//! (after pc=04164, shows 04165); both engines then continue through the
//! same 04000 power-up reboot path.  This is the already-documented
//! instruction-phase grant drift class (sw109 header: "Remaining known
//! divergence vs the oracle ... ~2-cycle instruction-phase drift ...
//! Suspect remaining ExtraDelay sites"), first observable in this rope
//! because its idle loop runs thousands of retires per interrupt.  The
//! divergence is pinned as a known-gap line in ragc-core NOTES (via
//! yaagcb1-rs/sw-178 record), NOT papered over: every retire before it
//! is byte-exact.  Run:
//!   gcc -O1 -I<yaAGC-dir> -o ttt_dump ragc-core/tests/harness/ttt_dump.c \
//!       <yaAGC-dir>/agc_engine.c <yaAGC-dir>/NullAPI.c -lm
//!   ./ttt_dump TICTACTOE.ROM 12225 > sw178_tictactoe_s12225.txt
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
    // Stock retire gate (harness/ttt_dump.c): emit only when the step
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
fn dump_tictactoe() {
    const N: usize = 12_225;
    let got = dump(ragc_ropes::TICTACTOE_ROPE, N);
    let golden = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/sw178_tictactoe_s12225.txt"
    );
    let want = std::fs::read_to_string(golden).unwrap();
    let mut first = None;
    for (i, (a, b)) in got.lines().zip(want.lines()).enumerate() {
        if a != b {
            first = Some((i, a.to_string(), b.to_string()));
            break;
        }
    }
    assert_eq!(got.lines().count(), want.lines().count(), "line count");
    assert!(
        first.is_none(),
        "first diff @retire {}: ragc {} vs stock {}",
        first.as_ref().map(|x| x.0).unwrap_or(0),
        first.as_ref().map(|x| x.1.clone()).unwrap_or_default(),
        first.as_ref().map(|x| x.2.clone()).unwrap_or_default()
    );
}
