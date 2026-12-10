//! sw-61 real-logic tier batch 30: eight self-contained LUMINARY131 roots
//! (/NORM2 + BUFNORM b0, CHECKMM b2, EJ2 b1, GTSFOUT b42, GOSLEEPS b10,
//! LRVEL b25, ITSLGCL1 b2), stepped step-by-step against the ragc engine,
//! differential vs the `agc-sw-support` ports. Landing words pinned (NEVER
//! executed). Every literal prints hex beside octal.
use agc_sw_support::*;
use luminary099_rs::addr::{REG_A, REG_L, REG_Q, REG_Z};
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

fn o(v: usize) -> String {
    format!("0o{:06o}/0x{:04X}", v & 0o177777, (v & 0xFFFF) as u16)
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

fn win(bank: u16, entry: u16, words: &[u16]) -> AgcCpu<'static> {
    let mut c = cpu();
    if bank >= 0o40 {
        c.write_io(0o7, 0o000100);
        c.write(0o4, (bank - 0o10) << 10);
    } else {
        c.write(0o4, bank << 10);
    }
    for (j, w) in words.iter().enumerate() {
        let cell = entry as usize + j;
        assert_eq!(c.read(cell), *w, "SELFCHECK {} want {}", o(cell), o(*w as usize));
    }
    c.update_pc(entry);
    c
}

fn pinprint(c: &mut AgcCpu<'static>, cell: usize, note: &str) {
    println!("PIN {} = {} ({}, NEVER run)", o(cell), o(c.read(cell) as usize), note);
}

fn say(name: &str, words: &[u16]) {
    println!(
        "{name} SELFCHECK-OK words={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(",")
    );
}

fn run(c: &mut AgcCpu<'static>, steps: u8) {
    for _ in 0..steps {
        c.step();
    }
}

#[test]
fn norm2_diff() {
    // /NORM2 @b0:0o2725 — EXTEND / AUG DVNORMCT(0o137) / EXTEND / DCA BUF
    // (pair 0o130,0o131) / DAS BUF. AUG is +/-1 on the raw 15-bit cell with
    // a RAW writeback (0o77776 -> 0o77775 keeps bit14); DAS turns (A,L) into
    // the doubled pair + overflow token, zeroing L. 5 steps (EXTENDs count).
    let words = [0o6u16, 0o24137, 0o6, 0o30131, 0o20131];
    let mut chk = win(0o0, 0o2725, &words);
    pinprint(&mut chk, 0o2732, "/NORM head CA BUF");
    say("/NORM2", &words);
    for (dvn, b0, b1, a, l) in [
        (0o000002u16, 0o000010u16, 0o000020u16, 0o123456u16, 0o065432u16),
        (0o77776, 0o00002, 0o77777, 0, 0),
        (0o00001, 0o40000, 0o00001, 0o177777, 0o177777),
        (0o40000, 0o00000, 0o00000, 0o000000, 0o000000),
    ] {
        let mut c = win(0o0, 0o2725, &words);
        c.write(0o137, dvn);
        c.write(0o130, b0);
        c.write(0o131, b1);
        c.write(REG_A as usize, a);
        c.write(REG_L as usize, l);
        let m = norm2(c.read(0o137), c.read(0o130), c.read(0o131));
        run(&mut c, m.steps);
        println!(
            "NORM2 dvn={} b0={} b1={} A={} L={} -> A'={} L'={} dvn'={} b0'={} b1'={} Z'={}",
            o(dvn as usize), o(b0 as usize), o(b1 as usize), o(a as usize), o(l as usize),
            o(c.read(REG_A) as usize), o(c.read(REG_L) as usize), o(c.read(0o137) as usize),
            o(c.read(0o130) as usize), o(c.read(0o131) as usize), o(c.read(REG_Z) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "NORM2 A dvn={dvn:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "NORM2 L dvn={dvn:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0), "NORM2 Q dvn={dvn:o}");
        assert_eq!(o(c.read(0o137) as usize), o(m.dvn as usize), "NORM2 AUG dvn={dvn:o}");
        assert_eq!(o(c.read(0o130) as usize), o(m.buf0 as usize), "NORM2 BUF dvn={dvn:o}");
        assert_eq!(o(c.read(0o131) as usize), o(m.buf1 as usize), "NORM2 BUF1 dvn={dvn:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "NORM2 Z dvn={dvn:o}");
    }
}

#[test]
fn bufnorm_diff() {
    // BUFNORM @b0:0o2500 — word-identical /NORM2 body; landing pin 0o2505.
    let words = [0o6u16, 0o24137, 0o6, 0o30131, 0o20131];
    let mut chk = win(0o0, 0o2500, &words);
    pinprint(&mut chk, 0o2505, "DVNORM head CA BUF");
    say("BUFNORM", &words);
    for (dvn, b0, b1) in [
        (0o000001u16, 0o000012u16, 0o000034u16),
        (0o77777, 0o177777, 0o77776),
    ] {
        let mut c = win(0o0, 0o2500, &words);
        c.write(0o137, dvn);
        c.write(0o130, b0);
        c.write(0o131, b1);
        let m = bufnorm(c.read(0o137), c.read(0o130), c.read(0o131));
        run(&mut c, m.steps);
        println!(
            "BUFNORM dvn={} -> A'={} L'={} dvn'={} b0'={} b1'={} Z'={}",
            o(dvn as usize), o(c.read(REG_A) as usize), o(c.read(REG_L) as usize),
            o(c.read(0o137) as usize), o(c.read(0o130) as usize),
            o(c.read(0o131) as usize), o(c.read(REG_Z) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "BUFNORM A dvn={dvn:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "BUFNORM L dvn={dvn:o}");
        assert_eq!(o(c.read(0o137) as usize), o(m.dvn as usize), "BUFNORM AUG dvn={dvn:o}");
        assert_eq!(o(c.read(0o130) as usize), o(m.buf0 as usize), "BUFNORM BUF dvn={dvn:o}");
        assert_eq!(o(c.read(0o131) as usize), o(m.buf1 as usize), "BUFNORM BUF1 dvn={dvn:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "BUFNORM Z dvn={dvn:o}");
    }
}

#[test]
fn checkmm_diff() {
    // CHECKMM @b2 fixed — INDEX Q / CS 0 / AD MODREG / EXTEND / BZF Q+2 /
    // TCF Q+1. Fold lands CS on cell C(Q); BZF taken = raw A in {0,-0} ->
    // Z 0o6744 in 5 steps; fall runs the TCF -> Z 0o6742 (13-bit data land)
    // in 6 steps.
    let words = [0o50002u16, 0o40000, 0o61010, 0o6, 0o16744, 0o16742];
    let mut chk = win(0o2, 0o5321, &words);
    pinprint(&mut chk, 0o6744, "BZF land TCQ cell");
    pinprint(&mut chk, 0o6742, "TCF land cell");
    say("CHECKMM", &words);
    for (q, a, c100, c101, modreg) in [
        (0o000100u16, 0o000000u16, 0o000020u16, 0o000000u16, 0o000000u16),
        (0o000101, 0o177776, 0o000020, 0o77777, 0o000000),
        (0o000000, 0o123456, 0o000020, 0o000000, 0o000010),
        (0o000002, 0o000001, 0o000020, 0o000000, 0o000000),
    ] {
        let mut c = win(0o2, 0o5321, &words);
        c.write(REG_Q as usize, q);
        c.write(REG_A as usize, a);
        c.write(0o100, c100);
        c.write(0o101, c101);
        c.write(0o1010, modreg);
        let k = (c.read(REG_Q) as usize) & 0o7777;
        let m = checkmm(
            c.read(REG_Q),
            c.read(REG_A),
            c.read(if k == 0 { REG_A as usize } else if k == 2 { REG_Q as usize } else { k }),
            c.read(0o1010),
        );
        run(&mut c, m.steps);
        println!(
            "CHECKMM Q={} A={} k={} MODREG={} -> A'={} Z'={} Q'={} taken={}",
            o(q as usize), o(a as usize), o(k), o(modreg as usize),
            o(c.read(REG_A) as usize), o(c.read(REG_Z) as usize),
            o(c.read(REG_Q) as usize), m.taken
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "CHECKMM A q={q:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "CHECKMM Z q={q:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(q as usize), "CHECKMM Q q={q:o}");
        assert_eq!(o(c.read(0o1010) as usize), o(modreg as usize), "CHECKMM MODREG q={q:o}");
    }
}

#[test]
fn ej2_diff() {
    // EJ2 @b1:0o3202 — TS BUF+1 / EXTEND / QXCH BUF / INDEX BUF / TC 2.
    // Unarmed: QXCH swaps Q into BUF, INDEX folds C(BUF)' into TC -> Z = 2 +
    // Q_seed, Q parks 0o3207, 5 steps. Armed: the clamp eats the EXTEND word
    // and 0o22130 decodes as plain LXCH (L swaps with BUF), 4 steps.
    let words = [0o54131u16, 0o6, 0o22130, 0o50130, 0o2];
    let mut chk = win(0o1, 0o3202, &words);
    pinprint(&mut chk, 0o2, "landing = REG_Q cell (parked PC is next fetch)");
    say("EJ2", &words);
    for (a, q, l, buf) in [
        (0o000015u16, 0o000003u16, 0o000007u16, 0o023456u16),
        (0o040015, 0o000010, 0o000007, 0o000000),
        (0o100015, 0o000003, 0o000005, 0o000007),
        (0o000000, 0o000000, 0o000000, 0o000000),
    ] {
        let mut c = win(0o1, 0o3202, &words);
        c.write(REG_A as usize, a);
        c.write(REG_Q as usize, q);
        c.write(REG_L as usize, l);
        c.write(0o130, buf);
        c.write(0o131, 0o000011);
        let m = ej2(c.read(REG_A), c.read(REG_Q), c.read(REG_L), c.read(0o130));
        run(&mut c, m.steps);
        println!(
            "EJ2 A={} Q={} L={} BUF={} -> A'={} Q'={} L'={} Z'={} c130'={} c131'={}",
            o(a as usize), o(q as usize), o(l as usize), o(buf as usize),
            o(c.read(REG_A) as usize), o(c.read(REG_Q) as usize), o(c.read(REG_L) as usize),
            o(c.read(REG_Z) as usize), o(c.read(0o130) as usize), o(c.read(0o131) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "EJ2 A a={a:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "EJ2 Q a={a:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "EJ2 L a={a:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "EJ2 Z a={a:o}");
        assert_eq!(o(c.read(0o130) as usize), o(m.st130 as usize), "EJ2 BUF a={a:o}");
        assert_eq!(o(c.read(0o131) as usize), o(m.st131 as usize), "EJ2 BUF1 a={a:o}");
    }
}

#[test]
fn gtsfout_diff() {
    // GTSFOUT @b42:0o2141 — DXCH SFTEMP1 / EXTEND / INDEX A / DCA SFOUTAB.
    // The DXCH-swapped A becomes the DCA fold offset onto windowed ROM
    // pair cells (0o2556+A, 0o2557+A) — live rope reads, seeds DEAD.
    let words = [0o52124u16, 0o6, 0o50000, 0o32557];
    let mut chk = win(0o42, 0o2141, &words);
    pinprint(&mut chk, 0o2145, "SFCOM head DXCH SFTEMP1");
    say("GTSFOUT", &words);
    for (a, l, sf0, sf1) in [
        (0o000022u16, 0o000011u16, 0o000033u16, 0o000044u16),
        (0o123456, 0o000000, 0o000000, 0o000000),
        (0o000000, 0o177777, 0o000002, 0o000777),
        (0o000001, 0o000002, 0o000004, 0o000010),
    ] {
        let mut c = win(0o42, 0o2141, &words);
        c.write(REG_A as usize, a);
        c.write(REG_L as usize, l);
        c.write(0o123, sf0);
        c.write(0o124, sf1);
        let a1 = rd15(c.read(0o123));
        let cell = (fold_idx(0o32557, a1) & 0o7777) as usize - 1;
        let m = gtsfout(
            c.read(REG_A),
            c.read(REG_L),
            c.read(0o123),
            c.read(0o124),
            c.read(cell),
            c.read(cell + 1),
        );
        assert_eq!(cell, m.cell, "GTSFOUT fold cell a1={a1:o}");
        run(&mut c, m.steps);
        println!(
            "GTSFOUT A={} L={} SF={} SF1={} foldcell={} wlo={} whi={} -> A'={} L'={} c123'={} c124'={} Z'={}",
            o(a as usize), o(l as usize), o(sf0 as usize), o(sf1 as usize), o(cell),
            o(c.read(cell) as usize), o(c.read(cell + 1) as usize),
            o(c.read(REG_A) as usize), o(c.read(REG_L) as usize),
            o(c.read(0o123) as usize), o(c.read(0o124) as usize), o(c.read(REG_Z) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "GTSFOUT A a={a:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "GTSFOUT L a={a:o}");
        assert_eq!(o(c.read(0o123) as usize), o(m.st123 as usize), "GTSFOUT 123 a={a:o}");
        assert_eq!(o(c.read(0o124) as usize), o(m.st124 as usize), "GTSFOUT 124 a={a:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "GTSFOUT Z a={a:o}");
    }
}

#[test]
fn gosleeps_diff() {
    // GOSLEEPS @b10:0o2755 — INDEX COPINDEX / CA PRIOOCT / MASK WAITMASK /
    // TC UPENT2. Folded CA reads the ROM priority vector live; MASK is the
    // engine mask15e form vs ROM 0o3004; TC raw-lands 0o3545, parks 0o2761.
    let words = [0o50164u16, 0o33532, 0o72761, 0o3545];
    let mut chk = win(0o10, 0o2755, &words);
    pinprint(&mut chk, 0o3545, "UPENT2 head");
    say("GOSLEEPS", &words);
    for idx in [0o000000u16, 0o000001, 0o000002, 0o000010] {
        let mut c = win(0o10, 0o2755, &words);
        c.write(0o164, idx);
        c.write(REG_A as usize, 0o123456);
        let m = gosleeps(c.read(0o164), c.read(0o3532 + idx as usize), c.read(0o2761));
        run(&mut c, m.steps);
        println!(
            "GOSLEEPS idx={} prio={} mask={} -> A'={} Q'={} Z'={}",
            o(idx as usize), o(c.read(0o3532 + idx as usize) as usize),
            o(c.read(0o2761) as usize), o(c.read(REG_A) as usize),
            o(c.read(REG_Q) as usize), o(c.read(REG_Z) as usize)
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "GOSLEEPS A idx={idx:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "GOSLEEPS Q idx={idx:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "GOSLEEPS Z idx={idx:o}");
        assert_eq!(o(c.read(0o164) as usize), o(idx as usize), "GOSLEEPS COP idx={idx:o}");
    }
}

#[test]
fn lrvel_diff() {
    // LRVEL @b25:0o3116 — TS TIMEHOLD(0o1104!) / CAF FIVE / INDEX TIMEHOLD /
    // TCF LRVELZ. The TS store doubles as the TCF fold: Z = 0o3104 + store.
    // Positive clamp skips CAF (3 steps); unarmed lands A = FIVE pool word.
    // NEGATIVE clamp re-decodes the TCF as MASK — banned arm (assert).
    let words = [0o55104u16, 0o34756, 0o51104, 0o13104];
    let mut chk = win(0o25, 0o3116, &words);
    pinprint(&mut chk, 0o3122, "-1 head CAF ONE (overrun, never a root step)");
    say("LRVEL", &words);
    for a in [0o000003u16, 0o000000, 0o040002, 0o040015] {
        let mut c = win(0o25, 0o3116, &words);
        c.write(REG_A as usize, a);
        let five = c.read(0o4756);
        let m = lrvel(c.read(REG_A), five);
        run(&mut c, m.steps);
        println!(
            "LRVEL A={} FIVE={} -> A'={} Z'={} c1104'={} steps={}",
            o(a as usize), o(five as usize), o(c.read(REG_A) as usize),
            o(c.read(REG_Z) as usize), o(c.read(0o1104) as usize), m.steps
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "LRVEL A a={a:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "LRVEL Z a={a:o}");
        assert_eq!(o(c.read(0o1104) as usize), o(m.st as usize), "LRVEL TH a={a:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0), "LRVEL Q a={a:o}");
    }
}

#[test]
fn itslgcl1_diff() {
    // ITSLGCL1 @b2 fixed — LXCH GOLOC+1 / LXCH BB / LXCH GOLOC+1 / EXTEND.
    // The BB store drives ebank/fbank and MOVES the window: landing word
    // 0o5451 pinned PRE-run only. A/Q untouched.
    let words = [0o22706u16, 0o22006, 0o22706, 0o6];
    let mut chk = win(0o2, 0o5445, &words);
    pinprint(&mut chk, 0o5451, "next section INDEX A (pinned PRE-run)");
    say("ITSLGCL1", &words);
    for (l, g, bb) in [
        (0o000011u16, 0o000020u16, 0o000004u16),
        (0o177777, 0o177777, 0o000000),
        (0o000000, 0o000015, 0o000707),
    ] {
        let mut c = win(0o2, 0o5445, &words);
        c.write(REG_L as usize, l);
        c.write(0o706, g);
        c.write(0o6, bb);
        let a_seed = c.read(REG_A);
        let q_seed = c.read(REG_Q);
        let m = itslgcl1(c.read(REG_L), c.read(0o706), c.read(0o6));
        run(&mut c, m.steps);
        println!(
            "ITSLGCL1 L={} G={} BB={} -> L'={} c706'={} BB'={} EB'={} FB'={} Z'={}",
            o(l as usize), o(g as usize), o(bb as usize), o(c.read(REG_L) as usize),
            o(c.read(0o706) as usize), o(c.read(0o6) as usize), o(c.read(0o3) as usize),
            o(c.read(0o4) as usize), o(c.read(REG_Z) as usize)
        );
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "ITSLGCL1 L l={l:o}");
        assert_eq!(o(c.read(0o706) as usize), o(m.st706 as usize), "ITSLGCL1 706 l={l:o}");
        assert_eq!(o(c.read(0o6) as usize), o(m.bb as usize), "ITSLGCL1 BB l={l:o}");
        assert_eq!(o(c.read(0o3) as usize), o(m.eb as usize), "ITSLGCL1 EB l={l:o}");
        assert_eq!(o(c.read(0o4) as usize), o(m.fb as usize), "ITSLGCL1 FB l={l:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "ITSLGCL1 Z l={l:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(a_seed as usize), "ITSLGCL1 A l={l:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(q_seed as usize), "ITSLGCL1 Q l={l:o}");
    }
}
