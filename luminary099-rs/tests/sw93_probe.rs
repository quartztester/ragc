//! sw-93 probe: ALGORTHM prefix @fb0o21:0o3142..0o3176 + HUGEQUOT island
//! 0o3177..0o3201, land pin 0o3202 (HAVEQUOT, already ported). Delete before
//! commit.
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

#[test]
fn alg_legs() {
    for (tag, a0, kc, ac, bit5, bit14) in [
        // (inputs below chosen so BZMF both ways + neg MP legs)
        ("straight-pos", 0o000012u16, 0o000020u16, 0o000005u16, 0o000000u16, 0o000000u16),
        ("straight-neg", 0o000012,     0o000020,     0o000176,     0o000000,     0o000000),
        ("huge",         0o000002,     0o000001,     0o000001,     0o000000,     0o000000),
        ("kc-neg",       0o040012,     0o040020,     0o000005,     0o000000,     0o000000),
    ] {
        let mut c = cpu();
        c.write(0o4, 0o21 << 10);
        c.write(REG_A, a0);
        c.write(0o1740, kc);
        c.write(0o1743, ac);
        c.write(0o1736, 0o000111);
        c.write(0o1737, 0o000222);
        c.write(0o1745, 0o000333);
        c.write(0o1746, 0o000444);
        let p5 = c.read(0o4747);
        let p14 = c.read(0o4736);
        let pmax = c.read(0o4733);
        println!("=== ALG {tag}: BIT5(4747)={:06o} k4736={:06o} POSMAX(4733)={:06o}", p5, p14, pmax);
        c.update_pc(0o3142);
        let mut n = 0usize;
        loop {
            n += 1;
            let z = c.read(REG_Z);
            let w = c.read(z as usize);
            c.step();
            let (a, l, q, z2) = (c.read(REG_A), c.read(REG_L), c.read(REG_Q), c.read(REG_Z));
            let cells: Vec<String> = [0o1736usize, 0o1737, 0o1740, 0o1743, 0o1745, 0o1746]
                .iter().map(|k| format!("{:04o}={:06o}", k, c.read(*k))).collect();
            println!("  s{n:02} {z:04o} {w:06o} -> A={a:06o} L={l:06o} Q={q:06o} Z={z2:04o} | {}", cells.join(" "));
            if c.read(REG_Z) == 0o3202 || n > 40 { break; }
        }
        println!("  end n={n} Z={:04o}", c.read(REG_Z));
    }
}
