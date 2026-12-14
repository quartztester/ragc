//! Stock loader.c: HALMAT binary image load/validate + halmat.h's word
//! format. Byte-exact port of the decode loop and every error message.

use crate::halmat::*;

pub fn halmat_qual_name(qual: u8) -> &'static str {
    match qual {
        QUAL_EMPTY => "  0",
        QUAL_SYT => "SYT",
        QUAL_INL => "INL",
        QUAL_VAC => "VAC",
        QUAL_XPT => "XPT",
        QUAL_LIT => "LIT",
        QUAL_IMD => "IMD",
        QUAL_AST => "AST",
        QUAL_CSZ => "CSZ",
        QUAL_ASZ => "ASZ",
        QUAL_OFF => "OFF",
        _ => "???",
    }
}

const HALMAT_OPCODE_XREC: u16 = 0x002;

fn decode_word_be(p: &[u8]) -> u32 {
    u32::from_be_bytes([p[0], p[1], p[2], p[3]])
}

fn decode_operand(w: u32) -> HalmatOperand {
    HalmatOperand {
        data: ((w >> 16) & 0xFFFF) as u16,
        tag1: ((w >> 8) & 0xFF) as u8,
        qual: ((w >> 4) & 0xF) as u8,
        tag2: ((w >> 1) & 0x7) as u8,
    }
}

/// Stock halmat_load_from_buffer(): decode an in-memory HALMAT byte
/// stream. The `<buffer>` source marker in messages is substituted with
/// the real path by [`halmat_load`], same as stock.
pub fn halmat_load_from_buffer(buf: &[u8]) -> Result<HalmatProgram, String> {
    let num_records = buf.len() / HALMAT_RECORD_BYTES;
    let num_words_total = buf.len() / 4;

    // Upper bound: worst case every word is its own operator instruction.
    let mut instrs: Vec<HalmatInstr> = Vec::with_capacity(num_words_total);

    for rec in 0..num_records {
        let record_base_word = rec * HALMAT_RECORD_WORDS;
        let mut lw = 0usize;
        while lw < HALMAT_RECORD_WORDS {
            let gw = record_base_word + lw;
            let w = decode_word_be(&buf[gw * 4..gw * 4 + 4]);

            if w & 1 != 0 {
                return Err(format!(
                    "malformed HALMAT stream in '<buffer>': expected an operator word \
                     at word index {gw}, found an operand word (record {rec})"
                ));
            }

            let mut instr = HalmatInstr {
                index: gw,
                tag: ((w >> 24) & 0xFF) as u8,
                numop: ((w >> 16) & 0xFF) as u8,
                opcode: ((((w >> 12) & 0xF) << 8) | ((w >> 4) & 0xFF)) as u16,
                copt: ((w >> 1) & 0x7) as u8,
                operand_count: 0,
                operands: [HalmatOperand::default(); HALMAT_MAX_OPERANDS],
            };

            if instr.numop as usize > HALMAT_MAX_OPERANDS {
                return Err(format!(
                    "instruction at word index {gw} in '<buffer>' claims {} operands, \
                     exceeding the {HALMAT_MAX_OPERANDS}-operand cap -- format assumption needs revisiting",
                    instr.numop
                ));
            }
            if lw + 1 + instr.numop as usize > HALMAT_RECORD_WORDS {
                return Err(format!(
                    "instruction at word index {gw} in '<buffer>' overruns its record boundary"
                ));
            }

            for i in 0..instr.numop as usize {
                let ogw = gw + 1 + i;
                let ow = decode_word_be(&buf[ogw * 4..ogw * 4 + 4]);
                if ow & 1 == 0 {
                    return Err(format!(
                        "malformed HALMAT stream in '<buffer>': expected an operand word \
                         at word index {ogw} (operand {i} of instruction at {gw})"
                    ));
                }
                instr.operands[i] = decode_operand(ow);
                instr.operand_count += 1;
            }

            lw += 1 + instr.numop as usize;
            instrs.push(instr);

            if instrs[instrs.len() - 1].opcode == HALMAT_OPCODE_XREC {
                break; // rest of this record is a wasted gap; move to next record
            }
        }
    }

    if instrs.is_empty() {
        // stock's empty/truncated-file rejection (see loader.c's comment)
        return Err(
            "'<buffer>' contains no HALMAT instructions -- the file is empty or the HAL/S \
             compile that produced it failed/was abandoned"
                .to_string(),
        );
    }

    Ok(HalmatProgram { instrs })
}

/// Rewrites a `<buffer>` marker into the real path (stock
/// substitute_buffer_marker(); C truncates the tail at 512 chars — a
/// message that long never occurs, quirks.md).
fn substitute_buffer_marker(msg: &str, path: &str) -> String {
    match msg.find("<buffer>") {
        Some(i) => format!("{}{}{}", &msg[..i], path, &msg[i + "<buffer>".len()..]),
        None => msg.to_string(),
    }
}

/// Stock halmat_load(): file-I/O wrapper; io errors follow its messages
/// (strerror text not reproduced — see NOTES quirks).
pub fn halmat_load(path: &str) -> Result<HalmatProgram, String> {
    let buf = std::fs::read(path)
        .map_err(|e| format!("cannot open '{path}': {}", io_reason(&e)))?;
    if buf.len() % HALMAT_RECORD_BYTES != 0 {
        return Err(format!(
            "'{path}' is {} bytes, not a multiple of the {HALMAT_RECORD_BYTES}-byte HALMAT record size",
            buf.len()
        ));
    }
    halmat_load_from_buffer(&buf).map_err(|e| substitute_buffer_marker(&e, path))
}

fn io_reason(e: &std::io::Error) -> String {
    // closest stock-equivalent: strerror(errno) wording for the common codes
    match e.kind() {
        std::io::ErrorKind::NotFound => "No such file or directory".to_string(),
        std::io::ErrorKind::PermissionDenied => "Permission denied".to_string(),
        _ => e.to_string(),
    }
}
