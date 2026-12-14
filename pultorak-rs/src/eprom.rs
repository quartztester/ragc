//! S-record loaders: verbatim ports of stock `CPM::readEPROM` (CPM images,
//! negative-logic bit flip) and `AGCmain.cpp loadEPROM/loadMemory` (AGC
//! fixed-memory H/L images).

use crate::machine::{Machine, NUMFBANK};

/// Port of CPM::readEPROM(). Returns the number of data bytes loaded.
/// Negative logic: EPROM words are bit-flipped on load (stock comment).
pub fn read_cpm_eprom(bytes: &[u8], eprom: &mut [i32]) -> Result<usize, String> {
    let mut loaded = 0usize;
    for line in split_lines(bytes) {
        if line.is_empty() {
            continue;
        }
        if line[0] != b'S' {
            return Err(format!("Error reading start of EPROM record"));
        }
        let total_byte_count = hex2(line, 2)?;
        let mut my_sum_check = (total_byte_count & 0xff) as i32;
        let address = hexn(line, 4, 3)?;
        my_sum_check = (my_sum_check + ((address & 0xff0000) >> 16)) % 256;
        my_sum_check = (my_sum_check + ((address & 0x00ff00) >> 8)) % 256;
        my_sum_check = (my_sum_check + (address & 0x0000ff)) % 256;
        let data_bytes = total_byte_count - 3 - 1;
        let mut i = (3 + 2) * 2; // index of first data-byte char
        let mut addr = address;
        for _ in 0..data_bytes {
            let data = hex2(line, i)?;
            my_sum_check = (my_sum_check + data) % 256;
            eprom[addr as usize] = (!data) & 0xff;
            addr += 1;
            loaded += 1;
            i += 2;
        }
        let sum_check = hex2(line, i)?;
        if sum_check != ((!my_sum_check) & 0xff) {
            return Err(format!("sumCheck failed at address {:x}", addr));
        }
    }
    Ok(loaded)
}

/// Port of AGCmain.cpp loadEPROM(): OR `data<<8` (high) or `data` (low)
/// into a 0x10000-word load buffer.
pub fn load_eprom(bytes: &[u8], load_buf: &mut [i32], high_bytes: bool) -> Result<(), String> {
    for line in split_lines(bytes) {
        if line.is_empty() {
            continue;
        }
        if line[0] != b'S' {
            return Err(format!("Error reading start of EPROM record"));
        }
        let total_byte_count = hex2(line, 2)?;
        let mut my_sum_check = (total_byte_count & 0xff) as i32;
        let address = hexn(line, 4, 3)?;
        my_sum_check = (my_sum_check + ((address & 0xff0000) >> 16)) % 256;
        my_sum_check = (my_sum_check + ((address & 0x00ff00) >> 8)) % 256;
        my_sum_check = (my_sum_check + (address & 0x0000ff)) % 256;
        let data_bytes = total_byte_count - 3 - 1;
        let mut i = (3 + 2) * 2;
        let mut addr = address;
        for _ in 0..data_bytes {
            let data = hex2(line, i)?;
            my_sum_check = (my_sum_check + data) % 256;
            if high_bytes {
                load_buf[addr as usize] |= (data << 8) & 0xff00;
            } else {
                load_buf[addr as usize] |= data & 0xff;
            }
            addr += 1;
            i += 2;
        }
        let sum_check = hex2(line, i)?;
        if sum_check != ((!my_sum_check) & 0xff) {
            return Err(format!("sumCheck failed at address {:x}", addr));
        }
    }
    Ok(())
}

/// Port of AGCmain.cpp loadMemory(): move the H|L load buffer into fixed
/// memory, skipping erasable addresses 0..1023.
pub fn load_agc_memory(m: &mut Machine, h: &[u8], l: &[u8]) -> Result<(), String> {
    let mut load_buf = vec![0i32; 0xffff + 1];
    load_eprom(h, &mut load_buf, true)?;
    load_eprom(l, &mut load_buf, false)?;
    for address in 1024..1024 * (NUMFBANK + 1) {
        m.write_memory(address as u32, load_buf[address] as u32);
    }
    Ok(())
}

/// Load the seven CPM EPROM images into the machine.
pub fn load_cpm_eproms(m: &mut Machine, images: [&[u8]; 7]) -> Result<(), String> {
    for (chip, img) in images.into_iter().enumerate() {
        read_cpm_eprom(img, &mut m.eprom[chip])?;
    }
    Ok(())
}

fn split_lines(bytes: &[u8]) -> Vec<&[u8]> {
    // fgets-based stock loop: keep the record bytes, strip \r\n
    bytes.split(|c| *c == b'\n').map(|l| {
        let mut e = l.len();
        while e > 0 && (l[e - 1] == b'\r' || l[e - 1] == b'\n') {
            e -= 1;
        }
        &l[..e]
    }).collect()
}

fn hexval(c: u8) -> Result<i32, String> {
    match c {
        b'0'..=b'9' => Ok((c - b'0') as i32),
        b'a'..=b'f' => Ok((c - b'a' + 10) as i32),
        b'A'..=b'F' => Ok((c - b'A' + 10) as i32),
        // strtol() on non-hex: stock reads garbage deterministically for
        // NUL/CRLF only at record tail; malformed inputs are hard errors.
        _ => Err(format!("bad hex char {}", c)),
    }
}

fn hex2(line: &[u8], i: usize) -> Result<i32, String> {
    if i + 2 > line.len() {
        return Err("truncated record".to_string());
    }
    Ok(hexval(line[i])? * 16 + hexval(line[i + 1])?)
}

fn hexn(line: &[u8], i: usize, nbytes: usize) -> Result<i32, String> {
    let mut v = 0i32;
    for k in 0..(nbytes * 2) {
        v = v * 16 + hexval(line[i + k])?;
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn srec_bitflip_and_sumcheck() {
        // S2 14(count) 000000(addr) FFFF...(16 data bytes) checksum
        // checksum = ~(0x14 + 0 + data-sum) & 0xff
        let rec = b"S214000000FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF";
        let acc: i32 = 0x14 + (0xFFFFFFFFu64 as i32 & 0) /*data below*/ + {
            let mut s = 0;
            for k in 0..16 {
                s += 0xff;
                let _ = k;
            }
            s
        };
        let chk = (!acc) & 0xff;
        let line = format!("{}{:02X}\r\n", std::str::from_utf8(rec).unwrap(), chk);
        let mut e = vec![0i32; 256];
        assert!(read_cpm_eprom(line.as_bytes(), &mut e).is_ok());
        assert_eq!(e[0], 0x00); // ~FF & 0xff
        assert_eq!(e[15], 0x00);
        // corrupt the checksum
        let bad = line.replace(&format!("{:02X}", chk), "00");
        let mut e2 = vec![0i32; 256];
        assert!(read_cpm_eprom(bad.as_bytes(), &mut e2).is_err());
    }
}
