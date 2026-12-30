//! THROWAWAY: nonzero word count + first words per 1K block of COMANCHE055_ROPE.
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
#[ignore = "throwaway: block census (issue #61)"]
fn block_census() {
    let rope = ragc_ropes::COMANCHE055_ROPE;
    println!("blocks: {}", rope.len());
    for b in 0..rope.len() {
        let nz = rope[b].iter().filter(|w| **w != 0).count();
        let w0 = rope[b][0];
        println!("block {:02} ({:02}o): nonzero {:5}  word0 raw {:06o}", b, b, nz, w0);
    }
    // Also via the engine read path (endian/shift handled) at abs 04000.
    let mut a = Null;
    let mut b2 = Null;
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(rope, &mut a, &mut b2, tx);
    let mut cpu = AgcCpu::new(mm);
    println!("ABS 04000 word = {:06o}", cpu.read(0o4000));
    println!("raw rope[?][0] candidates: p2 {:06o} p3 {:06o} p4 {:06o}", rope[2][0], rope[3][0], rope[4][0]);
}
