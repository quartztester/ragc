//! Stock disasm.c: unHALMAT.py-style plain-text listing, one instruction
//! line plus one indented line per operand.

use crate::halmat::{HalmatInstr, HalmatProgram};
use crate::loader::halmat_qual_name;
use crate::opcode::opcode_lookup;

pub fn halmat_disasm_instr(ins: &HalmatInstr, out: &mut String) {
    let desc = opcode_lookup(ins.opcode);
    let mnemonic = desc.map_or("????", |d| d.mnemonic);
    let gloss = desc.map_or(
        "unknown opcode -- not in the 179-entry inventory",
        |d| d.gloss,
    );

    out.push_str(&format!(
        "#{:<6} 0x{:03X} {:<4}  numop={} tag=0x{:02X} copt=0x{:X}  ; {}\n",
        ins.index, ins.opcode, mnemonic, ins.numop, ins.tag, ins.copt, gloss
    ));

    for o in 0..ins.operand_count as usize {
        let op = &ins.operands[o];
        out.push_str(&format!(
            "        [{}] data=0x{:04X}({}) qual={} tag1=0x{:02X} tag2=0x{:X}\n",
            o,
            op.data,
            op.data,
            halmat_qual_name(op.qual),
            op.tag1,
            op.tag2
        ));
    }
}

pub fn halmat_disasm_program(prog: &HalmatProgram, out: &mut String) {
    for ins in &prog.instrs {
        halmat_disasm_instr(ins, out);
    }
}
