//! THROWAWAY (#[ignore]): dump Comanche055 ROM at absolute addresses
//! FB | (Z & 0o777) — ragc's address space is FB bank (<<10) plus the
//! 1K-granular Z offset; mem.read takes the absolute address. Evidence for
//! issue #61: what code lives where the headless PROG 01 run spins.
//! Run: cargo test --release -p ragc --test hl_window -- --ignored --nocapture
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;

struct Null;
impl AgcIoPeriph for Null {
    fn read(&self, _c: usize) -> u16 {
        0
    }
    fn write(&mut self, _c: usize, _v: u16) {}
    fn is_interrupt(&mut self) -> u16 {
        0
    }
}

#[test]
#[ignore = "throwaway: dump absolute-address ROM words (issue #61)"]
fn dump_window() {
    let mut a = Null;
    let mut b = Null;
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(ragc_ropes::COMANCHE055_ROPE, &mut a, &mut b, tx);
    let mut cpu = AgcCpu::new(mm);
    // Ragc map: Z 4000-5777 = logical fixed bank 2 (off Z-4000);
    // Z 6000-7777 = logical fixed bank 3 (off Z-6000); Z 2000-3777 = FB bank.
    // GOJAM @ Z 4000.
    let d = |cpu: &mut AgcCpu, tag: &str, lo: usize, hi: usize| {
        println!("== {tag} Z {lo:05o}-{hi:05o} ==");
        for z in lo..hi {
            let w = cpu.read(z);
            let di = ragc_core::disasm::disasm(z as u16, w);
            let s = di
                .map(|i| format!("{:?} {:05o}", i.mnem, i.get_data_bits()))
                .unwrap_or_else(|_| "??".into());
            println!("  {z:05o} {w:06o} {s}");
        }
    };
    for z in 0o4000..0o4004usize {
        println!("ABS {z:06o} = {:06o}", cpu.read(z));
    }
    d(&mut cpu, "fixed b2", 0o5600, 0o5640);
    d(&mut cpu, "fixed b3", 0o6000, 0o6060);
    d(&mut cpu, "fixed b2", 0o5320, 0o5360);
    d(&mut cpu, "fixed b2", 0o5200, 0o5230);
    d(&mut cpu, "fixed b3", 0o6240, 0o6260);
    d(&mut cpu, "fixed b2", 0o4600, 0o4640);
}
