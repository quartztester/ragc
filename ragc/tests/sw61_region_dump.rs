//! THROWAWAY (#[ignore]): decode fixed 04670-04703 + bank-5 02530-02557
//! (issue #61 first-divergence region, stock-vs-ragc stream diff line ~400).
#[test]
#[ignore = "throwaway region decode (issue #61)"]
fn sw61_region_dump() {
    let dump = |label: &str, phys: usize, lo: usize, hi: usize| {
        println!("== {label} (phys bank {phys}) ==");
        for o in lo..=hi {
            let w = (u16::from_be(ragc_ropes::COMANCHE055_ROPE[phys][o]) >> 1) & 0x7fff;
            let s = ragc_core::disasm::disasm(0, w)
                .map(|i| format!("{:?} {:05o}", i.mnem, i.get_data_bits()))
                .unwrap_or_else(|_| format!("word {w:06o}"));
            println!("  {o:05o} {w:06o} {s}");
        }
    };
    dump("fixed 04670-04703", 0, 0o670, 0o703);
    dump("bank5 02530-02557", 5, 0o530, 0o557);
    dump("bank7 07654-07776 (cand16)", 7, 0o1654, 0o1776);
    dump("bank7 07654-07776 (cand36)", 7, 0o3654, 0o3776);
    dump("bank0 00000-00020", 0, 0o2000, 0o2020);
    dump("bank0 00170-00200", 0, 0o2170, 0o2200);
    dump("fixed 04000-04030", 0, 0o0, 0o30);
    // c055: retire 453267 divergence region (PC 06216-06230).
    for phys in 6..10 {
        dump("cand bank7 06214-06230", phys, 0o214, 0o230);
    }
    dump("bank0 cells 0000-0003", 0, 0o2000, 0o2003);
    dump("era-bank0 candidates", 12, 0, 3);
}
