// THROWAWAY: byte-level truth check of COMANCHE055_ROPE (issue #61).
#[test]
#[ignore = "throwaway"]
fn rope_bytes_probe() {
    let rom = ragc_ropes::COMANCHE055_ROPE;
    // raw u16 as stored (transmuted file bytes), then ragc rom.rs decode.
    for (bank, off) in [(1usize, 0o21usize), (1, 0o22), (1, 0o25), (27, 0o645), (27, 0o647)] {
        let w = rom[bank][off];
        println!("ROPE[{bank}][{off:04o}] raw u16 = {:04o}  from_be>>1 = {:06o}", w, (u16::from_be(w) >> 1) & 0o177777);
    }
}
