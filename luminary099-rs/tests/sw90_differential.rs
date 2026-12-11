//! sw-90 batch-59 differential: DRIFTSUB (IMU_COMPENSATION_PACKAGE.agc,
//! COMANCHE SHARED VERBATIM) + DVBYCOSM (FINDCDUW_-_GUIDAP_INTERFACE.agc) +
//! LOOPRATE (KALMAN_FILTER.agc), all COMANCHE-ABSENT.  All three roots are
//! machine-word-probe decoded (disasm dump): the armed words land MP/DV/DCA,
//! never MASK/BZF/CA, so the PAL-text mnemonics are untrustworthy here.
//! MASSMON (census b33:0o2233) culled mid-batch: word-0 SELFCHECK fails at
//! every plausible bank/entry — the census symtab address is bogus.
//! Pool: 0o4xxx cells are ROM-backed in ragc (erasable ends at 0o777), so
//! BIT4=0o10 / ZERO=0 / BIT10=0o1000 are read back from the engine and fed
//! to the ports as arguments; pool seed writes are silently ignored.

use agc_sw_support::{driftsub, dvbycosm, looprate};
use luminary099_rs::addr::{REG_A, REG_L, REG_Q, REG_Z};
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
        ragc_ropes::LUMINARY131_ROPE,
        Box::leak(Box::new(NoPeriph)),
        Box::leak(Box::new(NoPeriph)),
        tx,
    );
    let mut c = AgcCpu::new(mm);
    c.rupt = 0;
    c
}
fn win(fb: u16, entry: u16, words: &[u16]) -> AgcCpu<'static> {
    let mut c = cpu();
    c.write(0o4, fb << 10);
    for (j, w) in words.iter().enumerate() {
        assert_eq!(c.read(entry as usize + j), *w,
            "SELFCHECK ROM cell 0o{:o}", entry as usize + j);
    }
    c.update_pc(entry);
    c
}
macro_rules! ck {
    ($tag:expr, $name:expr, eng $e:expr, port $p:expr) => {
        assert_eq!($e, $p, "{} {}: eng {:06o}/{:04X} port {:06o}/{:04X}",
            $tag, $name, $e, $e, $p, $p);
    };
}

// ---------------------------------------------------------------------------
// DRIFTSUB @fb 0o6:0o3462..0o3501, fall 0o3502.  Window end = start+16-1 in
// OCTAL (0o3462 + 0o16 - 1 = 0o3501, verified by probe dump).
// ---------------------------------------------------------------------------
const DRIFT_W: [u16; 16] = [0o000006, 0o022131, 0o000006, 0o071074,
                            0o022155, 0o000006, 0o074750, 0o050130,
                            0o021472, 0o030155, 0o000006, 0o074750,
                            0o054001, 0o034755, 0o050130, 0o021472];

#[test]
fn driftsub_diff() {
    for (tag, a0, q0, buf, buf1, pip, mpac1, lo, hi) in [
        ("d-straight", 0o000600u16, 0o000010u16, 0o000000u16, 0o000010u16,
         0o12345u16, 0o000100u16, 0o01234u16, 0o05670u16),
        ("d-neg", 0o000600, 0o44444, 0o000003, 0o42345,
         0o42345, 0o40000, 0o000001, 0o77777),
        ("d-buf20", 0o41234, 0o000020, 0o000020, 0o000000,
         0o000010, 0o000000, 0o77777, 0o000001),
    ] {
        let mut c = win(0o6, 0o3462, &DRIFT_W);
        c.write(REG_A, a0);
        c.write(REG_L, 0);
        c.write(REG_Q, q0);
        c.write(0o130, buf);
        c.write(0o131, buf1);
        c.write(0o1074, pip);
        c.write(0o155, mpac1);
        c.write(0o1471 + buf as usize, lo);
        c.write(0o1472 + buf as usize, hi);
        let (pip, mpac1, bit4, zero) = (c.read(0o1074), c.read(0o155),
                                        c.read(0o4750), c.read(0o4755));
        let (lo0, hi0) = (c.read(0o1471 + buf as usize),
                          c.read(0o1472 + buf as usize));
        let p = driftsub(c.read(REG_A), q0, buf, buf1, pip, mpac1, bit4,
                         zero, lo0, hi0);
        for _ in 0..p.steps { c.step(); }
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "c131", eng c.read(0o131), port p.buf1);
        ck!(tag, "c155", eng c.read(0o155), port p.mpac1);
        let dk = 0o1472 + buf;
        ck!(tag, "dk", eng dk, port p.das_k);
        ck!(tag, "dashi", eng c.read((dk - 1) as usize), port p.das_hi);
        ck!(tag, "daslo", eng c.read(dk as usize), port p.das_lo);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
    }
}

// ---------------------------------------------------------------------------
// DVBYCOSM @fb 0o30:0o3571..0o3607, fall 0o3610.  BZMF legs park Z at the
// 12-bit jump operand without dispatching it; the clamp leg eats the first
// INDEX inside the TS step (ca_k stays 0 there, fold never happened).
// ---------------------------------------------------------------------------
const DVC_W: [u16; 15] = [0o060120, 0o054116, 0o050116, 0o030000,
                          0o000006, 0o063600, 0o040000, 0o060145,
                          0o000006, 0o063610, 0o000006, 0o050116,
                          0o030001, 0o000006, 0o010145];

#[test]
fn dvbycosm_diff() {
    for (tag, a0, c120, ca, l1b, tem5) in [
        ("v-fall", 0o000000u16, 0o00600u16, 0o01234u16, 0o02345u16, 0o12345u16),
        ("v-taken1", 0o000000, 0o00600, 0o42345, 0o02345, 0o00001),
        ("v-taken2", 0o000000, 0o00600, 0o01234, 0o02345, 0o00000),
        ("v-clamp", 0o40001, 0o00000, 0o01234, 0o02345, 0o00000),
        // BZMF2 in-band 0x8000..0xBFFF: !se(0o1234) = 0xFD63; tem5=0o41233
        // se image 0xC29B: 0xFD63+0xC29B -> +1 wrap -> 0xBFFF (engine taken,
        // any widened 0xC000 threshold falls; kills the mutation).
        ("v-bz2-band", 0o00000, 0o00600, 0o01234, 0o02345, 0o41233),
    ] {
        let mut c = win(0o30, 0o3571, &DVC_W);
        c.write(REG_A, a0);
        c.write(REG_L, 0);
        c.write(0o120, c120);
        c.write(0o600, ca);
        c.write(0o601, l1b);
        c.write(0o145, tem5);
        let (c120, ca, l1b, tem5) = (c.read(0o120), c.read(0o600),
                                     c.read(0o601), c.read(0o145));
        let p = dvbycosm(c.read(REG_A), c.read(REG_L), c120, ca, l1b, tem5);
        for _ in 0..p.steps { c.step(); }
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "addrwd", eng c.read(0o116), port p.addrwd);
        if p.ca_k != 0 {
            ck!(tag, "ca-k", eng c.read(0o116), port p.ca_k);
        }
    }
}

// ---------------------------------------------------------------------------
// LOOPRATE @fb 0o16:0o3674..0o3705, fall 0o3706; BZMF-taken lands raw 0o3736.
// ---------------------------------------------------------------------------
const LOOP_W: [u16; 10] = [0o000006, 0o051743, 0o071521, 0o030001,
                           0o051743, 0o055736, 0o000006, 0o074742,
                           0o000006, 0o063736];

#[test]
fn looprate_diff() {
    for (tag, a0, lseed, dt6, mk) in [
        ("l-probe", 0o033333u16, 0o033333u16, 0o000000u16, 0o037777u16),
        ("l-neg", 0o041234, 0o000010, 0o000002, 0o010000),
        ("l-zero", 0o000000, 0o000000, 0o000000, 0o000000),
    ] {
        let mut c = win(0o16, 0o3674, &LOOP_W);
        c.write(REG_A, a0);
        c.write(REG_L, lseed);
        c.write(0o1743, dt6);
        c.write(0o1521 + dt6 as usize, mk);
        let (mp_k, bit10) = (c.read(0o1521 + dt6 as usize), c.read(0o4742));
        let p = looprate(c.read(REG_A), c.read(REG_L), dt6, mp_k, bit10);
        for _ in 0..p.steps { c.step(); }
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "ts-k", eng 0o1736 + dt6, port p.ts_k);
        ck!(tag, "ts-store", eng c.read((0o1736 + dt6) as usize),
            port p.ts_store);
    }
}
