//! yashuttle-halmat-loader H3a tier: yaHALMAT2 interpreter core —
//! `interp.c`'s dispatch loop plus the class-0 opcode family (labels,
//! branches, DO/DO-FOR/DO-CASE loops, I/O brackets) and the exact
//! class-5/6/7/8 arithmetic, comparison and initialize opcodes the
//! control-flow fixture closure reaches.
//!
//! Scope (ragc #48 row 15, batch sw-151, tier H3a): a single primal
//! task executes one loaded `HalmatProgram` against byte-exact stock
//! goldens (see tests/interp_hal.rs + oracle/hal/). Not ported here —
//! each fails loudly rather than guessing: procedures/FUNCTION calls
//! (PCAL/FCAL/RTRN), READ/READALL, arrayed-paragraph replay
//! (ADLP/DLPE/DSUB/SLRI/SINT-OFF forms), structures (EXTN/TSUB/XPT),
//! containers, SCHEDULE/TASK (H3c), error handlers (ERON/ERSE).
//! virtual_time accounting is H3c contract currency and is deliberately
//! not modeled (it is never observable on stdout).

use crate::halmat::{
    HalmatInstr, HalmatOperand, HalmatProgram, QUAL_IMD, QUAL_INL, QUAL_LIT, QUAL_SYT, QUAL_VAC,
    QUAL_XPT,
};
use crate::literal::{HalmatLiteralTable, LitType};
use crate::scalar::{double_to_integer_wide, Scalar};
use crate::symtab::{SymShape, Symtab, HALMAT_SYM_FLAG_DOUBLE, HALMAT_SYM_FLAG_SINGLE};

const NO_TARGET: usize = usize::MAX;
const HALMAT_SYT_MAX: usize = 4096;
const HALMAT_LABEL_MAX: usize = 4096;
const HALMAT_MAX_CASES: usize = 64;
const HALMAT_DEVICE_MAX: usize = 10;

// Combined class:opcode codes (interp.c's OP_* defines).
const OP_NOP: u16 = 0x000;
const OP_IMRK: u16 = 0x003;
const OP_SMRK: u16 = 0x004;
const OP_PXRC: u16 = 0x005;
const OP_IFHD: u16 = 0x007;
const OP_LBL: u16 = 0x008;
const OP_BRA: u16 = 0x009;
const OP_FBRA: u16 = 0x00A;
const OP_DCAS: u16 = 0x00B;
const OP_ECAS: u16 = 0x00C;
const OP_CLBL: u16 = 0x00D;
const OP_DTST: u16 = 0x00E;
const OP_ETST: u16 = 0x00F;
const OP_DFOR: u16 = 0x010;
const OP_EFOR: u16 = 0x011;
const OP_CFOR: u16 = 0x012;
const OP_DSMP: u16 = 0x013;
const OP_ESMP: u16 = 0x014;
const OP_AFOR: u16 = 0x015;
const OP_CTST: u16 = 0x016;
const OP_WRIT: u16 = 0x021;
const OP_XXST: u16 = 0x025;
const OP_XXND: u16 = 0x026;
const OP_XXAR: u16 = 0x027;
const OP_UDEF: u16 = 0x02E;
const OP_CDEF: u16 = 0x02F;
const OP_MDEF: u16 = 0x02B;
const OP_CLOS: u16 = 0x030;
const OP_EDCL: u16 = 0x031;
const OP_TDCL: u16 = 0x033;
const OP_TERM: u16 = 0x037;
const OP_XREC: u16 = 0x002;
const OP_SASN: u16 = 0x501;
const OP_ITOS: u16 = 0x5C1;
const OP_SADD: u16 = 0x5AB;
const OP_SSUB: u16 = 0x5AC;
const OP_IASN: u16 = 0x601;
const OP_IADD: u16 = 0x6CB;
const OP_ISUB: u16 = 0x6CC;
const OP_IIPR: u16 = 0x6CD;
const OP_INEG: u16 = 0x6D0;
const OP_BTRU: u16 = 0x720;
const OP_BNEQ: u16 = 0x725;
const OP_BEQU: u16 = 0x726;
const OP_CNEQ: u16 = 0x745;
const OP_CEQU: u16 = 0x746;
const OP_CNGT: u16 = 0x747;
const OP_CGT: u16 = 0x748;
const OP_CNLT: u16 = 0x749;
const OP_CLT: u16 = 0x74A;
const OP_SNEQ: u16 = 0x7A5;
const OP_SEQU: u16 = 0x7A6;
const OP_SNGT: u16 = 0x7A7;
const OP_SGT: u16 = 0x7A8;
const OP_SNLT: u16 = 0x7A9;
const OP_SLT: u16 = 0x7AA;
const OP_INEQ: u16 = 0x7C5;
const OP_IEQU: u16 = 0x7C6;
const OP_INGT: u16 = 0x7C7;
const OP_IGT: u16 = 0x7C8;
const OP_INLT: u16 = 0x7C9;
const OP_ILT: u16 = 0x7CA;
const OP_CINT: u16 = 0x841;
const OP_SINT: u16 = 0x8A1;
const OP_IINT: u16 = 0x8C1;
const OP_EINT: u16 = 0x8E3;

/// resolved_value_t (interp.c): owned strings instead of borrowed C ones.
#[derive(Clone, Debug)]
pub enum Value {
    Int(i32),
    Sc(Scalar),
    Str(Vec<u8>),
    Bits(u32),
}

/// rv_to_integer (interp.c). RV_STRING never reaches a numeric consumer
/// in the ported fixture set; stock reads the uninitialized union field.
fn to_int(v: &Value) -> i32 {
    match v {
        Value::Sc(s) => Scalar::to_integer(*s),
        Value::Bits(b) => *b as i32,
        Value::Int(i) => *i,
        Value::Str(_) => 0,
    }
}

/// rv_to_scalar (interp.c).
fn to_scalar(v: &Value) -> Scalar {
    match v {
        Value::Sc(s) => *s,
        Value::Int(i) => Scalar::from_integer(*i, false),
        _ => Scalar::zero(false),
    }
}

/// scale_precision (interp.c): widening flips the flag, narrowing also
/// zeroes lsw. Exact per USA00309 Sec. 8.2 rules 7/12.
fn scale_precision(mut s: Scalar, to_double: bool) -> Scalar {
    s.double_precision = to_double;
    if !to_double {
        s.lsw = 0;
    }
    s
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SytKind {
    Unknown,
    Int,
    Sc,
    Chr,
    Bit,
}

/// halmat_syt_entry_t, scalar subset (containers/refs: H3b+).
#[derive(Clone, Debug)]
struct SytEntry {
    kind: SytKind,
    value: i32,
    scalar: Scalar,
    char_value: Vec<u8>,
    bit_value: u32,
}

impl Default for SytEntry {
    fn default() -> Self {
        SytEntry {
            kind: SytKind::Unknown,
            value: 0,
            scalar: Scalar::zero(false),
            char_value: Vec::new(),
            bit_value: 0,
        }
    }
}

/// halmat_vac_slot_t, plain-value subset.
#[derive(Clone, Debug)]
enum VacSlot {
    Int(i32),
    Sc(Scalar),
    St(Vec<u8>),
    Bi(u32, i32), // bits, declared width
}

#[derive(Clone, Debug)]
enum IoItem {
    Int(i32),
    Sc(Scalar),
    St(Vec<u8>),
    Bi(u32, i32),
    Ioctl(u8, i32),
}

/// halmat_io_pending_t, WRITE-frame subset.
#[derive(Clone, Debug, Default)]
struct IoFrame {
    active: bool,
    kind: i32,
    items: Vec<IoItem>,
}

/// halmat_device_mech_t.
#[derive(Clone, Debug, Default)]
struct DeviceMech {
    started: bool,
    page: i32,
    line: i32,
    col: i32,
    line_buf: Vec<u8>,
    line_has_data: bool,
}

/// One replayable interpreter session: stock `interp_init` +
/// `interp_run` for the single-primal-process scope.
pub struct Interp<'a> {
    prog: &'a HalmatProgram,
    lits: Option<&'a HalmatLiteralTable>,
    symtab: Option<&'a Symtab>,
    syt: Vec<SytEntry>,
    vac: std::collections::HashMap<usize, VacSlot>,
    pc: usize,
    halted: bool,
    exit_code: i32,
    pub stderr_bytes: Vec<u8>,

    // precompute_loop_targets
    ctst_exit: Vec<usize>,
    etst_back: Vec<usize>,
    // precompute_labels
    label_pos: Vec<usize>,
    label_pos_syt: Vec<usize>,
    // precompute_for_loops
    afor_body: Vec<usize>,
    afor_return: Vec<usize>,
    afor_control: Vec<u16>,
    efor_is_list: Vec<bool>,
    efor_dfor: Vec<usize>,
    dfor_efor: Vec<usize>,
    cfor_exit: Vec<usize>,
    dfor_body: Vec<usize>,
    // precompute_case_dispatch
    dcas_target: Vec<usize>,
    dcas_count: Vec<usize>,
    clbl_ecas: Vec<usize>,

    afor_stack: Vec<usize>,
    io_pending: IoFrame,
    io_stack: Vec<IoFrame>,
    mech: Vec<DeviceMech>,
    pub out: Vec<u8>,

    num_blanks: i32,
    page_length: i32,
    page_break: Vec<u8>,
    page_break_implies_newline: bool,

    // BEGIN H3LITE WIRING (sw-155-h3lite, #48 row 15)
    h3l: h3lite::Lite,
    // END H3LITE WIRING
}

impl<'a> Interp<'a> {
    pub fn new(
        prog: &'a HalmatProgram,
        lits: Option<&'a HalmatLiteralTable>,
        symtab: Option<&'a Symtab>,
    ) -> Self {
        let n = prog.instrs.len();
        let mut it = Interp {
            prog,
            lits,
            symtab,
            syt: vec![SytEntry::default(); HALMAT_SYT_MAX],
            vac: std::collections::HashMap::new(),
            pc: 0,
            halted: false,
            exit_code: 0,
            stderr_bytes: Vec::new(),
            ctst_exit: vec![NO_TARGET; n],
            etst_back: vec![NO_TARGET; n],
            label_pos: vec![NO_TARGET; HALMAT_LABEL_MAX],
            label_pos_syt: vec![NO_TARGET; HALMAT_SYT_MAX],
            afor_body: vec![NO_TARGET; n],
            afor_return: vec![NO_TARGET; n],
            afor_control: vec![0; n],
            efor_is_list: vec![false; n],
            efor_dfor: vec![NO_TARGET; n],
            dfor_efor: vec![NO_TARGET; n],
            cfor_exit: vec![NO_TARGET; n],
            dfor_body: vec![NO_TARGET; n],
            dcas_target: vec![NO_TARGET; n * HALMAT_MAX_CASES],
            dcas_count: vec![0; n],
            clbl_ecas: vec![NO_TARGET; n],
            afor_stack: Vec::new(),
            io_pending: IoFrame::default(),
            io_stack: Vec::new(),
            mech: (0..HALMAT_DEVICE_MAX).map(|_| DeviceMech::default()).collect(),
            out: Vec::new(),
            num_blanks: 5,
            page_length: 66,
            page_break: vec![0x0C],
            page_break_implies_newline: false,
            // BEGIN H3LITE WIRING (sw-155-h3lite): precompute_subprograms.
            h3l: h3lite::Lite::new(prog),
            // END H3LITE WIRING
        };
        it.precompute();
        it.seed_symtab();
        it
    }

    fn opcode_at(&self, pos: usize) -> u16 {
        self.prog.instrs[pos].opcode
    }

    fn precompute(&mut self) {
        let n = self.prog.instrs.len();
        // precompute_loop_targets: DTST pushes, CTST records, ETST pops.
        let mut stack: Vec<(usize, usize)> = Vec::new(); // (dtst_pos, ctst_pos)
        for i in 0..n {
            match self.opcode_at(i) {
                OP_DTST => stack.push((i, NO_TARGET)),
                OP_CTST => {
                    if let Some(top) = stack.last_mut() {
                        top.1 = i;
                    }
                }
                OP_ETST => {
                    if let Some((dtst, ctst)) = stack.pop() {
                        if ctst != NO_TARGET {
                            self.ctst_exit[ctst] = i + 1;
                        }
                        self.etst_back[i] = dtst + 1;
                    }
                }
                _ => {}
            }
        }
        // precompute_labels
        for i in 0..n {
            let ins = &self.prog.instrs[i];
            if ins.opcode == OP_LBL && ins.operand_count == 1 && ins.operands[0].qual == QUAL_SYT {
                let syt = ins.operands[0].data as usize;
                if syt < HALMAT_SYT_MAX {
                    self.label_pos_syt[syt] = i;
                }
            } else if ins.opcode == OP_LBL && ins.operand_count == 1 && ins.operands[0].qual == QUAL_INL {
                let label = ins.operands[0].data as usize;
                if label < HALMAT_LABEL_MAX {
                    self.label_pos[label] = i;
                }
            } else if ins.opcode == OP_ETST && ins.operand_count == 1 {
                let label = ins.operands[0].data as usize;
                if label < HALMAT_LABEL_MAX {
                    self.label_pos[label] = i + 1;
                }
                if label + 1 < HALMAT_LABEL_MAX {
                    self.label_pos[label + 1] = self.etst_back[i];
                }
            } else if ins.opcode == OP_EFOR && ins.operand_count == 1 {
                let label = ins.operands[0].data as usize;
                if label < HALMAT_LABEL_MAX {
                    self.label_pos[label] = i + 1;
                }
                if label + 1 < HALMAT_LABEL_MAX {
                    self.label_pos[label + 1] = i;
                }
            }
        }
        // precompute_for_loops
        struct ForFrame {
            is_list: bool,
            dfor_pos: usize,
            control_var: u16,
            afor_positions: Vec<usize>,
            cfor_positions: Vec<usize>,
        }
        let mut fst: Vec<ForFrame> = Vec::new();
        for i in 0..n {
            let ins = &self.prog.instrs[i];
            match ins.opcode {
                OP_DFOR => {
                    if fst.len() < 64 {
                        let is_list = ins.operand_count == 2;
                        fst.push(ForFrame {
                            is_list,
                            dfor_pos: i,
                            control_var: if is_list { ins.operands[1].data } else { 0 },
                            afor_positions: Vec::new(),
                            cfor_positions: Vec::new(),
                        });
                    }
                }
                OP_AFOR => {
                    if let Some(top) = fst.last_mut() {
                        if top.is_list {
                            top.afor_positions.push(i);
                            self.afor_control[i] = top.control_var;
                        }
                    }
                }
                OP_CFOR => {
                    if let Some(top) = fst.last_mut() {
                        if !top.is_list {
                            top.cfor_positions.push(i);
                        }
                    }
                }
                OP_EFOR => {
                    if let Some(fr) = fst.pop() {
                        if fr.is_list {
                            self.efor_is_list[i] = true;
                            let count = fr.afor_positions.len();
                            for (k, pos) in fr.afor_positions.iter().enumerate() {
                                self.afor_body[*pos] = fr.afor_positions[count - 1] + 1;
                                self.afor_return[*pos] =
                                    if k + 1 < count { fr.afor_positions[k + 1] } else { i + 1 };
                            }
                        } else {
                            self.efor_dfor[i] = fr.dfor_pos;
                            self.dfor_efor[fr.dfor_pos] = i;
                            for c in &fr.cfor_positions {
                                self.cfor_exit[*c] = i + 1;
                            }
                            self.dfor_body[fr.dfor_pos] = match fr.cfor_positions.last() {
                                Some(&last) => last + 1,
                                None => fr.dfor_pos + 1,
                            };
                        }
                    }
                }
                _ => {}
            }
        }
        // precompute_case_dispatch
        struct CaseFrame {
            dcas_pos: usize,
            clbl_positions: Vec<usize>,
        }
        let mut cst: Vec<CaseFrame> = Vec::new();
        for i in 0..n {
            match self.opcode_at(i) {
                OP_DCAS => {
                    if cst.len() < 64 {
                        cst.push(CaseFrame { dcas_pos: i, clbl_positions: Vec::new() });
                    }
                }
                OP_CLBL => {
                    if let Some(top) = cst.last_mut() {
                        if top.clbl_positions.len() < HALMAT_MAX_CASES {
                            top.clbl_positions.push(i);
                        }
                    }
                }
                OP_ECAS => {
                    if let Some(fr) = cst.pop() {
                        let clbl_count = fr.clbl_positions.len();
                        // last CLBL is trailing bookkeeping, not a jump target
                        let ordinary = clbl_count.saturating_sub(1);
                        self.dcas_count[fr.dcas_pos] = ordinary;
                        for (k, &clbl_pos) in fr.clbl_positions.iter().enumerate() {
                            self.clbl_ecas[clbl_pos] = i + 1;
                            if k < ordinary {
                                self.dcas_target[fr.dcas_pos * HALMAT_MAX_CASES + k] = clbl_pos + 1;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// interp_set_symtab's plain-symbol type pre-seed.
    fn seed_symtab(&mut self) {
        let Some(st) = self.symtab else { return };
        for sym in &st.entries {
            if sym.index >= HALMAT_SYT_MAX || sym.shape != SymShape::None {
                continue;
            }
            let e = &mut self.syt[sym.index];
            if e.kind != SytKind::Unknown {
                continue;
            }
            match sym.hal_class {
                1 | 9 => {
                    e.kind = SytKind::Bit;
                    e.bit_value = 0;
                }
                2 => {
                    e.kind = SytKind::Chr;
                    e.char_value = Vec::new();
                }
                5 => {
                    e.kind = SytKind::Sc;
                    e.scalar = Scalar::zero(false);
                }
                6 => {
                    e.kind = SytKind::Int;
                    e.value = 0;
                }
                _ => {}
            }
        }
    }

    fn sym_of(&self, syt: usize) -> Option<&crate::symtab::SymtabEntry> {
        self.symtab?.find_by_index(syt)
    }

    fn fail(&mut self, ins: &HalmatInstr, msg: String) {
        if self.halted {
            return;
        }
        let line = format!("yaHALMAT2: {msg} (at HALMAT word #{})\n", ins.index);
        self.stderr_bytes.extend_from_slice(line.as_bytes());
        self.halted = true;
        self.exit_code = 1;
    }

    fn is_array_shaped(&self, syt: usize) -> bool {
        match self.sym_of(syt) {
            Some(s) => s.shape != SymShape::None,
            None => false,
        }
    }

    fn coerce_int_precision(&self, dest_syt: usize, value: i32) -> i32 {
        if let Some(dsym) = self.sym_of(dest_syt) {
            if dsym.hal_class == 6 && dsym.flags & HALMAT_SYM_FLAG_DOUBLE == 0 {
                return (value as i16) as i32; // single INTEGER: wrap to 16-bit
            }
        }
        value
    }

    // ---- resolution / storage (resolve_operand & friends) ----

    fn read_syt(e: &SytEntry) -> Value {
        match e.kind {
            SytKind::Sc => Value::Sc(e.scalar),
            SytKind::Chr => Value::Str(e.char_value.clone()),
            SytKind::Bit => Value::Bits(e.bit_value),
            _ => Value::Int(e.value),
        }
    }

    fn resolve_operand(&mut self, op: &HalmatOperand, ins: &HalmatInstr) -> Result<Value, ()> {
        match op.qual {
            QUAL_SYT => {
                let syt = op.data as usize;
                if syt >= HALMAT_SYT_MAX {
                    self.fail(ins, format!("SYT index {syt} out of range"));
                    return Err(());
                }
                if let Some(psym) = self.sym_of(syt) {
                    if psym.hal_class == 0x48 {
                        // PROCESS name used as a BIT: no tasks ported -> never active.
                        return Ok(Value::Bits(0));
                    }
                }
                if self.is_array_shaped(syt) {
                    // arrayed-paragraph replay is not ported (H3a scope note)
                    self.fail(ins, format!(
                        "H3a: SYT index {syt} is a whole ARRAY/VECTOR/MATRIX (arrayed-paragraph replay not ported)"
                    ));
                    return Err(());
                }
                Ok(Self::read_syt(&self.syt[syt]))
            }
            QUAL_LIT => {
                let idx = op.data as usize;
                let lits = match self.lits {
                    Some(l) => l,
                    None => {
                        self.fail(ins, format!("literal index {idx} out of range"));
                        return Err(());
                    }
                };
                let Some(lit) = lits.entries.get(idx) else {
                    self.fail(ins, format!("literal index {idx} out of range"));
                    return Err(());
                };
                match lit.kind {
                    LitType::Str => Ok(Value::Str(lit.string.clone())),
                    LitType::Fixed | LitType::Double => Ok(Value::Sc(Scalar::from_ibm_words(
                        lit.msw,
                        lit.lsw,
                        lit.kind == LitType::Double,
                    ))),
                    LitType::Bit => Ok(Value::Bits(lit.bits)),
                    LitType::Other => {
                        self.fail(ins, format!("literal index {idx} has an unsupported type for this context"));
                        Err(())
                    }
                }
            }
            QUAL_IMD => Ok(Value::Int((op.data as i16) as i32)),
            QUAL_VAC => {
                let slot = op.data as usize;
                // BEGIN H3LITE WIRING (sw-155-h3lite): DSUB element reads.
                if let Some(v) = h3lite::read_ref(self, slot) {
                    return Ok(v);
                }
                // END H3LITE WIRING
                match self.vac.get(&slot) {
                    Some(VacSlot::Int(i)) => Ok(Value::Int(*i)),
                    Some(VacSlot::Sc(s)) => Ok(Value::Sc(*s)),
                    Some(VacSlot::St(s)) => Ok(Value::Str(s.clone())),
                    Some(VacSlot::Bi(b, _)) => Ok(Value::Bits(*b)),
                    None => Ok(Value::Int(0)),
                }
            }
            QUAL_XPT => {
                self.fail(ins, "H3a: XPT/structure operand resolution not ported".into());
                Err(())
            }
            q => {
                self.fail(ins, format!("operand qualifier {q} not yet implemented in this context"));
                Err(())
            }
        }
    }

    fn write_syt_entry(&mut self, dest_syt: usize, e: &mut SytEntry, val: &Value) -> bool {
        if e.kind == SytKind::Unknown {
            e.kind = match val {
                Value::Str(_) => SytKind::Chr,
                Value::Bits(_) => SytKind::Bit,
                Value::Sc(_) => SytKind::Sc,
                Value::Int(_) => SytKind::Int,
            };
        }
        match e.kind {
            SytKind::Chr => match val {
                Value::Str(s) => {
                    e.char_value = s.clone();
                    true
                }
                _ => false, // "cannot assign a non-CHARACTER value..."
            },
            SytKind::Bit => match val {
                Value::Bits(b) => {
                    e.bit_value = *b;
                    true
                }
                _ => false,
            },
            SytKind::Sc => {
                let mut sv = to_scalar(val);
                if let Some(dsym) = self.sym_of(dest_syt) {
                    if dsym.flags & (HALMAT_SYM_FLAG_SINGLE | HALMAT_SYM_FLAG_DOUBLE) != 0 {
                        let want_double = dsym.flags & HALMAT_SYM_FLAG_DOUBLE != 0;
                        if sv.double_precision != want_double {
                            sv = scale_precision(sv, want_double);
                        }
                    }
                }
                e.scalar = sv;
                true
            }
            _ => {
                e.value = self.coerce_int_precision(dest_syt, to_int(val));
                true
            }
        }
    }

    /// write_destination, plain-SYT subset.
    fn write_destination(&mut self, op: &HalmatOperand, val: &Value, ins: &HalmatInstr) -> bool {
        if op.qual == QUAL_SYT {
            let syt = op.data as usize;
            if syt >= HALMAT_SYT_MAX {
                self.fail(ins, format!("SYT index {syt} out of range"));
                return false;
            }
            if self.is_array_shaped(syt) {
                self.fail(ins, format!(
                    "H3a: SYT index {syt} is a whole ARRAY/VECTOR/MATRIX (arrayed-paragraph replay not ported)"
                ));
                return false;
            }
            let mut e = self.syt[syt].clone();
            let ok = self.write_syt_entry(syt, &mut e, val);
            self.syt[syt] = e;
            if !ok {
                self.fail(ins, "cannot assign value of the wrong kind to this destination".into());
            }
            return ok;
        }
        // BEGIN H3LITE WIRING (sw-155-h3lite): VAC destination = DSUB element ref.
        if op.qual == QUAL_VAC {
            return h3lite::write_vac(self, op, val, ins);
        }
        // END H3LITE WIRING
        self.fail(ins, "H3a: assignment destination qualifier not ported".into());
        false
    }

    fn set_vac(&mut self, index: usize, v: Value) {
        let slot = match v {
            Value::Int(i) => VacSlot::Int(i),
            Value::Sc(s) => VacSlot::Sc(s),
            Value::Str(s) => VacSlot::St(s),
            Value::Bits(b) => VacSlot::Bi(b, 32),
        };
        self.vac.insert(index, slot);
    }

    fn set_vac_bool(&mut self, index: usize, b: bool) {
        self.vac.insert(index, VacSlot::Int(i32::from(b)));
    }

    // ---- device mechanism (paged device, stock flush_write model) ----

    fn emit_line(out: &mut Vec<u8>, dm: &mut DeviceMech) {
        // Stock device_emit_line (no output_fn seam in this port; the
        // device is always a byte sink).
        let n = dm.line_buf.len();
        out.extend_from_slice(&dm.line_buf[..n]);
        out.push(b'\n');
        dm.line_buf.clear();
        dm.line_has_data = false;
        dm.col = 1;
    }

    fn emit_page_break(&mut self, page: i32) {
        // expand_page_break_string: only '%p' substitution (never set by
        // default "\f"), so the template passes through verbatim.
        let s = self.page_break.clone();
        self.out.extend_from_slice(&s);
        if self.page_break_implies_newline {
            self.out.push(b'\n');
        }
        let _ = page;
    }

    fn write_at(dm: &mut DeviceMech, col: i32, text: &[u8]) {
        let start = (col - 1) as usize;
        let need = start + text.len();
        if start > dm.line_buf.len() {
            dm.line_buf.resize(start, b' ');
        }
        // overwrite/extend at start
        let end = start + text.len();
        if end > dm.line_buf.len() {
            dm.line_buf.resize(end, b' ');
        }
        dm.line_buf[start..end].copy_from_slice(text);
        dm.col = col + text.len() as i32;
        let _ = need;
    }

    fn advance_lines(&mut self, device: usize, n: i32) {
        if n == 0 {
            self.mech[device].col = 1;
            return;
        }
        for _ in 0..n {
            let dm = &mut self.mech[device];
            Self::emit_line(&mut self.out, dm);
            if self.mech[device].line >= self.page_length {
                self.mech[device].page += 1;
                let p = self.mech[device].page;
                self.emit_page_break(p);
                self.mech[device].line = 1;
            } else {
                self.mech[device].line += 1;
            }
        }
    }

    fn emit_field(&mut self, device: usize, text: &[u8], need_sep: &mut bool) {
        let width = text.len() as i32;
        if width == 0 {
            return;
        }
        let wrap_col: i32 = 132; // default paged line length (state->line_length < 0)
        let dm = &mut self.mech[device];
        let mut col = if *need_sep { dm.col + self.num_blanks } else { dm.col };
        if *need_sep && col - 1 + width > wrap_col {
            self.advance_lines(device, 1);
            col = self.mech[device].col;
        }
        Self::write_at(&mut self.mech[device], col, text);
        self.mech[device].line_has_data = true;
        *need_sep = true;
    }

    fn do_ioctl(&mut self, device: usize, kind: u8, n: i32, ins: &HalmatInstr) -> Result<bool, ()> {
        // flush_write's ioctl branch; unpaged never (device 6 paged default).
        let wrap_col: i32 = 132;
        match kind {
            1 => {
                let new_col = self.mech[device].col + n;
                if new_col < 1 {
                    self.fail(ins, "TAB: would move left of column 1".into());
                    return Err(());
                }
                if new_col > wrap_col {
                    self.fail(ins, format!("TAB: would move right of column {wrap_col}"));
                    return Err(());
                }
                self.mech[device].col = new_col;
            }
            2 => {
                if n < 1 {
                    self.fail(ins, "COLUMN: must be >= 1".into());
                    return Err(());
                }
                if n > wrap_col {
                    self.fail(ins, format!("COLUMN: must be <= {wrap_col}"));
                    return Err(());
                }
                self.mech[device].col = n;
            }
            3 => {
                if n < 0 {
                    self.fail(ins, "SKIP: argument must not be negative".into());
                    return Err(());
                }
                self.advance_lines(device, n);
            }
            4 => {
                // dm_do_line (paged)
                if n < 1 || n > self.page_length {
                    self.fail(ins, format!("LINE: argument {n} out of range 1..{} (--page-length)", self.page_length));
                    return Err(());
                }
                if n >= self.mech[device].line {
                    let d = n - self.mech[device].line;
                    self.advance_lines(device, d);
                } else {
                    Self::emit_line(&mut self.out, &mut self.mech[device]);
                    self.mech[device].page += 1;
                    let p = self.mech[device].page;
                    self.emit_page_break(p);
                    for _ in 1..n {
                        self.out.push(b'\n');
                    }
                    self.mech[device].line = n;
                }
            }
            5 => {
                if n < 0 {
                    self.fail(ins, "PAGE: argument must not be negative".into());
                    return Err(());
                }
                if n > 0 {
                    let saved_line = self.mech[device].line;
                    Self::emit_line(&mut self.out, &mut self.mech[device]);
                    for _ in 0..n {
                        self.mech[device].page += 1;
                        let p = self.mech[device].page;
                        self.emit_page_break(p);
                    }
                    self.mech[device].line = 1;
                    if saved_line > 1 {
                        for _ in 1..saved_line {
                            self.out.push(b'\n');
                        }
                        self.mech[device].line = saved_line;
                    }
                    return Ok(false); // PAGE(0) alone keeps need_sep
                }
            }
            _ => {}
        }
        Ok(true)
    }

    /// flush_write, plain-item subset.
    fn flush_write(&mut self, device: usize, ins: &HalmatInstr) {
        let dm = &mut self.mech[device];
        if !dm.started {
            dm.started = true;
            dm.page = 1;
            dm.line = 1;
            dm.col = 1;
        } else {
            self.advance_lines(device, 1);
        }
        let items = std::mem::take(&mut self.io_pending.items);
        let mut need_sep = false;
        for item in &items {
            match item {
                IoItem::Ioctl(kind, n) => {
                    if self.do_ioctl(device, *kind, *n, ins).is_err() {
                        self.io_pending.items = items;
                        return;
                    }
                    // stock: every ioctl overrides the standard field
                    // separation for what follows, except a no-op PAGE(0)
                    if !(*kind == 5 && *n == 0) {
                        need_sep = false;
                    }
                }
                IoItem::St(s) => self.emit_field(device, s, &mut need_sep),
                IoItem::Sc(s) => {
                    let buf = Scalar::format(*s);
                    self.emit_field(device, buf.as_bytes(), &mut need_sep);
                }
                IoItem::Bi(bits, width) => {
                    let mut buf = Vec::new();
                    let width = *width;
                    for i in 0..width {
                        let bit_index = width - 1 - i;
                        buf.push(if (*bits >> bit_index) & 1u32 != 0 { b'1' } else { b'0' });
                        if (i + 1) % 4 == 0 && (i + 1) != width {
                            buf.push(b' ');
                        }
                    }
                    self.emit_field(device, &buf, &mut need_sep);
                }
                IoItem::Int(v) => {
                    let s = format!("{v:>11}"); // "%11d"
                    self.emit_field(device, s.as_bytes(), &mut need_sep);
                }
            }
        }
        self.io_pending.items = Vec::new();
    }

    // ---- dispatch loop (interp_step/exec_one, single primal task) ----

    /// Stock `interp_run`: run to halt, return the process exit code.
    pub fn run(&mut self) -> i32 {
        while !self.halted {
            if self.pc >= self.prog.instrs.len() {
                // fail() needs an instr; report at the last known position.
                let idx = self.prog.instrs.len().saturating_sub(1);
                let mut ins = HalmatInstr {
                    index: idx,
                    tag: 0,
                    numop: 0,
                    opcode: 0,
                    copt: 0,
                    operand_count: 0,
                    operands: Default::default(),
                };
                ins.index = self.prog.instrs.get(idx).map(|i| i.index).unwrap_or(idx);
                self.fail(&ins, "instruction stream ended without a CLOS".into());
                break;
            }
            let ins = &self.prog.instrs[self.pc];
            self.exec_one(ins);
        }
        // interp_cleanup: flush any still-buffered line on open devices.
        for d in 0..HALMAT_DEVICE_MAX {
            if self.mech[d].started && self.mech[d].line_has_data {
                Self::emit_line(&mut self.out, &mut self.mech[d]);
            }
        }
        self.exit_code
    }

    fn exec_one(&mut self, ins: &HalmatInstr) {
        let pc0 = self.pc;
        let mut branched = false;
        let op = ins.opcode;
        let o = &ins.operands;
        let cnt = ins.operand_count as usize;

        // Borrow-safe resolve helper: results are owned Values.
        macro_rules! rv {
            ($i:expr) => {
                match self.resolve_operand(&ins.operands[$i], ins) {
                    Ok(v) => v,
                    Err(()) => return,
                }
            };
        }
        macro_rules! need_cnt {
            ($n:expr, $name:expr) => {
                if cnt != $n {
                    self.fail(ins, format!("{}: expected {} operands", $name, $n));
                    self.pc = pc0 + 1;
                    return;
                }
            };
        }

        match op {
            // Structural/bookkeeping markers: no runtime effect of their own.
            OP_NOP | OP_IMRK | OP_SMRK | OP_PXRC | OP_XREC | OP_IFHD | OP_LBL | OP_DTST
            | OP_DSMP | OP_ESMP | OP_MDEF | OP_CDEF | OP_EDCL | OP_TDCL | OP_UDEF | OP_EINT => {}

            OP_BRA | OP_FBRA => {
                let cond_ok = if op == OP_FBRA {
                    need_cnt!(2, "FBRA");
                    let a = rv!(1);
                    to_int(&a) != 0 // true: fall through, no branch
                } else {
                    need_cnt!(1, "BRA");
                    true
                };
                if op == OP_BRA || !cond_ok {
                    let label = o[0].data as usize;
                    let target = if o[0].qual == QUAL_SYT {
                        if label < HALMAT_SYT_MAX {
                            self.label_pos_syt[label]
                        } else {
                            NO_TARGET
                        }
                    } else if o[0].qual == QUAL_INL {
                        if label < HALMAT_LABEL_MAX {
                            self.label_pos[label]
                        } else {
                            NO_TARGET
                        }
                    } else {
                        self.fail(ins, format!("branch: unsupported target operand qualifier {}", o[0].qual));
                        self.pc = pc0 + 1;
                        return;
                    };
                    if target == NO_TARGET {
                        self.fail(ins, format!("branch to undefined label {label}"));
                        self.pc = pc0 + 1;
                        return;
                    }
                    self.pc = target;
                    branched = true;
                }
            }

            OP_CTST => {
                need_cnt!(1, "CTST");
                let a = rv!(0);
                let cond_true = to_int(&a) != 0;
                let exit_loop = if ins.tag == 1 { cond_true } else { !cond_true };
                if exit_loop {
                    let target = self.ctst_exit[pc0];
                    if target == NO_TARGET {
                        self.fail(ins, "CTST has no matching ETST".into());
                        self.pc = pc0 + 1;
                        return;
                    }
                    self.pc = target;
                    branched = true;
                }
            }

            OP_CFOR => {
                need_cnt!(1, "CFOR");
                let a = rv!(0);
                let cond_true = to_int(&a) != 0;
                let exit_loop = if ins.tag == 1 { cond_true } else { !cond_true };
                if exit_loop {
                    let target = self.cfor_exit[pc0];
                    if target == NO_TARGET {
                        self.fail(ins, "CFOR has no matching (range-form) EFOR".into());
                        self.pc = pc0 + 1;
                        return;
                    }
                    self.pc = target;
                    branched = true;
                }
            }

            OP_DCAS => {
                need_cnt!(2, "DCAS");
                let a = rv!(1);
                let sel = to_int(&a);
                let count = self.dcas_count[pc0];
                if sel >= 1 && (sel as usize) <= count {
                    // in-range: jump to case body; out-of-range: fall through
                    // (stock: no jump on out-of-range, USA003087 §10.3 rule 3)
                    let t = self.dcas_target[pc0 * HALMAT_MAX_CASES + (sel as usize - 1)];
                    self.pc = t;
                    branched = true;
                }
            }
            OP_CLBL => {
                // fell through a case body: jump to the ECAS join point
                let target = self.clbl_ecas[pc0];
                if target == NO_TARGET {
                    self.fail(ins, "CLBL has no matching ECAS".into());
                    self.pc = pc0 + 1;
                    return;
                }
                self.pc = target;
                branched = true;
            }
            OP_ECAS => {} // join point; no-op

            OP_ETST => {
                let target = self.etst_back[pc0];
                if target == NO_TARGET {
                    self.fail(ins, "ETST has no matching DTST".into());
                    self.pc = pc0 + 1;
                    return;
                }
                self.pc = target;
                branched = true;
            }

            OP_AFOR => {
                need_cnt!(1, "AFOR");
                let a = rv!(0);
                if self.afor_body[pc0] == NO_TARGET {
                    self.fail(ins, "AFOR outside of a recognized list-form DO FOR".into());
                    self.pc = pc0 + 1;
                    return;
                }
                let cv = self.afor_control[pc0] as usize;
                let e = &mut self.syt[cv];
                e.kind = SytKind::Int;
                e.value = to_int(&a);
                self.afor_stack_push(self.afor_return[pc0]);
                self.pc = self.afor_body[pc0];
                branched = true;
            }

            OP_DFOR => {
                if cnt == 2 {
                    // list form: no-op, AFOR does the real work
                } else if cnt < 4 {
                    self.fail(ins, "DFOR: expected 2 (list) or 4-5 (range) operands".into());
                    self.pc = pc0 + 1;
                    return;
                } else {
                    let a = rv!(2); // initial value
                    if o[1].qual != QUAL_SYT {
                        self.fail(ins, "DFOR: control variable must be SYT".into());
                        self.pc = pc0 + 1;
                        return;
                    }
                    let cv = o[1].data as usize;
                    let is_scalar_var =
                        self.sym_of(cv).map(|s| s.hal_class == 5).unwrap_or(false);
                    let initial_d = match &a {
                        Value::Sc(s) => Scalar::to_double(*s),
                        _ => to_int(&a) as f64,
                    };
                    if is_scalar_var {
                        let e = &mut self.syt[cv];
                        e.kind = SytKind::Sc;
                        e.scalar = Scalar::from_double(initial_d, false);
                    } else {
                        let e = &mut self.syt[cv];
                        e.kind = SytKind::Int;
                        e.value = to_int(&a);
                    }
                    let final_val = rv!(3);
                    let incr_val = if cnt == 5 { rv!(4) } else { Value::Int(1) };
                    let incr_d = match &incr_val {
                        Value::Sc(s) => Scalar::to_double(*s),
                        _ => to_int(&incr_val) as f64,
                    };
                    let final_d = match &final_val {
                        Value::Sc(s) => Scalar::to_double(*s),
                        _ => to_int(&final_val) as f64,
                    };
                    let in_range = if incr_d >= 0.0 { initial_d <= final_d } else { initial_d >= final_d };
                    if !in_range {
                        let efor_pos = self.dfor_efor[pc0];
                        if efor_pos == NO_TARGET {
                            self.fail(ins, "DFOR has no matching EFOR".into());
                            self.pc = pc0 + 1;
                            return;
                        }
                        self.pc = efor_pos + 1;
                    } else {
                        let body_pos = self.dfor_body[pc0];
                        if body_pos == NO_TARGET {
                            self.fail(ins, "DFOR has no precomputed body start".into());
                            self.pc = pc0 + 1;
                            return;
                        }
                        self.pc = body_pos;
                    }
                    branched = true;
                }
            }

            OP_EFOR => {
                if self.efor_is_list[pc0] {
                    match self.afor_stack_pop() {
                        Some(t) => {
                            self.pc = t;
                            branched = true;
                        }
                        None => {
                            self.fail(ins, "EFOR with no matching AFOR dispatch".into());
                            self.pc = pc0 + 1;
                        }
                    }
                } else {
                    let dfor_pos = self.efor_dfor[pc0];
                    if dfor_pos == NO_TARGET {
                        self.fail(ins, "EFOR has no matching DFOR".into());
                        self.pc = pc0 + 1;
                        return;
                    }
                    // Resolve the DFOR's own final/increment operands afresh
                    // (stock OP_EFOR does exactly this).
                    let (final_val, incr_val) = {
                        let dfor = &self.prog.instrs[dfor_pos];
                        let f = match self.resolve_operand(&dfor.operands[3], ins) {
                            Ok(v) => v,
                            Err(()) => {
                                self.pc = pc0 + 1;
                                return;
                            }
                        };
                        let i = if dfor.operand_count == 5 {
                            match self.resolve_operand(&dfor.operands[4], ins) {
                                Ok(v) => v,
                                Err(()) => {
                                    self.pc = pc0 + 1;
                                    return;
                                }
                            }
                        } else {
                            Value::Int(1)
                        };
                        (f, i)
                    };
                    let control_var = self.prog.instrs[dfor_pos].operands[1].data as usize;
                    let incr_d = match &incr_val {
                        Value::Sc(s) => Scalar::to_double(*s),
                        _ => to_int(&incr_val) as f64,
                    };
                    let final_d = match &final_val {
                        Value::Sc(s) => Scalar::to_double(*s),
                        _ => to_int(&final_val) as f64,
                    };
                    let in_range;
                    {
                        let e = &mut self.syt[control_var];
                        if e.kind == SytKind::Sc {
                            let new_value_d = Scalar::to_double(e.scalar) + incr_d;
                            e.scalar = Scalar::from_double(new_value_d, false);
                            in_range = if incr_d >= 0.0 { new_value_d <= final_d } else { new_value_d >= final_d };
                        } else {
                            let new_value = e.value.wrapping_add(to_int(&incr_val));
                            e.value = new_value;
                            in_range = if incr_d >= 0.0 {
                                (new_value as f64) <= final_d
                            } else {
                                (new_value as f64) >= final_d
                            };
                        }
                    }
                    if in_range {
                        self.pc = dfor_pos + 1;
                        branched = true;
                    }
                    // else: fall through, loop exit
                }
            }

            _ => {
                // BEGIN H3LITE WIRING (sw-155-h3lite, #48 row 15): the
                // branch-capable tier (procedures, DSUB) plus in-call CLOS
                // return is routed here, not through exec_data_op, because
                // these ops finalize their own pc (exec_one's tail would
                // otherwise overwrite it; no `branched` field needed).
                if h3lite::handles(op) || (op == OP_CLOS && self.h3l.in_call()) {
                    h3lite::exec(self, ins);
                    return;
                }
                // END H3LITE WIRING
                if !self.exec_data_op(ins) {
                    return; // failed inside; pc already left for cleanup
                }
            }
        }
        if !branched {
            self.pc = pc0 + 1;
        }
    }

    fn afor_stack_push(&mut self, t: usize) {
        self.afor_stack.push(t);
    }
    fn afor_stack_pop(&mut self) -> Option<usize> {
        self.afor_stack.pop()
    }

    /// The value-computing / I/O opcode families (class-5/6/7/8 closure
    /// + XXST/XXAR/WRIT/XXND/CLOS brackets). Returns false on fail.
    fn exec_data_op(&mut self, ins: &HalmatInstr) -> bool {
        let pc0 = self.pc;
        let op = ins.opcode;
        let cnt = ins.operand_count as usize;
        macro_rules! rv {
            ($i:expr) => {
                match self.resolve_operand(&ins.operands[$i], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                }
            };
        }
        macro_rules! need_cnt {
            ($n:expr, $name:expr) => {
                if cnt != $n {
                    self.fail(ins, format!("{}: expected {} operands", $name, $n));
                    self.pc = pc0 + 1;
                    return false;
                }
            };
        }
        let o = &ins.operands;

        match op {
            // ---- comparisons (results land in vac[ins.index]) ----
            OP_CNEQ | OP_CEQU | OP_CNGT | OP_CGT | OP_CNLT | OP_CLT => {
                need_cnt!(2, "character comparison");
                let a = rv!(0);
                let b = rv!(1);
                let (sa, sb) = match (&a, &b) {
                    (Value::Str(x), Value::Str(y)) => (x.clone(), y.clone()),
                    _ => {
                        self.fail(ins, "character comparison: both operands must be CHARACTER".into());
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                let cmp = sa.cmp(&sb);
                use std::cmp::Ordering::*;
                let result = match op {
                    OP_CNEQ => cmp != Equal,
                    OP_CEQU => cmp == Equal,
                    OP_CNGT => cmp != Greater,
                    OP_CGT => cmp == Greater,
                    OP_CNLT => cmp != Less,
                    _ => cmp == Less,
                };
                self.set_vac_bool(ins.index, result);
            }
            OP_SNEQ | OP_SEQU | OP_SNGT | OP_SGT | OP_SNLT | OP_SLT => {
                need_cnt!(2, "scalar comparison");
                let a = rv!(0);
                let b = rv!(1);
                // Exact hex-float comparison via subtraction, sign/true-zero
                // test (stock OP_S* case).
                let diff = Scalar::sub(to_scalar(&a), to_scalar(&b));
                let is_zero = diff.msw == 0 && diff.lsw == 0;
                let is_negative = (diff.msw >> 31) & 1 != 0;
                let result = match op {
                    OP_SNEQ => !is_zero,
                    OP_SEQU => is_zero,
                    OP_SNGT => is_zero || is_negative,
                    OP_SGT => !is_zero && !is_negative,
                    OP_SNLT => is_zero || !is_negative,
                    _ => !is_zero && is_negative,
                };
                self.set_vac_bool(ins.index, result);
            }
            OP_INEQ | OP_IEQU | OP_INGT | OP_IGT | OP_INLT | OP_ILT => {
                need_cnt!(2, "integer comparison");
                let a = rv!(0);
                let b = rv!(1);
                let ai = to_int(&a);
                let bi = to_int(&b);
                let result = match op {
                    OP_INEQ => ai != bi,
                    OP_IEQU => ai == bi,
                    OP_INGT => ai <= bi,
                    OP_IGT => ai > bi,
                    OP_INLT => ai >= bi,
                    _ => ai < bi,
                };
                self.set_vac_bool(ins.index, result);
            }
            OP_BTRU => {
                need_cnt!(1, "BTRU");
                let a = rv!(0);
                match &a {
                    Value::Bits(b) => {
                        let v = *b;
                        self.set_vac_bool(ins.index, v != 0);
                    }
                    _ => {
                        self.fail(ins, "BTRU: operand is not BIT".into());
                        self.pc = pc0 + 1;
                        return false;
                    }
                }
            }
            OP_BEQU | OP_BNEQ => {
                need_cnt!(2, "BEQU/BNEQ");
                let a = rv!(0);
                let b = rv!(1);
                match (&a, &b) {
                    (Value::Bits(x), Value::Bits(y)) => {
                        let (x, y) = (*x, *y);
                        let equal = x == y;
                        self.set_vac_bool(ins.index, if op == OP_BEQU { equal } else { !equal });
                    }
                    _ => {
                        self.fail(ins, "BEQU/BNEQ: both operands must be BIT".into());
                        self.pc = pc0 + 1;
                        return false;
                    }
                }
            }

            // ---- arithmetic ----
            OP_IADD | OP_ISUB => {
                need_cnt!(2, "IADD/ISUB");
                let a = rv!(0);
                let b = rv!(1);
                let r = if op == OP_IADD {
                    to_int(&a).wrapping_add(to_int(&b))
                } else {
                    to_int(&a).wrapping_sub(to_int(&b))
                };
                self.set_vac(ins.index, Value::Int(r));
            }
            OP_IIPR => {
                need_cnt!(2, "IIPR");
                let a = rv!(0);
                let b = rv!(1);
                let r = to_int(&a).wrapping_mul(to_int(&b));
                self.set_vac(ins.index, Value::Int(r));
            }
            OP_INEG => {
                need_cnt!(1, "INEG");
                let a = rv!(0);
                self.set_vac(ins.index, Value::Int(to_int(&a).wrapping_neg()));
            }
            OP_SADD | OP_SSUB => {
                need_cnt!(2, "SADD/SSUB");
                let a = rv!(0);
                let b = rv!(1);
                let r = if op == OP_SADD {
                    Scalar::add(to_scalar(&a), to_scalar(&b))
                } else {
                    Scalar::sub(to_scalar(&a), to_scalar(&b))
                };
                self.set_vac(ins.index, Value::Sc(r));
            }
            OP_ITOS => {
                need_cnt!(1, "ITOS");
                let a = rv!(0);
                // Single precision is the only representation ITOS carries
                // (class-5/ITOS.md, cross-checked against reference yaHALMAT).
                let s = Scalar::from_integer(to_int(&a), false);
                self.set_vac(ins.index, Value::Sc(s));
            }

            // ---- class-8 direct initializes ----
            OP_IINT => {
                need_cnt!(2, "IINT");
                let a = rv!(1);
                if o[0].qual != QUAL_SYT {
                    self.fail(ins, "IINT: destination must be SYT".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                let e = &mut self.syt[o[0].data as usize];
                e.kind = SytKind::Int;
                e.value = to_int(&a);
            }
            OP_SINT => {
                need_cnt!(2, "SINT");
                if o[0].qual == crate::halmat::QUAL_OFF && o[1].qual == QUAL_LIT {
                    // BEGIN H3LITE WIRING (sw-155-h3lite): xint_offset_run.
                    return h3lite::sint_off(self, ins);
                    // END H3LITE WIRING
                }
                let mut a = rv!(1);
                let mut sv = to_scalar(&a);
                // id 68: literal widening into a SCALAR DOUBLE destination
                // re-derives the full msw/lsw from the literal table.
                if o[1].qual == QUAL_LIT && !sv.double_precision && o[0].qual == QUAL_SYT {
                    if let (true, Some(lits)) = (self.symtab.is_some(), self.lits) {
                        if let Some(dsym) = self.sym_of(o[0].data as usize) {
                            if dsym.flags & HALMAT_SYM_FLAG_DOUBLE != 0 {
                                if let Some(lit) = lits.entries.get(o[1].data as usize) {
                                    sv = Scalar::from_ibm_words(lit.msw, lit.lsw, true);
                                }
                            }
                        }
                    }
                }
                a = Value::Sc(sv);
                if !self.write_destination(&o[0], &a, ins) {
                    self.pc = pc0 + 1;
                    return false;
                }
            }
            OP_CINT => {
                need_cnt!(2, "CINT");
                if o[0].qual == crate::halmat::QUAL_OFF && o[1].qual == QUAL_LIT {
                    self.fail(ins, "H3a: CINT OFFSET-form (array INITIAL) not ported".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                let a = rv!(1);
                if o[0].qual != QUAL_SYT {
                    self.fail(ins, "CINT: unsupported destination qualifier".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                match a {
                    Value::Str(s) => {
                        let e = &mut self.syt[o[0].data as usize];
                        e.kind = SytKind::Chr;
                        e.char_value = s;
                    }
                    _ => {
                        self.fail(ins, "CINT: initializer is not CHARACTER".into());
                        self.pc = pc0 + 1;
                        return false;
                    }
                }
            }

            // ---- xASN family (source-first, receivers trailing) ----
            OP_IASN | OP_SASN => {
                if cnt < 2 {
                    self.fail(ins, "IASN/SASN: expected at least 2 operands".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                let a = rv!(0);
                for ri in 1..cnt {
                    let mut coerced = a.clone();
                    let dest_sym = if o[ri].qual == QUAL_SYT {
                        self.sym_of(o[ri].data as usize)
                    } else {
                        None
                    };
                    let dest_class = dest_sym.map(|s| s.hal_class as i32).unwrap_or(-1);
                    let flags = dest_sym.map(|s| s.flags).unwrap_or(0);
                    if dest_class == 5 {
                        let mut sv = to_scalar(&coerced);
                        if flags & (HALMAT_SYM_FLAG_SINGLE | HALMAT_SYM_FLAG_DOUBLE) != 0 {
                            let want_double = flags & HALMAT_SYM_FLAG_DOUBLE != 0;
                            if sv.double_precision != want_double {
                                // id 45/51/68: for a literal SOURCE being
                                // widened, re-derive full precision from the
                                // litfile rather than zero-padding.
                                if want_double && o[0].qual == QUAL_LIT {
                                    if let Some(lits) = self.lits {
                                        if let Some(lit) = lits.entries.get(o[0].data as usize) {
                                            sv = Scalar::from_ibm_words(lit.msw, lit.lsw, true);
                                        } else {
                                            sv = scale_precision(sv, want_double);
                                        }
                                    }
                                } else {
                                    sv = scale_precision(sv, want_double);
                                }
                            }
                        }
                        coerced = Value::Sc(sv);
                    } else if dest_class == 2 {
                        let s = Scalar::format(to_scalar(&coerced));
                        coerced = Value::Str(s.into_bytes());
                    } else if dest_class == 6 || op == OP_IASN {
                        coerced = Value::Int(to_int(&coerced));
                    } else {
                        coerced = Value::Sc(to_scalar(&coerced));
                    }
                    if !self.write_destination(&o[ri], &coerced, ins) {
                        self.pc = pc0 + 1;
                        return false;
                    }
                }
            }

            // ---- I/O brackets ----
            OP_XXST => {
                need_cnt!(1, "XXST");
                // BEGIN H3LITE WIRING (sw-155-h3lite): CALL bracket open /
                // WRITE bracket suspends an open CALL bracket.
                if h3lite::xxst(self, ins) {
                    self.pc = pc0 + 1;
                    return true;
                }
                // END H3LITE WIRING
                if o[0].qual == QUAL_SYT {
                    self.fail(ins, "H3a: CALL brackets (procedure calls) not ported".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                let a = rv!(0);
                if self.io_pending.active {
                    let prev = std::mem::take(&mut self.io_pending);
                    self.io_stack.push(prev);
                }
                self.io_pending = IoFrame {
                    active: true,
                    kind: to_int(&a),
                    items: Vec::new(),
                };
            }
            OP_XXAR => {
                // BEGIN H3LITE WIRING (sw-155-h3lite): CALL arg capture /
                // container row-slice capture for an XXAR-led ADLP group.
                if h3lite::xxar(self, ins) {
                    self.pc = pc0 + 1;
                    return true;
                }
                // END H3LITE WIRING
                if !self.io_pending.active {
                    self.fail(ins, "XXAR outside of an XXST...XXND block".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                need_cnt!(1, "XXAR");
                if self.io_pending.kind == 1 || self.io_pending.kind == 4 {
                    self.fail(ins, "H3a: READ/READALL arguments not ported".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                if self.io_pending.kind == 2 && o[0].tag2 != 0 {
                    // WRITE I/O control specifier: 1=TAB 2=COLUMN 3=SKIP 4=LINE 5=PAGE
                    let a = rv!(0);
                    self.io_pending.items.push(IoItem::Ioctl(o[0].tag2, to_int(&a)));
                    self.pc = pc0 + 1;
                    return true;
                }
                if o[0].tag1 == 10 && o[0].qual == QUAL_XPT {
                    self.fail(ins, "H3a: whole-STRUCTURE WRITE argument not ported".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                if o[0].qual == QUAL_SYT
                    && (o[0].tag1 == 3 || o[0].tag1 == 4 || o[0].tag1 == 5 || o[0].tag1 == 6)
                    && self.is_array_shaped(o[0].data as usize)
                {
                    self.fail(ins, "H3a: whole-container WRITE argument not ported".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                let mut a = rv!(0);
                // tag1==6 INTEGER-class scalar (a bare numeric literal
                // resolving as RV_SCALAR): format as INTEGER.
                if matches!(a, Value::Sc(_)) && o[0].tag1 == 6 {
                    let raw = if o[0].qual == QUAL_LIT {
                        self.lits
                            .and_then(|l| l.entries.get(o[0].data as usize))
                            .map(|l| l.numeric)
                    } else {
                        Some(Scalar::to_double(to_scalar(&a)))
                    };
                    let raw = raw.unwrap_or(0.0);
                    a = Value::Int(double_to_integer_wide(raw));
                }
                let item = match a {
                    Value::Str(s) => IoItem::St(s),
                    Value::Sc(s) => IoItem::Sc(s),
                    Value::Bits(b) => {
                        let mut width = 32;
                        if o[0].qual == QUAL_SYT {
                            if let Some(sym) = self.sym_of(o[0].data as usize) {
                                if sym.bit_width > 0 {
                                    width = sym.bit_width;
                                }
                            }
                        } else if o[0].qual == QUAL_VAC {
                            if let Some(VacSlot::Bi(_, w)) = self.vac.get(&(o[0].data as usize)) {
                                if *w > 0 {
                                    width = *w;
                                }
                            }
                        } else if o[0].qual == QUAL_LIT {
                            if let Some(lit) =
                                self.lits.and_then(|l| l.entries.get(o[0].data as usize))
                            {
                                if lit.kind == LitType::Bit && lit.bit_width > 0 {
                                    width = lit.bit_width;
                                }
                            }
                        }
                        IoItem::Bi(b, width)
                    }
                    Value::Int(iv) => {
                        // Plain (single) INTEGER is a 16-bit halfword:
                        // narrow unless declared DOUBLE or a LIT source.
                        let mut ival = iv;
                        let mut is_double_integer = false;
                        if o[0].qual == QUAL_SYT {
                            if let Some(sym) = self.sym_of(o[0].data as usize) {
                                if sym.flags & HALMAT_SYM_FLAG_DOUBLE != 0 {
                                    is_double_integer = true;
                                }
                            }
                        }
                        if !is_double_integer && o[0].qual != QUAL_LIT {
                            ival = (ival as u16 as i16) as i32;
                        }
                        IoItem::Int(ival)
                    }
                };
                self.io_pending.items.push(item);
            }
            OP_WRIT => {
                need_cnt!(1, "WRIT");
                let a = rv!(0);
                let device = to_int(&a);
                if device != 6 {
                    self.fail(ins, format!("WRITE({device}): device not mapped (use --ddo)"));
                    self.pc = pc0 + 1;
                    return false;
                }
                self.flush_write(device as usize, ins);
            }
            OP_XXND => {
                // BEGIN H3LITE WIRING (sw-155-h3lite): CALL bracket close =
                // ASSIGN writeback; plain WRITE close restores a suspended
                // CALL bracket.
                if h3lite::xxnd(self, ins) {
                    self.pc = pc0 + 1;
                    return true;
                }
                // END H3LITE WIRING
                // Closes the most recently opened bracket (ASSIGN-form
                // call writeback is H3b; WRITE frames simply close).
                if let Some(prev) = self.io_stack.pop() {
                    self.io_pending = prev;
                } else {
                    self.io_pending.active = false;
                }
            }

            OP_CLOS => {
                // UPDATE/CLOSE blocks reuse CLOS with a $UPDATE label
                // (STATEMENT LABEL, hal_class 0x42): pure marker.
                if cnt == 1 && o[0].qual == QUAL_SYT {
                    if let Some(csym) = self.sym_of(o[0].data as usize) {
                        if csym.hal_class == 0x42 {
                            return true; // UPDATE-block marker, not a unit close
                        }
                    }
                }
                // Primal process closing with no dependents: the whole
                // program ends, exit 0 (close_current_process).
                self.halted = true;
                self.exit_code = 0;
                return true;
            }

            OP_TERM => {
                self.halted = true;
                self.exit_code = 0;
                return true;
            }

            _ => {
                self.fail(ins, format!("H3a: opcode 0x{op:03X} not ported"));
                self.pc = pc0 + 1;
                return false;
            }
        }
        true
    }
}

// BEGIN H3LITE WIRING (sw-155-h3lite, #48 row 15): module mount.
// Child module of interp (the h3c pattern) for private-item access; all
// state in Lite, all hooks in delimited H3LITE WIRING hunks above.
#[path = "h3lite/mod.rs"]
mod h3lite;
// END H3LITE WIRING
