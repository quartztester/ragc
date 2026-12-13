//! sw-121 (batch 94) C055 differential harness: Comanche055-unique roots
//! ported to `agc-sw-support` vs the COMANCHE055 rope under ragc.
//!
//! Entries come from the yaYUL symtab rebuilt from the pinned Comanche055
//! PAL (assembled .bin byte-identical to `ragc-ropes/res/COMANCHE055.ROM`,
//! sha 2ba31de9..., binsource bank order 2,3,0,1). Every window is pinned
//! and SELFCHECKed against the .agc head words inside `win()`.
use agc_sw_support::{dznomcom, loadyz, rescales, stopyz, tsk, zeroeror};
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



