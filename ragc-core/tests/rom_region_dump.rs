// THROWAWAY: print disassembly of ROM regions (issue #61 diagnosis).
use ragc_core::disasm::disasm;

#[test]
#[ignore = "throwaway ROM region dump"]
fn rom_region_dump() {
    let rom = ragc_ropes::COMANCHE055_ROPE;
    let refmap = [2usize, 3, 0, 1, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19,
        20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35];
    let rd = |bank: usize, off: usize| (u16::from_be(rom[refmap[bank]][off]) >> 1) & 0o177777;
    println!("== all banks, Z = bank*0o2000 + off");
    for b in 0..36usize {
        for o in 0..1024usize {
            let w = rd(b, o);
            let z = b * 0o2000 + o;
            match disasm(0, w) {
                Ok(i) => println!("  {:06o} {:06o} {:?} K{:05o}", z, w, i.mnem, i.inst_data & 0o1777),
                Err(_) => println!("  {:06o} {:06o} EXT/DATA", z, w),
            }
        }
    }
}
