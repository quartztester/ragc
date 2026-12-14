//! Self-checks for the new logic that goldens alone don't pin:
//! inflate/deflate codec edges, IBM float values, container round-trip.

use yashuttle_halmat_loader::*;
use yashuttle_halmat_loader::zlib::*;
use yashuttle_halmat_loader::literal::ibm_hex_float_to_double;

#[test]
fn ibm_float_known_values() {
    // 1.0 = characteristic 0x41 (16^0 after normalization), fraction 1/16
    assert_eq!(ibm_hex_float_to_double(0x4110_0000, 0), 1.0);
    assert_eq!(ibm_hex_float_to_double(0xC110_0000, 0), -1.0);
    // 0.5 = 0x41080000 (1/32 fraction * 16^1)
    assert_eq!(ibm_hex_float_to_double(0x4108_0000, 0), 0.5);
    // fraction all-zero with any characteristic is signed zero
    assert_eq!(ibm_hex_float_to_double(0x4000_0000, 0), 0.0);
    assert!(ibm_hex_float_to_double(0x8000_0000, 0).is_sign_negative());
}

#[test]
fn zlib_roundtrip_stored() {
    let data: Vec<u8> = (0..200_000u32).map(|i| (i * 7 % 251) as u8).collect();
    let z = zlib_compress_stored(&data);
    assert_eq!(&z[..2], &[0x78, 0x01]);
    let out = zlib_decompress_exact(&z, data.len() as u64).unwrap();
    assert_eq!(out, data);
    // multi-block stored: 200000 spans >65535-byte blocks (3 blocks)
    // and system zlib (via python at golden time) reads the same stream;
    // adler corruption must be caught:
    let mut bad = z.clone();
    bad[30] ^= 0xFF;
    assert!(zlib_decompress_exact(&bad, data.len() as u64).is_err());
    // corrupt the first stored block's NLEN -> reader must reject
    let mut bad2 = z.clone();
    bad2[5] ^= 0x01;
    assert!(zlib_decompress_exact(&bad2, data.len() as u64).is_err());
}

#[test]
fn gzip_decompress_small_vector() {
    // python: gzip.compress(b"hello world " * 500)
    // produced at golden time; keep an inline copy of the first bytes
    // impossible (stream too long) — build via our own gzip writer? We
    // have none: decode a tiny fixed-huffman gzip crafted by hand here.
    // header: 1f 8b 08 00 x4(0) 00 03, then fixed block "hi\n" codes:
    // reuse zlib_compress_stored + gzip framing instead:
    let payload = b"hello hello hello";
    let deflated = zlib_compress_stored(payload); // 78 01 ... adler
    let mut gz = vec![0x1f, 0x8b, 0x08, 0x00, 0, 0, 0, 0, 0x03, 0x02];
    gz.extend_from_slice(&deflated[2..deflated.len() - 4]); // raw deflate only
    let out = gzip_decompress(&gz).unwrap();
    assert_eq!(out, payload);
    // non-gzip input rejected
    assert!(gzip_decompress(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]).is_none());
}

#[test]
fn container_roundtrip_rust_to_rust() {
    let dir = std::env::temp_dir().join(format!("yhl_rt_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("rt.yhla");
    let halmat = vec![0u8; 7200]; // all-NOP record decodes fine
    let lits = HalmatLiteralTable::default();
    fn mk<'a>(halmat: &'a [u8], lits: &'a HalmatLiteralTable) -> container::ContainerUnit<'a> {
        container::ContainerUnit {
            label: "unit-zero",
            halmat_bytes: halmat,
            have_lit: true,
            litfile_bytes: &[],
            literals: Some(lits),
            have_sym: false,
            symtab_bytes: &[],
        }
    }
    let unit = mk(
        &halmat, &lits);
    container::halmat_container_write(path.to_str().unwrap(), std::slice::from_ref(&unit), 0).unwrap();
    assert!(container::halmat_container_sniff(path.to_str().unwrap()));
    let c = container::halmat_container_read(path.to_str().unwrap()).unwrap();
    assert_eq!(c.units.len(), 1);
    assert_eq!(c.primary_idx, 0);
    assert_eq!(c.units[0].label, "unit-zero");
    assert_eq!(c.units[0].halmat_bytes, halmat);
    assert_eq!(c.units[0].litfile_bytes.len(), 0);
    assert!(!c.units[0].have_sym);
    // primary_idx out of range rejected
    assert!(container::halmat_container_write(path.to_str().unwrap(), std::slice::from_ref(&unit), 5).is_err());

    // string blob must carry ONLY LIT_STRING cells: (u32 len; bytes) each
    let mut lits2 = HalmatLiteralTable::default();
    lits2.entries = vec![
        HalmatLiteral { kind: LitType::Str, string: b"ab".to_vec(), ..Default::default() },
        HalmatLiteral { kind: LitType::Fixed, msw: 0x4110_0000, ..Default::default() },
    ];
    let unit2 = container::ContainerUnit {
        label: "blob-kind",
        halmat_bytes: &halmat,
        have_lit: true,
        litfile_bytes: &[],
        literals: Some(&lits2),
        have_sym: false,
        symtab_bytes: &[],
    };
    container::halmat_container_write(path.to_str().unwrap(), std::slice::from_ref(&unit2), 0).unwrap();
    let c2 = container::halmat_container_read(path.to_str().unwrap()).unwrap();
    assert_eq!(c2.units[0].string_blob, vec![0, 0, 0, 2, b'a', b'b']);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn opcode_table_is_sorted_and_complete() {
    // the binary search + probe rely on the stock table's sortedness
    assert!(OPCODE_TABLE.windows(2).all(|w| w[0].opcode < w[1].opcode));
    assert_eq!(OPCODE_TABLE.len(), 179);
    assert_eq!(OPCODE_TABLE[0].mnemonic, "NOP");
    assert_eq!(OPCODE_TABLE[178].mnemonic, "EINT");
    assert!(opcode_lookup(0x006).is_none());
    assert_eq!(opcode_lookup(0x04A).unwrap().gloss, "Built-in function call (e.g. PRIO, SINCOS)");
}

#[test]
fn qual_names_match_stock_table() {
    assert_eq!(halmat_qual_name(0), "  0");
    assert_eq!(halmat_qual_name(3), "VAC");
    assert_eq!(halmat_qual_name(10), "OFF");
    assert_eq!(halmat_qual_name(11), "???");
}
