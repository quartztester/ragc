//! sw-121 (batch 94) C055 differential harness: Comanche055-unique roots
//! ported to `agc-sw-support` vs the COMANCHE055 rope under ragc.
//!
//! Entries come from the yaYUL symtab rebuilt from the pinned Comanche055
//! PAL (assembled .bin byte-identical to `ragc-ropes/res/COMANCHE055.ROM`,
//! sha 2ba31de9..., binsource bank order 2,3,0,1). Every window is pinned
//! and SELFCHECKed against the .agc head words inside `win()`.
use agc_sw_support::{
    cmend, dznomcom, enabl1, enabl2, endjets, kresume2, loadyz, rcsswit, reinit, reject3, rescales,
    setdesmd, stbydump, stopyz, tsk, zeroeror,
};
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;

struct NoPeriph;
impl AgcIoPeriph for NoPeriph {
    fn read(&self, _c: usize) -> u16 { 0 }
    fn write(&mut self, _c: usize, _v: u16) {}
    fn is_interrupt(&mut self) -> u16 { 0 }
}
fn cpu() -> AgcCpu<'static> {
    let q: &'static mut heapless::spsc::Queue<u8, 8> =
        Box::leak(Box::new(heapless::spsc::Queue::new()));
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(
        ragc_ropes::COMANCHE055_ROPE,
        Box::leak(Box::new(NoPeriph)),
        Box::leak(Box::new(NoPeriph)),
        tx,
    );
    let mut c = AgcCpu::new(mm);
    c.rupt = 0;
    c
}
/// Pin a window at `entry` (FBANK bank<<10 at cell 0o4 unless fixed-bank
/// visible >= 0o4000) and SELFCHECK every pinned word against the rope.
fn win(bank: u16, entry: u16, words: &[u16]) -> AgcCpu<'static> {
    let mut c = cpu();
    if entry < 0o4000 {
        c.write(0o4, bank << 10);
    }
    for (j, w) in words.iter().enumerate() {
        assert_eq!(
            c.read(entry as usize + j),
            *w,
            "SELFCHECK cell 0o{:o} bank 0o{:o}",
            entry as usize + j,
            bank
        );
    }
    c.update_pc(entry);
    c
}

const REG_A: usize = 0o0;
const REG_L: usize = 0o1;
const REG_Q: usize = 0o2;
const REG_Z: usize = 0o5;

/// Step until Z lands on `want_z` (the seeded Q / TC Q return cell).
/// Returns the number of engine steps taken; panics past the watchdog so
/// an infinite root can never hang the suite.
fn run_to_z(c: &mut AgcCpu<'static>, want_z: u16, max: u32) -> u32 {
    for n in 1..=max {
        c.step();
        // Q parks at 0o3 exactly on the TC-Q redispatch landing step; Z
        // alone is ambiguous on fixed-bank roots (it sweeps through the
        // landing value one word early).
        if c.read(REG_Z) == want_z && c.read(REG_Q) == 0o3 {
            return n;
        }
    }
    panic!(
        "run_to_z watchdog: Z never reached 0o{:o} in {} steps (Z=0o{:o})",
        want_z,
        max,
        c.read(REG_Z)
    );
}

macro_rules! ck {
    ($got:expr, $want:expr, $name:expr) => {
        assert_eq!(
            $got, $want,
            "{} (got 0o{:o}/0x{:x}, want 0o{:o}/0x{:x})",
            $name, $got, $got, $want, $want
        );
    };
}

// ---------------------------------------------------------------- TSK ----
const TSK: [u16; 2] = [0o55510, 0o00002];

#[test]
fn tsk_diff() {
    for a_seed in [0o000025u16, 0o000001, 0o023456, 0o037777] {
        let mut c = win(0o21, 0o2072, &TSK);
        c.write(REG_A, a_seed);
        c.write(REG_L, 0o055555);
        c.write(REG_Q, 0o2074);
        c.write(0o1510, 0o077777); // KMPAC seed (pre-store)
        let out = tsk(c.read(REG_A), c.read(REG_L), c.read(REG_Q));
        let steps = run_to_z(&mut c, out.z, 16);
        ck!(c.read(REG_A), out.a, "TSK A");
        ck!(c.read(REG_L), out.l, "TSK L");
        ck!(c.read(REG_Q), out.q, "TSK Q");
        ck!(steps, out.steps, "TSK steps");
        ck!(c.read(0o1510), out.kmpac, "TSK KMPAC");
    }
}

// ------------------------------------------------------------- DZNOCOM ----
const DZNOCOM: [u16; 3] = [0o55721, 0o35021, 0o00002];

#[test]
fn dznomcom_diff() {
    for a_seed in [0o012345u16, 0o000001, 0o037777] {
        let mut c = win(0o15, 0o3034, &DZNOCOM);
        c.write(REG_A, a_seed);
        c.write(REG_L, 0o024670);
        c.write(REG_Q, 0o3037);
        c.write(0o1721, 0o033333); // JETEM+1 seed (pre-store)
        let zero_rom = c.read(0o5021); // Comanche fixed ZERO constant cell
        let out = dznomcom(c.read(REG_A), c.read(REG_L), c.read(REG_Q), zero_rom);
        let steps = run_to_z(&mut c, out.z, 16);
        ck!(c.read(REG_A), out.a, "DZNOCOM A");
        ck!(c.read(REG_L), out.l, "DZNOCOM L");
        ck!(c.read(REG_Q), out.q, "DZNOCOM Q");
        ck!(steps, out.steps, "DZNOCOM steps");
        ck!(c.read(0o1721), out.jetem1, "DZNOCOM JETEM+1");
    }
}

// --------------------------------------------------------------- LOADYZ ----
const LOADYZ: [u16; 5] = [0o31156, 0o55650, 0o31157, 0o55652, 0o00002];

#[test]
fn loadyz_diff() {
    for (ctheta, cpsi) in [
        (0o020000u16, 0o060000u16),
        (0o77777, 0o70000),
        (0o000001, 0o000002),
    ] {
        let mut c = win(0o22, 0o3144, &LOADYZ);
        c.write(REG_L, 0o013570);
        c.write(REG_Q, 0o3151);
        c.write(0o1156, ctheta); // CTHETA
        c.write(0o1157, cpsi); // CPSI
        c.write(0o1650, 0o044444); // CDUYD seed
        c.write(0o1652, 0o055555); // CDUZD seed
        let out = loadyz(c.read(0o1156), c.read(0o1157), c.read(REG_L), c.read(REG_Q));
        let steps = run_to_z(&mut c, out.z, 32);
        ck!(c.read(REG_A), out.a, "LOADYZ A");
        ck!(c.read(REG_L), out.l, "LOADYZ L");
        ck!(steps, out.steps, "LOADYZ steps");
        ck!(c.read(0o1650), out.cduyd, "LOADYZ CDUYD");
        ck!(c.read(0o1652), out.cduzd, "LOADYZ CDUZD");
    }
}

// ------------------------------------------------------------- ZEROEROR ----
const ZEROEROR: [u16; 7] =
    [0o30032, 0o55646, 0o30033, 0o55650, 0o30034, 0o55652, 0o00002];

#[test]
fn zeroeror_diff() {
    for (cdux, cduy, cduz) in [
        (0o010000u16, 0o020000u16, 0o040000u16),
        (0o77777, 0o76666, 0o75555),
        (0o000001, 0o000002, 0o000003),
    ] {
        let mut c = win(0o20, 0o2155, &ZEROEROR);
        c.write(REG_L, 0o024671);
        c.write(REG_Q, 0o2164);
        c.write(0o32, cdux); // CDUX
        c.write(0o33, cduy); // CDUY
        c.write(0o34, cduz); // CDUZ
        c.write(0o1646, 0o011111); // CDUXD seed
        c.write(0o1650, 0o022222); // CDUYD seed
        c.write(0o1652, 0o033333); // CDUZD seed
        let out = zeroeror(
            c.read(0o32),
            c.read(0o33),
            c.read(0o34),
            c.read(REG_L),
            c.read(REG_Q),
        );
        let steps = run_to_z(&mut c, out.z, 32);
        ck!(c.read(REG_A), out.a, "ZEROEROR A");
        ck!(c.read(REG_L), out.l, "ZEROEROR L");
        ck!(steps, out.steps, "ZEROEROR steps");
        ck!(c.read(0o1646), out.cduxd, "ZEROEROR CDUXD");
        ck!(c.read(0o1650), out.cduyd, "ZEROEROR CDUYD");
        ck!(c.read(0o1652), out.cduzd, "ZEROEROR CDUZD");
    }
}

// --------------------------------------------------------------- STOPYZ ----
const STOPYZ: [u16; 12] = [
    0o35021, 0o55577, 0o55600, 0o55601, 0o55602, 0o55527, 0o55530, 0o55531, 0o55532, 0o55565,
    0o55566, 0o00002,
];

#[test]
fn stopyz_diff() {
    for a_seed in [0o74444u16, 0o012345, 0o000001] {
        let mut c = win(0o2, 0o4537, &STOPYZ);
        c.write(REG_A, a_seed);
        c.write(REG_L, 0o055555);
        c.write(REG_Q, 0o4551);
        // pre-dirty every zeroed cell
        for k in [
            0o1577usize, 0o1600, 0o1601, 0o1602, 0o1527, 0o1530, 0o1531, 0o1532, 0o1565, 0o1566,
        ] {
            c.write(k, 0o066666);
        }
        let zero_rom = c.read(0o5021);
        let out = stopyz(zero_rom, c.read(REG_A), c.read(REG_L), c.read(REG_Q));
        let steps = run_to_z(&mut c, out.z, 64);
        ck!(c.read(REG_A), out.a, "STOPYZ A");
        ck!(steps, out.steps, "STOPYZ steps");
        let cells = [
            (0o1577usize, out.delcduy[0]),
            (0o1600, out.delcduy[1]),
            (0o1601, out.delcduz[0]),
            (0o1602, out.delcduz[1]),
            (0o1527, out.wbody1[0]),
            (0o1530, out.wbody1[1]),
            (0o1531, out.wbody2[0]),
            (0o1532, out.wbody2[1]),
            (0o1565, out.bias[0]),
            (0o1566, out.bias[1]),
        ];
        for (k, want) in cells {
            ck!(c.read(k), want, "STOPYZ cell");
        }
    }
}

// ------------------------------------------------------------- RESCALES ----
const RESCALES: [u16; 5] = [0o00006, 0o71731, 0o20001, 0o20001, 0o00002];

#[test]
fn rescales_diff() {
    for (a_seed, sat) in [
        (0o000004u16, 0o000010u16),
        (0o000002, 0o77777),
        (0o77777, 0o000003),
        (0o000001, 0o000001),
    ] {
        let mut c = win(0o34, 0o2623, &RESCALES);
        c.write(REG_A, a_seed);
        c.write(REG_L, 0o024670);
        c.write(REG_Q, 0o2630);
        c.write(0o1731, sat); // SATSCALE
        let out = rescales(c.read(REG_A), c.read(REG_L), c.read(REG_Q), c.read(0o1731));
        let steps = run_to_z(&mut c, out.z, 64);
        ck!(c.read(REG_A), out.a, "RESCALES A");
        ck!(c.read(REG_L), out.l, "RESCALES L");
        ck!(c.read(REG_Q), out.q, "RESCALES Q");
        ck!(steps, out.steps, "RESCALES steps");
    }
}

// ---------------------------------------------------------------------------
// sw-122 (batch 95): RESUME/TASKOVER-landing roots. Stop predicate: the PC
// register (cell 0o5) parks on the fixed-bank landing cell exactly when the
// terminal jump retires — fixed cells >= 0o4000 cannot false-match the
// window-root PC sweep below 0o4000.
// ---------------------------------------------------------------------------

/// Step until the PC register lands on `want_pc` (terminal-jump park).
fn run_to_pc(c: &mut AgcCpu<'static>, want_pc: u16, max: u32) -> u32 {
    for n in 1..=max {
        c.step();
        if c.read(REG_Z) == want_pc {
            return n;
        }
    }
    panic!(
        "run_to_pc watchdog: PC never reached 0o{:o} in {} steps (PC=0o{:o})",
        want_pc,
        max,
        c.read(REG_Z)
    );
}

// ------------------------------------------------------------- KRESUME2 ----
const KRESUME2: [u16; 3] = [0o45021, 0o55465, 0o15333];

#[test]
fn kresume2_diff() {
    for a_seed in [0o012345u16, 0o000001, 0o037777] {
        let mut c = win(0o21, 0o3155, &KRESUME2);
        c.write(REG_A, a_seed);
        c.write(REG_L, 0o024670);
        c.write(REG_Q, 0o3200);
        c.write(0o1465, 0o055555); // T5PHASE pre-dirty
        let zero_rom = c.read(0o5021);
        assert_eq!(zero_rom, 0, "C055 fixed ZERO pool cell");
        let out = kresume2(zero_rom, c.read(REG_A), c.read(REG_L), c.read(REG_Q));
        let steps = run_to_pc(&mut c, out.pc, 16);
        ck!(c.read(0o1465), out.t5phase, "KRESUME2 T5PHASE");
        ck!(c.read(REG_A), out.a, "KRESUME2 A");
        ck!(c.read(REG_L), out.l, "KRESUME2 L");
        ck!(c.read(REG_Q), out.q, "KRESUME2 Q");
        ck!(steps, out.steps, "KRESUME2 steps");
    }
}

// ------------------------------------------------------------- SETDESMD ----
const SETDESMD: [u16; 3] = [0o31314, 0o55315, 0o5333];

#[test]
fn setdesmd_diff() {
    for sws in [0o030000u16, 0o040000, 0o010000, 0o077777] {
        let mut c = win(0o6, 0o3154, &SETDESMD);
        c.write(REG_A, 0o012345);
        c.write(REG_L, 0o024670);
        c.write(REG_Q, 0o3200);
        c.write(0o1314, sws); // SWSAMPLE
        c.write(0o1315, 0o077777); // DESOPMOD pre-dirty
        let out = setdesmd(c.read(0o1314), c.read(REG_L), c.read(REG_Q));
        let steps = run_to_pc(&mut c, out.pc, 16);
        ck!(c.read(0o1315), out.desopmod, "SETDESMD DESOPMOD");
        ck!(c.read(REG_A), out.a, "SETDESMD A");
        ck!(c.read(REG_Q), out.q, "SETDESMD Q");
        ck!(steps, out.steps, "SETDESMD steps");
    }
}

// --------------------------------------------------------------- RCSSWIT ----
const RCSSWIT: [u16; 4] = [0o55501, 0o32627, 0o54030, 0o5333];

#[test]
fn rcsswit_diff() {
    for a_seed in [0o012345u16, 0o037777, 0o000001] {
        let mut c = win(0o21, 0o2617, &RCSSWIT);
        c.write(REG_A, a_seed);
        c.write(REG_L, 0o024670);
        c.write(REG_Q, 0o3200);
        c.write(0o1501, 0o066666); // RCSFLAGS pre-dirty
        c.write(0o30, 0o044444); // TIME5 pre-dirty
        let t5wait60 = c.read(0o2627);
        assert_eq!(t5wait60, 0o037772, "T5WAIT60 pool word (DEC 16378)");
        let out = rcsswit(c.read(REG_A), t5wait60, c.read(REG_L), c.read(REG_Q));
        let steps = run_to_pc(&mut c, out.pc, 16);
        ck!(c.read(0o1501), out.rcsflags, "RCSSWIT RCSFLAGS");
        ck!(c.read(0o30), out.time5, "RCSSWIT TIME5");
        ck!(c.read(REG_A), out.a, "RCSSWIT A");
        ck!(c.read(REG_L), out.l, "RCSSWIT L");
        ck!(c.read(REG_Q), out.q, "RCSSWIT Q");
        ck!(steps, out.steps, "RCSSWIT steps");
    }
}

// ---------------------------------------------------------------- ENDJETS ----
const ENDJETS: [u16; 6] = [0o45017, 0o71501, 0o55501, 0o45021, 0o55465, 0o15333];

#[test]
fn endjets_diff() {
    for rcs in [0o077777u16, 0o040100, 0o007777, 0o060000] {
        let mut c = win(0o17, 0o3567, &ENDJETS);
        c.write(REG_A, 0o066666);
        c.write(REG_Q, 0o3700);
        c.write(0o1501, rcs); // RCSFLAGS
        c.write(0o1465, 0o055555); // T5PHASE pre-dirty
        let bit1_rom = c.read(0o5017);
        let zero_rom = c.read(0o5021);
        let out = endjets(bit1_rom, zero_rom, c.read(0o1501), c.read(REG_L), c.read(REG_Q));
        let steps = run_to_pc(&mut c, out.pc, 16);
        ck!(c.read(0o1501), out.rcsflags, "ENDJETS RCSFLAGS");
        ck!(c.read(0o1465), out.t5phase, "ENDJETS T5PHASE");
        ck!(c.read(REG_A), out.a, "ENDJETS A");
        ck!(c.read(REG_Q), out.q, "ENDJETS Q");
        ck!(steps, out.steps, "ENDJETS steps");
    }
}

// ---------------------------------------------------------------- REINIT ----
const REINIT: [u16; 4] = [0o32540, 0o54030, 0o55465, 0o15333];

#[test]
fn reinit_diff() {
    for a_seed in [0o012345u16, 0o000001] {
        let mut c = win(0o21, 0o2534, &REINIT);
        c.write(REG_A, a_seed);
        c.write(REG_L, 0o024670);
        c.write(REG_Q, 0o3200);
        c.write(0o30, 0o055555); // TIME5 pre-dirty
        c.write(0o1465, 0o066666); // T5PHASE pre-dirty
        let delay200 = c.read(0o2540);
        assert_eq!(delay200, 0o037754, "DELAY200 pool word");
        let out = reinit(delay200, c.read(REG_A), c.read(REG_L), c.read(REG_Q));
        let steps = run_to_pc(&mut c, out.pc, 16);
        ck!(c.read(0o30), out.time5, "REINIT TIME5");
        ck!(c.read(0o1465), out.t5phase, "REINIT T5PHASE");
        ck!(c.read(REG_A), out.a, "REINIT A");
        ck!(c.read(REG_Q), out.q, "REINIT Q");
        ck!(steps, out.steps, "REINIT steps");
    }
}

// ---------------------------------------------------------------- CM/END ----
const CM_END: [u16; 6] = [0o31623, 0o54021, 0o6, 0o33745, 0o53313, 0o5333];

#[test]
fn cmend_diff() {
    // SR (cell 0o21) is timer-intercepted in ragc: deliberately not
    // compared (see `cmend` doc). CM/SAVE only flows into SR.
    for (lo, hi) in [
        (0o055555u16, 0o066666u16),
        (0o000001, 0o000002),
        (0o077777, 0o040000),
    ] {
        let mut c = win(0o15, 0o3736, &CM_END);
        c.write(0o1623, 0o011111); // CM/SAVE
        c.write(0o1312, lo); // T5LOC
        c.write(0o1313, hi); // T5LOC+1
        c.write(REG_A, 0o012345);
        c.write(REG_L, 0o024670);
        c.write(REG_Q, 0o3745);
        let idler_lo = c.read(0o3744);
        let idler_hi = c.read(0o3745);
        assert_ne!(idler_lo, idler_hi, "DCA pair arms distinguishable");
        let out = cmend(idler_lo, idler_hi, c.read(0o1312), c.read(0o1313), c.read(REG_Q));
        let steps = run_to_pc(&mut c, out.pc, 16);
        ck!(c.read(0o1312), out.t5loc, "CM/END T5LOC");
        ck!(c.read(0o1313), out.t5loc1, "CM/END T5LOC+1");
        ck!(c.read(REG_A), out.a, "CM/END A");
        ck!(c.read(REG_L), out.l, "CM/END L");
        ck!(c.read(REG_Q), out.q, "CM/END Q");
        ck!(steps, out.steps, "CM/END steps");
    }
}

// ------------------------------------------------------------- STBYDUMP ----
const STBYDUMP: [u16; 6] = [0o15324, 0o34777, 0o54030, 0o6, 0o32664, 0o53313];

#[test]
fn stbydump_diff() {
    for a_seed in [0o000000u16, 0o000001, 0o037777] {
        let mut c = win(0o15, 0o2654, &STBYDUMP);
        c.write(REG_A, a_seed);
        c.write(REG_L, 0o024670);
        c.write(REG_Q, 0o3200);
        c.write(0o30, 0o033333); // TIME5 (body must not run)
        let out = stbydump(c.read(REG_A), c.read(REG_L), c.read(REG_Q));
        let steps = run_to_pc(&mut c, out.pc, 16);
        ck!(c.read(REG_A), out.a, "STBYDUMP A");
        ck!(c.read(REG_L), out.l, "STBYDUMP L");
        ck!(c.read(REG_Q), out.q, "STBYDUMP Q");
        ck!(c.read(0o30), 0o033333, "STBYDUMP TIME5 untouched");
        ck!(steps, out.steps, "STBYDUMP steps");
    }
}

// ---------------------------------------------------------------------------
// sw-123 (batch 96): C055 strict-tier closeout — REJECT3 restricted arm,
// ENABL1/ENABL2 (TVCRESTARTS ch12-outcounter family). ch12 observed via
// read_io; ENABL2 lands on the fixed-bank NOQRSM cell 0o5335.
// ---------------------------------------------------------------------------

// -------------------------------------------------------------- REJECT3 ----
const REJECT3: [u16; 12] = [
    0o35046, 0o71330, 0o54061, 0o45023, 0o50061, 0o26052, 0o35004, 0o61330,
    0o57330, 0o77671, 0o10000, 0o05333,
];

#[test]
fn reject3_diff() {
    for (ms, itemp1) in [(0o052001u16, 0o52u16 + 1), (0o046002, 0o52 + 2), (0o022003, 0o52 + 3)] {
        let mut c = win(0o7, 0o2326, &REJECT3);
        c.write(0o1330, ms); // MARKSTAT
        for k in 0o52u16..=0o60 {
            c.write(k as usize, 0o100 + k); // QPRET fold targets pre-dirty
        }
        c.write(REG_A, 0o012345);
        c.write(REG_L, 0o024670);
        c.write(REG_Q, 0o60000);
        let low9 = c.read(0o5046);
        let seven = c.read(0o5023);
        let bit12 = c.read(0o5004);
        assert_eq!((low9, seven, bit12), (0o000777, 0o000007, 0o004000), "REJECT3 pool words");
        let out = reject3(
            low9, seven, bit12,
            c.read(0o7671), // MASK kaddr = fixed pool copy of PRIO34
            c.read(0o1330),
            c.read(itemp1 as usize), // folded ADS cell = 0o52 + ITEMP1
            c.read(REG_A),
            c.read(REG_L),
            c.read(REG_Q),
        );
        assert_eq!(itemp1, 0o52 + out.itemp1, "REJECT3 fold cell self-check");
        let steps = run_to_pc(&mut c, out.pc, 32);
        ck!(c.read(0o61), out.itemp1, "REJECT3 ITEMP1");
        ck!(c.read(itemp1 as usize), out.foldcell, "REJECT3 folded ADS cell");
        ck!(c.read(0o1330), out.markstat, "REJECT3 MARKSTAT");
        ck!(c.read(REG_A), out.a, "REJECT3 A");
        ck!(c.read(REG_L), out.l, "REJECT3 L");
        ck!(c.read(REG_Q), out.q, "REJECT3 Q");
        ck!(steps, out.steps, "REJECT3 steps");
    }
}

// --------------------------------------------------------------- ENABL1 ----
const ENABL1: [u16; 9] = [
    0o35010, 0o65005, 0o000006, 0o005012, 0o33257, 0o55312, 0o33263, 0o54030,
    0o15333,
];

#[test]
fn enabl1_diff() {
    for ch12_seed in [0o000000u16, 0o010000] {
        let mut c = win(0o16, 0o3163, &ENABL1);
        c.write(REG_A, 0o012345);
        c.write(REG_L, 0o024670);
        c.write(REG_Q, 0o3200);
        c.write(0o1312, 0o066666); // T5LOC pre-dirty
        c.write(0o30, 0o055555); // TIME5 pre-dirty
        c.write_io(0o12, ch12_seed);
        let bit8 = c.read(0o5010);
        let bit11 = c.read(0o5005);
        let tvcadr = c.read(0o3257);
        let tvcdelta = c.read(0o3263);
        assert_eq!((bit8, bit11, tvcadr, tvcdelta), (0o000200, 0o002000, 0o03174, 0o37772), "ENABL1 pool words");
        let out = enabl1(
            bit8, bit11, tvcadr, tvcdelta, c.read_io(0o12),
            c.read(REG_A), c.read(REG_L), c.read(REG_Q),
        );
        let steps = run_to_pc(&mut c, out.pc, 32);
        ck!(c.read_io(0o12) & 0o77777, out.ch12, "ENABL1 CH12");
        ck!(c.read(0o1312), out.t5loc, "ENABL1 T5LOC");
        ck!(c.read(0o30), out.time5, "ENABL1 TIME5");
        ck!(c.read(REG_A), out.a, "ENABL1 A");
        ck!(c.read(REG_L), out.l, "ENABL1 L");
        ck!(c.read(REG_Q), out.q, "ENABL1 Q");
        ck!(steps, out.steps, "ENABL1 steps");
    }
}

// --------------------------------------------------------------- ENABL2 ----
const ENABL2: [u16; 9] = [
    0o22016, 0o35016, 0o000006, 0o005012, 0o33261, 0o55312, 0o37700, 0o54030,
    0o15335,
];

#[test]
fn enabl2_diff() {
    let mut c = win(0o16, 0o3174, &ENABL2);
    c.write(REG_A, 0o012345);
    c.write(REG_L, 0o024670);
    c.write(REG_Q, 0o3200);
    c.write(0o16, 0o03163); // BANKRUPT (band 00)
    c.write(0o1312, 0o066666); // T5LOC pre-dirty
    c.write(0o30, 0o055555); // TIME5 pre-dirty
    c.write_io(0o12, 0o30000);
    let bit2 = c.read(0o5016);
    let tvcadr2 = c.read(0o3261);
    let oct37776 = c.read(0o7700);
    assert_eq!((bit2, tvcadr2, oct37776), (0o000002, 0o03205, 0o37776), "ENABL2 pool words");
    let out = enabl2(
        bit2, tvcadr2, oct37776, c.read_io(0o12), c.read(0o16),
        c.read(REG_L), c.read(REG_Q),
    );
    let steps = run_to_pc(&mut c, out.pc, 32);
    ck!(c.read_io(0o12) & 0o77777, out.ch12, "ENABL2 CH12");
    ck!(c.read(0o16), out.bankrupt, "ENABL2 BANKRUPT");
    ck!(c.read(0o1312), out.t5loc, "ENABL2 T5LOC");
    ck!(c.read(0o30), out.time5, "ENABL2 TIME5");
    ck!(c.read(REG_A), out.a, "ENABL2 A");
    ck!(c.read(REG_L), out.l, "ENABL2 L");
    ck!(c.read(REG_Q), out.q, "ENABL2 Q");
    ck!(steps, out.steps, "ENABL2 steps");
}
