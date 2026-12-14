//! Byte-golden replay: every test reads its fixture INPUTS from
//! tests/fixtures/*.in (dumped by `oracle/probe emit`), replays them
//! through the Rust port, and asserts the produced trace equals the
//! committed stock-C output in tests/golden/*.golden byte-for-byte.
//! Regenerate: sh oracle/build.sh && (cd oracle && env -i ./probe emit
//! ../tests/fixtures && for s in mcm prot load bus busprot busload reg
//! psw pb edge; do env -i ./probe trace $s > ../tests/golden/$s.golden;
//! done) — `env -i` matters, stock reads YAGPC_* env switches.

use yashuttle_bus::mcm::Mcm;
use yashuttle_bus::membus::MemoryBus;
use yashuttle_bus::pb::*;
use yashuttle_bus::regmem::{Psw, Register, RegisterFile};

fn fx(name: &str) -> Vec<String> {
    let p = format!("{}/tests/fixtures/{}.in", env!("CARGO_MANIFEST_DIR"), name);
    std::fs::read_to_string(&p)
        .unwrap()
        .lines()
        .map(|s| s.to_string())
        .collect()
}

fn check(name: &str, actual: &str) {
    let p = format!("{}/tests/golden/{}.golden", env!("CARGO_MANIFEST_DIR"), name);
    let expected = std::fs::read_to_string(&p).unwrap();
    if actual != expected {
        let a: Vec<&str> = actual.lines().collect();
        let e: Vec<&str> = expected.lines().collect();
        for i in 0..a.len().max(e.len()) {
            if a.get(i) != e.get(i) {
                panic!(
                    "{name}: first diff at line {}:\n rust: {:?}\nstock: {:?}",
                    i + 1,
                    a.get(i),
                    e.get(i)
                );
            }
        }
        panic!("{name}: line counts differ");
    }
}

fn b(v: bool) -> u32 {
    v as u32
}

/// mcm / bus op sections share the line format (isSet32 addr v okexp afterexp).
fn replay_setsec(name: &str, on_bus: bool) {
    let mut out = String::new();
    let (mut m, mut bus);
    if on_bus {
        bus = Some(MemoryBus::new(Mcm::new(0x40000)));
        m = None;
    } else {
        m = Some(Mcm::new(4096));
        bus = None;
    }
    let mut pass = 0;
    let mut n = 0;
    for line in fx(name) {
        let t: Vec<&str> = line.split(' ').collect();
        let (is32, addr, v, ok_exp, after_exp): (u32, u32, u32, u32, u32) =
            (t[0].parse().unwrap(), t[1].parse().unwrap(), t[2].parse().unwrap(),
             t[3].parse().unwrap(), t[4].parse().unwrap());
        let (ok, after) = if on_bus {
            let bu = bus.as_mut().unwrap();
            let ok = if is32 == 1 { bu.set32(addr, v, true) } else { bu.set16(addr, v, true) };
            let after = if is32 == 1 { bu.get32(addr) } else { bu.get16(addr) };
            (ok, after)
        } else {
            let mm = m.as_mut().unwrap();
            let ok = if is32 == 1 { mm.set32(addr, v, true) } else { mm.set16(addr, v, true) };
            let after = if is32 == 1 { mm.get32(addr) } else { mm.get16(addr) };
            (ok, after)
        };
        out.push_str(&format!("{} {} {} {} {}\n", if is32 == 1 { "set32" } else { "set16" }, addr, v, b(ok), after));
        n += 1;
        pass += ((ok as u32 == ok_exp) && (after == after_exp)) as u32;
    }
    out.push_str(&format!("EXP {}/{}\n", pass, n));
    check(name, &out);
}

#[test]
fn golden_mcm() {
    replay_setsec("mcm", false);
}

#[test]
fn golden_bus() {
    replay_setsec("bus", true);
}

#[test]
fn golden_prot() {
    let mut m = Mcm::new(4096);
    let mut out = String::new();
    let mut pass = 0;
    let mut n = 0;
    for line in fx("prot") {
        let t: Vec<&str> = line.split(' ').collect();
        match t[0] {
            "w" => {
                let (addr, ok_exp, after_exp, prot_exp) =
                    (t[1].parse::<u32>().unwrap(), t[2].parse::<u32>().unwrap(),
                     t[3].parse::<u32>().unwrap(), t[4].parse::<u32>().unwrap());
                m.set_store_protect(addr, true);
                let ok = m.set16(addr, 0xbeef, true);
                let after = m.get16(addr);
                let prot = m.get_store_protect(addr);
                out.push_str(&format!("w {} {} {} {}\n", addr, b(ok), after, b(prot)));
                n += 1;
                pass += ((b(ok) == ok_exp) && (after == after_exp) && (b(prot) == prot_exp)) as u32;
            }
            "u" => {
                let (ok_exp, after_exp) = (t[1].parse::<u32>().unwrap(), t[2].parse::<u32>().unwrap());
                m.set_store_protect(0, false);
                // stock passes fx->addr, which is 0 in every unprotect fixture
                let ok = m.set16(0, 0xcafe, true);
                let after = m.get16(0);
                out.push_str(&format!("u {} {}\n", b(ok), after));
                n += 1;
                pass += ((b(ok) == ok_exp) && (after == after_exp)) as u32;
            }
            _ => {
                let (addr32, ok_exp, after_exp) =
                    (t[1].parse::<u32>().unwrap(), t[2].parse::<u32>().unwrap(),
                     t[3].parse::<u32>().unwrap());
                m.set_store_protect(addr32 + 1, true);
                let ok = m.set32(addr32, 0x11223344, true);
                let after = m.get32(addr32);
                out.push_str(&format!("b {} {} {}\n", addr32, b(ok), after));
                n += 1;
                pass += ((b(ok) == ok_exp) && (after == after_exp)) as u32;
                m.set_store_protect(addr32 + 1, false);
            }
        }
    }
    out.push_str(&format!("EXP {}/{}\n", pass, n));
    check("prot", &out);
}

/// load / busload share the two-line byte/result format.
fn replay_load(name: &str, on_bus: bool) {
    let lines = fx(name);
    let bt: Vec<&str> = lines[0].split(' ').collect();
    let rt: Vec<&str> = lines[1].split(' ').collect();
    let base: u32 = bt[1].parse().unwrap();
    let n: usize = bt[2].parse().unwrap();
    let bytes: Vec<u8> = bt[3..3 + n].iter().map(|s| s.parse().unwrap()).collect();
    let addr0: u32 = rt[1].parse().unwrap();
    let cnt: usize = rt[2].parse().unwrap();
    let exps: Vec<u32> = rt[3..3 + cnt].iter().map(|s| s.parse().unwrap()).collect();

    let mut out = String::new();
    let mut pass = 0;
    let mut bus = MemoryBus::new(Mcm::new(if on_bus { 0x40000 } else { 4096 }));
    let mut m = Mcm::new(4096);
    if on_bus {
        bus.load16(base, &bytes);
    } else {
        m.load16(base, &bytes);
    }
    for i in 0..cnt {
        let addr = addr0 + i as u32;
        let got = if on_bus { bus.get16(addr) } else { m.get16(addr) };
        out.push_str(&format!("L {} {}\n", addr, got));
        pass += (got == exps[i]) as u32;
    }
    out.push_str(&format!("EXP {}/{}\n", pass, cnt));
    check(name, &out);
}

#[test]
fn golden_load() {
    replay_load("load", false);
}

#[test]
fn golden_busload() {
    replay_load("busload", true);
}

#[test]
fn golden_busprot() {
    let mut bus = MemoryBus::new(Mcm::new(0x40000));
    let mut out = String::new();
    let mut pass = 0;
    let mut n = 0;
    for line in fx("busprot") {
        let t: Vec<&str> = line.split(' ').collect();
        let (addr, ok_exp, prot_exp, after_exp) =
            (t[0].parse::<u32>().unwrap(), t[1].parse::<u32>().unwrap(),
             t[2].parse::<u32>().unwrap(), t[3].parse::<u32>().unwrap());
        bus.set_store_protect(addr, true);
        let ok = bus.set16(addr, 0x4321, true);
        let prot = bus.get_store_protect(addr);
        let after = bus.get16(addr);
        out.push_str(&format!("bp {} {} {} {}\n", addr, b(ok), b(prot), after));
        n += 1;
        pass += ((b(ok) == ok_exp) && (b(prot) == prot_exp) && (after == after_exp)) as u32;
        bus.set_store_protect(addr, false);
    }
    out.push_str(&format!("EXP {}/{}\n", pass, n));
    check("busprot", &out);
}

#[test]
fn golden_reg() {
    let mut out = String::new();
    let mut pass = 0;
    let mut n = 0;
    let mut rf = RegisterFile::new(8);
    for line in fx("reg") {
        let t: Vec<&str> = line.split(' ').collect();
        match t[0] {
            "R" => {
                let op = t[1];
                let (v, g32_exp, g16_exp) =
                    (t[2].parse::<u32>().unwrap(), t[3].parse::<u32>().unwrap(),
                     t[4].parse::<u32>().unwrap());
                let mut r = Register::new();
                if op == "set32" {
                    r.set32(v);
                } else {
                    r.set16(v);
                }
                let (g32, g16) = (r.get32(), r.get16());
                out.push_str(&format!("R {} {} {} {}\n", op, v, g32, g16));
                n += 1;
                pass += ((g32 == g32_exp) && (g16 == g16_exp)) as u32;
            }
            "B" => {
                let (v, bpos) = (t[1].parse::<u32>().unwrap(), t[2].parse::<i32>().unwrap() as u32);
                let (hg, get_exp, hs1, s1_exp, hs0, s0_exp) = (
                    t[3].parse::<u32>().unwrap(), t[4].parse::<u32>().unwrap(),
                    t[5].parse::<u32>().unwrap(), t[6].parse::<u32>().unwrap(),
                    t[7].parse::<u32>().unwrap(), t[8].parse::<u32>().unwrap(),
                );
                if hg == 1 {
                    let mut r = Register::new();
                    r.set32(v);
                    let got = r.getbit32(bpos);
                    out.push_str(&format!("B {} {} g {}\n", v, bpos, got));
                    n += 1;
                    pass += (got == get_exp) as u32;
                }
                if hs1 == 1 {
                    let mut r = Register::new();
                    r.set32(v);
                    r.setbit32(bpos, 1);
                    let got = r.get32();
                    out.push_str(&format!("B {} {} s1 {}\n", v, bpos, got));
                    n += 1;
                    pass += (got == s1_exp) as u32;
                }
                if hs0 == 1 {
                    let mut r = Register::new();
                    r.set32(v);
                    r.setbit32(bpos, 0);
                    let got = r.get32();
                    out.push_str(&format!("B {} {} s0 {}\n", v, bpos, got));
                    n += 1;
                    pass += (got == s0_exp) as u32;
                }
            }
            _ => {
                let (base, val, dse_exp) =
                    (t[1].parse::<i32>().unwrap(), t[2].parse::<u32>().unwrap(),
                     t[3].parse::<u32>().unwrap());
                rf.set_dse(base, val);
                let got = rf.get_dse(base);
                out.push_str(&format!("D {} {} {}\n", base, val, got));
                n += 1;
                pass += (got == dse_exp) as u32;
            }
        }
    }
    out.push_str(&format!("EXP {}/{}\n", pass, n));
    check("reg", &out);
}

fn psw_get(p: &Psw, idx: usize) -> u32 {
    match idx {
        0 => p.get_nia(),
        1 => p.cc(),
        2 => p.carry(),
        3 => p.overflow(),
        4 => p.fixed_pt_overflow(),
        5 => p.exponent_underflow(),
        6 => p.significance_mask(),
        7 => p.bsr(),
        8 => p.dsr(),
        9 => p.int_mask(),
        10 => p.reg_set(),
        11 => p.mach_check_mask(),
        12 => p.wait_state() as u32,
        13 => p.problem_state() as u32,
        _ => p.int_code(),
    }
}

fn psw_set(p: &mut Psw, name: &str, val: u32) {
    match name {
        "setNIA" => p.set_nia(val),
        "setCC" => p.set_cc(val),
        "setCarry" => p.set_carry(val),
        "setOverflow" => p.set_overflow(val),
        "setFixedPtOverflow" => p.set_fixed_pt_overflow(val),
        "setExponentUnderflow" => p.set_exponent_underflow(val),
        "setSignificanceMask" => p.set_significance_mask(val),
        "setBSR" => p.set_bsr(val),
        "setDSR" => p.set_dsr(val),
        "setEAHigh" => p.set_ea_high(val),
        "setIntMask" => p.set_int_mask(val),
        "setRegSet" => p.set_reg_set(val),
        "setMachCheckMask" => p.set_mach_check_mask(val),
        "setWaitState" => p.set_wait_state(val as i32),
        "setProblemState" => p.set_problem_state(val as i32),
        _ => p.set_int_code(val),
    }
}

#[test]
fn golden_psw() {
    let mut out = String::new();
    let mut pass = 0;
    let mut n = 0;
    for line in fx("psw") {
        let t: Vec<&str> = line.split(' ').collect();
        if t[0] == "P" {
            let (p1, p2) = (t[1].parse::<u32>().unwrap(), t[2].parse::<u32>().unwrap());
            let mut p = Psw::new();
            p.load(p1, p2);
            out.push_str(&format!("P {} {}", p1, p2));
            let mut okall = true;
            for g in 0..15 {
                let got = psw_get(&p, g);
                out.push_str(&format!(" {}", got));
                okall &= got == t[3 + g].parse::<u32>().unwrap();
            }
            out.push_str(&format!(" {} {}\n", p.ic16(), p.ea_high()));
            n += 1;
            pass += okall as u32;
        } else {
            let (p1, p2, setter, val) =
                (t[1].parse::<u32>().unwrap(), t[2].parse::<u32>().unwrap(),
                 t[3], t[4].parse::<u32>().unwrap());
            let mut p = Psw::new();
            p.load(p1, p2);
            psw_set(&mut p, setter, val);
            let (g1, g2) = (p.psw1.get32(), p.psw2.get32());
            out.push_str(&format!("S {} {} {} {} {} {}\n", p1, p2, setter, val, g1, g2));
            n += 1;
            pass += ((g1 == t[5].parse::<u32>().unwrap())
                     && (g2 == t[6].parse::<u32>().unwrap())) as u32;
        }
    }
    out.push_str(&format!("EXP {}/{}\n", pass, n));
    check("psw", &out);
}

/// One `D|...|` trace line for a descriptor (shared by pb + edge sections).
fn pb_line(s: &str) -> String {
    let desc = pb_make_desc(s);
    let mut out = format!(
        "D|{}|{}|{}|{}|{}|{}",
        s, desc.len, desc.ptype.name(), desc.mask, desc.masked_val, desc.orig_len
    );
    for c in 0..PB_FIELD_TABLE_SIZE {
        let f = &desc.field[c];
        if !f.present {
            continue;
        }
        out.push_str(&format!("|{}:{}:{}:{}", c as u8 as char, f.mask, f.shift, f.bitlen));
    }
    out
}

fn pb_field_count(s: &str) -> usize {
    let desc = pb_make_desc(s);
    desc.field.iter().filter(|f| f.present).count()
}

fn unhex(h: &str) -> String {
    (0..h.len() / 2)
        .map(|i| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap() as char)
        .collect()
}

#[test]
fn golden_pb() {
    let lines = fx("pb");
    let mut out = String::new();
    let mut pass = 0;
    let mut n = 0;
    for line in &lines {
        let t: Vec<&str> = line.split(' ').collect();
        let d = unhex(t[0]);
        out.push_str(&pb_line(&d));
        out.push('\n');
        // cross-check like the probe's print_pb
        let desc = pb_make_desc(&d);
        let mut ok = desc.len == t[1].parse::<i32>().unwrap()
            && desc.orig_len == desc.len
            && desc.ptype.name() == t[2]
            && desc.mask == t[3].parse::<u32>().unwrap()
            && desc.masked_val == t[4].parse::<u32>().unwrap();
        for spec in &t[5..] {
            let s: Vec<&str> = spec.split(':').collect();
            let c = s[0].as_bytes()[0] as usize;
            let f = &desc.field[c];
            ok &= f.present
                && f.mask == s[1].parse::<u32>().unwrap()
                && f.shift == s[2].parse::<i32>().unwrap()
                && f.bitlen == s[3].parse::<i32>().unwrap();
        }
        ok &= pb_field_count(&d) == t.len() - 5;
        n += 1;
        pass += ok as u32;
    }
    out.push_str(&format!("EXP {}/{}\n", pass, n));
    check("pb", &out);
}

#[test]
fn golden_edge() {
    let mut out = String::new();
    let mut m: Option<Mcm> = None;
    let mut bus: Option<MemoryBus> = None;
    let mut reg = Register::new();
    let mut rf = RegisterFile::new(0);
    let mut p = Psw::new();
    for line in fx("edge") {
        let t: Vec<&str> = line.split(' ').collect();
        let op = t[0];
        let u = |i: usize| -> u32 { t[i].parse().unwrap() };
        match op {
            "mcm" => {
                m = Some(Mcm::new(u(1)));
                bus = None;
            }
            "bus" => {
                bus = Some(MemoryBus::new(Mcm::new(u(1))));
                m = None;
            }
            "buse" => bus = None,
            "get16" | "get32" => {
                let a = u(1);
                let v = match (&bus, &m) {
                    (Some(bu), _) if op.as_bytes()[3] == b'1' => bu.get16(a),
                    (Some(_), _) => bus.as_ref().unwrap().get32(a),
                    (_, Some(mm)) if op.as_bytes()[3] == b'1' => mm.get16(a),
                    (_, Some(mm)) => mm.get32(a),
                    _ => unreachable!(),
                };
                out.push_str(&format!("{} {} -> {}\n", op, a, v));
            }
            "set16" | "set32" | "bset16" => {
                let (a, v, cp) = (u(1), u(2), u(3) == 1);
                let r = match op {
                    "bset16" => bus.as_mut().unwrap().set16(a, v, cp),
                    _ if bus.is_some() => {
                        if op.as_bytes()[3] == b'1' {
                            bus.as_mut().unwrap().set16(a, v, cp)
                        } else {
                            bus.as_mut().unwrap().set32(a, v, cp)
                        }
                    }
                    _ => {
                        if op.as_bytes()[3] == b'1' {
                            m.as_mut().unwrap().set16(a, v, cp)
                        } else {
                            m.as_mut().unwrap().set32(a, v, cp)
                        }
                    }
                };
                out.push_str(&format!("{} {} {} {} -> {}\n", op, a, v, b(cp), b(r)));
            }
            "pset" | "bprot" => {
                let (a, v) = (u(1), u(2) == 1);
                if op == "bprot" {
                    bus.as_mut().unwrap().set_store_protect(a, v);
                } else if let Some(bu) = bus.as_mut() {
                    bu.mcm.set_store_protect(a, v);
                } else {
                    m.as_mut().unwrap().set_store_protect(a, v);
                }
            }
            "pget" | "bget" => {
                let a = u(1);
                let pv = if op == "bget" {
                    bus.as_ref().unwrap().get_store_protect(a)
                } else if let Some(bu) = bus.as_ref() {
                    bu.mcm.get_store_protect(a)
                } else {
                    m.as_ref().unwrap().get_store_protect(a)
                };
                out.push_str(&format!("{} {} -> {}\n", op, a, b(pv)));
            }
            "load16" => {
                let base = u(1);
                let n: usize = t[2].parse().unwrap();
                let bytes: Vec<u8> = t[3..3 + n].iter().map(|s| s.parse().unwrap()).collect();
                if let Some(bu) = bus.as_mut() {
                    bu.load16(base, &bytes);
                } else {
                    m.as_mut().unwrap().load16(base, &bytes);
                }
                out.push_str(&format!("load16 {} {}\n", base, n));
            }
            "dump" => {
                let hw0 = u(1);
                let cnt: usize = t[2].parse().unwrap();
                out.push_str(&format!("dump {}", hw0));
                for i in 0..cnt {
                    let a = hw0 + i as u32;
                    let v = if let Some(bu) = bus.as_ref() {
                        let k = ((a & bu.addr_mask) as usize) * 2;
                        ((bu.mcm.data[k] as u32) << 8) | bu.mcm.data[k + 1] as u32
                    } else {
                        let mm = m.as_ref().unwrap();
                        let k = (a as usize) * 2;
                        ((mm.data[k] as u32) << 8) | mm.data[k + 1] as u32
                    };
                    out.push_str(&format!(" {}", v));
                }
                out.push('\n');
            }
            "rinit" => reg = Register::new(),
            "rset32" | "rset16" => {
                let v = u(1);
                if op.as_bytes()[4] == b'3' {
                    reg.set32(v);
                } else {
                    reg.set16(v);
                }
                out.push_str(&format!("{} {}\n", op, v));
            }
            "rget32" => out.push_str(&format!("rget32 -> {}\n", reg.get32())),
            "rget16" => out.push_str(&format!("rget16 -> {}\n", reg.get16())),
            "rgetbit32" | "rgetbit16" => {
                let bpos: u32 = t[1].parse().unwrap();
                let v = if op.as_bytes()[7] == b'3' {
                    reg.getbit32(bpos)
                } else {
                    reg.getbit16(bpos)
                };
                out.push_str(&format!("{} {} -> {}\n", op, bpos, v));
            }
            "rsetbit32" | "rsetbit16" => {
                let (bpos, v) = (t[1].parse::<u32>().unwrap(), u(2));
                if op.as_bytes()[7] == b'3' {
                    reg.setbit32(bpos, v);
                } else {
                    reg.setbit16(bpos, v);
                }
                out.push_str(&format!("{} {} {}\n", op, bpos, v));
            }
            "rf" => {
                let num: usize = t[1].parse().unwrap();
                rf = RegisterFile::new(num);
                out.push_str(&format!("rf {}\n", num));
            }
            "rfset" => rf.set_r(t[1].parse().unwrap(), u(2)),
            "rfget" => {
                let x: usize = t[1].parse().unwrap();
                out.push_str(&format!("rfget {} -> {}\n", x, rf.r(x).get32()));
            }
            "rfdse" => rf.set_dse(t[1].parse().unwrap(), u(2)),
            "rfdseget" => {
                let base: i32 = t[1].parse().unwrap();
                out.push_str(&format!("rfdseget {} -> {}\n", base, rf.get_dse(base)));
            }
            "pswinit" => p = Psw::new(),
            "pload" => {
                let (p1, p2) = (u(1), u(2));
                p.load(p1, p2);
                out.push_str(&format!("pload {} {}\n", p1, p2));
            }
            "pnia" => {
                let v = u(1);
                p.set_nia(v);
                out.push_str(&format!("pnia {}\n", v));
            }
            "psetregset" => p.set_reg_set(1),
            "psetmachcheckmask" => p.set_mach_check_mask(1),
            "psetwaitstate" => p.set_wait_state(1),
            "psetproblemstate" => p.set_problem_state(1),
            "pseteahigh" => p.set_ea_high(15),
            "pgetwait" => out.push_str(&format!("pgetwait -> {}\n", p.wait_state())),
            "pic16" => out.push_str(&format!("pic16 -> {}\n", p.ic16())),
            "pgetall" => {
                out.push_str("pgetall");
                for g in 0..15 {
                    out.push_str(&format!(" {}", psw_get(&p, g)));
                }
                out.push_str(&format!(" {} {}\n", p.ic16(), p.ea_high()));
            }
            "pbdesc" => {
                let d = unhex(t[1]);
                out.push_str(&pb_line(&d));
                out.push('\n');
            }
            "pbget" => {
                let d = unhex(t[1]);
                let (data, c) = (u(2), t[3].parse::<i32>().unwrap() as usize);
                let pd = pb_make_desc(&d);
                out.push_str(&format!("pbget {} {} -> {}\n", data, c, pb_get_field(data, &pd.field[c])));
            }
            "pbfld" => {
                let d = unhex(t[1]);
                let (c, v) = (t[2].parse::<i32>().unwrap() as usize, u(3));
                let pd = pb_make_desc(&d);
                out.push_str(&format!("pbfld {} {} -> {}\n", c, v, pb_fld(&pd.field[c], v)));
            }
            "pbset" => {
                let d = unhex(t[1]);
                let (bl, c) = (t[2].parse::<i32>().unwrap(), t[3].parse::<i32>().unwrap() as usize);
                let (tv, v) = (u(4), u(5));
                let pd = pb_make_desc(&d);
                out.push_str(&format!(
                    "pbset {} {} {} {} -> {}\n",
                    bl, c, tv, v,
                    pb_set_fld(tv, bl, &pd.field[c], v)
                ));
            }
            other => panic!("unhandled edge op {other}"),
        }
    }
    check("edge", &out);
}
