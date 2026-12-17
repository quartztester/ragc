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
    HalmatInstr, HalmatOperand, HalmatProgram, QUAL_AST, QUAL_IMD, QUAL_INL, QUAL_LIT, QUAL_OFF,
    QUAL_SYT, QUAL_VAC, QUAL_XPT,
};
use crate::literal::{HalmatLiteralTable, LitType};
use crate::scalar::{double_to_integer_wide, Scalar};
use crate::symtab::{SymShape, Symtab, HALMAT_SYM_FLAG_DOUBLE, HALMAT_SYM_FLAG_SINGLE};
use crate::taskctx::TaskCtx;

const NO_TARGET: usize = usize::MAX;
const HALMAT_SYT_MAX: usize = 4096;
const HALMAT_LABEL_MAX: usize = 4096;
const HALMAT_MAX_CASES: usize = 64;
const HALMAT_CONTAINER_CAPACITY: usize = 64; // state.h:188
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

// H3b: classes 1-6 + class-0 proc/file forms (opcode.rs combined codes).
const OP_BASN: u16 = 0x101;
const OP_BAND: u16 = 0x102;
const OP_BOR: u16 = 0x103;
const OP_BNOT: u16 = 0x104;
const OP_BCAT: u16 = 0x105;
const OP_BTOB: u16 = 0x121;
const OP_CTOB: u16 = 0x141;
const OP_STOB: u16 = 0x1A1;
const OP_ITOB: u16 = 0x1C1;
const OP_CASN: u16 = 0x201;
const OP_CCAT: u16 = 0x202;
const OP_BTOC: u16 = 0x221;
const OP_CTOC: u16 = 0x241;
const OP_STOC: u16 = 0x2A1;
const OP_ITOC: u16 = 0x2C1;
const OP_MASN: u16 = 0x301;
const OP_MTRA: u16 = 0x329;
const OP_MTOM: u16 = 0x341;
const OP_MNEG: u16 = 0x344;
const OP_MADD: u16 = 0x362;
const OP_MSUB: u16 = 0x363;
const OP_MMPR: u16 = 0x368;
const OP_VVPR: u16 = 0x387;
const OP_MSPR: u16 = 0x3A5;
const OP_MSDV: u16 = 0x3A6;
const OP_MINV: u16 = 0x3CA;
const OP_VASN: u16 = 0x401;
const OP_VTOV: u16 = 0x441;
const OP_VNEG: u16 = 0x444;
const OP_MVPR: u16 = 0x46C;
const OP_VMPR: u16 = 0x46D;
const OP_VADD: u16 = 0x482;
const OP_VSUB: u16 = 0x483;
const OP_VCRS: u16 = 0x48B;
const OP_VSPR: u16 = 0x4A5;
const OP_VSDV: u16 = 0x4A6;
const OP_BTOS: u16 = 0x521;
const OP_CTOS: u16 = 0x541;
const OP_SIEX: u16 = 0x571;
const OP_SPEX: u16 = 0x572;
const OP_VDOT: u16 = 0x58E;
const OP_STOS: u16 = 0x5A1;
const OP_SSPR: u16 = 0x5AD;
const OP_SSDV: u16 = 0x5AE;
const OP_SEXP: u16 = 0x5AF;
const OP_SNEG: u16 = 0x5B0;
const OP_BTOI: u16 = 0x621;
// H3b: arrayed-paragraph replay + repeated-initialize group markers.
const OP_ADLP: u16 = 0x017;
const OP_DLPE: u16 = 0x018;
const OP_IDLP: u16 = 0x01A;
const OP_SLRI: u16 = 0x802;
const OP_ELRI: u16 = 0x803;
const OP_ETRI: u16 = 0x804;
const OP_BINT: u16 = 0x821;
const OP_SFAR: u16 = 0x047;
const OP_CTOI: u16 = 0x641;
const OP_STOI: u16 = 0x6A1;
const OP_ITOI: u16 = 0x6C1;
const OP_IPEX: u16 = 0x6D2;
const OP_READ: u16 = 0x01F;
const OP_RDAL: u16 = 0x020;
const OP_DSUB: u16 = 0x019;
const OP_PCAL: u16 = 0x01D;
const OP_FCAL: u16 = 0x01E;
const OP_RTRN: u16 = 0x032;
const OP_PDEF: u16 = 0x02D;
const OP_FDEF: u16 = 0x02C;
const OP_PMHD: u16 = 0x059;
const OP_PMAR: u16 = 0x05A;
const OP_PMIN: u16 = 0x05B;
const OP_STRI: u16 = 0x801;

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

/// halmat_syt_entry_t, scalar + container subset (structs: H3b+ scope-cut,
/// fail loud). elements mirror stock's halmat_scalar_t* store; INTEGER
/// arrays keep their values coerced through from_integer.
#[derive(Clone, Debug)]
struct SytEntry {
    kind: SytKind,
    value: i32,
    scalar: Scalar,
    char_value: Vec<u8>,
    bit_value: u32,
    /// sw-155-ops1 (h3ops): stock syt[].name_target (state.h 301) —
    /// SYT index a NAME pointer points at, or HALMAT_NAME_NULL (0xFFFF).
    name_target: u16,
    els: Vec<Scalar>,
    bit_els: Vec<u32>,
    char_els: Vec<Vec<u8>>,
    el_count: usize,
    rows: i32,
    cols: i32,
    aov: bool,
    aom: bool,
    array_len: i32,
}

impl Default for SytEntry {
    fn default() -> Self {
        SytEntry {
            kind: SytKind::Unknown,
            value: 0,
            scalar: Scalar::zero(false),
            char_value: Vec::new(),
            bit_value: 0,
            name_target: 0,
            els: Vec::new(),
            bit_els: Vec::new(),
            char_els: Vec::new(),
            el_count: 0,
            rows: 0,
            cols: 0,
            aov: false,
            aom: false,
            array_len: 0,
        }
    }
}

/// One structure-field shadow slot (stock halmat_syt_entry_t + optional
/// VECTOR-terminal elements[]); shared by TINT (h3c) and EXTN/XPT (h3ops2).
#[derive(Clone, Debug, Default)]
pub struct StructShadow {
    pub entry: SytEntry,
    pub elements: Vec<Scalar>,
    pub cols: i32,
}

/// Shadow-field storage key (stock find_or_create_struct_field_path,
/// interp.c 559-597): (base_syt, field_syt, copy_index, mid_path). The
/// mid_path component disambiguates named-sub-template hops — field_syt
/// alone cannot tell `A%B%X` from `A%C%X` when X is one shared field
/// symbol (stock state.h struct_mid_path comment; sw-163 seam 1).
pub(crate) type FieldKey = (usize, usize, i32, Vec<usize>);

/// Key for the ordinary, mid-path-free (2-operand EXTN) case: empty
/// mid_path, identical key/behavior to the pre-sw-163 scheme (stock
/// find_or_create_struct_field's NULL/0 delegation, interp.c 595-597).
pub(crate) fn field_key(base: usize, field: usize, copy: i32) -> FieldKey {
    (base, field, copy, Vec::new())
}

/// halmat_vac_slot_t: plain values plus the DSUB reference family.
/// Cont carries a container copy; CRef adds the writable (syt, offset,
/// stride) writeback ref (stock is_container_ref); Ref is a scalar-element
/// ref; BRef is a BITPART ref (syt, position-1, width, array element).
#[derive(Clone, Debug)]
#[allow(dead_code)] // is_int: stock RV_CONTAINER element-kind flag (H3c readers)
enum VacSlot {
    Int(i32),
    Sc(Scalar),
    St(Vec<u8>),
    Bi(u32, i32), // bits, declared width
    Ref(usize, usize),
    BRef(usize, i32, i32, i32),
    /// EXTN result (stock vac slot is_struct_ref trio + struct_mid_path,
    /// interp.c 5566): qualified-name reference consumed by QUAL_XPT
    /// operands (copy <0 = ambient). mid lists every operand strictly
    /// between base and final field (multi-hop `A%B%C` references).
    StructRef {
        base: usize,
        field: usize,
        copy: i32,
        mid: Vec<usize>,
    },
    Cont {
        els: Vec<Scalar>,
        rows: i32,
        cols: i32,
        is_int: bool,
    },
    CRef {
        els: Vec<Scalar>,
        rows: i32,
        cols: i32,
        is_int: bool,
        wref: (usize, usize, usize), // (syt, offset, stride)
    },
    // sw-155-ops1 (h3ops): SUBBIT(x) = ... receiver slot (stock
    // is_subbit_ref/subbit_target_syt, interp.c 9747-9756 + 1381-1463).
    SubRef(usize),
    // TSUB copy-select result (stock is_copy_ref), consumed by EXTN
    // (sw-155-ops2). copy is 0-based (interp.c 5719-5723).
    CopyRef { base: u16, copy: i32 },
}

#[derive(Clone, Debug)]
enum IoItem {
    Int(i32),
    Sc(Scalar),
    St(Vec<u8>),
    Bi(u32, i32),
    Ioctl(u8, i32),
    // H3b CALL/READ items
    Cont {
        els: Vec<Scalar>,
        rows: i32,
        cols: i32,
        is_int: bool,
        vecmat: bool,
    },
    BitArr {
        els: Vec<u32>,
        width: i32,
    },
    ChrArr {
        els: Vec<Vec<u8>>,
    },
    // Whole STRUCTURE WRITE argument (stock XXAR is_structure item,
    // sw-155-ops2 fold). Copy resolved eagerly at capture (stock 11584+).
    StructW {
        base: usize,
        template: usize,
        copy: i32,
    },
    // Whole STRUCTURE READ destination (stock XXAR dest_is_structure,
    // interp.c 11465-11500, flush 12451-12547): template field chain,
    // one data field per terminal, written straight into each shadow slot.
    StructR {
        base: usize,
        template: usize,
        copy: i32,
    },
    RdDest {
        op: HalmatOperand,
        class: u8,
        is_container: bool,
    },
}

/// halmat_io_pending_t, WRITE + CALL + READ frame (READ frame fields are
/// stock's has_skip/skip_n/has_column/column_n; call frames carry the
/// meta vector parallel to items[]: (is_assign, dest operand)).
#[derive(Clone, Debug, Default)]
struct IoFrame {
    active: bool,
    kind: i32,
    items: Vec<IoItem>,
    is_call: bool,
    call_target: u16,
    start_pc: usize,
    has_skip: bool,
    skip_n: i32,
    has_column: bool,
    column_n: i32,
    call_meta: Vec<(bool, HalmatOperand)>,
}

/// One call frame: return pc, FCAL result vac slot (NO_TARGET for PCAL).
#[derive(Clone, Copy, Debug)]
struct CallFrame {
    return_pc: usize,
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
    /// interp_set_symtab (interp.c 3524-3535): SYT indices with the
    /// AUTOMATIC flag, and per-task saved copies swapped by
    /// swap_task_context (interp.c 14515-14528).
    auto_syms: Vec<usize>,
    auto_saved: Vec<Vec<SytEntry>>,
    // END H3LITE WIRING
    // H3b: arrayed-paragraph replay + call machinery + subprogram map
    arrayed_index: i32,
    in_para_replay: bool,
    stri_target_syt: usize,
    symbol_def_pos: Vec<usize>,
    def_clos_target: Vec<usize>,
    call_stack: Vec<CallFrame>,
    // H3b: READ device 5 (stdin); (data, cursor). H3c extends to --ddi files.
    stdin_data: Vec<u8>,
    stdin_pos: usize,
    read_started: bool,
    read_line_start: usize,
    // H3b: --raf=B,R,1,F attachment (device-namespace FILE(N) backing),
    // (record size bytes, path). Engine tests set a private mkdtemp target.
    raf: Option<(i32, std::path::PathBuf)>,
    raf_open: bool,
    raf_pos: usize,
    // H3c contract stub (see crate::taskctx).
    pub task: TaskCtx,
    // sw-155-ops1 (h3ops): shaping bracket state (stock shape_pending),
    // see crate::interp::h3ops. The struct shadow-field table is the
    // Interp-level struct_fields map below (single stock state->struct_fields
    // store, shared with TASN/TEQU since the ops1/ops2 fold).
    h3ops: h3ops::H3OpsState,
    // sw-155-ops2 (src/h3ops2/): error-handler table + inline-FUNCTION
    // frames + scheduler mirrors. Structure field shadow slots (stock
    // state->struct_fields) moved up from Sched3c at sw-155-ops2 so
    // EXTN/XPT, TINT and the h3ops T-family share one store.
    pub ops2: h3ops2::Ops2,
    struct_fields: std::collections::HashMap<FieldKey, StructShadow>,
    // set by exec_data_op/exec_h3b arms that branch (exec_one then skips pc+1)
    branched: bool,
    // H3b: precompute_arrayed_paragraphs (ADLP/IDLP- and SLRI-led groups).
    para_end: Vec<usize>,
    para_count: Vec<i32>,
    para_unit: Vec<i32>,
}

impl<'a> Interp<'a> {
    pub fn new(
        prog: &'a HalmatProgram,
        lits: Option<&'a HalmatLiteralTable>,
        symtab: Option<&'a Symtab>,
    ) -> Self {
        let n = prog.instrs.len();
        // interp_set_symtab (interp.c 3524-3535): AUTOMATIC symbol list.
        let auto_syms: Vec<usize> = symtab
            .map(|st| {
                st.entries
                    .iter()
                    .filter(|e| {
                        e.flags & crate::symtab::HALMAT_SYM_FLAG_AUTOMATIC != 0
                            && e.index < HALMAT_SYT_MAX
                    })
                    .map(|e| e.index)
                    .collect()
            })
            .unwrap_or_default();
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
            auto_syms,
            auto_saved: Vec::new(),
            // END H3LITE WIRING
            arrayed_index: -1,
            in_para_replay: false,
            stri_target_syt: NO_TARGET,
            ops2: h3ops2::Ops2::default(),
            struct_fields: std::collections::HashMap::new(),
            symbol_def_pos: vec![NO_TARGET; HALMAT_SYT_MAX],
            def_clos_target: vec![NO_TARGET; n],
            call_stack: Vec::new(),
            stdin_data: Vec::new(),
            stdin_pos: 0,
            read_started: false,
            read_line_start: 0,
            raf: None,
            raf_open: false,
            raf_pos: 0,
            task: TaskCtx::default(),
            h3ops: h3ops::H3OpsState::default(),
            branched: false,
            para_end: Vec::new(),
            para_count: Vec::new(),
            para_unit: Vec::new(),
        };
        it.precompute();
        it.precompute_subprograms();
        it.precompute_arrayed_paragraphs();
        it.seed_symtab();
        it
    }

    /// Bytes fed to device 5 by READ/READALL (stock's stdin).
    pub fn set_stdin(&mut self, data: Vec<u8>) {
        self.stdin_data = data;
    }

    /// Attach the `--raf=B,recsize,1,path` random-access file (stock
    /// `--raf` option): FILE(N) opcodes bind to this target.
    pub fn set_raf(&mut self, recsize: i32, path: &std::path::Path) {
        self.raf = Some((recsize, path.to_path_buf()));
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

    /// swap_task_context AUTOMATIC locals (interp.c 14515-14528): the
    /// live slot moves into the outgoing task's saved copy, the incoming
    /// task's saved copy (zeroed = fresh) becomes live.
    pub(crate) fn swap_automatics(&mut self, old: usize, new: usize) {
        if self.auto_syms.is_empty() {
            return;
        }
        let n = old.max(new) + 1;
        if self.auto_saved.len() < n {
            self.auto_saved.resize(n, vec![SytEntry::default(); self.auto_syms.len()]);
        }
        for (i, &sym) in self.auto_syms.iter().enumerate() {
            let live = std::mem::replace(&mut self.syt[sym], SytEntry::default());
            std::mem::swap(&mut self.syt[sym], &mut self.auto_saved[new][i]);
            self.auto_saved[old][i] = live;
        }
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
                    // arrayed-paragraph / subscript element read
                    if self.arrayed_index >= 0 {
                        let idx = self.arrayed_index as usize;
                        return Ok(self.read_container_elem(syt, idx));
                    }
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
            QUAL_XPT => {
                // EXTN qualified reference (stock resolve_xpt_field 5630):
                // the value lives in the field's shadow slot. shortcut:
                // subscripted qualified reads are needed by no flipped deck;
                // upgrade with a fixture that subscripts a qualified name.
                let (base, field, copy, mid) = match h3ops2::xpt_slot(self, op) {
                    Some(t) => t,
                    None => {
                        self.fail(ins, "H3a: XPT/structure operand resolution not ported".into());
                        return Err(());
                    }
                };
                let entry = self
                    .struct_fields
                    .get(&(base, field, copy, mid))
                    .map(|f| f.entry.clone())
                    .unwrap_or_default();
                Ok(Self::read_syt(&entry))
            }
            QUAL_VAC => {
                let slot = op.data as usize;
                // BEGIN H3LITE WIRING (sw-155-h3lite): DSUB element reads.
                if let Some(v) = h3lite::read_ref(self, slot) {
                    return Ok(v);
                }
                // END H3LITE WIRING
                match self.vac.get(&slot) {
                    Some(VacSlot::StructRef { .. }) => {
                        // EXTN reference read through a plain VAC operand:
                        // stock consumers always use QUAL_XPT for these.
                        self.fail(ins, "qualified-name reference in a plain VAC operand".into());
                        Err(())
                    }
                    Some(VacSlot::Int(i)) => Ok(Value::Int(*i)),
                    Some(VacSlot::Sc(s)) => Ok(Value::Sc(*s)),
                    Some(VacSlot::St(s)) => Ok(Value::Str(s.clone())),
                    Some(VacSlot::Bi(b, _)) => Ok(Value::Bits(*b)),
                    Some(VacSlot::Ref(syt, off)) => {
                        let (syt, off) = (*syt, *off);
                        Ok(self.read_container_elem(syt, off))
                    }
                    Some(VacSlot::BRef(syt, pos, width, arr)) => {
                        let (syt, pos, width, arr) = (*syt, *pos, *width, *arr);
                        Ok(Value::Bits(self.bitpart_read(syt, pos, width, arr)))
                    }
                    // sw-155-ops1 reference-only slots: stock reads the
                    // union's .integer field, i.e. plain 0, for these.
                    Some(VacSlot::SubRef(_) | VacSlot::CopyRef { .. }) => {
                        Ok(Value::Int(0))
                    }
                    Some(VacSlot::Cont { els, .. } | VacSlot::CRef { els, .. }) => {
                        // container in a scalar context: stock reads the
                        // arrayed element (ADLP replay) or fails.
                        if self.arrayed_index >= 0 {
                            let (base, stride) = match self.vac.get(&slot) {
                                Some(VacSlot::CRef { wref, .. }) => (wref.1, wref.2),
                                _ => (0, 1),
                            };
                            let idx = base + self.arrayed_index as usize * stride;
                            match els.get(idx) {
                                Some(s) => Ok(Value::Sc(*s)),
                                None => {
                                    self.fail(ins, "arrayed container index out of range".into());
                                    Err(())
                                }
                            }
                        } else {
                            self.fail(ins, "container operand in scalar context".into());
                            Err(())
                        }
                    }
                    None => {
                        // Phantom VAC read: the port has no slot here, so
                        // some earlier store was lost — the exact silent-
                        // red class stock's is_container arm calls out
                        // ("silently reading whatever stale ... integer
                        // happened to hold ... no error at all", interp.c
                        // 1072-1083). Fail loudly instead of guessing 0.
                        self.fail(ins, format!("VAC slot {slot} read before any assignment (lost store?)"));
                        Err(())
                    }
                }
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

    /// write_destination, SYT + VAC-reference subset.
    fn write_destination(&mut self, op: &HalmatOperand, val: &Value, ins: &HalmatInstr) -> bool {
        if op.qual == QUAL_SYT {
            let syt = op.data as usize;
            if syt >= HALMAT_SYT_MAX {
                self.fail(ins, format!("SYT index {syt} out of range"));
                return false;
            }
            if self.is_array_shaped(syt) {
                // stock write_destination QUAL_SYT arrayed arms
                // (interp.c 1287-1370).
                let is_zero = matches!(val, Value::Int(0))
                    || matches!(val, Value::Sc(s) if Scalar::to_double(*s) == 0.0);
                if self.arrayed_index < 0 {
                    // USA003087 Sec. 8.2 rule 3 null-VECTOR/MATRIX idiom
                    // (stock 1288-1320): `M = 0;` zeros every element;
                    // ARRAY has no documented equivalent and still fails.
                    let vm = matches!(
                        self.sym_of(syt).map(|s| s.shape),
                        Some(crate::symtab::SymShape::Matrix)
                            | Some(crate::symtab::SymShape::Vector)
                    );
                    if is_zero && vm {
                        self.ensure_container(syt);
                        let e = &mut self.syt[syt];
                        for el in e.els.iter_mut() {
                            *el = Scalar::zero(el.double_precision);
                        }
                        return true;
                    }
                    self.fail(ins, format!(
                        "SYT index {syt} is a whole ARRAY/VECTOR/MATRIX referenced outside an arrayed-paragraph replay"
                    ));
                    return false;
                }
                self.ensure_container(syt);
                let (aom, aov, array_len, rows, cols) = {
                    let e = &self.syt[syt];
                    (e.aom, e.aov, e.array_len, e.rows, e.cols)
                };
                // `K=0;` on an ARRAY-of-MATRIX replays ADLP(5)/DLPE and
                // zeros the FULL rows*cols block per pass (stock
                // 1341-1353); non-zero per-element replayed writes are not
                // valid HAL/S and fall through to the ordinary write.
                if is_zero && aom && array_len > 0 {
                    let block = (rows.max(0) * cols.max(0)) as usize;
                    let i = (self.arrayed_index as usize) % array_len as usize;
                    let e = &mut self.syt[syt];
                    for k in 0..block {
                        e.els[i * block + k] = Scalar::zero(e.els[i * block + k].double_precision);
                    }
                    return true;
                }
                if is_zero && aov && rows > 0 {
                    let i = (self.arrayed_index as usize) % rows as usize;
                    let e = &mut self.syt[syt];
                    for k in 0..cols.max(0) as usize {
                        let s = &mut e.els[i * cols as usize + k];
                        *s = Scalar::zero(s.double_precision);
                    }
                    return true;
                }
                let idx = (self.arrayed_index as usize)
                    % self.syt[syt].el_count.max(1);
                self.write_container_element(syt, idx, val, ins);
                return !self.halted;
            }
            let mut e = self.syt[syt].clone();
            let ok = self.write_syt_entry(syt, &mut e, val);
            self.syt[syt] = e;
            if !ok {
                self.fail(ins, "cannot assign value of the wrong kind to this destination".into());
            }
            return ok;
        }
        if op.qual == QUAL_VAC {
            let slot = op.data as usize;
            // BEGIN H3LITE WIRING (sw-155-h3lite): VAC destination = DSUB
            // element ref. h3lite claims only slots it created (restacked on
            // the sw-154 h3int inline dispatch, which owns every other slot).
            if h3lite::owns_ref(self, slot) {
                return h3lite::write_vac(self, op, val, ins);
            }
            // END H3LITE WIRING
            // sw-155-ops1 (h3ops): SUBBIT assignment receiver
            // (stock is_subbit_ref, write_destination QUAL_VAC case, interp.c 1381-1464).
            if let Some(&VacSlot::SubRef(target)) = self.vac.get(&slot) {
                return h3ops::qcvt::write_subbit_target(self, target, val, ins);
            }
            // bitpart ref: read-modify-write the enclosing BIT element
            if let Some(&VacSlot::BRef(syt, pos, width, arr)) = self.vac.get(&slot) {
                let bits = match val {
                    Value::Bits(b) => *b,
                    _ => {
                        self.fail(ins, "BITPART assignment source is not BIT".into());
                        return false;
                    }
                };
                self.bitpart_write(syt, pos, width, arr, bits);
                return true;
            }
            if let Some(&VacSlot::Ref(syt, off)) = self.vac.get(&slot) {
                self.write_container_element(syt, off, val, ins);
                return !self.halted;
            }
            if let Some(VacSlot::CRef { wref, .. }) = self.vac.get(&slot) {
                let (wsyt, off, stride) = *wref;
                if self.arrayed_index < 0 {
                    self.fail(ins, "assignment to a subscripted container requires an arrayed paragraph".into());
                    return false;
                }
                let idx = off + (self.arrayed_index as usize) * stride;
                self.write_container_element(wsyt, idx, val, ins);
                return !self.halted;
            }
            if matches!(self.vac.get(&slot), Some(VacSlot::Cont { .. })) {
                self.fail(ins, "assignment destination is not a subscript reference".into());
                return false;
            }
            // plain vac slot
            self.set_vac(slot, val.clone());
            return true;
        }
        if op.qual == QUAL_XPT {
            // Qualified-name assignment: store through the field's shadow
            // slot (same scaling/width path as a plain SYT destination).
            let (base, field, copy, mid) = match h3ops2::xpt_slot(self, op) {
                Some(t) => t,
                None => {
                    self.fail(ins, "assignment to a qualified name with no EXTN slot".into());
                    return false;
                }
            };
            let key = (base, field, copy, mid);
            self.struct_fields.entry(key.clone()).or_default();
            let mut e = self.struct_fields[&key].entry.clone();
            let ok = self.write_syt_entry(field, &mut e, val);
            self.struct_fields.get_mut(&key).unwrap().entry = e;
            if !ok {
                self.fail(ins, "cannot assign value of the wrong kind to this destination".into());
                return false;
            }
            return true;
        }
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

    /// format_bit_field (interp.c): binary-digit string, blank after each
    /// group of 4 bits, none after the last group.
    fn format_bit_field(bits: u32, width: i32) -> Vec<u8> {
        let mut buf = Vec::new();
        for i in 0..width {
            let bit_index = width - 1 - i;
            buf.push(if (bits >> bit_index) & 1u32 != 0 { b'1' } else { b'0' });
            if (i + 1) % 4 == 0 && (i + 1) != width {
                buf.push(b' ');
            }
        }
        buf
    }

    /// flush_write, all item kinds (interp.c flush_write).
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
                    let buf = Self::format_bit_field(*bits, *width);
                    self.emit_field(device, &buf, &mut need_sep);
                }
                IoItem::Int(v) => {
                    let s = format!("{v:>11}"); // "%11d"
                    self.emit_field(device, s.as_bytes(), &mut need_sep);
                }
                IoItem::Cont { els, rows, cols, is_int, vecmat } => {
                    // mmwsnp_vector_forces_newline + per-element data
                    // formats (interp.c flush_write container branch).
                    if *vecmat && self.mech[device].col != 1 {
                        self.advance_lines(device, 1);
                        self.mech[device].col = 1;
                        need_sep = false;
                    }
                    if *rows > 0 && *vecmat {
                        let mut align_col = 1;
                        for r in 0..*rows {
                            if r > 0 {
                                self.advance_lines(device, 1);
                                self.mech[device].col = align_col;
                                need_sep = false;
                            }
                            for c in 0..*cols {
                                let buf = Scalar::format(els[(r * cols + c) as usize]);
                                let blen = buf.len() as i32;
                                self.emit_field(device, buf.as_bytes(), &mut need_sep);
                                if r == 0 && c == 0 {
                                    align_col = self.mech[device].col - blen;
                                }
                            }
                        }
                    } else {
                        for el in els {
                            let buf = if *is_int {
                                format!("{:>11}", Scalar::to_integer(*el))
                            } else {
                                Scalar::format(*el)
                            };
                            self.emit_field(device, buf.as_bytes(), &mut need_sep);
                        }
                    }
                }
                IoItem::BitArr { els, width } => {
                    for bits in els {
                        let buf = Self::format_bit_field(*bits, *width);
                        self.emit_field(device, &buf, &mut need_sep);
                    }
                }
                IoItem::ChrArr { els } => {
                    for s in els {
                        self.emit_field(device, s, &mut need_sep);
                    }
                }
                IoItem::StructW { base, template, copy } => {
                    self.write_structure_fields(device, *base, *template, *copy, ins, &mut need_sep);
                }
                IoItem::RdDest { .. } | IoItem::StructR { .. } => {
                    self.fail(ins, "H3b: WRITE reached a READ destination item".into());
                    self.io_pending.items = items;
                    return;
                }
            }
        }
        self.io_pending.items = Vec::new();
    }

    /// write_structure_fields (interp.c 4101-4238). The mid_path hop is
    /// unrepresentable on this folded tree (EXTN rejects multi-hop
    /// qualified references upstream, so every reachable shadow slot has
    /// an empty mid path): fields are the same (base, field, copy)
    /// shadow keys TASN/EXTN use, and stock's find_or_create
    /// zero-creates on first read (side effect preserved — a WRITE can
    /// seed union scans that follow it). unpaged quoting is out of
    /// scope: this engine only ever renders paged device output (see
    /// do_ioctl's own note).
    fn write_structure_fields(
        &mut self,
        device: usize,
        base: usize,
        template: usize,
        copy: i32,
        ins: &HalmatInstr,
        need_sep: &mut bool,
    ) {
        let mut field = self.sym_of(template).map(|t| t.struct_first_field).unwrap_or(-1);
        while field >= 0 {
            let f = field as usize;
            let Some(fsym) = self.sym_of(f).cloned() else { break };
            if fsym.hal_class == 0x0A {
                // Named sub-STRUCTURE instance vs anonymous nested
                // grouping (stock 4114-4147): the anonymous label is a
                // zero-cost compile-time hop the real chain walks past
                // via its own field list; the named instance recurses
                // into ITS template. (The mid_path key hop that a named
                // instance carries on stock dies upstream here — see
                // the fn comment.)
                let tmpl = if fsym.struct_template_syt >= 0 {
                    fsym.struct_template_syt as usize
                } else {
                    f
                };
                self.write_structure_fields(device, base, tmpl, copy, ins, need_sep);
                field = fsym.struct_next_field;
                continue;
            }
            let sh = self.struct_fields.entry(field_key(base, f, copy)).or_default().clone();
            if fsym.hal_class == 4 && fsym.cols > 0 {
                for k in 0..fsym.cols {
                    let v = sh.elements.get(k as usize).copied().unwrap_or(Scalar::zero(false));
                    let buf = Scalar::format(v);
                    self.emit_field(device, buf.as_bytes(), need_sep);
                }
            } else if fsym.hal_class == 3 && fsym.rows > 0 {
                // MATRIX terminal row-forcing (incl. ARRAY-of-MATRIX:
                // total_rows = rows * array_dims[0], stock 4165-4207).
                let mut total_rows = fsym.rows;
                if matches!(fsym.shape, crate::symtab::SymShape::Array)
                    && fsym.array_dim_count == 1
                    && fsym.array_dims[0] > 0
                {
                    total_rows = fsym.rows * fsym.array_dims[0];
                }
                if self.mech[device].col != 1 {
                    self.advance_lines(device, 1);
                    self.mech[device].col = 1;
                    *need_sep = false;
                }
                let mut align_col = 1;
                for r in 0..total_rows {
                    if r > 0 {
                        self.advance_lines(device, 1);
                        self.mech[device].col = align_col;
                        *need_sep = false;
                    }
                    for c in 0..fsym.cols {
                        let v = sh
                            .elements
                            .get((r * fsym.cols + c) as usize)
                            .copied()
                            .unwrap_or(Scalar::zero(false));
                        let buf = Scalar::format(v);
                        let blen = buf.len() as i32;
                        self.emit_field(device, buf.as_bytes(), need_sep);
                        if r == 0 && c == 0 {
                            align_col = self.mech[device].col - blen;
                        }
                    }
                }
            } else if fsym.hal_class == 6 {
                let s = format!("{:>11}", sh.entry.value);
                self.emit_field(device, s.as_bytes(), need_sep);
            } else if fsym.hal_class == 1 {
                let width = if fsym.bit_width > 0 { fsym.bit_width } else { 32 };
                let buf = Self::format_bit_field(sh.entry.bit_value, width);
                self.emit_field(device, &buf, need_sep);
            } else if fsym.hal_class == 5 {
                let buf = Scalar::format(sh.entry.scalar);
                self.emit_field(device, buf.as_bytes(), need_sep);
            } else if fsym.hal_class == 2 {
                self.emit_field(device, &sh.entry.char_value, need_sep);
            } else {
                self.fail(
                    ins,
                    format!(
                        "WRITE: structure terminal '{}' has an unsupported type for whole-structure WRITE",
                        String::from_utf8_lossy(&fsym.name)
                    ),
                );
                break;
            }
            field = fsym.struct_next_field;
        }
    }

    // ---- dispatch loop (interp_step/exec_one, single primal task) ----

    /// precompute_arrayed_paragraphs (interp.c), verbatim port: ADLP/
    /// IDLP-trailed paragraphs replay from i-1 (extended back along
    /// same-statement VAC/XPT dependency chains, never past the last
    /// SMRK boundary); SLRI-led repeated-initialize groups register at
    /// i+1 with a positive unit_size.
    fn precompute_arrayed_paragraphs(&mut self) {
        let n = self.prog.instrs.len();
        self.para_end = vec![NO_TARGET; n];
        self.para_count = vec![0; n];
        self.para_unit = vec![0; n];
        let mut boundary = 0usize;
        let mut i = 0usize;
        while i < n {
            let opcode = self.prog.instrs[i].opcode;
            if opcode == OP_SMRK {
                boundary = i + 1;
            } else if opcode == OP_ADLP || opcode == OP_IDLP {
                let mut j = i;
                let mut count = 0i32;
                while j < n && (self.prog.instrs[j].opcode == OP_ADLP || self.prog.instrs[j].opcode == OP_IDLP) {
                    let adlp = &self.prog.instrs[j];
                    if adlp.operand_count == 1 && adlp.operands[0].qual == QUAL_IMD {
                        count = adlp.operands[0].data as i16 as i32;
                    }
                    j += 1;
                }
                let prev_is_whole_array_sfar = i > 0
                    && self.prog.instrs[i - 1].opcode == OP_SFAR
                    && self.prog.instrs[i - 1].operand_count == 1
                    && self.prog.instrs[i - 1].operands[0].qual == QUAL_SYT;
                // (An earlier sw revision also skipped XXAR-led groups;
                // stock has no such skip — interp.c 1560-1595 keeps the
                // item's own XXAR at i-1 INSIDE its replay (a whole ARRAY/
                // structure-copy WRITE argument "must stay included";
                // test_tsub/test_structcopy_init regression note). Duplicate
                // capture on replay passes 2+ is prevented downstream by
                // stock's own guards, not here.)
                if j < n && self.prog.instrs[j].opcode == OP_DLPE && count > 0 && i > 0
                    && !prev_is_whole_array_sfar
                {
                    let mut start = i - 1;
                    let scan_end = i - 1;
                    let mut progress = true;
                    while progress && start > boundary {
                        progress = false;
                        for p in start..=scan_end {
                            let cur = &self.prog.instrs[p];
                            for k in 0..cur.operand_count as usize {
                                let qual = cur.operands[k].qual;
                                if qual != QUAL_VAC && qual != QUAL_XPT {
                                    continue;
                                }
                                let target_word = cur.operands[k].data as usize;
                                let mut candidate = start;
                                while candidate > boundary
                                    && self.prog.instrs[candidate - 1].index >= target_word
                                {
                                    candidate -= 1;
                                }
                                if candidate < start
                                    && candidate >= boundary
                                    && self.prog.instrs[candidate].index == target_word
                                {
                                    start = candidate;
                                    progress = true;
                                }
                            }
                        }
                    }
                    self.para_end[start] = j + 1;
                    self.para_count[start] = count;
                }
            } else if opcode == OP_SLRI {
                let slri = &self.prog.instrs[i];
                if slri.operand_count == 2
                    && slri.operands[0].qual == QUAL_IMD
                    && slri.operands[1].qual == QUAL_IMD
                {
                    let count = slri.operands[0].data as i16 as i32;
                    let unit_size = slri.operands[1].data as i16 as i32;
                    let mut j = i + 1;
                    while j < n
                        && !(self.prog.instrs[j].opcode == OP_ELRI
                            && self.prog.instrs[j].tag == slri.tag)
                    {
                        j += 1;
                    }
                    if j < n && count > 0 && unit_size > 0 && j + 1 <= n {
                        self.para_end[i + 1] = j + 1;
                        self.para_count[i + 1] = count;
                        self.para_unit[i + 1] = unit_size;
                    }
                }
            }
            i += 1;
        }
    }

    /// run_arrayed_paragraph (interp.c): replay [start,end) `count`
    /// times with arrayed_index advancing; nested registered paragraphs
    /// recurse and their arrayed_index is restored afterwards.
    fn run_arrayed_paragraph(
        &mut self,
        start: usize,
        end: usize,
        count: i32,
        unit_size: i32,
        outer_base: i32,
    ) {
        let saved_flag = self.in_para_replay;
        self.in_para_replay = true;
        for idx in 0..count {
            if self.halted {
                break;
            }
            let level_base = if unit_size > 0 { outer_base + idx * unit_size } else { idx };
            self.arrayed_index = level_base;
            self.pc = start;
            while self.pc < end && !self.halted {
                let nested_end = if self.pc == start {
                    NO_TARGET
                } else {
                    self.para_end.get(self.pc).copied().unwrap_or(NO_TARGET)
                };
                if nested_end != NO_TARGET && nested_end <= end {
                    let (nc, nu) = (self.para_count[self.pc], self.para_unit[self.pc]);
                    let ne = nested_end;
                    let p = self.pc;
                    self.run_arrayed_paragraph(p, ne, nc, nu, level_base);
                    self.pc = ne;
                    self.arrayed_index = level_base;
                } else {
                    let ins = &self.prog.instrs[self.pc];
                    self.exec_one(ins);
                }
            }
        }
        self.in_para_replay = saved_flag;
    }

    /// Stock `interp_run`: run to halt, return the process exit code.
    #[allow(unreachable_code)] // H3C WIRING: H3a loop below kept verbatim
    pub fn run(&mut self) -> i32 {
        // BEGIN H3C WIRING (sw-151-h3c, #48 row 15) — additive; merge-queue-7
        // keeps it as-is. Every run goes through the H3c scheduler loop
        // (the only entry that routes class-7/8/scheduler arms through
        // h3c::exec_h3c); for scheduler-free programs it degenerates to
        // the H3a loop below, bit-identically — pinned by
        // tests/h3c_engine.rs::h3a_regression_under_scheduler.
        return h3c::run(self);
        // END H3C WIRING
        #[allow(unreachable_code)]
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
            // Arrayed-paragraph replay hook lives in exec_one itself now
            // (sw-165: the live h3c scheduler calls exec_one per
            // instruction, so a hook here could never fire).
            {
                let ins = &self.prog.instrs[self.pc];
                self.exec_one(ins);
            }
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
        // Arrayed-paragraph replay hook (stock interp_step): a
        // registered paragraph at pc replays N times instead of
        // executing once. Lives here, not in run(), because the live
        // h3c scheduler loop (h3c::run -> sched_step) calls exec_one
        // directly per instruction — without this the pre-registered
        // ADLP compute paragraphs never replay under the scheduler
        // (h3lite models only XXAR-led I/O-arg ADLPs). Guarded so
        // exec_one calls made *inside* run_arrayed_paragraph don't
        // re-trigger it on the paragraph's own start instruction.
        if !self.in_para_replay {
            let para_e = self.para_end.get(self.pc).copied().unwrap_or(NO_TARGET);
            if para_e != NO_TARGET {
                let start = self.pc;
                let (count, unit) = (self.para_count[start], self.para_unit[start]);
                self.run_arrayed_paragraph(start, para_e, count, unit, 0);
                self.arrayed_index = -1;
                if !self.halted {
                    self.pc = para_e;
                }
                return;
            }
        }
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
            | OP_DSMP | OP_ESMP | OP_MDEF | OP_CDEF | OP_EDCL | OP_TDCL | OP_UDEF | OP_EINT
            | OP_ADLP | OP_IDLP | OP_DLPE | OP_SLRI | OP_ELRI | OP_ETRI => {}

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
                // sw-155-ops2 seam: RTRN routes here only while an h3l
                // frame is active; otherwise the call was made by a tier
                // below (CALL-bracket call_stack, or an IDEF inline body),
                // so the RTRN belongs to exec_data_op's RTRN arm.
                // shortcut: mixed h3lite-call + ops2-inline nesting is
                // ambiguous with two frame stacks; upgrade when a deck
                // exercises it (no stock deck interleaves the stacks).
                if (h3lite::handles(op) && !(op == OP_RTRN && !self.h3l.in_call()))
                    || (op == OP_CLOS && self.h3l.in_call())
                {
                    h3lite::exec(self, ins);
                    return;
                }
                // END H3LITE WIRING
                if !self.exec_data_op(ins) {
                    return; // failed inside; pc already left for cleanup
                }
            }
        }
        self.task.instr_count += 1;
        self.task.virtual_time += crate::taskctx::op_cost_ticks(
            ins,
            if self.io_pending.active { self.io_pending.kind } else { -1 },
            self.io_pending.is_call,
            0,
            0,
        );
        if !branched && !self.branched {
            self.pc = pc0 + 1;
        }
        self.branched = false;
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
                if o[0].qual == QUAL_OFF && o[1].qual == QUAL_LIT {
                    // INITIAL array run (xint_offset_run)
                    if !self.xint_offset_run(ins) {
                        self.pc = pc0 + 1;
                        return false;
                    }
                    self.pc = pc0 + 1;
                    return true;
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
                if o[0].qual == QUAL_OFF && o[1].qual == QUAL_LIT {
                    if !self.xint_offset_run(ins) {
                        self.pc = pc0 + 1;
                        return false;
                    }
                    self.pc = pc0 + 1;
                    return true;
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
            OP_BINT => {
                // class-8/BINT.md: SYT form routed through
                // write_destination so IDLP-replayed uniform INITIAL()
                // lands per-element via arrayed_index.
                need_cnt!(2, "BINT");
                if o[0].qual == QUAL_OFF && o[1].qual == QUAL_LIT {
                    if !self.xint_offset_run(ins) {
                        self.pc = pc0 + 1;
                        return false;
                    }
                    self.pc = pc0 + 1;
                    return true;
                }
                let a = rv!(1);
                if o[0].qual != QUAL_SYT {
                    self.fail(ins, "BINT: unsupported destination qualifier".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                if !matches!(a, Value::Bits(_)) {
                    self.fail(ins, "BINT: initializer is not BIT".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                if !self.write_destination(&o[0], &a, ins) {
                    self.pc = pc0 + 1;
                    return false;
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
                // CALL opener: QUAL_SYT callee. Exclusive-holder waits are
                // H3c (single-task: the holder is always this task).
                if o[0].qual == QUAL_SYT {
                    if self.io_pending.active {
                        if self.io_stack.len() >= 8 {
                            self.fail(ins, "XXST nesting too deep".into());
                            self.pc = pc0 + 1;
                            return false;
                        }
                        let prev = std::mem::take(&mut self.io_pending);
                        self.io_stack.push(prev);
                    }
                    let mut f = IoFrame::default();
                    f.active = true;
                    f.is_call = true;
                    f.call_target = o[0].data;
                    f.start_pc = self.pc;
                    self.io_pending = f;
                    self.pc = pc0 + 1;
                    return true;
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
                    start_pc: self.pc,
                    ..IoFrame::default()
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
                if self.io_pending.is_call {
                    let is_assign = o[0].tag2 != 0;
                    let cls = o[0].tag1;
                    let arr = o[0].qual == QUAL_SYT && self.is_array_shaped(o[0].data as usize);
                    let item = if arr && (cls == 1 || cls == 5 || cls == 6 || cls == 4 || cls == 3) {
                        self.ensure_container(o[0].data as usize);
                        let e = &self.syt[o[0].data as usize];
                        match cls {
                            1 => IoItem::BitArr {
                            els: e.bit_els.clone(),
                            width: self
                                .sym_of(o[0].data as usize)
                                .map(|s| s.bit_width)
                                .filter(|w| *w > 0)
                                .unwrap_or(1),
                        },
                            2 => IoItem::ChrArr { els: e.char_els.clone() },
                            _ => IoItem::Cont {
                                els: e.els.clone(),
                                rows: e.rows,
                                cols: e.cols,
                                is_int: cls == 6,
                                // stock 11871: container_is_vecmat is the
                                // capture operand's TAG1 class, never the
                                // shape (ARRAY-of-MATRIX carries TAG1=3 too).
                                vecmat: cls == 3 || cls == 4,
                            },
                        }
                    } else {
                        match self.capture_write_item(&o[0], ins) {
                            Ok(v) => v,
                            Err(()) => {
                                self.pc = pc0 + 1;
                                return false;
                            }
                        }
                    };
                    self.io_pending.items.push(item);
                    let meta = (is_assign, o[0].clone());
                    self.io_pending.call_meta.push(meta);
                    self.pc = pc0 + 1;
                    return true;
                }
                if !self.io_pending.is_call && self.io_pending.kind != 2 {
                    // READ/READALL destination capture (interp.c items[i]
                    // dest_operand/dest_class/dest_is_container). Stock's
                    // discriminator is "not a call and not WRITE kind 2"
                    // (11343): READ(5)'s XXST carries kind 0, which the
                    // earlier kind==1|4 approximation never matched.
                    // shortcut: upgrade if a fixture needs a distinct
                    // READALL-family kind arm (stock treats all !=2 alike).
                    if o[0].tag2 != 0 {
                        let a = rv!(0);
                        let n = to_int(&a);
                        match o[0].tag2 {
                            3 => {
                                self.io_pending.has_skip = true;
                                self.io_pending.skip_n = n;
                            }
                            1 => {
                                self.io_pending.has_column = true;
                                self.io_pending.column_n = n + 1;
                            }
                            2 => {
                                self.io_pending.has_column = true;
                                self.io_pending.column_n = n;
                            }
                            _ => {
                                self.fail(ins, "READ: LINE/PAGE control specifiers are not yet implemented".into());
                                self.pc = pc0 + 1;
                                return false;
                            }
                        }
                        self.pc = pc0 + 1;
                        return true;
                    }
                    let cls = o[0].tag1;
                    if (cls == 3 || cls == 4)
                        && o[0].qual == QUAL_SYT
                        && self.arrayed_index < 0
                        && self.is_array_shaped(o[0].data as usize)
                    {
                        self.io_pending.items.push(IoItem::RdDest {
                            op: o[0].clone(),
                            class: cls,
                            is_container: true,
                        });
                        self.pc = pc0 + 1;
                        return true;
                    }
                    if cls == 10 && o[0].qual == QUAL_XPT {
                        // Stock whole-structure READ destination: the XPT
                        // operand names EXTN's own VAC slot, validated as
                        // a bare struct_ref whose field slot IS the
                        // template (raw SYM_TYPE 0x3E); copy resolved
                        // eagerly, mirroring the WRITE-side StructW capture
                        // (stock interp.c 11465-11500).
                        let idx = o[0].data as usize;
                        if idx >= crate::interp::h3ops::HALMAT_VAC_MAX {
                            self.fail(ins, "READ: XPT stream position out of range".into());
                            self.pc = pc0 + 1;
                            return false;
                        }
                        let sr = match self.vac.get(&idx) {
                            Some(VacSlot::StructRef { base, field, copy, .. }) => (*base, *field, *copy),
                            _ => {
                                self.fail(ins, "READ: XPT operand does not reference an EXTN result".into());
                                self.pc = pc0 + 1;
                                return false;
                            }
                        };
                        if !self.sym_of(sr.1).map(|s| s.hal_class == 0x3E).unwrap_or(false) {
                            self.fail(ins, "READ: structure argument must be a whole (unqualified) structure reference".into());
                            self.pc = pc0 + 1;
                            return false;
                        }
                        let copy = if sr.2 >= 0 { sr.2 } else { h3ops::structs::current_copy_index(self) };
                        self.io_pending.items.push(IoItem::StructR { base: sr.0, template: sr.1, copy });
                        self.pc = pc0 + 1;
                        return true;
                    }
                    if cls != 1 && cls != 2 && cls != 5 && cls != 6 {
                        self.fail(ins, format!("READ: only BIT/CHARACTER/SCALAR/INTEGER arguments are implemented (got HALMAT class {cls})"));
                        self.pc = pc0 + 1;
                        return false;
                    }
                    self.io_pending.items.push(IoItem::RdDest {
                        op: o[0].clone(),
                        class: cls,
                        is_container: false,
                    });
                    self.pc = pc0 + 1;
                    return true;
                }
                if self.io_pending.kind == 2 && o[0].tag2 != 0 {
                    // WRITE I/O control specifier: 1=TAB 2=COLUMN 3=SKIP 4=LINE 5=PAGE
                    let a = rv!(0);
                    self.io_pending.items.push(IoItem::Ioctl(o[0].tag2, to_int(&a)));
                    self.pc = pc0 + 1;
                    return true;
                }
                if o[0].tag1 == 10 && o[0].qual == QUAL_XPT {
                    // Whole STRUCTURE WRITE argument (stock XXAR capture
                    // 11570-11610): the XPT stream slot must hold an EXTN
                    // result, and a bare/unqualified structure ref is
                    // recognized by the field symbol being the TEMPLATE
                    // itself (raw SYM_TYPE 0x3E — a qualified single-field
                    // reference can never produce that). Stock resolves
                    // the ambient copy EAGERLY here: the item is a
                    // captured snapshot, and the ADLP replay that made
                    // this XXAR is long over by flush time.
                    let idx = o[0].data as usize;
                    if idx >= crate::interp::h3ops::HALMAT_VAC_MAX {
                        self.fail(ins, "WRITE/CALL: XPT stream position out of range".into());
                        self.pc = pc0 + 1;
                        return false;
                    }
                    let sr = match self.vac.get(&idx) {
                        Some(VacSlot::StructRef { base, field, copy, .. }) => (*base, *field, *copy),
                        _ => {
                            self.fail(ins, "WRITE/CALL: XPT operand does not reference an EXTN result".into());
                            self.pc = pc0 + 1;
                            return false;
                        }
                    };
                    if !self.sym_of(sr.1).map(|s| s.hal_class == 0x3E).unwrap_or(false) {
                        self.fail(ins, "WRITE/CALL: structure argument must be a whole (unqualified) structure reference".into());
                        self.pc = pc0 + 1;
                        return false;
                    }
                    let copy = if sr.2 >= 0 { sr.2 } else { h3ops::structs::current_copy_index(self) };
                    self.io_pending.items.push(IoItem::StructW { base: sr.0, template: sr.1, copy });
                    self.pc = pc0 + 1;
                    return true;
                }
                if o[0].qual == QUAL_VAC {
                    // stock whole_vac_container (interp.c 11647+): a VAC
                    // holding a DSUB container result (e.g. the row select
                    // AA$(ROW,*)) is a whole-container WRITE argument;
                    // ADLP replay passes 2+ must not append duplicates.
                    let slotc = match self.vac.get(&(o[0].data as usize)) {
                        Some(VacSlot::Cont { els, rows, cols, is_int })
                        | Some(VacSlot::CRef { els, rows, cols, is_int, .. }) => {
                            Some((els.clone(), *rows, *cols, *is_int))
                        }
                        _ => None,
                    };
                    if let Some((els, rows, cols, _)) = slotc {
                        if self.arrayed_index <= 0 {
                            self.io_pending.items.push(IoItem::Cont {
                                els,
                                rows,
                                cols,
                                is_int: o[0].tag1 == 6,
                                // stock 11871 keys vecmat on the operand
                                // tag (VECTOR/MATRIX), not the shape;
                                // merged q14 (sw-163 replay rework owns
                                // this capture site).
                                vecmat: o[0].tag1 == 3 || o[0].tag1 == 4,
                            });
                        }
                        self.pc = pc0 + 1;
                        return true;
                    }
                }
                if o[0].qual == QUAL_SYT
                    && (1..=6).contains(&o[0].tag1)
                    && self.is_array_shaped(o[0].data as usize)
                    && (self.arrayed_index < 0
                        || ((o[0].tag1 == 3 || o[0].tag1 == 4)
                            && {
                                // stock replay_container_row: only an
                                // ARRAY-of-MATRIX/OF-VECTOR terminal
                                // replays through the container branch;
                                // a plain MATRIX never sits in a replay,
                                // and if one did it takes the ordinary
                                // per-element path (interp.c 11703-11712).
                                let s = o[0].data as usize;
                                self.ensure_container(s);
                                self.syt[s].aom || self.syt[s].aov
                            }))
                {
                    // Whole-container WRITE argument (stock XXAR capture:
                    // is_container / is_bit_array / is_char_array items).
                    // Stock whole_syt (interp.c 11703-11730): during an
                    // arrayed replay only the VECTOR/MATRIX-tagged (3/4)
                    // args — the array_of_matrix/array_of_vector row
                    // replay, bug id 59 — take the container branch, one
                    // element block per pass via resolve_container's
                    // arrayed slice (interp.c 2124-2161); plain/BIT/CHAR
                    // arrays fall through to the per-element path.
                    let syt = o[0].data as usize;
                    self.ensure_container(syt);
                    let vecmat = o[0].tag1 == 3 || o[0].tag1 == 4; // stock 11871
                    let item = match o[0].tag1 {
                        1 => {
                            let e = &self.syt[syt];
                            IoItem::BitArr {
                                els: e.bit_els.clone(),
                                width: self
                                    .sym_of(syt)
                                    .map(|s| s.bit_width)
                                    .filter(|w| *w > 0)
                                    .unwrap_or(1),
                            }
                        }
                        2 => {
                            let e = &self.syt[syt];
                            IoItem::ChrArr { els: e.char_els.clone() }
                        }
                        _ => {
                            let (els, rows, cols, _) = match self.resolve_container(&o[0], ins) {
                                Ok(t) => t,
                                Err(()) => {
                                    self.pc = pc0 + 1;
                                    return false;
                                }
                            };
                            IoItem::Cont {
                                els,
                                rows,
                                cols,
                                is_int: o[0].tag1 == 6,
                                vecmat,
                            }
                        }
                    };
                    self.io_pending.items.push(item);
                    self.pc = pc0 + 1;
                    return true;
                }
                let item = match self.capture_write_item(&o[0], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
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
                // Closes the most recently opened bracket. Call frames
                // perform the stock ASSIGN-form writeback first (the body
                // has already run: return pc == call pc + 1 == this pc).
                if self.io_pending.is_call && self.io_pending.active {
                    if !self.xxnd_call_writeback(ins) {
                        self.pc = pc0 + 1;
                        return false;
                    }
                }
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
                // Return from a PCAL/FCAL body whose end is the CLOS
                // (stock task_return_unwind + pc = call_pos + 1). A function
                // reaching CLOS without RTRN keeps stock's fixup-zero slot
                // only when ERR FIX would apply; single-task default applies
                // the fixup, i.e. the slot stays as-is here.
                if let Some(f) = self.call_stack.pop() {
                    self.pc = f.return_pc + 1;
                    self.branched = true;
                    return true;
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

            _ => return self.exec_h3b(ins),
        }
        true
    }

    // ================= H3b: containers, refs, class 1-6, proc/file =====


    /// XXAR plain-argument capture (resolve + class-6/tag-width/narrow rules).
    fn capture_write_item(&mut self, op: &HalmatOperand, ins: &HalmatInstr) -> Result<IoItem, ()> {
        let mut a = match self.resolve_operand(op, ins) {
            Ok(v) => v,
            Err(()) => return Err(()),
        };
        if matches!(a, Value::Sc(_)) && op.tag1 == 6 {
            let raw = if op.qual == QUAL_LIT {
                self.lits
                    .and_then(|l| l.entries.get(op.data as usize))
                    .map(|l| l.numeric)
            } else {
                Some(Scalar::to_double(to_scalar(&a)))
            };
            let raw = raw.unwrap_or(0.0);
            a = Value::Int(double_to_integer_wide(raw));
        }
        Ok(match a {
            Value::Str(s) => IoItem::St(s),
            Value::Sc(s) => IoItem::Sc(s),
            Value::Bits(b) => {
                let mut width = 32;
                if op.qual == QUAL_SYT {
                    if let Some(sym) = self.sym_of(op.data as usize) {
                        if sym.bit_width > 0 {
                            width = sym.bit_width;
                        }
                    }
                } else if op.qual == QUAL_VAC {
                    if let Some(VacSlot::Bi(_, w)) = self.vac.get(&(op.data as usize)) {
                        if *w > 0 {
                            width = *w;
                        }
                    }
                } else if op.qual == QUAL_XPT {
                    // Qualified-name item: declared width of the FIELD symbol
                    // (tint_null_terminal STATUS BIT(16) golden).
                    if let Some((_, field, _, _)) = h3ops2::xpt_slot(self, op) {
                        if let Some(sym) = self.sym_of(field) {
                            if sym.bit_width > 0 {
                                width = sym.bit_width;
                            }
                        }
                    }
                } else if op.qual == QUAL_LIT {
                    if let Some(lit) = self.lits.and_then(|l| l.entries.get(op.data as usize)) {
                        if lit.kind == LitType::Bit && lit.bit_width > 0 {
                            width = lit.bit_width;
                        }
                    }
                }
                IoItem::Bi(b, width)
            }
            Value::Int(iv) => {
                let mut ival = iv;
                let mut is_double_integer = false;
                if op.qual == QUAL_SYT {
                    if let Some(sym) = self.sym_of(op.data as usize) {
                        if sym.flags & HALMAT_SYM_FLAG_DOUBLE != 0 {
                            is_double_integer = true;
                        }
                    }
                }
                if !is_double_integer && op.qual != QUAL_LIT {
                    ival = (ival as u16 as i16) as i32;
                }
                IoItem::Int(ival)
            }
        })
    }
    /// xint_offset_run (interp.c): INITIAL array literal run.
    fn xint_offset_run(&mut self, ins: &HalmatInstr) -> bool {
        let pc0 = self.pc;
        let mut want_double = false;
        if self.stri_target_syt < HALMAT_SYT_MAX {
            if let Some(dsym) = self.sym_of(self.stri_target_syt) {
                if dsym.flags & HALMAT_SYM_FLAG_DOUBLE != 0 {
                    want_double = true;
                }
            }
        }
        let o = &ins.operands;
        let run_count = if o[1].tag1 > 0 { o[1].tag1 as i32 } else { 1 };
        for k in 0..run_count {
            let mut lit_op = o[1];
            lit_op.data = (o[1].data as u32 + k as u32) as u16;
            let mut rv = match self.resolve_operand(&lit_op, ins) {
                Ok(v) => v,
                Err(()) => return false,
            };
            if want_double {
                if let Value::Sc(s) = rv {
                    if !s.double_precision {
                        if let Some(lit) =
                            self.lits.and_then(|l| l.entries.get(lit_op.data as usize))
                        {
                            rv = Value::Sc(Scalar::from_ibm_words(
                                lit.msw,
                                lit.lsw,
                                true,
                            ));
                        }
                    }
                }
            }
            let mut off_op = o[0];
            off_op.data = (o[0].data as u32 + k as u32) as u16;
            // write_destination through the OFFSET qualifier: element at
            // (offset + k) of the STRI-marked array.
            let syt = self.stri_target_syt;
            if syt >= HALMAT_SYT_MAX {
                self.fail(ins, "xINT OFFSET run without a STRI target".into());
                return false;
            }
            self.ensure_container(syt);
            let idx = off_op.data as i64 + 0; // OFFSET literal is the element index
            let _ = idx;
            self.arrayed_index = off_op.data as i32;
            let ok = self.write_destination(&HalmatOperand {
                qual: QUAL_SYT,
                tag1: 0,
                tag2: 0,
                data: syt as u16,
                ..Default::default()
            }, &rv, ins);
            self.arrayed_index = -1;
            if !ok {
                let _ = pc0;
                return false;
            }
        }
        true
    }

    /// ensure_container (interp.c): materialize element storage from symtab.
    fn ensure_container(&mut self, syt: usize) {
        if self.syt[syt].el_count > 0 {
            return;
        }
        let Some(sym) = self.sym_of(syt) else { return };
        let (class, shape, rows, cols, dimc, dims, bw) = (
            sym.hal_class,
            sym.shape,
            sym.rows,
            sym.cols,
            sym.array_dim_count,
            sym.array_dims,
            sym.bit_width,
        );
        let e = &mut self.syt[syt];
        // Stock ensure_container (interp.c 1819-1835): an `ARRAY(*)`
        // assumed-size parameter (negative dim sentinel, e.g. vsum's
        // VSUM param V dims=[-4]) has NO size of its own — left entirely
        // unallocated; bind_call_argument sizes it from the caller's
        // actual argument (interp.c 2439-2456). prod_count's `> 0`
        // filter would otherwise allocate 1*cols elements and the bind
        // then fails on the bogus shape mismatch.
        if shape == SymShape::Array && dimc >= 1 && dims[0] < 0 {
            return;
        }
        match class {
            1 => {
                // ensure_container class-1 (stock): element count is the
                // array dimension product ONLY (per-element bit width is
                // sym.bit_width, never multiplied in).
                let n = if dimc == 2 && dims[0] > 0 && dims[1] > 0 {
                    (dims[0] * dims[1]) as usize
                } else if dimc >= 1 && dims[0] > 0 {
                    dims[0] as usize
                } else {
                    Self::prod_count(dimc, &dims, 1)
                };
                e.bit_els = vec![0u32; n];
                e.el_count = n;
                e.cols = cols;
            }
            2 => {
                let n = if dimc == 2 && dims[0] > 0 && dims[1] > 0 {
                    (dims[0] * dims[1]) as usize
                } else if dimc >= 1 && dims[0] > 0 {
                    dims[0] as usize
                } else {
                    Self::prod_count(dimc, &dims, 1)
                };
                let w = if bw > 0 { bw as usize } else { 1 };
                e.char_els = vec![vec![b' '; w]; n];
                e.el_count = n;
                e.cols = cols;
            }
            3 => {
                match shape {
                    SymShape::Matrix => {
                        e.rows = rows;
                        e.cols = cols;
                        let n = (rows.max(0) * cols.max(0)) as usize;
                        e.els = vec![Scalar::zero(false); n];
                        e.el_count = n;
                    }
                    SymShape::Array if dimc == 1 && dims[0] > 0 && rows > 0 && cols > 0 => {
                        // ARRAY(n) MATRIX(r,c) — the shape this symtab format
                        // actually encodes (outer length in EXT_ARRAY, the
                        // element MATRIX's own r,c in SYM_LENGTH, matching
                        // stock symtab.c's packing): stock ensure_container's
                        // ARRAY-of-MATRIX arm (interp.c 1736-1767), which
                        // keeps rows/cols at their per-element MATRIX meaning
                        // and threads the outer length via array_len.
                        e.aom = true;
                        e.array_len = dims[0];
                        e.rows = rows;
                        e.cols = cols;
                        let n = (dims[0] * rows * cols).max(0) as usize;
                        e.els = vec![Scalar::zero(false); n];
                        e.el_count = n;
                    }
                    SymShape::Array if dimc >= 3 => {
                        // ARRAY OF MATRIX: dims = [len, rows, cols]
                        e.aom = true;
                        e.array_len = dims[0];
                        e.rows = dims[1];
                        e.cols = dims[2];
                        let n = (dims[0] * dims[1] * dims[2]).max(0) as usize;
                        e.els = vec![Scalar::zero(false); n];
                        e.el_count = n;
                    }
                    _ => {
                        let n = Self::prod_count(dimc, &dims, 1);
                        e.els = vec![Scalar::zero(false); n];
                        e.el_count = n;
                    }
                }
            }
            4 => {
                match shape {
                    SymShape::Vector => {
                        e.cols = cols;
                        let n = cols.max(0) as usize;
                        e.els = vec![Scalar::zero(false); n];
                        e.el_count = n;
                    }
                    SymShape::Array if dimc == 2 => {
                        // ARRAY OF VECTOR: dims = [len, elen]
                        e.aov = true;
                        e.array_len = dims[0];
                        e.cols = dims[1];
                        let n = (dims[0] * dims[1]).max(0) as usize;
                        e.els = vec![Scalar::zero(false); n];
                        e.el_count = n;
                    }
                    SymShape::Array if dimc == 1 && cols > 0 && dims[0] > 0 => {
                        // ARRAY(n) VECTOR(m) (stock 1707-1739): stored
                        // row-major n*m, rows=n/cols=m so DSUB's rows>0
                        // logic and the ADLP-replay slice in
                        // resolve_container/store_container_dest apply.
                        // The old fall-through sized it dims[0] only,
                        // discarding the vector's m components (3x
                        // undersize, stock's exact prior-bug comment).
                        e.aov = true;
                        e.rows = dims[0];
                        e.cols = cols;
                        let n = (dims[0] * cols).max(0) as usize;
                        e.els = vec![Scalar::zero(false); n];
                        e.el_count = n;
                    }
                    _ => {
                        let n = Self::prod_count(dimc, &dims, cols.max(1) as usize);
                        e.els = vec![Scalar::zero(false); n];
                        e.el_count = n;
                    }
                }
            }
            _ => {
                // class 5/6 arrays. A genuinely 2-D ARRAY(r,c) is stored
                // row-major with rows/cols set (stock ensure_container
                // 1766-1793), which is what lets DSUB's rows>0 matrix
                // logic address it as X(row,col) / X$(row,*). 3-D and
                // beyond keep the flat product form.
                if shape == SymShape::Array && dimc == 2 && dims[0] > 0 && dims[1] > 0 {
                    e.rows = dims[0];
                    e.cols = dims[1];
                    e.el_count = (dims[0] * dims[1]) as usize;
                    e.els = vec![Scalar::zero(false); e.el_count];
                    return;
                }
                let n = Self::prod_count(dimc, &dims, cols.max(1) as usize);
                e.els = vec![Scalar::zero(false); n];
                e.el_count = n;
            }
        }
    }

    /// Real-store element write for the h3c INITIAL arms (STRI/xint run,
    /// MINT/VINT). Pre-merge H3c kept a side store (sc.containers) that
    /// nothing read once H3b's SYT container landed; writes go straight
    /// to the SYT entry now.
    pub(super) fn init_container_elem(&mut self, syt: usize, idx: usize, v: &Value) {
        self.ensure_container(syt);
        let e = &mut self.syt[syt];
        match v {
            Value::Bits(b) => {
                if idx >= e.bit_els.len() {
                    e.bit_els.resize(idx + 1, 0);
                }
                e.el_count = e.el_count.max(e.bit_els.len());
                e.bit_els[idx] = *b;
            }
            Value::Str(s) => {
                if idx >= e.char_els.len() {
                    e.char_els.resize(idx + 1, Vec::new());
                }
                e.el_count = e.el_count.max(e.char_els.len());
                e.char_els[idx] = s.clone();
            }
            _ => {
                let s = to_scalar(v);
                if idx >= e.els.len() {
                    e.els.resize(idx + 1, Scalar::zero(false));
                }
                e.el_count = e.els.len();
                e.els[idx] = s;
            }
        }
    }

    pub(super) fn container_scalars(&mut self, syt: usize) -> Vec<Scalar> {
        self.ensure_container(syt);
        self.syt[syt].els.clone()
    }

    fn prod_count(dimc: i32, dims: &[i32; 4], fallback: usize) -> usize {
        if dimc <= 0 {
            return fallback;
        }
        let mut n: i64 = 1;
        for d in dims[..dimc as usize].iter() {
            if *d > 0 {
                n *= *d as i64;
            }
        }
        n.max(0) as usize
    }

    fn read_container_elem(&self, syt: usize, idx: usize) -> Value {
        let e = &self.syt[syt];
        if !e.bit_els.is_empty() {
            return Value::Bits(e.bit_els[idx % e.bit_els.len()]);
        }
        if !e.char_els.is_empty() {
            return Value::Str(
                e.char_els.get(idx % e.char_els.len()).cloned().unwrap_or_default(),
            );
        }
        let s = e.els.get(idx % e.els.len().max(1)).copied().unwrap_or(Scalar::zero(false));
        match self.sym_of(syt).map(|x| x.hal_class) {
            Some(6) => Value::Int(Scalar::to_integer(s)),
            _ => Value::Sc(s),
        }
    }

    fn write_container_element(&mut self, syt: usize, idx: usize, val: &Value, ins: &HalmatInstr) {
        self.ensure_container(syt);
        let class = self.sym_of(syt).map(|s| s.hal_class).unwrap_or(0);
        let flags = self.sym_of(syt).map(|s| s.flags).unwrap_or(0);
        let bw = self.sym_of(syt).map(|s| s.bit_width).unwrap_or(0);
        // precompute inputs so the entry borrow stays exclusive
        let bits_in = match val {
            Value::Bits(b) => {
                let mask = if bw >= 32 || bw <= 0 { 0xFFFFFFFFu32 } else { (1u32 << bw) - 1 };
                Some(*b & mask)
            }
            _ => None,
        };
        let int_in = self.coerce_int_precision(syt, to_int(val));
        let mut sv = to_scalar(val);
        if class == 5 || class == 3 || class == 4 {
            if flags & (HALMAT_SYM_FLAG_SINGLE | HALMAT_SYM_FLAG_DOUBLE) != 0 {
                let want_double = flags & HALMAT_SYM_FLAG_DOUBLE != 0;
                if sv.double_precision != want_double {
                    sv = scale_precision(sv, want_double);
                }
            }
        }
        let e = &mut self.syt[syt];
        if !e.bit_els.is_empty() {
            match bits_in {
                Some(b) => {
                    let n = e.bit_els.len();
                    e.bit_els[idx % n] = b;
                }
                None => self.fail(ins, "cannot assign a non-BIT value to a BIT array element".into()),
            }
            return;
        }
        if !e.char_els.is_empty() {
            match val {
                Value::Str(s) => {
                    let n = e.char_els.len();
                    e.char_els[idx % n] = s.clone();
                }
                _ => self.fail(
                    ins,
                    "cannot assign a non-CHARACTER value to a CHARACTER array element".into(),
                ),
            }
            return;
        }
        if idx >= e.els.len() {
            self.fail(ins, format!("container element index {idx} out of range"));
            return;
        }
        if class == 6 {
            e.els[idx] = Scalar::from_integer(int_in, false);
            return;
        }
        e.els[idx] = sv;
    }

    /// Bitpart extraction: declared-width bits are right-justified in the
    /// storage word; position is 1-based from the MSB of the declaration.
    fn bitpart_raw(&self, syt: usize, arr: i32) -> (u32, i32) {
        let e = &self.syt[syt];
        let decl = self.sym_of(syt).map(|s| s.bit_width).unwrap_or(0);
        // stock bitpart read (interp.c 1016-1032): only a NON-negative
        // array offset reads a bit element; -1 (scalar base) reads the
        // target's current scalar raw — never ensure_container's
        // zero-filled bit_els[0], which shadows a scalar bit_value.
        if arr >= 0 && !e.bit_els.is_empty() {
            let i = (arr.max(0) as usize) % e.bit_els.len();
            return (e.bit_els[i], if decl > 0 { decl } else { 32 });
        }
        match e.kind {
            SytKind::Bit => (e.bit_value, if decl > 0 { decl } else { 32 }),
            SytKind::Int => (e.value as u32, if decl > 0 { decl } else { 16 }),
            _ => (0, 32),
        }
    }

    fn bitpart_read(&self, syt: usize, position: i32, width: i32, arr: i32) -> u32 {
        let (raw, decl) = self.bitpart_raw(syt, arr);
        let shift = (decl - (position - 1) - width).max(0) as u32;
        let mask = if width >= 32 { 0xFFFFFFFFu32 } else { (1u32 << width) - 1 };
        (raw >> shift) & mask
    }

    fn bitpart_write(&mut self, syt: usize, position: i32, width: i32, arr: i32, bits: u32) {
        let (raw, decl) = self.bitpart_raw(syt, arr);
        let shift = (decl - (position - 1) - width).max(0) as u32;
        let mask = if width >= 32 { 0xFFFFFFFFu32 } else { (1u32 << width) - 1 };
        let nr = (raw & !(mask << shift)) | ((bits & mask) << shift);
        let e = &mut self.syt[syt];
        if !e.bit_els.is_empty() {
            let i = (arr.max(0) as usize) % e.bit_els.len();
            e.bit_els[i] = nr;
        } else if e.kind == SytKind::Int {
            e.value = nr as i32;
        } else {
            e.kind = SytKind::Bit;
            e.bit_value = nr;
        }
    }

    /// resolve_container (interp.c): elements + shape for a whole vector/
    /// matrix/array operand (owned copy).
    fn resolve_container(
        &mut self,
        op: &HalmatOperand,
        ins: &HalmatInstr,
    ) -> Result<(Vec<Scalar>, i32, i32, bool), ()> {
        if op.qual == QUAL_SYT {
            let syt = op.data as usize;
            if !self.is_array_shaped(syt) && syt < HALMAT_SYT_MAX {
                // plain scalar as a 1-element container
                let v = Self::read_syt(&self.syt[syt]);
                return Ok((vec![to_scalar(&v)], 0, 1, false));
            }
            self.ensure_container(syt);
            // resolve_container QUAL_SYT arrayed replay, AOM branch
            // (sw-163, interp.c 2124-2161): mid ADLP/DLPE replay an
            // ARRAY-of-MATRIX operand resolves to just the ONE matrix
            // block at the current arrayed_index, not the whole flat
            // container (aov branch below is sw-165's is_int form).
            if self.arrayed_index >= 0 {
                let (aom, rows, cols, array_len) = {
                    let e = &self.syt[syt];
                    (e.aom, e.rows, e.cols, e.array_len)
                };
                if aom && array_len > 0 {
                    let block = (rows.max(0) * cols.max(0)) as usize;
                    let i = (self.arrayed_index as usize) % array_len as usize;
                    let e = &self.syt[syt];
                    let s = e.els[i * block..(i + 1) * block].to_vec();
                    return Ok((s, rows, cols, false));
                }
            }
            let is_int = self.sym_of(syt).map(|s| s.hal_class == 6).unwrap_or(false);
            if self.syt[syt].aov && self.arrayed_index >= 0 && self.syt[syt].rows > 0 {
                // Stock 2122-2138: an ARRAY-of-VECTOR operand mid
                // ADLP/DLPE replay resolves to just the VECTOR at the
                // current arrayed_index, not the whole container.
                let e = &self.syt[syt];
                let i = (self.arrayed_index as usize) % (e.rows.max(1) as usize);
                let c = e.cols.max(0) as usize;
                let lo = (i * c).min(e.els.len());
                let hi = (lo + c).min(e.els.len());
                return Ok((e.els[lo..hi].to_vec(), 0, e.cols, is_int));
            }
            let e = &self.syt[syt];
            Ok((e.els.clone(), e.rows, e.cols, is_int))
        } else if op.qual == QUAL_XPT {
            // resolve_container QUAL_XPT (interp.c 2172-2190): a qualified
            // structure-field reference whose terminal is itself
            // VECTOR/MATRIX-shaped resolves to that field's own shadow
            // entry with the ordinary elements/rows/cols shape.
            let Some(k) = self.xpt_shadow(op, ins) else {
                return Err(());
            };
            let is_int = self.sym_of(k.1).map(|s| s.hal_class == 6).unwrap_or(false);
            let sh = &self.struct_fields[&k];
            Ok((sh.elements.clone(), sh.entry.rows, sh.entry.cols, is_int))
        } else if op.qual == QUAL_VAC {
            // h3lite DSUB '*' row-slice ref (DsubRef::Row in the refs
            // map, no vac slot): a whole-container consumer (xADD,
            // BFNC container selectors) materializes the contiguous
            // run — stock 7179-7211 leaves such a slice in the VAC as a
            // container result, this tier stores the run lazily instead.
            // Bounds mirror stock's vac-ref resolve (interp.c 982-990):
            // ref SYT >= HALMAT_SYT_MAX is only legal for this tier's
            // synthetic materialized-column keys (storage lives in
            // h3l.els, same dual read as h3lite's xxar row-capture hook
            // 375-382); anything else unresolved is a BOUNDS abort
            // ("out of range" stock messages), never an index panic.
            if let Some(h3lite::DsubRef::Row { syt, base, count }) = self.h3l.refs.get(&(op.data as usize)) {
                let (syt, base, count) = (*syt, *base, *count);
                let mut els: Vec<Scalar> = Vec::with_capacity(count);
                for i in 0..count {
                    if syt < HALMAT_SYT_MAX {
                        match self.syt.get(syt) {
                            Some(e)
                                if !e.els.is_empty()
                                    || !e.bit_els.is_empty()
                                    || !e.char_els.is_empty() =>
                            {
                                els.push(to_scalar(&self.read_container_elem(syt, base + i)))
                            }
                            _ => {
                                self.fail(ins, "subscript reference out of range".into());
                                return Err(());
                            }
                        }
                    } else {
                        match self.h3l.els.get(&syt).and_then(|e| e.get(base + i)) {
                            Some(v) => els.push(to_scalar(v)),
                            None => {
                                self.fail(ins, "VAC subscript reference SYT out of range".into());
                                return Err(());
                            }
                        }
                    }
                }
                return Ok((els, 0, count as i32, false));
            }
            match self.vac.get(&(op.data as usize)) {
                Some(VacSlot::Cont { els, rows, cols, is_int })
                | Some(VacSlot::CRef { els, rows, cols, is_int, .. }) => {
                    Ok((els.clone(), *rows, *cols, *is_int))
                }
                Some(VacSlot::Ref(syt, off)) => {
                    let (syt, off) = (*syt, *off);
                    let v = self.read_container_elem(syt, off);
                    Ok((vec![to_scalar(&v)], 0, 1, matches!(v, Value::Int(_))))
                }
                _ => {
                    self.fail(ins, "container operand expected (not a plain value)".into());
                    Err(())
                }
            }
        } else {
            self.fail(ins, "H3b: container operand qualifier not ported".into());
            Err(())
        }
    }

    /// resolve_xpt_field (interp.c 787-866) on the port's shadow store:
    /// key from the EXTN slot (mid-path included, seam 1), lazily shape-
    /// allocating an untouched terminal from its symtab entry — VECTOR
    /// (813-822), plain MATRIX (823-835) and ARRAY-of-MATRIX (836-855)
    /// terminals, exactly stock's three branches.
    pub(crate) fn xpt_shadow(&mut self, op: &HalmatOperand, ins: &HalmatInstr) -> Option<FieldKey> {
        let (base, field, copy, mid) = match h3ops2::xpt_slot(self, op) {
            Some(t) => t,
            None => {
                self.fail(ins, "XPT operand does not reference an EXTN result".into());
                return None;
            }
        };
        let key = (base, field, copy, mid);
        let fsym = self.sym_of(field).cloned();
        let sh = self.struct_fields.entry(key.clone()).or_default();
        if sh.elements.is_empty() {
            if let Some(fsym) = fsym.as_ref() {
                let (rows, cols, dimc, dims, class, shape) = (
                    fsym.rows,
                    fsym.cols,
                    fsym.array_dim_count,
                    fsym.array_dims,
                    fsym.hal_class,
                    fsym.shape,
                );
                use crate::symtab::SymShape;
                if class == 4 && cols > 0 {
                    sh.elements = vec![Scalar::zero(false); cols as usize];
                    sh.cols = cols;
                    sh.entry.rows = 0;
                    sh.entry.cols = cols;
                    sh.entry.el_count = cols as usize;
                } else if class == 3 && matches!(shape, SymShape::Matrix) && rows > 0 && cols > 0 {
                    let n = (rows * cols) as usize;
                    sh.elements = vec![Scalar::zero(false); n];
                    sh.cols = cols;
                    sh.entry.rows = rows;
                    sh.entry.cols = cols;
                    sh.entry.el_count = n;
                } else if class == 3
                    && matches!(shape, SymShape::Array)
                    && dimc == 1
                    && rows > 0
                    && cols > 0
                    && dims[0] > 0
                {
                    // ARRAY(n) MATRIX(r,c) terminal: array_len separate
                    // from rows/cols (state.h array_of_matrix comment).
                    let n = (dims[0] * rows * cols) as usize;
                    sh.elements = vec![Scalar::zero(false); n];
                    sh.cols = cols;
                    sh.entry.aom = true;
                    sh.entry.array_len = dims[0];
                    sh.entry.rows = rows;
                    sh.entry.cols = cols;
                    sh.entry.el_count = n;
                }
            }
        }
        Some(key)
    }

    fn store_container_result(&mut self, vac_index: usize, els: Vec<Scalar>, rows: i32, cols: i32) {
        self.vac.insert(vac_index, VacSlot::Cont { els, rows, cols, is_int: false });
    }

    /// MASN/VASN destination store: whole SYT array, VAC container, or
    /// writable container-ref scatter.
    fn store_container_dest(
        &mut self,
        op: &HalmatOperand,
        els: Vec<Scalar>,
        rows: i32,
        cols: i32,
        ins: &HalmatInstr,
    ) -> bool {
        if op.qual == QUAL_VAC {
            let slot = op.data as usize;
            if let Some(VacSlot::CRef { wref, .. }) = self.vac.get(&slot) {
                let (wsyt, off, stride) = *wref;
                self.ensure_container(wsyt);
                let count = els.len();
                {
                    let e = &mut self.syt[wsyt];
                    for k in 0..count {
                        let i = off + k * stride;
                        if i < e.els.len() {
                            e.els[i] = els[k];
                        }
                    }
                }
                let (er, ec) = {
                    let e = &self.syt[wsyt];
                    (e.rows, e.cols)
                };
                let _ = (er, ec);
                self.vac.insert(slot, VacSlot::CRef { els, rows, cols, is_int: false, wref: (wsyt, off, stride) });
                return true;
            }
            self.store_container_result(slot, els, rows, cols);
            return true;
        }
        if op.qual == QUAL_XPT {
            // MASNP/VASNOP qualified structure-field receiver (interp.c
            // 7900-7955): write the source container straight into the ONE
            // target field's shadow storage; an ARRAY-of-MATRIX terminal's
            // declared shape is fixed and must not be clobbered by the
            // source's own rows/cols metadata (7926-7949).
            let Some(k) = self.xpt_shadow(op, ins) else {
                return false;
            };
            let n_src = els.len();
            let sh = self.struct_fields.get_mut(&k).unwrap();
            if sh.elements.len() != n_src {
                sh.elements = vec![Scalar::zero(false); n_src];
                sh.entry.el_count = n_src;
            }
            for (d, s) in sh.elements.iter_mut().zip(els.iter()) {
                *d = *s;
            }
            if !sh.entry.aom {
                sh.entry.rows = rows;
                sh.entry.cols = cols;
                sh.cols = cols;
            }
            return true;
        }
        if op.qual == QUAL_SYT {
            let syt = op.data as usize;
            self.ensure_container(syt);
            let flags = self.sym_of(syt).map(|s| s.flags).unwrap_or(0);
            let e = &mut self.syt[syt];
            if e.aov && self.arrayed_index >= 0 && e.rows > 0 {
                // Stock MASN/VASN AOV destination mid ADLP/DLPE replay
                // (interp.c 7961-7980): write just the current
                // arrayed_index' own VECTOR(cols); plain memcpy, no
                // precision scaling (stock breaks before that block).
                if els.len() != e.cols as usize {
                    self.fail(ins, "cannot assign container of wrong shape".into());
                    return false;
                }
                let i = (self.arrayed_index as usize) % (e.rows.max(1) as usize);
                let c = e.cols as usize;
                for k in 0..els.len() {
                    let at = i * c + k;
                    if at < e.els.len() {
                        e.els[at] = els[k];
                    }
                }
                return true;
            }
            if e.els.len() != els.len() {
                self.fail(ins, "cannot assign container of wrong shape".into());
                return false;
            }
            let want_double = flags & HALMAT_SYM_FLAG_DOUBLE != 0;
            let scaled = flags & (HALMAT_SYM_FLAG_SINGLE | HALMAT_SYM_FLAG_DOUBLE) != 0;
            for k in 0..els.len() {
                e.els[k] = if scaled { scale_precision(els[k], want_double) } else { els[k] };
            }
            if rows > 0 {
                e.rows = rows;
            }
            if cols > 0 {
                e.cols = cols;
            }
            return true;
        }
        self.fail(ins, "H3b: container destination qualifier not ported".into());
        false
    }

    // ---- subprograms ----

    /// precompute_subprograms: PDEF/FDEF bodies + body-skip CLOS targets.
    fn precompute_subprograms(&mut self) {
        let n = self.prog.instrs.len();
        let mut stack: Vec<usize> = Vec::new();
        for i in 0..n {
            let ins = &self.prog.instrs[i];
            match ins.opcode {
                OP_PDEF | OP_FDEF => {
                    if ins.operand_count == 1 && ins.operands[0].qual == QUAL_SYT {
                        let sym = ins.operands[0].data as usize;
                        if sym < HALMAT_SYT_MAX {
                            self.symbol_def_pos[sym] = i;
                        }
                        stack.push(sym);
                    }
                }
                OP_CLOS => {
                    // A bare CLOS closes the innermost open definition.
                    // CLOS carrying an UPDATE-label operand (0x42) is a
                    // statement marker, not a close.
                    let is_marker = ins.operand_count == 1
                        && ins.operands[0].qual == QUAL_SYT
                        && self.sym_of(ins.operands[0].data as usize).map(|s| s.hal_class == 0x42).unwrap_or(false);
                    if !is_marker {
                        if let Some(sym) = stack.pop() {
                            if sym < HALMAT_SYT_MAX && self.symbol_def_pos[sym] != NO_TARGET {
                                let dp = self.symbol_def_pos[sym];
                                self.def_clos_target[dp] = i + 1;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn resolve_call_target(&self, sym: u16) -> usize {
        if let Some(e) = self.sym_of(sym as usize) {
            if e.hal_class == 0x45 && e.sym_ptr > 0 && (e.sym_ptr as usize) < HALMAT_SYT_MAX {
                return e.sym_ptr as usize;
            }
        }
        sym as usize
    }

    fn resolve_param_syt(&self, callee_syt: usize, i: u8) -> usize {
        if let Some(e) = self.sym_of(callee_syt) {
            if e.sym_ptr > 0 && (e.sym_ptr as usize) < HALMAT_SYT_MAX {
                return e.sym_ptr as usize + i as usize;
            }
        }
        callee_syt + 1 + i as usize
    }

    /// bind_call_argument: copy a captured item into the parameter slot.
    fn bind_call_argument(&mut self, item: IoItem, param_syt: usize, ins: &HalmatInstr) -> bool {
        if param_syt >= HALMAT_SYT_MAX {
            self.fail(ins, "too many call arguments".into());
            return false;
        }
        match item {
            IoItem::Cont { els, rows, cols, .. } => {
                self.ensure_container(param_syt);
                let flags = self.sym_of(param_syt).map(|s| s.flags).unwrap_or(0);
                let to_double = flags & HALMAT_SYM_FLAG_DOUBLE != 0;
                let scaled = flags & (HALMAT_SYM_FLAG_SINGLE | HALMAT_SYM_FLAG_DOUBLE) != 0;
                let pe = &mut self.syt[param_syt];
                if pe.els.is_empty() {
                    pe.els = vec![Scalar::zero(to_double); els.len()];
                    pe.el_count = els.len();
                } else if els.len() != pe.el_count {
                    self.fail(ins, format!(
                        "procedure/function call: MATRIX/VECTOR/ARRAY argument shape does not match parameter {param_syt}"
                    ));
                    return false;
                }
                for k in 0..els.len() {
                    pe.els[k] = if scaled { scale_precision(els[k], to_double) } else { els[k] };
                }
                if rows > 0 { pe.rows = rows; }
                if cols > 0 { pe.cols = cols; }
                true
            }
            IoItem::BitArr { els, width } => {
                let pe = &mut self.syt[param_syt];
                pe.bit_els = els;
                pe.cols = width;
                pe.el_count = pe.bit_els.len();
                true
            }
            IoItem::ChrArr { els } => {
                let pe = &mut self.syt[param_syt];
                pe.char_els = els;
                pe.el_count = pe.char_els.len();
                true
            }
            other => {
                let v = match other {
                    IoItem::Int(i) => Value::Int(i),
                    IoItem::Sc(s) => Value::Sc(s),
                    IoItem::St(s) => Value::Str(s),
                    IoItem::Bi(b, _) => Value::Bits(b),
                    _ => Value::Int(0),
                };
                let mut e = self.syt[param_syt].clone();
                if !self.write_syt_entry(param_syt, &mut e, &v) {
                    self.fail(ins, "cannot bind call argument of the wrong kind".into());
                    return false;
                }
                self.syt[param_syt] = e;
                true
            }
        }
    }

    /// XXND ASSIGN writeback for call frames.
    fn xxnd_call_writeback(&mut self, ins: &HalmatInstr) -> bool {
        let target = self.resolve_call_target(self.io_pending.call_target);
        let count = self.io_pending.items.len();
        let mut pos: u8 = 0;
        for i in 0..count {
            let param_syt = self.resolve_param_syt(target, pos);
            pos += 1;
            let (is_assign, dest) = match self.io_pending.call_meta.get(i) {
                Some(m) => *m,
                None => continue,
            };
            if !is_assign {
                continue;
            }
            if self.is_array_shaped(param_syt) {
                if dest.qual != QUAL_SYT {
                    self.fail(ins, "ASSIGN: whole-ARRAY receiver must be a plain SYT variable".into());
                    return false;
                }
                let dest_syt = dest.data as usize;
                self.ensure_container(param_syt);
                self.ensure_container(dest_syt);
                let (pn, dn) = {
                    (self.syt[param_syt].el_count, self.syt[dest_syt].el_count)
                };
                if pn != dn {
                    self.fail(ins, format!("ASSIGN: whole-ARRAY shape mismatch ({pn} vs {dn} elements)"));
                    return false;
                }
                let (p_els, p_bits, p_chr, rows, cols) = {
                    let pe = &self.syt[param_syt];
                    (pe.els.clone(), pe.bit_els.clone(), pe.char_els.clone(), pe.rows, pe.cols)
                };
                let de = &mut self.syt[dest_syt];
                if !p_bits.is_empty() {
                    de.bit_els = p_bits;
                } else if !p_chr.is_empty() {
                    de.char_els = p_chr;
                } else if !p_els.is_empty() {
                    de.els = p_els;
                    de.rows = rows;
                    de.cols = cols;
                } else {
                    self.fail(ins, "ASSIGN: whole-ARRAY receiver's storage kind doesn't match the parameter's".into());
                    return false;
                }
                continue;
            }
            let pop = HalmatOperand { qual: QUAL_SYT, tag1: 0, tag2: 0, data: param_syt as u16, ..Default::default() };
            let v = match self.resolve_operand(&pop, ins) {
                Ok(v) => v,
                Err(()) => return false,
            };
            if !self.write_destination(&dest, &v, ins) {
                return false;
            }
        }
        true
    }

    // ---- stdin read primitives (device 5; stock fgetc_refill over a buffer) ----

    fn stdin_get(&mut self) -> Option<u8> {
        if self.stdin_pos < self.stdin_data.len() {
            let c = self.stdin_data[self.stdin_pos];
            self.stdin_pos += 1;
            Some(c)
        } else {
            None
        }
    }

    fn stdin_unget(&mut self) {
        if self.stdin_pos > 0 {
            self.stdin_pos -= 1;
        }
    }

    fn stdin_skip_ws(&mut self) -> Option<u8> {
        loop {
            match self.stdin_get() {
                Some(c) if (c as char).is_ascii_whitespace() => {}
                other => return other,
            }
        }
    }

    fn discard_to_eol(&mut self) {
        while let Some(c) = self.stdin_get() {
            if c == b'\n' {
                return;
            }
        }
    }

    /// read_skip_separator: DATA / NULL(',') / TERMINATE(';').
    fn read_skip_separator(&mut self, require_separator: bool) -> u8 {
        let mut c = self.stdin_skip_ws();
        if require_separator && c == Some(b',') {
            c = self.stdin_skip_ws();
        }
        if c == Some(b';') {
            self.stdin_unget();
            return 1; // TERMINATE
        }
        if c == Some(b',') {
            self.stdin_unget();
            return 2; // NULL
        }
        if c.is_some() {
            self.stdin_unget();
        }
        0 // DATA
    }

    /// C `fscanf %lf` subset: [+-]digits[.digits][Ee[+-]digits].
    fn stdin_fscanf_lf(&mut self) -> Option<f64> {
        let start = self.stdin_pos;
        // stdin_skip_ws CONSUMES the first non-ws char; put it back so the
        // peek-based scanner below sees it.
        if self.stdin_skip_ws().is_some() {
            self.stdin_unget();
        }
        let mut s: Vec<u8> = Vec::new();
        let mut digits = false;
        if let Some(c) = self.stdin_peek() {
            if c == b'+' || c == b'-' {
                s.push(c);
                self.stdin_pos += 1;
            }
        }
        while let Some(c) = self.stdin_peek() {
            if c.is_ascii_digit() {
                s.push(c);
                digits = true;
                self.stdin_pos += 1;
            } else {
                break;
            }
        }
        if self.stdin_peek() == Some(b'.') {
            s.push(b'.');
            self.stdin_pos += 1;
            while let Some(c) = self.stdin_peek() {
                if c.is_ascii_digit() {
                    s.push(c);
                    digits = true;
                    self.stdin_pos += 1;
                } else {
                    break;
                }
            }
        }
        if !digits {
            self.stdin_pos = start;
            return None;
        }
        if matches!(self.stdin_peek(), Some(b'E') | Some(b'e')) {
            let save = self.stdin_pos;
            s.push(b'E');
            self.stdin_pos += 1;
            if matches!(self.stdin_peek(), Some(b'+') | Some(b'-')) {
                s.push(self.stdin_data[self.stdin_pos]);
                self.stdin_pos += 1;
            }
            let mut ed = false;
            while let Some(c) = self.stdin_peek() {
                if c.is_ascii_digit() {
                    s.push(c);
                    ed = true;
                    self.stdin_pos += 1;
                } else {
                    break;
                }
            }
            if !ed {
                self.stdin_pos = save;
            }
        }
        String::from_utf8(s).ok()?.parse::<f64>().ok()
    }

    fn stdin_peek(&self) -> Option<u8> {
        self.stdin_data.get(self.stdin_pos).copied()
    }

    /// C `fscanf %ld`: [+-]digits.
    fn stdin_fscanf_ld(&mut self) -> Option<i64> {
        let start = self.stdin_pos;
        if self.stdin_skip_ws().is_some() {
            self.stdin_unget();
        }
        let mut s: Vec<u8> = Vec::new();
        if let Some(c) = self.stdin_peek() {
            if c == b'+' || c == b'-' {
                s.push(c);
                self.stdin_pos += 1;
            }
        }
        while let Some(c) = self.stdin_peek() {
            if c.is_ascii_digit() {
                s.push(c);
                self.stdin_pos += 1;
            } else {
                break;
            }
        }
        if s.iter().all(|c| !c.is_ascii_digit()) {
            self.stdin_pos = start;
            return None;
        }
        String::from_utf8(s).ok()?.parse::<i64>().ok()
    }

    /// C `fscanf %1023s`.
    fn stdin_fscanf_s(&mut self) -> Option<Vec<u8>> {
        if self.stdin_skip_ws().is_some() {
            self.stdin_unget();
        }
        let mut s = Vec::new();
        while let Some(c) = self.stdin_peek() {
            if (c as char).is_ascii_whitespace() {
                break;
            }
            s.push(c);
            self.stdin_pos += 1;
            if s.len() >= 1023 {
                break;
            }
        }
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }

    /// The H3b opcode family (classes 1-6, DSUB, CALL/proc/file forms).
    /// Same contract as exec_data_op: returns false on fail (pc = pc+1).
    fn exec_h3b(&mut self, ins: &HalmatInstr) -> bool {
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
            // ---- class 1: BIT ----
            OP_BASN => {
                need_cnt!(2, "BASN");
                let a = rv!(0);
                if !matches!(a, Value::Bits(_)) {
                    self.fail(ins, "BASN: source is not BIT".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                if !self.write_destination(&o[1], &a, ins) {
                    self.pc = pc0 + 1;
                    return false;
                }
            }
            OP_BAND | OP_BOR => {
                need_cnt!(2, "BAND/BOR");
                let a = rv!(0);
                let b = rv!(1);
                match (&a, &b) {
                    (Value::Bits(x), Value::Bits(y)) => {
                        let (x, y) = (*x, *y);
                        let r = if op == OP_BAND { x & y } else { x | y };
                        self.vac.insert(ins.index, VacSlot::Bi(r, 32));
                    }
                    _ => {
                        self.fail(ins, "BAND/BOR: both operands must be BIT".into());
                        self.pc = pc0 + 1;
                        return false;
                    }
                }
            }
            OP_BNOT | OP_ITOB | OP_BTOB => {
                let name = if op == OP_BNOT { "BNOT" } else if op == OP_ITOB { "ITOB" } else { "BTOB" };
                need_cnt!(1, name);
                let a = rv!(0);
                let (bits, width) = match (&a, op) {
                    (Value::Bits(b), _) => {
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
                        if op == OP_BNOT {
                            let mask = if width >= 32 { 0xFFFFFFFFu32 } else { (1u32 << width) - 1 };
                            ((!*b) & mask, width)
                        } else {
                            (*b, width)
                        }
                    }
                    (v, OP_ITOB) => (to_int(v) as u32, 32),
                    _ => {
                        self.fail(ins, format!("{name}: operand is not BIT"));
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                self.vac.insert(ins.index, VacSlot::Bi(bits, width));
            }
            OP_BCAT => {
                need_cnt!(2, "BCAT");
                let a = rv!(0);
                let b = rv!(1);
                let width2 = {
                    let mut w2 = -1i32;
                    if o[1].qual == QUAL_SYT {
                        if let Some(sym) = self.sym_of(o[1].data as usize) {
                            if sym.bit_width > 0 {
                                w2 = sym.bit_width;
                            }
                        }
                    } else if o[1].qual == QUAL_VAC {
                        // stock 9355-9359: a bitpart_ref (BIT-partition DSUB
                        // extraction) contributes its own bitpart_width;
                        // then an explicit-width Bi slot.
                        match self.vac.get(&(o[1].data as usize)) {
                            Some(VacSlot::BRef(_, _, width, _)) => {
                                w2 = *width;
                            }
                            Some(VacSlot::Bi(_, w)) => {
                                if *w > 0 {
                                    w2 = *w;
                                }
                            }
                            _ => {}
                        }
                    } else if o[1].qual == QUAL_LIT {
                        if let Some(lit) = self.lits.and_then(|l| l.entries.get(o[1].data as usize))
                        {
                            if lit.kind == LitType::Bit && lit.bit_width > 0 {
                                w2 = lit.bit_width;
                            }
                        }
                    }
                    w2
                };
                let (x, y) = match (&a, &b) {
                    (Value::Bits(x), Value::Bits(y)) => (*x, *y),
                    _ => {
                        self.fail(ins, "BCAT: both operands must be BIT".into());
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                if width2 <= 0 {
                    self.fail(ins, "BCAT: second operand's declared BIT width is unknown".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                let mask2 = if width2 >= 32 { 0xFFFFFFFFu32 } else { (1u32 << width2) - 1 };
                self.vac
                    .insert(ins.index, VacSlot::Bi((x << width2) | (y & mask2), 32));
            }
            OP_CTOB => {
                need_cnt!(1, "CTOB");
                let a = rv!(0);
                let s = match &a {
                    Value::Str(s) => s.clone(),
                    _ => {
                        self.fail(ins, "CTOB: operand is not CHARACTER".into());
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                let (bits, bit_width) = if ins.tag == 0 {
                    let mut bits = 0u32;
                    let mut count = 0i32;
                    let mut illegal = s.is_empty();
                    for &c in &s {
                        if illegal {
                            break;
                        }
                        match c {
                            b'0' => {
                                bits <<= 1;
                                count += 1;
                            }
                            b'1' => {
                                bits = (bits << 1) | 1;
                                count += 1;
                            }
                            b' ' => {}
                            _ => illegal = true,
                        }
                        if count >= 32 {
                            count = 32;
                        }
                    }
                    if illegal {
                        // stock fixup default (single task): zero result
                        (0u32, 0i32)
                    } else {
                        (bits, count)
                    }
                } else {
                    let base = match ins.tag {
                        1 => 2,
                        3 => 8,
                        2 => 10,
                        _ => 16,
                    };
                    let t = String::from_utf8_lossy(&s);
                    let ts = t.trim_start();
                    match u32::from_str_radix(ts, base) {
                        Ok(v) => (v, 32i32),
                        Err(_) => {
                            self.fail(ins, format!("BIT@radix: '{}' is not a valid digit string for the radix", t));
                            self.pc = pc0 + 1;
                            return false;
                        }
                    }
                };
                self.vac.insert(ins.index, VacSlot::Bi(bits, bit_width));
            }
            OP_BTOC => {
                need_cnt!(1, "BTOC");
                let a = rv!(0);
                let b = match &a {
                    Value::Bits(b) => *b,
                    _ => {
                        self.fail(ins, "BTOC: operand is not BIT".into());
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                let mut width = 32i32;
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
                    if let Some(lit) = self.lits.and_then(|l| l.entries.get(o[0].data as usize)) {
                        if lit.kind == LitType::Bit && lit.bit_width > 0 {
                            width = lit.bit_width;
                        }
                    }
                }
                let text = match ins.tag {
                    2 | 3 | 4 => {
                        let maxval = if width >= 32 { 0xFFFFFFFFu32 } else { (1u32 << width) - 1 };
                        let v = if width >= 32 { b } else { b & maxval };
                        if ins.tag == 4 {
                            let digits = ((width + 3) / 4) as usize;
                            format!("{v:0digits$X}")
                        } else if ins.tag == 3 {
                            let digits = ((width + 2) / 3) as usize;
                            format!("{v:0digits$o}")
                        } else {
                            let mut digits = 1usize;
                            let mut t = maxval;
                            while t >= 10 {
                                t /= 10;
                                digits += 1;
                            }
                            format!("{v:0digits$}")
                        }
                    }
                    _ => {
                        let mut out = String::new();
                        for i in 0..width {
                            out.push(if (b >> (width - 1 - i)) & 1 != 0 { '1' } else { '0' });
                        }
                        out
                    }
                };
                self.vac.insert(ins.index, VacSlot::St(text.into_bytes()));
            }
            OP_BTOI => {
                need_cnt!(1, "BTOI");
                let a = rv!(0);
                match &a {
                    Value::Bits(b) => {
                        self.vac.insert(ins.index, VacSlot::Int(*b as i32));
                    }
                    _ => {
                        self.fail(ins, "BTOI: operand is not BIT".into());
                        self.pc = pc0 + 1;
                        return false;
                    }
                }
            }
            OP_BTOS => {
                need_cnt!(1, "BTOS");
                let a = rv!(0);
                match &a {
                    Value::Bits(b) => {
                        self.vac.insert(ins.index, VacSlot::Sc(Scalar::from_double(*b as f64, false)));
                    }
                    _ => {
                        self.fail(ins, "BTOS: operand is not BIT".into());
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
            }
            OP_STOB => {
                if cnt == 3 && o[1].tag1 == 3 && o[2].tag1 == 3 {
                    let a = rv!(0);
                    let wv = rv!(1);
                    let width = to_int(&wv);
                    if width < 0 || width > 32 {
                        self.fail(ins, "STOB: width out of range".into());
                        self.pc = pc0 + 1;
                        return false;
                    }
                    let mask = if width == 32 { 0xFFFFFFFFu32 } else { (1u32 << width) - 1 };
                    self.vac
                        .insert(ins.index, VacSlot::Bi(to_int(&a) as u32 & mask, width));
                } else if cnt == 1 {
                    let a = rv!(0);
                    self.vac.insert(ins.index, VacSlot::Bi(to_int(&a) as u32, 32));
                } else {
                    self.fail(ins, "STOB: unsupported operand count".into());
                    self.pc = pc0 + 1;
                    return false;
                }
            }

            // ---- class 2: CHARACTER ----
            OP_CASN => {
                need_cnt!(2, "CASN");
                let a = rv!(0);
                if !matches!(a, Value::Str(_)) {
                    self.fail(ins, "CASN: source is not CHARACTER".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                if !self.write_destination(&o[1], &a, ins) {
                    self.pc = pc0 + 1;
                    return false;
                }
            }
            OP_CCAT => {
                need_cnt!(2, "CCAT");
                let a = rv!(0);
                let b = rv!(1);
                match (&a, &b) {
                    (Value::Str(x), Value::Str(y)) => {
                        let mut r = x.clone();
                        r.extend_from_slice(y);
                        self.vac.insert(ins.index, VacSlot::St(r));
                    }
                    _ => {
                        self.fail(ins, "CCAT: both operands must be CHARACTER".into());
                        self.pc = pc0 + 1;
                        return false;
                    }
                }
            }
            OP_CTOC => {
                need_cnt!(1, "CTOC");
                let a = rv!(0);
                match &a {
                    Value::Str(s) => {
                        self.vac.insert(ins.index, VacSlot::St(s.clone()));
                    }
                    _ => {
                        self.fail(ins, "CTOC: operand is not CHARACTER".into());
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
            }
            OP_STOC => {
                need_cnt!(1, "STOC");
                let a = rv!(0);
                let buf = Scalar::format(to_scalar(&a));
                self.vac.insert(ins.index, VacSlot::St(buf.into_bytes()));
            }
            OP_ITOC => {
                need_cnt!(1, "ITOC");
                let a = rv!(0);
                let buf = format!("{}", to_int(&a));
                self.vac.insert(ins.index, VacSlot::St(buf.into_bytes()));
            }
            OP_CTOS | OP_CTOI => {
                let name = if op == OP_CTOS { "CTOS" } else { "CTOI" };
                need_cnt!(1, name);
                let a = rv!(0);
                let s = match &a {
                    Value::Str(s) => s.clone(),
                    _ => {
                        self.fail(ins, format!("{name}: operand is not CHARACTER"));
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                // ctoi_parse_scalar validates the grammar; the value is the
                // parsed double (stock passes strtod's result through).
                let t = String::from_utf8_lossy(&s).trim().to_string();
                let parsed: f64 = t.replace('d', "E").replace('D', "E").parse().unwrap_or(0.0);
                if op == OP_CTOS {
                    self.vac.insert(ins.index, VacSlot::Sc(Scalar::from_double(parsed, false)));
                } else {
                    self.vac.insert(ins.index, VacSlot::Int(parsed.round() as i32));
                }
            }

            // ---- class 5/6: scalar / integer ----
            OP_SSPR => {
                need_cnt!(2, "SSPR");
                let a = rv!(0);
                let b = rv!(1);
                let r = Scalar::multiply(to_scalar(&a), to_scalar(&b));
                self.vac.insert(ins.index, VacSlot::Sc(r));
            }
            OP_SSDV => {
                need_cnt!(2, "SSDV");
                let a = rv!(0);
                let b = rv!(1);
                let av = to_scalar(&a);
                let bv = to_scalar(&b);
                let q = if av.double_precision || bv.double_precision {
                    if Scalar::to_double(bv) == 0.0 {
                        self.fail(ins, "division by zero (floating point divide exception)".into());
                        self.pc = pc0 + 1;
                        return false;
                    }
                    let mut q = Scalar::from_double(
                        Scalar::to_double(av) / Scalar::to_double(bv),
                        true,
                    );
                    q.double_precision = true;
                    q
                } else {
                    match Scalar::divide(av, bv) {
                        Some(q) => q,
                        None => {
                            self.fail(ins, "division by zero (floating point divide exception)".into());
                            self.pc = pc0 + 1;
                            return false;
                        }
                    }
                };
                self.vac.insert(ins.index, VacSlot::Sc(q));
            }
            OP_SNEG => {
                need_cnt!(1, "SNEG");
                let a = rv!(0);
                let r = Scalar::negate(to_scalar(&a));
                self.vac.insert(ins.index, VacSlot::Sc(r));
            }
            OP_STOS => {
                need_cnt!(1, "STOS");
                let a = rv!(0);
                let r = scale_precision(to_scalar(&a), ins.tag == 2);
                self.vac.insert(ins.index, VacSlot::Sc(r));
            }
            OP_STOI | OP_ITOI => {
                // stock: overflow fixup applies by default (single task);
                // the stored value is plain rv_to_integer.
                let name = if op == OP_STOI { "STOI" } else { "ITOI" };
                need_cnt!(1, name);
                let a = rv!(0);
                self.vac.insert(ins.index, VacSlot::Int(to_int(&a)));
            }
            OP_IPEX => {
                need_cnt!(2, "IPEX");
                let a = rv!(0);
                let b = rv!(1);
                let base = to_int(&a);
                let exponent = to_int(&b);
                if exponent < 0 {
                    self.fail(ins, "IPEX: negative exponent (expected non-negative literal)".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                let zero_to_zero = base == 0 && exponent == 0;
                // fixup applies by default: 0**0 -> 0
                let mut result: i32 = if zero_to_zero { 0 } else { 1 };
                if !zero_to_zero {
                    for _ in 0..exponent {
                        result = result.wrapping_mul(base);
                    }
                }
                self.vac.insert(ins.index, VacSlot::Int(result));
            }
            OP_SIEX | OP_SPEX => {
                need_cnt!(2, "SPEX/SIEX");
                let a = rv!(0);
                let b = rv!(1);
                let base = to_scalar(&a);
                let exponent = to_int(&b);
                let dbl = base.double_precision;
                if op == OP_SPEX && exponent < 0 {
                    self.fail(ins, "SPEX: negative exponent (expected a positive literal)".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                let result = if Scalar::to_double(base) == 0.0 && exponent <= 0 {
                    // fixup applies by default: scalar zero
                    Scalar::zero(dbl)
                } else {
                    let mut result = Scalar::from_integer(1, dbl);
                    let magnitude = exponent.unsigned_abs();
                    for _ in 0..magnitude {
                        result = Scalar::multiply(result, base);
                    }
                    if exponent < 0 {
                        match Scalar::divide(Scalar::from_integer(1, dbl), result) {
                            Some(r) => r,
                            None => {
                                self.fail(ins, "SIEX: division by zero (0 raised to a negative exponent)".into());
                                self.pc = pc0 + 1;
                                return false;
                            }
                        }
                    } else {
                        result
                    }
                };
                self.vac.insert(ins.index, VacSlot::Sc(result));
            }
            OP_SEXP => {
                need_cnt!(2, "SEXP");
                let a = rv!(0);
                let b = rv!(1);
                let base = to_scalar(&a);
                let base_d = Scalar::to_double(base);
                let exponent_d = Scalar::to_double(to_scalar(&b));
                let result = if base_d == 0.0 && exponent_d <= 0.0 {
                    0.0 // fixup applies by default
                } else if base_d < 0.0 {
                    base_d.abs().powf(exponent_d) // fixup applies: |base|**e
                } else {
                    base_d.powf(exponent_d)
                };
                self.vac
                    .insert(ins.index, VacSlot::Sc(Scalar::from_double(result, base.double_precision)));
            }

            // ---- class 3/4: containers ----
            OP_MASN | OP_VASN => {
                if cnt < 2 {
                    self.fail(ins, "xASN: expected at least 2 operands".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                let (els, rows, cols, _is_int) = match self.resolve_container(&o[0], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                for ri in 1..cnt {
                    if !self.store_container_dest(&o[ri], els.clone(), rows, cols, ins) {
                        self.pc = pc0 + 1;
                        return false;
                    }
                }
            }
            OP_MTOM | OP_VTOV => {
                // Precision scale (exp$(@SINGLE)/@DOUBLE tag), 1 operand;
                // consumed by a following MASN/VASN via this instruction's
                // own VAC slot.
                need_cnt!(1, "MTOM/VTOV");
                let (mut els, rows, cols, _is_int) = match self.resolve_container(&o[0], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                let to_double = ins.tag == 2;
                for e in els.iter_mut() {
                    *e = scale_precision(*e, to_double);
                }
                self.store_container_result(ins.index, els, rows, cols);
            }
            OP_MNEG | OP_VNEG => {
                need_cnt!(1, "MNEG/VNEG");
                let (mut els, rows, cols, _is_int) = match self.resolve_container(&o[0], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                for e in els.iter_mut() {
                    *e = Scalar::negate(*e);
                }
                self.store_container_result(ins.index, els, rows, cols);
            }
            OP_MADD | OP_MSUB | OP_VADD | OP_VSUB => {
                // "no destination operand -- consumed by a following
                // MASN/VASN via a VAC-qualified operand" (class-3/MADD.md).
                need_cnt!(2, "xADD/xSUB");
                let (ea, ra, ca, _) = match self.resolve_container(&o[0], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                let (eb, _rb, _cb, _) = match self.resolve_container(&o[1], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                if ea.len() != eb.len() {
                    self.fail(ins, "xADD/xSUB: operand shape mismatch".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                let els: Vec<Scalar> = ea
                    .iter()
                    .zip(eb.iter())
                    .map(|(x, y)| {
                        if op == OP_MADD || op == OP_VADD {
                            Scalar::add(*x, *y)
                        } else {
                            Scalar::sub(*x, *y)
                        }
                    })
                    .collect();
                self.store_container_result(ins.index, els, ra, ca);
            }
            OP_MSPR | OP_MSDV | OP_VSPR | OP_VSDV => {
                // stock 8082-8114: 2 operands (container, scalar); the
                // result lands in the operator word's own slot (index).
                // The earlier 3-operand port never ran on a live deck —
                // stock rejects operand_count != 2 outright.
                need_cnt!(2, "xSPR/xSDV");
                let (ea, ra, ca, _) = match self.resolve_container(&o[0], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                if ea.len() > HALMAT_CONTAINER_CAPACITY {
                    self.fail(ins, "MSPR/MSDV/VSPR/VSDV: container too large".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                let sv = to_scalar(&rv!(1));
                let div = op == OP_MSDV || op == OP_VSDV;
                let els: Vec<Scalar> = if div && Scalar::to_double(sv) == 0.0 {
                    // USA003090 App. C error 25: standard fixup is the
                    // original container, unchanged — not an abort.
                    if !h3ops2::arithmetic_fixup(self, 25) {
                        return false; // GOTO handler redirected
                    }
                    ea.clone()
                } else if div {
                    ea.iter()
                        .map(|x| Scalar::divide(*x, sv).unwrap_or(Scalar::zero(false)))
                        .collect()
                } else {
                    ea.iter().map(|x| Scalar::multiply(*x, sv)).collect()
                };
                self.store_container_result(ins.index, els, ra, ca);
            }
            OP_VVPR => {
                // stock interp.c 8380-8395: TWO operands (VVPR A,B); the
                // count_a x count_b outer product goes to the VAC at
                // ins.index (ext04c_products w#134 -> MASN VAC#134).
                need_cnt!(2, "VVPR");
                let (ea, _, _, _) = match self.resolve_container(&o[0], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                let (eb, _, _, _) = match self.resolve_container(&o[1], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                let mut els = Vec::with_capacity(ea.len() * eb.len());
                for x in ea.iter() {
                    for y in eb.iter() {
                        els.push(Scalar::multiply(*x, *y));
                    }
                }
                self.store_container_result(ins.index, els, ea.len() as i32, eb.len() as i32);
            }
            OP_MMPR => {
                // stock interp.c 8186-8219: TWO operands (MMPR A,B); the
                // rows_a x cols_b product goes to the VAC slot at the
                // instruction's own index (consumed later by MASN, e.g.
                // matvec w#167 -> MASN VAC#167). mm6sn_display_multiply_-
                // residual_source_unidentified: the whole dot product
                // accumulates in a genuine EXTENDED register pair (AEDR),
                // truncating to single ONCE at the end — hrfp_addE is
                // hrfp_addsub (hal_random.c 189), modeled by Scalar::add
                // on a double-precision (extended) accumulator; result
                // is {single, sum.msw, 0} even from DOUBLE inputs.
                need_cnt!(2, "MMPR");
                let (a, ra, ca, _) = match self.resolve_container(&o[0], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                let (b, rb, cb, _) = match self.resolve_container(&o[1], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                if ra <= 0 || ca <= 0 || rb <= 0 || cb <= 0 {
                    self.fail(ins, "MMPR: operands must be MATRIX (unknown shape)".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                if ca != rb {
                    self.fail(ins, format!("MMPR: dimension mismatch ({ra}x{ca} times {rb}x{cb})"));
                    self.pc = pc0 + 1;
                    return false;
                }
                let mut els = vec![Scalar::zero(false); (ra as usize) * (cb as usize)];
                for i in 0..ra as usize {
                    for j in 0..cb as usize {
                        let mut sum = Scalar::zero(true);
                        for k in 0..ca as usize {
                            let prod = Scalar::multiply(a[i * ca as usize + k], b[k * cb as usize + j]);
                            sum = Scalar::add(sum, prod);
                        }
                        els[i * cb as usize + j] = Scalar::from_ibm_words(sum.msw, 0, false);
                    }
                }
                self.store_container_result(ins.index, els, ra, cb);
            }
            OP_MVPR => {
                // stock interp.c 8221-8248: TWO operands (MMPR A,V);
                // rows_a-element VECTOR result to the VAC at ins.index
                // (VASN consumes it; unit_vcrs_fpu_leak w#41 -> VAC#41).
                // mv6sn accumulator: same extended-accumulate, single
                // once-at-end rule as MMPR above.
                need_cnt!(2, "MVPR");
                let (m, rm, cm, _) = match self.resolve_container(&o[0], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                let (v, _, _, _) = match self.resolve_container(&o[1], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                if rm <= 0 || cm <= 0 {
                    self.fail(ins, "MVPR: first operand must be MATRIX".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                if cm as usize != v.len() {
                    self.fail(ins, "MVPR: dimension mismatch".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                let mut els = vec![Scalar::zero(false); rm as usize];
                for i in 0..rm as usize {
                    let mut sum = Scalar::zero(true);
                    for k in 0..cm as usize {
                        let prod = Scalar::multiply(m[i * cm as usize + k], v[k]);
                        sum = Scalar::add(sum, prod);
                    }
                    els[i] = Scalar::from_ibm_words(sum.msw, 0, false);
                }
                self.store_container_result(ins.index, els, 0, rm);
            }
            OP_VMPR => {
                // stock interp.c 8250-8275: TWO operands (VMPR V,M); the
                // cols_b-element VECTOR result goes to the VAC at
                // ins.index (ext04c_products w#115 -> VASN VAC#115).
                // VM6SN: same extended-accumulate, single once-at-end
                // rule as MMPR/MVPR above.
                need_cnt!(2, "VMPR");
                let (v, _, _, _) = match self.resolve_container(&o[0], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                let (m, rm, cm, _) = match self.resolve_container(&o[1], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                let nrow = v.len();
                if rm <= 0 || cm <= 0 {
                    self.fail(ins, "VMPR: second operand must be MATRIX".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                if nrow != rm as usize {
                    self.fail(ins, "VMPR: dimension mismatch".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                let mut els = vec![Scalar::zero(false); cm as usize];
                for j in 0..cm as usize {
                    let mut sum = Scalar::zero(true);
                    for k in 0..nrow {
                        let prod = Scalar::multiply(v[k], m[k * cm as usize + j]);
                        sum = Scalar::add(sum, prod);
                    }
                    els[j] = Scalar::from_ibm_words(sum.msw, 0, false);
                }
                self.store_container_result(ins.index, els, 0, cm);
            }
            OP_VCRS => {
                // stock interp.c 8277-8351: TWO operands (VCRS A,B);
                // 3-element VECTOR result to the VAC at ins.index (vec
                // w#80 -> VASN VAC#80). id 64/73: SINGLE precision uses
                // each component's two exact-rounded single products
                // re-widened to an EXTENDED pair (SEDR, companions zero)
                // and takes {single, s.msw, 0} per component.
                need_cnt!(2, "VCRS");
                let (a, _, _, _) = match self.resolve_container(&o[0], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                let (b, _, _, _) = match self.resolve_container(&o[1], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                if a.len() != 3 || b.len() != 3 {
                    self.fail(ins, "VCRS: both operands must be 3-element VECTORs".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                let dbl = a[0].double_precision || b[0].double_precision;
                // (a_i*b_j, b_i*a_j) term index pairs per component
                // (stock 8300-8305 / 8332-8347): c0=a1b2-a2b1 etc.
                let comps = [(1usize, 2usize, 2usize, 1usize), (2, 0, 0, 2), (0, 1, 1, 0)];
                let mut els = Vec::with_capacity(3);
                for (ai, bj, bi, aj) in comps {
                    if dbl {
                        // shortcut: VX6D3's MED rounds each operand to
                        // 31 bits (hrfp_mulQeE, hal_random.c 208) before
                        // the product; the port multiplies exactly
                        // instead. Upgrade when a golden deck exercises
                        // DOUBLE VCRS (no committed deck does).
                        els.push(Scalar::sub(
                            Scalar::multiply(a[ai], b[bj]),
                            Scalar::multiply(a[bi], b[aj]),
                        ));
                    } else {
                        let x = Scalar::from_ibm_words(Scalar::multiply(a[ai], b[bj]).msw, 0, true);
                        let y = Scalar::from_ibm_words(Scalar::multiply(a[bi], b[aj]).msw, 0, true);
                        els.push(Scalar::from_ibm_words(Scalar::sub(x, y).msw, 0, false));
                    }
                }
                self.store_container_result(ins.index, els, 0, 3);
            }
            OP_MTRA => {
                // stock interp.c 8115-8127: ONE operand; the transpose
                // goes to the VAC at the instruction's own index
                // (ext04c_products w#59 -> MASN VAC#59).
                need_cnt!(1, "MTRA");
                let (a, ra, ca, _) = match self.resolve_container(&o[0], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                if ra <= 0 || ca <= 0 {
                    self.fail(ins, "MTRA: operand is not a MATRIX (unknown shape)".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                let mut els = vec![Scalar::zero(false); (ra as usize) * (ca as usize)];
                for i in 0..ra as usize {
                    for j in 0..ca as usize {
                        els[j * ra as usize + i] = a[i * ca as usize + j];
                    }
                }
                self.store_container_result(ins.index, els, ca, ra);
            }
            OP_VDOT => {
                need_cnt!(2, "VDOT");
                let (a, _, _, _) = match self.resolve_container(&o[0], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                let (b, _, _, _) = match self.resolve_container(&o[1], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                if a.len() != b.len() {
                    self.fail(ins, "VDOT: operand shape mismatch".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                let mut sum = 0.0f64;
                for i in 0..a.len() {
                    let prod = Scalar::multiply(a[i], b[i]);
                    sum += Scalar::to_double(prod);
                }
                // stock: double accumulator, single-precision result (msw)
                self.vac
                    .insert(ins.index, VacSlot::Sc(Scalar::from_double(sum, false)));
            }
            OP_MINV => {
                need_cnt!(2, "MINV");
                let (a, ra, ca, _) = match self.resolve_container(&o[0], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                };
                if ra <= 0 || ca <= 0 || ra != ca {
                    self.fail(ins, "MINV: operand is not a square MATRIX".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                let exponent = to_int(&rv!(1));
                let dbl = a.iter().any(|e| e.double_precision);
                let n = ra as usize;
                // Negative exponent: invert first (stock interp.c 8160:
                // matrix_invert = MM14 RTL port; singular -> App. C
                // error 27 -> identity fixup, same as BFNC 49), then the
                // |N|-fold multiplication loop below runs on the inverse.
                let base = if exponent < 0 {
                    match crate::hmatrix::matrix_invert(&a, n, &mut self.ops2.fpu) {
                        Some(b) => b,
                        None => {
                            if !h3ops2::arithmetic_fixup(self, 27) {
                                return true; // GOTO handler redirected
                            }
                            crate::hmatrix::fill_identity(&a, n)
                        }
                    }
                } else {
                    a.clone()
                };
                let mut els = vec![Scalar::zero(dbl); n * n];
                for i in 0..n {
                    els[i * n + i] = Scalar::from_integer(1, dbl);
                }
                if exponent != 0 {
                    // M^n by repeated square MMPR (double accumulation)
                    let mut cur = base;
                    for _ in 0..exponent.unsigned_abs() {
                        let mut out = vec![Scalar::zero(dbl); n * n];
                        for i in 0..n {
                            for j in 0..n {
                                let mut s = 0.0f64;
                                for k in 0..n {
                                    let p = Scalar::multiply(els[i * n + k], cur[k * n + j]);
                                    s += Scalar::to_double(p);
                                }
                                out[i * n + j] = Scalar::from_double(s, dbl);
                            }
                        }
                        std::mem::swap(&mut els, &mut out);
                        let _ = &mut cur;
                    }
                    // NOTE: this computes I * M^exp? -- els started as I;
                    // swap above multiplies (els) by cur = M each iteration.
                }
                // Stock MINV stores the result into the VAC slot at the
                // instruction index (store_container_result, interp.c
                // 8182); operand[1] is the exponent LITERAL, not a
                // destination (class-3/MINV.md, 029-DATATYPES.hal). The
                // old store_container_dest(&o[1]) could never fire — the
                // errfix_matrix deck (its only user) died at w#55.
                self.store_container_result(ins.index, els, ra, ca);
            }

            // ---- DSUB subscript references ----
            OP_DSUB => return self.exec_dsub(ins),

            // ---- INITIAL markers ----
            OP_STRI => {
                if cnt == 1 && o[0].qual == QUAL_SYT {
                    self.stri_target_syt = o[0].data as usize;
                }
            }

            // ---- subprograms ----
            OP_PDEF | OP_FDEF => {
                let target = self.def_clos_target[pc0];
                if target == NO_TARGET {
                    self.fail(ins, "FDEF/TDEF/PDEF has no matching CLOS".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                self.pc = target;
                self.branched = true;
            }
            OP_PCAL | OP_FCAL => {
                let name = if op == OP_PCAL { "PCAL" } else { "FCAL" };
                if !(self.io_pending.active && self.io_pending.is_call) {
                    self.fail(ins, format!("{name} outside of an XXST...XXND call block"));
                    self.pc = pc0 + 1;
                    return false;
                }
                need_cnt!(1, name);
                let proc = self.resolve_call_target(o[0].data);
                if proc >= HALMAT_SYT_MAX || self.symbol_def_pos[proc] == NO_TARGET {
                    self.fail(ins, format!("call to undefined procedure (symbol {proc})"));
                    self.pc = pc0 + 1;
                    return false;
                }
                let count = self.io_pending.items.len();
                let mut bind_ok = true;
                let mut pos: u8 = 0;
                let items = std::mem::take(&mut self.io_pending.items);
                for i in 0..count {
                    let param_syt = self.resolve_param_syt(proc, pos);
                    pos += 1;
                    if self.io_pending.call_meta.get(i).map(|m| m.0).unwrap_or(false) {
                        continue; // ASSIGN parameter: bound at XXND writeback
                    }
                    let item = items[i].clone();
                    if !self.bind_call_argument(item, param_syt, ins) {
                        bind_ok = false;
                        break;
                    }
                }
                self.io_pending.items = items;
                if !bind_ok {
                    self.pc = pc0 + 1;
                    return false;
                }
                if self.call_stack.len() >= 64 {
                    self.fail(ins, "call nesting too deep".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                self.call_stack.push(CallFrame { return_pc: self.pc });
                self.pc = self.symbol_def_pos[proc] + 1;
                self.branched = true;
            }
            OP_RTRN => {
                if cnt > 1 {
                    self.fail(ins, "RTRN: expected 0 or 1 operands".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                if self.call_stack.is_empty() {
                    // Inline FUNCTION return (stock 4614), shared helper
                    // with h3lite's catch-all RTRN arm: stores into the
                    // IDEF's VAC slot, falls through (no pc jump).
                    if let Some(r) = h3ops2::inline_rtrn(self, ins) {
                        return r;
                    }
                    // Primal process implicit end (close_current_process).
                    self.halted = true;
                    self.exit_code = 0;
                    return true;
                }
                let frame = self.call_stack.pop().unwrap();
                // stock task_return_unwind: procedure-level ON ERROR
                // handlers die with the procedure (interp.c 1934).
                self.ops2.unwind_scope(self.call_stack.len() as i32);
                let fcal = self.prog.instrs[frame.return_pc].clone();
                let vac_index = fcal.index;
                if cnt == 1 {
                    let whole = (o[0].qual == QUAL_SYT
                        && self.sym_of(o[0].data as usize).map(|s| {
                            (s.hal_class == 3 || s.hal_class == 4) && s.shape != SymShape::None
                        }).unwrap_or(false))
                        || (o[0].qual == QUAL_VAC
                            && matches!(
                                self.vac.get(&(o[0].data as usize)),
                                Some(VacSlot::Cont { .. }) | Some(VacSlot::CRef { .. })
                            ));
                    if whole {
                        let (els, rows, cols, _) =
                            match self.resolve_container(&o[0], ins) {
                                Ok(v) => v,
                                Err(()) => {
                                    self.pc = pc0 + 1;
                                    return false;
                                }
                            };
                        self.store_container_result(vac_index, els, rows, cols);
                    } else {
                        let v = rv!(0);
                        self.set_vac(vac_index, v);
                    }
                }
                self.pc = frame.return_pc + 1;
                self.branched = true;
            }
            // ---- READ / READALL ----
            OP_READ | OP_RDAL => return self.exec_read(ins),

            // ---- sw-155-ops2 control/file/misc family (src/h3ops2/) ----
            // SFAR is deliberately NOT here: it stays sibling-owned in
            // src/h3ops/shaping.rs (exec_h3ops fallback below) so the
            // SFST/SFND bracket and the SHP consumers share one store.
            h3ops2::OP_EXTN
            | h3ops2::OP_IDEF
            | h3ops2::OP_ICLS
            | h3ops2::OP_FILE
            | h3ops2::OP_ERON
            | h3ops2::OP_ERSE
            | h3ops2::OP_SFST
            | h3ops2::OP_SFND
            | h3ops2::OP_LFNC
            | h3ops2::OP_BFNC => return h3ops2::exec(self, ins),

            // ---- documented stock fail-loud / not-yet-ported family ----
            OP_PMHD | OP_PMAR | OP_PMIN => {
                // stock interp.c 14086-14110: %macro invocations (PMHD/
                // PMAR/PMIN, e.g. %SVC) compile to raw AP-101S machine
                // instructions, no portable HALMAT semantics -- stock
                // fails loud with this exact INVALID_OPCODE message;
                // ext10_percent golden pins it byte-exact.
                let mnem = if op == OP_PMHD { "PMHD" } else if op == OP_PMAR { "PMAR" } else { "PMIN" };
                self.fail(
                    ins,
                    format!(
                        "opcode 0x{op:03X} ({mnem}): %macro invocations (%SVC etc.) compile to raw \
                         AP-101S machine instructions with no portable HALMAT-level semantics -- \
                         out of scope for this interpreter"
                    ),
                );
                self.pc = pc0 + 1;
                return false;
            }

            _ => {
                // sw-155-ops1 (h3ops): Q-conversion / SHP / T&N compare
                // families live in src/h3ops/; everything else keeps the
                // verbatim not-ported fail below.
                if let Some(r) = h3ops::exec_h3ops(self, ins) {
                    return r;
                }
                self.fail(ins, format!("H3b: opcode 0x{op:03X} not ported"));
                self.pc = pc0 + 1;
                return false;
            }
        }
        true
    }

    /// READ/READALL (interp.c) for device 5 = stdin.
    fn exec_read(&mut self, ins: &HalmatInstr) -> bool {
        let pc0 = self.pc;
        if !self.io_pending.active {
            self.fail(ins, "READ/READALL outside of an XXST...XXND block".into());
            self.pc = pc0 + 1;
            return false;
        }
        if ins.operand_count != 1 {
            self.fail(ins, "READ/READALL: expected 1 operand".into());
            self.pc = pc0 + 1;
            return false;
        }
        let a = match self.resolve_operand(&ins.operands[0], ins) {
            Ok(v) => v,
            Err(()) => {
                self.pc = pc0 + 1;
                return false;
            }
        };
        let device = to_int(&a);
        if device != 5 {
            self.fail(ins, format!("READ({device}): device not mapped (use --ddi)"));
            self.pc = pc0 + 1;
            return false;
        }
        let rdal = ins.opcode == OP_RDAL;
        let skip_lines = if self.io_pending.has_skip { self.io_pending.skip_n } else { 1 };
        if self.read_started {
            for _ in 0..skip_lines {
                self.discard_to_eol();
            }
            if skip_lines > 0 {
                self.read_line_start = self.stdin_pos;
            }
        } else {
            self.read_started = true;
            self.read_line_start = self.stdin_pos;
        }
        if self.io_pending.has_column && self.io_pending.has_skip {
            let col = (self.io_pending.column_n - 1).max(0) as usize;
            self.stdin_pos = (self.read_line_start + col).min(self.stdin_data.len());
        }

        let items = std::mem::take(&mut self.io_pending.items);
        let mut ok = true;
        if rdal {
            for (i, item) in items.iter().enumerate() {
                let (op0, class) = match item {
                    IoItem::RdDest { op, class, .. } => (op.clone(), *class),
                    _ => continue,
                };
                if class != 2 {
                    self.fail(ins, format!(
                        "READALL({device}): item {i} is not CHARACTER (only CHARACTER targets are supported)"
                    ));
                    ok = false;
                    break;
                }
                let mut maxlen = 255usize;
                if op0.qual == QUAL_SYT {
                    if let Some(dsym) = self.sym_of(op0.data as usize) {
                        if dsym.hal_class == 2 && dsym.bit_width > 0 && (dsym.bit_width as usize) < maxlen {
                            maxlen = dsym.bit_width as usize;
                        }
                    }
                }
                let mut buf: Vec<u8> = Vec::new();
                let mut got_eof = false;
                let mut line_consumed = false;
                while buf.len() < maxlen {
                    match self.stdin_get() {
                        Some(b'\n') => {
                            line_consumed = true;
                            break;
                        }
                        Some(c) => buf.push(c),
                        None => {
                            got_eof = true;
                            break;
                        }
                    }
                }
                if line_consumed {
                    // stock: device_line_start tracks the next line for COLUMN anchors
                    self.read_line_start = self.stdin_pos;
                }
                if buf.is_empty() && got_eof {
                    if h3ops2::io_error_redirect_on_eof(self) {
                        return false; // ON ERROR$(IO:5) GO TO (interp.c io_error_redirect_on_eof)
                    }
                    self.fail(ins, format!("READALL({device}): end of input for CHARACTER"));
                    ok = false;
                    break;
                }
                if !self.write_destination(&op0, &Value::Str(buf), ins) {
                    ok = false;
                    break;
                }
            }
        } else {
            let mut any_field_read = false;
            let saved_arrayed = self.arrayed_index;
            let mut have_last = false;
            let mut last_rv = Value::Int(0);
            let n = items.len();
            for i in 0..n {
                if let IoItem::StructR { base, template, copy } = &items[i] {
                    // stock READ whole-structure destination flush
                    // (interp.c 12451-12547): one data field per template
                    // terminal in declaration order, read with %lf even
                    // for INTEGER/BIT terminals, written straight into
                    // each (base, field, copy) shadow slot.
                    let (base, template, copy) = (*base, *template, *copy);
                    let mut field = self.sym_of(template).map(|t| t.struct_first_field).unwrap_or(-1);
                    let mut stop = false;
                    while !stop && field >= 0 {
                        let f = field as usize;
                        let Some(fsym) = self.sym_of(f).cloned() else { break };
                        if fsym.hal_class == 4 && fsym.cols > 0 {
                            {
                                let sh = self.struct_fields.entry(field_key(base, f, copy)).or_default();
                                if sh.elements.is_empty() {
                                    sh.elements = vec![Scalar::zero(false); fsym.cols as usize];
                                    sh.cols = fsym.cols;
                                }
                            }
                            for k in 0..fsym.cols as usize {
                                let fld = self.read_skip_separator(any_field_read);
                                any_field_read = true;
                                if fld == 1 {
                                    stop = true;
                                    break;
                                }
                                if fld == 2 {
                                    continue;
                                }
                                match self.stdin_fscanf_lf() {
                                    Some(v) => {
                                        self.struct_fields.get_mut(&field_key(base, f, copy)).unwrap().elements[k] =
                                            Scalar::from_double(v, false);
                                    }
                                    None => {
                                        if h3ops2::io_error_redirect_on_eof(self) {
                                            return false;
                                        }
                                        self.fail(ins, format!("READ({device}): end of input or malformed SCALAR"));
                                        stop = true;
                                        ok = false;
                                        break;
                                    }
                                }
                            }
                        } else if fsym.hal_class == 5 || fsym.hal_class == 6 || fsym.hal_class == 1 {
                            let fld = self.read_skip_separator(any_field_read);
                            any_field_read = true;
                            if fld == 1 {
                                stop = true;
                                break;
                            }
                            if fld != 2 {
                                match self.stdin_fscanf_lf() {
                                    Some(v) => {
                                        let sh = self.struct_fields.entry(field_key(base, f, copy)).or_default();
                                        // stock stamps the terminal's type
                                        // every read (interp.c 12529-12536).
                                        if fsym.hal_class == 6 {
                                            sh.entry.kind = SytKind::Int;
                                            sh.entry.value = v as i32;
                                        } else if fsym.hal_class == 1 {
                                            sh.entry.kind = SytKind::Bit;
                                            sh.entry.bit_value = (v as i32) as u32;
                                        } else {
                                            sh.entry.kind = SytKind::Sc;
                                            sh.entry.scalar = Scalar::from_double(v, false);
                                        }
                                    }
                                    None => {
                                        if h3ops2::io_error_redirect_on_eof(self) {
                                            return false;
                                        }
                                        self.fail(ins, format!("READ({device}): end of input or malformed SCALAR"));
                                        stop = true;
                                        ok = false;
                                        break;
                                    }
                                }
                            }
                        } else {
                            self.fail(
                                ins,
                                format!(
                                    "READ: structure terminal '{}' has an unsupported type for whole-structure READ",
                                    String::from_utf8_lossy(&fsym.name)
                                ),
                            );
                            stop = true;
                            ok = false;
                            break;
                        }
                        field = fsym.struct_next_field;
                    }
                    if stop {
                        break;
                    }
                    continue;
                }
                let (op0, class, is_container) = match &items[i] {
                    IoItem::RdDest { op, class, is_container } => (op.clone(), *class, *is_container),
                    _ => continue,
                };
                if op0.qual == QUAL_SYT && self.is_array_shaped(op0.data as usize) {
                    self.arrayed_index = i as i32;
                }
                if is_container {
                    let syt = op0.data as usize;
                    self.ensure_container(syt);
                    let count = self.syt[syt].el_count;
                    let mut stop = false;
                    for k in 0..count {
                        let field = self.read_skip_separator(any_field_read);
                        any_field_read = true;
                        if field == 1 {
                            stop = true;
                            break;
                        }
                        if field == 2 {
                            continue;
                        }
                        match self.stdin_fscanf_lf() {
                            Some(v) => self.syt[syt].els[k] = Scalar::from_double(v, false),
                            None => {
                                if h3ops2::io_error_redirect_on_eof(self) {
                                    return false;
                                }
                                self.fail(ins, format!("READ({device}): end of input or malformed SCALAR"));
                                stop = true;
                                ok = false;
                                break;
                            }
                        }
                    }
                    if stop {
                        break;
                    }
                    continue;
                }
                let field = self.read_skip_separator(any_field_read);
                any_field_read = true;
                if field == 1 {
                    // TERMINATE: stock fans the last value out to the
                    // trailing items of the same subscripted array.
                    if have_last
                        && op0.qual == QUAL_SYT
                        && self.is_array_shaped(op0.data as usize)
                    {
                        let arr = op0.data as usize;
                        let mut j = i;
                        while j < n {
                            match &items[j] {
                                IoItem::RdDest { op, .. }
                                    if op.qual == QUAL_SYT && op.data as usize == arr =>
                                {
                                    self.arrayed_index = j as i32;
                                    if !self.write_destination(&op.clone(), &last_rv.clone(), ins) {
                                        ok = false;
                                    }
                                    j += 1;
                                }
                                _ => break,
                            }
                        }
                    }
                    break;
                }
                if field == 2 {
                    continue;
                }
                let v = if class == 6 {
                    match self.stdin_fscanf_ld() {
                        Some(v) => Value::Int(v as i32),
                        None => {
                            if h3ops2::io_error_redirect_on_eof(self) {
                                return false;
                            }
                            self.fail(ins, format!("READ({device}): end of input or malformed INTEGER"));
                            ok = false;
                            break;
                        }
                    }
                } else if class == 1 {
                    match self.stdin_fscanf_ld() {
                        Some(v) => Value::Bits(v as u32),
                        None => {
                            if h3ops2::io_error_redirect_on_eof(self) {
                                return false;
                            }
                            self.fail(ins, format!("READ({device}): end of input or malformed BIT"));
                            ok = false;
                            break;
                        }
                    }
                } else if class == 2 {
                    match self.stdin_fscanf_s() {
                        Some(v) => Value::Str(v),
                        None => {
                            if h3ops2::io_error_redirect_on_eof(self) {
                                return false;
                            }
                            self.fail(ins, format!("READ({device}): end of input for CHARACTER"));
                            ok = false;
                            break;
                        }
                    }
                } else {
                    match self.stdin_fscanf_lf() {
                        Some(v) => Value::Sc(Scalar::from_double(v, false)),
                        None => {
                            if h3ops2::io_error_redirect_on_eof(self) {
                                return false;
                            }
                            self.fail(ins, format!("READ({device}): end of input or malformed SCALAR"));
                            ok = false;
                            break;
                        }
                    }
                };
                have_last = true;
                last_rv = v.clone();
                if !self.write_destination(&op0, &v, ins) {
                    ok = false;
                    break;
                }
            }
            self.arrayed_index = saved_arrayed;
        }
        self.io_pending.active = false;
        self.io_pending.items.clear();
        self.io_pending.call_meta.clear();
        if !ok {
            self.pc = pc0 + 1;
            return false;
        }
        true
    }

    /// DSUB: subscript references into containers (element ref, bitpart,
    /// AST slices with writable refs, char substrings, literal slices).
    fn exec_dsub(&mut self, ins: &HalmatInstr) -> bool {
        let pc0 = self.pc;
        let cnt = ins.operand_count as usize;
        let o = &ins.operands;
        macro_rules! rv {
            ($i:expr) => {
                match self.resolve_operand(&o[$i], ins) {
                    Ok(v) => v,
                    Err(()) => {
                        self.pc = pc0 + 1;
                        return false;
                    }
                }
            };
        }
        if cnt < 2 {
            self.fail(ins, "DSUB: expected at least 2 operands".into());
            self.pc = pc0 + 1;
            return false;
        }
        // Literal CHARACTER base: tag==2 char substring.
        if o[0].qual == QUAL_LIT {
            if ins.tag != 2 || cnt < 3 || o[1].tag1 != 2 {
                self.fail(ins, "DSUB: unsupported subscript shape on a literal/CONSTANT base".into());
                self.pc = pc0 + 1;
                return false;
            }
            let basev = match self.resolve_operand(&o[0], ins) {
                Ok(v) => v,
                Err(()) => {
                    self.pc = pc0 + 1;
                    return false;
                }
            };
            let src = match &basev {
                Value::Str(s) => s.clone(),
                _ => {
                    self.fail(ins, "DSUB: literal base is not a CHARACTER constant".into());
                    self.pc = pc0 + 1;
                    return false;
                }
            };
            let srclen = src.len() as i32;
            let mut start = to_int(&rv!(1));
            let mut end = to_int(&rv!(2));
            if start < 1 {
                start = 1;
            }
            if end > srclen {
                end = srclen;
            }
            let width = (end - start + 1).max(0) as usize;
            let sub = src[((start - 1) as usize)..((start - 1) as usize + width)].to_vec();
            self.vac.insert(ins.index, VacSlot::St(sub));
            return true;
        }
        if o[0].qual != QUAL_SYT {
            self.fail(ins, "DSUB: reference must be SYT or XPT".into());
            self.pc = pc0 + 1;
            return false;
        }
        let base_syt = o[0].data as usize;
        if base_syt >= HALMAT_SYT_MAX {
            self.fail(ins, "DSUB: SYT index out of range".into());
            self.pc = pc0 + 1;
            return false;
        }
        self.ensure_container(base_syt);
        let num = cnt - 1;
        let class = self.sym_of(base_syt).map(|s| s.hal_class).unwrap_or(0);
        let ast_axis = (0..num).find(|&i| o[1 + i].qual == QUAL_AST).map(|i| i as i32).unwrap_or(-1);

        // helper snapshot of base shape
        let (count, rows, cols, is_bit, is_chr, aom, array_len) = {
            let e = &self.syt[base_syt];
            (
                e.el_count,
                e.rows,
                e.cols,
                !e.bit_els.is_empty(),
                !e.char_els.is_empty(),
                e.aom,
                e.array_len,
            )
        };

        if ast_axis >= 0 {
            // whole / row / column container slices with writable refs
            if num == 1 {
                let els = self.syt[base_syt].els.clone();
                self.vac.insert(
                    ins.index,
                    VacSlot::CRef { els, rows: 0, cols: count as i32, is_int: class == 6, wref: (base_syt, 0, 1) },
                );
                return true;
            }
            if num == 2 && rows > 0 && o[1].qual == QUAL_AST && o[2].qual == QUAL_AST {
                let els = self.syt[base_syt].els.clone();
                self.vac.insert(
                    ins.index,
                    VacSlot::CRef { els, rows, cols, is_int: false, wref: (base_syt, 0, 1) },
                );
                return true;
            }
            if num == 2 && rows > 0 {
                let other = 1 - ast_axis as usize;
                let n = to_int(&rv!(1 + other)) - 1;
                let n = n.max(0);
                if ast_axis == 1 {
                    let r = (n % rows) as usize;
                    let els: Vec<Scalar> =
                        self.syt[base_syt].els[r * cols as usize..(r + 1) * cols as usize].to_vec();
                    self.vac.insert(
                        ins.index,
                        VacSlot::CRef { els, rows: 0, cols, is_int: false, wref: (base_syt, r * cols as usize, 1) },
                    );
                } else {
                    let c = (n % cols) as usize;
                    let els: Vec<Scalar> = (0..rows as usize)
                        .map(|r| self.syt[base_syt].els[r * cols as usize + c])
                        .collect();
                    self.vac.insert(
                        ins.index,
                        VacSlot::CRef { els, rows, cols: 1, is_int: false, wref: (base_syt, c, cols as usize) },
                    );
                }
                return true;
            }
            if num == 3 && ast_axis == 0 && is_bit
                && ((o[2].tag1 == 2 && o[3].tag1 == 2) || (o[2].tag1 == 3 && o[3].tag1 == 3))
            {
                let (position, width) = if o[2].tag1 == 3 {
                    (to_int(&rv!(3)), to_int(&rv!(2)))
                } else {
                    let p = to_int(&rv!(2));
                    let e = to_int(&rv!(3));
                    (p, e - p + 1)
                };
                let decl = self.sym_of(base_syt).map(|s| s.bit_width).unwrap_or(32).max(32);
                if width < 0 || width > 32 || position < 1 || position + width - 1 > decl {
                    self.fail(ins, "DSUB: BIT array element to-partition subscript out of range".into());
                    self.pc = pc0 + 1;
                    return false;
                }
                let mut elem_idx = if self.arrayed_index >= 0 { self.arrayed_index } else { 0 };
                elem_idx %= count.max(1) as i32;
                self.vac.insert(ins.index, VacSlot::BRef(base_syt, position, width, elem_idx));
                return true;
            }
            if num == 3 && aom && o[1].tag1 == 5 && o[2].qual == QUAL_AST && o[3].qual == QUAL_AST {
                let mut idx = to_int(&rv!(1)) - 1;
                idx = idx.clamp(0, (array_len - 1).max(0));
                let per = (rows * cols) as usize;
                let els = self.syt[base_syt].els[(idx as usize) * per..(idx as usize + 1) * per].to_vec();
                self.vac.insert(
                    ins.index,
                    VacSlot::CRef { els, rows, cols, is_int: false, wref: (base_syt, idx as usize * per, 1) },
                );
                return true;
            }
            self.fail(ins, "H3b: DSUB '*' subscript form not ported".into());
            self.pc = pc0 + 1;
            return false;
        }

        // scalar subscript paths
        // (stock gates this on rows>0 alone — a 2-D ARRAY(r,c) reaches it
        // exactly like a MATRIX; see ensure_container's 2-D ARRAY branch)
        if rows > 0 && num == 2 {
            let mut r = to_int(&rv!(1)) - 1;
            let mut c = to_int(&rv!(2)) - 1;
            if r < 0 {
                r = 0;
            }
            if c < 0 {
                c = 0;
            }
            // stock (interp.c 7789-7802) clamps only the LOW end; an
            // above-extent offset WRAPS via % element_count, it is not
            // clamped to the last element.
            let ec = self.syt[base_syt].el_count.max(1);
            let off = (r * cols + c) as usize % ec;
            self.vac.insert(ins.index, VacSlot::Ref(base_syt, off));
            return true;
        }
        if class == 4 && num == 1 {
            let n = (to_int(&rv!(1)) - 1).max(0) as usize;
            self.vac.insert(ins.index, VacSlot::Ref(base_syt, n));
            return true;
        }
        if class == 3 && aom && num == 3 && o[1].tag1 == 5 {
            let idx = (to_int(&rv!(1)) - 1).clamp(0, (array_len - 1).max(0));
            let per = (rows * cols) as usize;
            if o[2].qual != QUAL_AST && o[3].qual != QUAL_AST {
                let mut r = to_int(&rv!(2)) - 1;
                let mut c = to_int(&rv!(3)) - 1;
                r = r.clamp(0, (rows - 1).max(0));
                c = c.clamp(0, (cols - 1).max(0));
                let off = idx as usize * per + (r * cols + c) as usize;
                self.vac.insert(ins.index, VacSlot::Ref(base_syt, off));
                return true;
            }
        }
        if (class == 5 || class == 6) && num == 1 {
            let n = (to_int(&rv!(1)) - 1).max(0) as usize;
            self.vac.insert(ins.index, VacSlot::Ref(base_syt, n));
            return true;
        }
        if class == 1 && is_bit && num == 2 {
            let (position, width) = if o[2].tag1 == 3 {
                (to_int(&rv!(2)), to_int(&rv!(1)))
            } else {
                let p = to_int(&rv!(1));
                let e = to_int(&rv!(2));
                (p, e - p + 1)
            };
            let decl = self.sym_of(base_syt).map(|s| s.bit_width).unwrap_or(32).max(32);
            if width < 0 || width > 32 || position < 1 || position + width - 1 > decl {
                self.fail(ins, "DSUB: BIT to-partition subscript out of range".into());
                self.pc = pc0 + 1;
                return false;
            }
            let arr = if count > 1 { self.arrayed_index.max(0) } else { 0 };
            self.vac.insert(ins.index, VacSlot::BRef(base_syt, position, width, arr));
            return true;
        }
        if class == 1 && is_bit && num == 1 {
            let n = (to_int(&rv!(1)) - 1).max(0) as usize;
            self.vac.insert(ins.index, VacSlot::Ref(base_syt, n));
            return true;
        }
        if class == 2 && is_chr && num >= 2 {
            // CHARACTER array/substring: (elem, start[, end]) numeric bounds
            let elem = (to_int(&rv!(1)) - 1).max(0) as usize;
            let slot = elem % count.max(1);
            let s = self.syt[base_syt].char_els[slot].clone();
            let srclen = s.len() as i32;
            let (start, end) = if o[2].tag1 == 3 {
                let p = to_int(&rv!(2));
                (p, p + to_int(&rv!(3)) - 1)
            } else {
                (to_int(&rv!(2)), to_int(&rv!(3)))
            };
            let start = start.max(1);
            let end = end.min(srclen);
            let w = (end - start + 1).max(0) as usize;
            let sub = s[((start - 1) as usize)..((start - 1) as usize + w)].to_vec();
            self.vac.insert(ins.index, VacSlot::St(sub));
            return true;
        }
        if class == 2 && num == 1 {
            let n = (to_int(&rv!(1)) - 1).max(0) as usize;
            self.vac.insert(ins.index, VacSlot::Ref(base_syt, n));
            return true;
        }
        if class == 2 && num >= 2 {
            // scalar CHARACTER substring X(m:n)
            let s = match &self.syt[base_syt].clone().char_value.clone() {
                v => v.clone(),
            };
            let srclen = s.len() as i32;
            let (start, end) = if o[1].tag1 == 3 {
                let p = to_int(&rv!(1));
                (p, p + to_int(&rv!(2)) - 1)
            } else {
                (to_int(&rv!(1)), to_int(&rv!(2)))
            };
            let start = start.max(1);
            let end = end.min(srclen);
            let w = (end - start + 1).max(0) as usize;
            if start as usize - 1 + w > s.len() {
                self.fail(ins, "DSUB: CHARACTER substring out of range".into());
                self.pc = pc0 + 1;
                return false;
            }
            let sub = s[(start as usize - 1)..(start as usize - 1 + w)].to_vec();
            self.vac.insert(ins.index, VacSlot::St(sub));
            return true;
        }
        self.fail(ins, "H3b: DSUB subscript form not ported".into());
        self.pc = pc0 + 1;
        false
    }
}

// BEGIN H3LITE WIRING (sw-155-h3lite, #48 row 15): module mount.
// Child module of interp (the h3c pattern) for private-item access; all
// state in Lite, all hooks in delimited H3LITE WIRING hunks above.
#[path = "h3lite/mod.rs"]
mod h3lite;
// END H3LITE WIRING

// BEGIN H3C WIRING (sw-151-h3c, #48 row 15) — additive module mount;
// merge-queue-7 keeps this block as-is. All H3c code lives under
// src/h3c/ (H3b owns src/h3b/ — the two branches merge mechanically).
// The child-module mount is what lets the class-7/8/scheduler ports
// touch Interp state like the stock interp.c file-scope statics do.
#[path = "h3c/mod.rs"]
pub mod h3c;
#[path = "h3ops2/mod.rs"]
pub(crate) mod h3ops2;
// END H3C WIRING

// BEGIN H3OPS WIRING (sw-155-ops1, #48 row 15) — additive module mount;
// same child-module seam as h3c above. Owns the row-15 tail conversion/
// comparison families (SUBBIT Q-cvt, VSHP/SSHP/ISHP/MSHP+SFAR, TSUB/TASN/
// TEQU/TNEQ, NASN/NEQU/NNEQ); dispatched from exec_h3b's fallback arm.
// The sibling sw-155-ops2 branch owns EXTN/IDEF/ICLS/FILE/BFNC/LFNC/
// SFST/SFND/ERON/ERSE — merge seam is the one dispatch arm touched in
// exec_h3b.
#[path = "h3ops/mod.rs"]
pub mod h3ops;
// END H3OPS WIRING
