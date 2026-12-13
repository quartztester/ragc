//! `listing2binsource` — Rust port of `Tools/listing2binsource.c`.
//! Batch 101, ragc#47.
use ragc_tools::{add_agc, o_w, Sscan};
use std::fs::File;
use std::io::{Read, Write};
use std::process::exit;

const NUM_BANKS: i32 = 0o44;
const WORDS_PER_BANK: i32 = 0o2000;
const BANK_OFFSET: i32 = 0o2000;
const UNASSIGNED: i32 = 0o100000;
const CORRUPTED: i32 = 0o100001;
const OVERWRITTEN: i32 = 0o100002;

struct L {
    rope: Vec<i32>, // flat [36][1024], int16-valued semantics via truncation
    retval: i32,
}

impl L {
    fn at(&self, bank: i32, off: i32) -> i32 {
        // C 2-D indexing on rope[36][1024]; out-of-range is UB there. We
        // bound the flat index to avoid panics (inputs stay in range).
        let idx = bank * WORDS_PER_BANK + off;
        let idx = idx.clamp(0, NUM_BANKS * WORDS_PER_BANK - 1) as usize;
        self.rope[idx]
    }
    fn set(&mut self, bank: i32, off: i32, v: i32) {
        let idx = bank * WORDS_PER_BANK + off;
        if (0..NUM_BANKS * WORDS_PER_BANK).contains(&idx) {
            self.rope[idx as usize] = v;
        }
    }
    fn print_error(&mut self, page: i32, line: i32, msg: &str) -> i32 {
        eprintln!("Error (p{page}, line {line}): {msg}");
        1
    }
}

/// i16 round-trip (C int16_t storage).
fn i16(v: i32) -> i32 {
    (v as i16) as i32
}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    if argv.len() < 3 {
        eprintln!("Usage: listing2binsource [-v] infile outfile");
        exit(1);
    }
    let (mut i, mut verbose) = (1, false);
    if argv[1] == "--verbose" || argv[1] == "-v" {
        if argv.len() < 4 {
            eprintln!("Usage: listing2binsource [-v] infile outfile");
            exit(1);
        }
        verbose = true;
        i = 2;
    }
    if verbose {
        println!("Opening input file {}...", argv[i]);
    }
    let mut infile = match File::open(&argv[i]) {
        Ok(f) => f,
        Err(_) => {
            eprintln!("Error, could not open file \"{}\".", argv[i]);
            exit(1);
        }
    };
    i += 1;
    if verbose {
        println!("Opening output file {}...", argv[i]);
    }
    let mut outfile = match File::create(&argv[i]) {
        Ok(f) => f,
        Err(_) => {
            eprintln!("Error, could not open file \"{}\".", argv[i]);
            exit(1);
        }
    };

    let mut st = L {
        rope: vec![i16(UNASSIGNED); (NUM_BANKS * WORDS_PER_BANK) as usize],
        retval: 0,
    };
    if verbose {
        println!("Initializing rope image...");
    }
    if verbose {
        println!("Processing input file...");
    }

    let mut raw = Vec::new();
    infile.read_to_end(&mut raw).unwrap();
    let mut line_no = 0i32;
    let mut current_page = 0i32;
    let mut bank = -1i32;
    let mut offset = -1i32;
    let mut last_line_type: u8 = b'c';
    let mut use_parity = false;
    let mut no_banksums = false;

    for chunk in raw.split(|&b| b == b'\n') {
        // fgets loop equivalence: skip a phantom empty line after a final \n.
        line_no += 1;
        // normalize: drop spaces, stop at \n (gone) \r or '#'
        let mut out: Vec<u8> = Vec::with_capacity(chunk.len() + 1);
        for &c in chunk {
            if c == b'\r' || c == b'#' {
                break;
            }
            if c == b' ' {
                continue;
            }
            out.push(c);
        }
        if out.is_empty() {
            continue;
        }
        out.push(b',');
        while out.len() >= 2 && out[out.len() - 1] == b',' && out[out.len() - 2] == b',' {
            out.pop();
        }
        let input_length = out.len();
        // synonyms
        match out[0] {
            b':' => out[0] = b'c',
            b'.' => out[0] = b'p',
            b'&' | b'+' => out[0] = b'a',
            _ => {}
        }

        match out[0] {
            b'y' => use_parity = true,
            b'n' => no_banksums = true,
            b'p' => {
                let first_comma = out.iter().position(|&c| c == b',').unwrap();
                let ok_last = first_comma == input_length - 1;
                let mut parsed: Option<(i32, u8)> = None;
                if ok_last {
                    let mut sc = Sscan::new(&out);
                    if sc.literal(b"p") {
                        if let Some(num) = sc.dec() {
                            if let Some(cch) = sc.chr() {
                                if cch == b',' {
                                    parsed = Some((num, cch));
                                }
                            }
                        }
                    }
                }
                if let Some((num, _)) = parsed {
                    if num != current_page + 1 {
                        st.retval = st.print_error(
                            current_page,
                            line_no,
                            "Page number out of sequence.",
                        );
                    }
                    if !matches!(last_line_type, b'c' | b'p' | b'a' | b'y' | b'n') {
                        st.retval = st.print_error(
                            current_page,
                            line_no,
                            "Missing address-check line.",
                        );
                    }
                    current_page = num;
                } else {
                    st.retval =
                        st.print_error(current_page, line_no, "Ill-formed page line.");
                }
            }
            b'c' | b'a' => {
                let first_comma = out.iter().position(|&c| c == b',').unwrap();
                let mut s = first_comma;
                if first_comma + 1 < input_length {
                    match out[first_comma + 1..].iter().position(|&c| c == b',') {
                        Some(p2) => s = first_comma + 1 + p2,
                        None => s = usize::MAX, // C: strstr returns NULL
                    }
                }
                let mut done = false;
                if s == input_length - 1 {
                    let mut sc = Sscan::new(&out[1..]);
                    let v1 = sc.oct();
                    let mut pair: Option<(i32, i32)> = None;
                    if v1.is_some() && sc.literal(b",") {
                        if let Some(jv) = sc.oct() {
                            if sc.chr() == Some(b',') {
                                pair = Some((v1.unwrap(), jv));
                            }
                        }
                    }
                    if let Some((iv, jv)) = pair {
                        done = true;
                        st.process_a_or_c(
                            out[0], iv, jv, &mut bank, &mut offset, last_line_type,
                            current_page, line_no,
                        );
                    }
                }
                if !done && s == input_length - 1 {
                    let mut sc = Sscan::new(&out[1..]);
                    if let (Some(jv), Some(b',')) = (sc.oct(), sc.chr()) {
                        let (iv, jv) = if (0o4000..=0o5777).contains(&jv) {
                            (2, jv - BANK_OFFSET)
                        } else if (0o6000..=0o7777).contains(&jv) {
                            (3, jv - 2 * BANK_OFFSET)
                        } else {
                            (-1, jv)
                        };
                        st.process_a_or_c(
                            out[0], iv, jv, &mut bank, &mut offset, last_line_type,
                            current_page, line_no,
                        );
                        done = true;
                    }
                }
                if !done {
                    st.retval = st.print_error(
                        current_page,
                        line_no,
                        "Ill-formed address or check line.",
                    );
                }
            }
            _ => {
                // octal-code line
                if bank < 0
                    || bank >= NUM_BANKS
                    || offset < 0
                    || offset >= WORDS_PER_BANK
                {
                    st.retval = st.print_error(
                        current_page,
                        line_no,
                        "Missing address assignment.",
                    );
                    // C keeps parsing (stores become gated on retval==0).
                }
                let mut s = 0usize;
                while let Some(ss) = find_comma(&out, s) {
                    if ss >= input_length {
                        break;
                    }
                    let mut sc = Sscan::new(&out[s..]);
                    let (mut iv, c1) = match (sc.oct(), sc.chr()) {
                        (Some(v), Some(c)) if c == b',' || c == b' ' || c == b'\t' => (v, true),
                        _ => (CORRUPTED, false),
                    };
                    if !c1 {
                        st.retval = st.print_error(
                            current_page,
                            line_no,
                            "Illegal characters in octal field.",
                        );
                    }
                    if use_parity {
                        let parity = iv & 7;
                        if parity > 1 {
                            iv = CORRUPTED;
                            st.retval = st.print_error(
                                current_page,
                                line_no,
                                "Illegal parity digit (must be 0 or 1)",
                            );
                        }
                        iv >>= 3;
                        // C computes the parity check in 32-bit ints.
                        let mut word = iv | (parity << 15);
                        word ^= word >> 8;
                        word ^= word >> 4;
                        word ^= word >> 2;
                        word ^= word >> 1;
                        word &= 1;
                        if word != 1 {
                            iv = CORRUPTED;
                            st.retval =
                                st.print_error(current_page, line_no, "Parity error");
                        }
                    }
                    if st.retval == 0 && (iv < 0 || iv > 0o77777) {
                        iv = CORRUPTED;
                        st.retval = st.print_error(
                            current_page,
                            line_no,
                            "Bad octal field, greater than 5 digits.",
                        );
                    }
                    if st.retval == 0
                        && st.at(bank, offset) >= 0
                        && st.at(bank, 1) != 0
                    {
                        // C source quirk: `rope[bank][offset <= 077777]` is
                        // rope[bank][1]; replicated verbatim.
                        iv = OVERWRITTEN;
                        let msg = format!(
                            "Memory overwrite at ({},{}), existing contents: {}.",
                            o_w(bank, 2),
                            o_w(offset, 4),
                            o_w(st.at(bank, offset), 5)
                        );
                        st.retval = st.print_error(current_page, line_no, &msg);
                    }
                    if st.retval == 0 {
                        st.set(bank, offset, i16(iv));
                    }
                    offset += 1;
                    s = ss + 1;
                }
            }
        }
        last_line_type = out[0];
    }

    if st.retval == 0 && !no_banksums {
        for i in 0..NUM_BANKS {
            let bank = if i < 4 { i ^ 2 } else { i };
            if verbose {
                println!("Generating bugger word for bank {:02o}...", bank);
            }
            let mut j = WORDS_PER_BANK;
            while j > 0 {
                let value = st.at(bank, j - 1);
                if value != i16(UNASSIGNED) {
                    if verbose {
                        println!(
                            "Last used word in bank {:02o} is at offset {:04o}.",
                            bank,
                            BANK_OFFSET + j - 1
                        );
                    }
                    let mut checksum: u16 = 0;
                    for k in 0..j {
                        let mut value = st.at(bank, k);
                        if value < 0 {
                            eprintln!(
                                "Warning: zeroing unassigned word at ({:02o},{:04o}).",
                                bank,
                                BANK_OFFSET + k
                            );
                            value = 0;
                        }
                        checksum = add_agc(checksum, value as u16);
                    }
                    let bugger = if (checksum & 0o40000) == 0 {
                        if verbose {
                            println!(
                                "Checksum for bank {:02o} is {:05o}, MSB=0, bugger word is {:05o}.",
                                bank,
                                checksum,
                                add_agc(bank as u16, !checksum & 0o77777)
                            );
                        }
                        add_agc(bank as u16, !checksum & 0o77777)
                    } else {
                        if verbose {
                            println!(
                                "Checksum for bank {:02o} is {:05o}, MSB=1, bugger word is {:05o}.",
                                bank,
                                checksum,
                                add_agc((!bank as u16) & 0o77777, !checksum & 0o77777)
                            );
                        }
                        add_agc((!bank as u16) & 0o77777, !checksum & 0o77777)
                    };
                    if verbose {
                        println!(
                            "Bugger word {:05o} at ({:02o},{:04o}).",
                            bugger,
                            bank,
                            BANK_OFFSET + j
                        );
                    }
                    st.set(bank, j, i16(bugger as i32));
                    break;
                }
                j -= 1;
            }
        }
    }

    if st.retval == 0 {
        if verbose {
            println!("Writing output...");
        }
        outfile
            .write_all(
                b"; Copyright: Public domain\n\
                  ; Filename:  XXXX.binsource\n\
                  ; Purpose:   XXXX\n\
                  ; Contact:   info@sandroid.org\n\
                  ; Mods:      XXXX-XX-XX XXX    Auto-generated by listing2binsource.\n\
                  ;            XXXX-XX-XX XXX    XXXX\n\
                  ;\n",
            )
            .unwrap();
        let mut count: i32 = 0;
        for i in 0..NUM_BANKS {
            let bank = if i < 4 { i ^ 2 } else { i };
            for j in 0..WORDS_PER_BANK {
                let value = st.at(bank, j);
                if count % 8 == 0 {
                    outfile.write_all(b"\n").unwrap();
                }
                if count % 32 == 0 {
                    outfile.write_all(b"\n").unwrap();
                }
                if count % 256 == 0 {
                    let bank_string = if count < 2048 {
                        format!(" {}", o_w(0o4000 + count, 5))
                    } else {
                        format!(
                            " {:02o},{:04o}",
                            bank,
                            BANK_OFFSET + (count % 1024)
                        )
                    };
                    outfile
                        .write_all(format!("; {}\n", bank_string).as_bytes())
                        .unwrap();
                }
                if count % 1024 == 0 {
                    outfile
                        .write_all(format!("BANK={}\n", o_w(bank, 1)).as_bytes())
                        .unwrap();
                }
                if value >= 0 {
                    outfile
                        .write_all(format!("{} ", o_w(value, 5)).as_bytes())
                        .unwrap();
                } else {
                    outfile.write_all(b"  @   ").unwrap();
                }
                count += 1;
            }
        }
    }
    exit(st.retval);
}

impl L {
    fn process_a_or_c(
        &mut self,
        first: u8,
        i: i32,
        j: i32,
        bank: &mut i32,
        offset: &mut i32,
        last_line_type: u8,
        current_page: i32,
        line_no: i32,
    ) {
        let i = i;
        let mut j = j;
        if i < 0 || i >= NUM_BANKS || j < BANK_OFFSET || j > BANK_OFFSET + WORDS_PER_BANK
        {
            self.retval =
                self.print_error(current_page, line_no, "Address out of range.");
        }
        j -= BANK_OFFSET;
        if first == b'a' {
            if last_line_type != b'c' && last_line_type != b'p' {
                self.retval = self.print_error(
                    current_page,
                    line_no,
                    "Missing address-check line.",
                );
            }
            *bank = i;
            *offset = j;
        } else if *bank != i || *offset != j + 1 {
            let msg = format!(
                "Address-check mismatch, expecting ({},{}), got ({},{}).",
                o_w(*bank, 2),
                o_w(*offset + BANK_OFFSET, 4),
                o_w(i, 2),
                o_w(j + 1 + BANK_OFFSET, 4)
            );
            self.retval = self.print_error(current_page, line_no, &msg);
        }
    }
}

fn find_comma(b: &[u8], from: usize) -> Option<usize> {
    b[from..].iter().position(|&c| c == b',').map(|p| from + p)
}
