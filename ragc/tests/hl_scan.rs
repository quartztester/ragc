//! THROWAWAY: FB-window disambiguation dump (issue #61).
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
#[ignore = "throwaway"]
fn dump() {
    let mut a = Null;
    let mut b = Null;
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(ragc_ropes::COMANCHE055_ROPE, &mut a, &mut b, tx);
    let mut cpu = AgcCpu::new(mm);
    for fb in [0o14000usize, 0o16000, 0o166000, 0o66000] {
        // Write FB through the era window the same way a program XCH would.
        cpu.write(ragc_core::consts::cpu::REG_FB as usize, fb as u16);
        println!("== FB {fb:06o} (readback {:06o}) ==", cpu.read(ragc_core::consts::cpu::REG_FB as usize));
        for z in (0o2640..0o2651).chain(0o3370..0o3402).chain(0o3440..0o3471) {
            let w = cpu.read(z);
            let s = ragc_core::disasm::disasm(z as u16, w)
                .map(|i| format!("{:?} {:05o}", i.mnem, i.get_data_bits()))
                .unwrap_or_else(|_| "??".into());
            println!("  {z:05o} {w:06o} {s}");
        }
    }
}
