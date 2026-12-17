#!/usr/bin/env python3
"""sw-155 poison matrix for yashuttle-halmat-loader H3-lite (ragc #48 row 15).

New mutants per h3lite op (src/h3lite/mod.rs) plus one per wiring hook
(src/interp.rs). One mutation per run; each MUST turn `cargo test` red
(rc=101) or HANG (killed at budget — hang counts as detected). Every mutant
runs in a FRESH scratch copy of the crate (repo checkout never mutated)
with its own CARGO_TARGET_DIR under that scratch, sequential, one process
group per mutant (start_new_session; on the 300 s budget the whole
cargo/test tree is SIGKILLed via killpg; orphans referencing the scratch
are swept first). Same v4 harness contract as oracle/poison.py (sw-151).

sw-155-v2 restack on master 0b5548e RETIRED these superseded mutants
(h3int inline dispatch wins per H3LITE-NOTES; the mutated code is
unreachable, so a run would only measure dead code):
  h3l_stri_off1 / h3l_sint_run / h3l_sint_idx / h3l_hook_sint_off —
    exec_h3c OP_STRI arm + OP_SINT OFFSET+LIT arm (h3c/mod.rs,
    init_bits::xint_offset_run) now own the STRI/SINT run.
  h3l_adlp_fall — exec_one's inline no-op arm matches ADLP/IDLP/DLPE/
    SLRI/ELRI/ETRI before the catch-all.
  h3l_fdef_pc1 — exec_h3c OP_TDEF|OP_FDEF|OP_PDEF arm intercepts the
    def-skip jump.
20 active mutants remain, all reachable through interp_h3lite/interp_hal
decks (h3l_dsub_flatten killed by tests/fixtures/test_arr2d_nonsq: 2x3
array, distinct per-cell values, off-diagonal + row-slice reads).

sw-161 adds 8 last-mile mutants (31 total): nested-XXST frame push, XXND
IND-alias resolve, struct-field BIT kind stamp, container bind/capture/
writeback, 1-D `,*` — all KILLED by the sw-161 un-deferred h3c goldens
(h3c table +5 scheduler mutants too: swap/gate/acquire/release).

sw-166 adds 7 CHARACTER-subscript / assumed-size-bind mutants (38 total):
h3l_ctp_gate_off / h3l_ctp_offby1 / h3l_ctp_width / h3l_csidx_offby1 /
h3l_csidx_gate_off are KILLED by the newly promoted char_subscript,
ctoi_invalid_digit(__b) and h3b_charsub decks; h3l_csz_sign_swap and
h3l_assumed_bind_off are proven-equivalent survivors citing the
reformat_csz / vsum deferred pins (same "proven survivor citing a
deferred pin" convention as the h3b table). h3l_nest_push_off, which
survives on the folded master, is disposed as a GREEN-DECK DEAD-PATH by
reach-probe (NOTES "h3l_nest_push_off disposition"); its kill owner is
the deferred outer170_vecinit pin.
This run also adopts the h3b harness's build-gate (a mutant that does not
COMPILE is a SKIP, not a kill), the Q10_SHARED_TARGET opt-in and the
non-vacuity test-count gate.

sw-158 adds 3 clamp-direction mutants (23 total): each drops the per-dim
below-extent clamp introduced by the stock-faithful clamp fix at one
changed site in dsub(), restoring the pre-fix rem_euclid wrap. All three
are KILLED by the negwrap (2-D) and negwrap1d (1-D) goldens.

Killability scope: the array/matrix h5 deck fixtures are silent (no
stdout), so pure element-INDEX mutants of their write paths would be
equivalent; only rc-affecting mutants were kept. Silent-fixture equivalence
is documented in yashuttle-RECON NOTES (poison section).

usage: python3 poison_h3lite.py <path-to-yashuttle-halmat-loader-crate> [skip-name ...]
Log: ~/.hermes/cache/scratch/logs/sw155_poison_halmat_loader_h3lite.log
"""
import glob
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile

CRATE = os.path.abspath(sys.argv[1])
SKIP = set(sys.argv[2:])
BUDGET_S = 300
LOG = os.path.expanduser("~/.hermes/cache/scratch/logs/sw155_poison_halmat_loader_h3lite.log")
os.makedirs(os.path.dirname(LOG), exist_ok=True)

H3L = "src/h3lite/mod.rs"
INT = "src/interp.rs"

# name, file, old, new  (str.replace, first occurrence; old must be unique)
MUTATIONS = [
    # --- DSUB (subscript refs) ---
    ("h3l_dsub_flatten", H3L,
     "let lin = r as i64 * rc.1 as i64 + c as i64;",
     "let lin = c as i64 * rc.1 as i64 + r as i64;"),
    # sw-158 clamp-direction mutants: drop the per-dim below-extent clamp at
    # each site changed by the clamp fix (restores the pre-fix rem_euclid
    # wrap). Killed by tests/fixtures/test_negwrap golden unless noted.
    ("h3l_dsub_clamp_r", H3L,
     "let r = (subs[0].unwrap() - 1).max(0);",
     "let r = (subs[0].unwrap() - 1);"),
    ("h3l_dsub_clamp_c", H3L,
     "let c = (subs[1].unwrap() - 1).max(0);",
     "let c = (subs[1].unwrap() - 1);"),
    ("h3l_dsub_clamp1d", H3L,
     "let lin = (subs[0].unwrap() - 1).max(0) as i64;",
     "let lin = (subs[0].unwrap() - 1) as i64;"),
    ("h3l_dsub_rowbase", H3L,
     "base: r * rc.1 as usize, count: rc.1 as usize }",
     "base: (r + 1) * rc.1 as usize, count: rc.1 as usize }"),
    ("h3l_dsub_fixed_swap", H3L,
     "let fixed = if num == 2 { subs[1 - axis] } else { None };",
     "let fixed = if num == 2 { subs[axis] } else { None };"),
    ("h3l_handles_nodsub", H3L,
     "OP_DSUB | OP_ADLP | OP_IDLP | OP_DLPE | OP_CASN | OP_CCAT | OP_ITOC",
     "OP_ADLP | OP_IDLP | OP_DLPE | OP_CASN | OP_CCAT | OP_ITOC"),
    # --- ADLP/DLPE/ETRI markers ---
    # --- CASN / CCAT / ITOC (CHARACTER trio) ---
    ("h3l_casn_src", H3L,
     "it.write_destination(&o[1], &a, ins);",
     "it.write_destination(&o[0], &a, ins);"),
    ("h3l_ccat_swap", H3L,
     "let mut r = x.clone();\n                        r.extend_from_slice(y);",
     "let mut r = y.clone();\n                        r.extend_from_slice(x);"),
    ("h3l_itoc_pad", H3L,
     'format!("{}", to_int(&a))',
     'format!("{:>3}", to_int(&a))'),
    # --- SSPR / SSDV (class-5 scalars) ---
    ("h3l_sspr_div", H3L,
     "Scalar::multiply(to_scalar(&a), to_scalar(&b))",
     "Scalar::divide(to_scalar(&a), to_scalar(&b)).unwrap_or_else(|| Scalar::multiply(to_scalar(&b), to_scalar(&a)))"),
    ("h3l_ssdv_swap", H3L,
     "match Scalar::divide(to_scalar(&a), to_scalar(&b)) {",
     "match Scalar::divide(to_scalar(&b), to_scalar(&a)) {"),
    # --- STRI / SINT-OFF repeated-initialize group ---
    # --- FDEF/PDEF/FCAL/PCAL/RTRN + CALL-bracket coordination ---
    ("h3l_fcal_target", H3L,
     "let target = it.h3l.def_pos[callee] + 1;",
     "let target = it.h3l.def_pos[callee];"),
    ("h3l_fcal_result", H3L,
     "result_vac: if op == OP_FCAL { Some(ins.index) } else { None },",
     "result_vac: if op == OP_FCAL { Some(ins.index + 1) } else { None },"),
    ("h3l_rtrn_result", H3L,
     "if let Some(slot) = fr.result_vac {",
     "if false { let slot = 0usize;"),
    ("h3l_pcal_param", H3L,
     "return e.sym_ptr as usize + i;",
     "return e.sym_ptr as usize + i + 1;"),
    ("h3l_xxnd_assign", H3L,
     "if !arg.is_assign {\n                continue;\n            }",
     "if arg.is_assign {\n                continue;\n            }"),
    # --- wiring hooks in interp.rs (one per seam) ---
    ("h3l_hook_vacwrite_off", INT,
     "if h3lite::owns_ref(self, slot) {\n                return h3lite::write_vac(self, op, val, ins);\n            }",
     "if false && h3lite::owns_ref(self, slot) {\n                return h3lite::write_vac(self, op, val, ins);\n            }"),
    ("h3l_hook_vacread_off", INT,
     "if let Some(v) = h3lite::read_ref(self, slot) {",
     "if let Some(v) = Option::<Value>::None {"),
    ("h3l_hook_clos_off", INT,
     "if (h3lite::handles(op) && !(op == OP_RTRN && !self.h3l.in_call()))\n                    || (op == OP_CLOS && self.h3l.in_call())", # q14: sw-163 struct-CALL guard hook form
     "if h3lite::handles(op) && !(op == OP_RTRN && !self.h3l.in_call())"),
    ("h3l_hook_xxnd_off", INT,
     "if h3lite::xxnd(self, ins) {",
     "if false && h3lite::xxnd(self, ins) {"),
    ("h3l_hook_xxar_off", INT,
     "if h3lite::xxar(self, ins) {",
     "if false && h3lite::xxar(self, ins) {"),
    ("h3l_hook_xxst_off", INT,
     "if h3lite::xxst(self, ins) {",
     "if false && h3lite::xxst(self, ins) {"),
    # --- sw-161 last-mile: nested brackets, whole-struct/container call
    # args, 1-D `,*`. All KILLED by the newly un-deferred h3c goldens
    # (exclusive_cutoff / exclusive_serialized / reentrant_automatic /
    # examplen180 / bit_array_dsub). ---
    ("h3l_nest_push_off", H3L,
     "            let prev = it.h3l.pending.take();\n            it.h3l.suspended.push(prev);",
     "            // mutant: enclosing frame dropped (nested CALL lost)"),
    ("h3l_xxnd_ind_off", H3L,
     "let target = resolve_call_target(it, p.target);",
     "let target = p.target;"),
    ("h3l_csfield_bit_off", H3L,
     "                dst.entry.kind = SytKind::Bit;\n                dst.entry.bit_value = src.entry.bit_value;",
     "                dst.entry.bit_value = src.entry.bit_value;"),
    ("h3l_cont_bind_off", H3L,
     "if let Some(ca) = &arg.cont {",
     "if let Some(ca) = arg.cont.as_ref().filter(|_| false) {"),
    ("h3l_cont_wb_off", H3L,
     "if arg.dest.qual == QUAL_SYT\n                && it.is_array_shaped(arg.dest.data as usize)\n                && it.is_array_shaped(param)",
     "if false && arg.dest.qual == QUAL_SYT\n                && it.is_array_shaped(arg.dest.data as usize)\n                && it.is_array_shaped(param)"),
    ("h3l_dsub_star1d_off", H3L,
     "} else if num == 2 && base_syt != usize::MAX && rc.1 <= 1 && fixed.is_some() {", # q14: sw-163 added base_syt guard
     "} else if false {"),
    ("h3l_cont_capt_off", H3L,
     "if op.qual == QUAL_SYT && (1..=6).contains(&op.tag1) && it.is_array_shaped(op.data as usize) {",
     "if false {"),
    ("h3l_vaccont_capt_off", H3L,
     "if let Some((els, rows, cols, is_int)) = vac_container(it, op) {",
     "if let Some((els, rows, cols, is_int)) = vac_container(it, op).filter(|_| false) {"),
    # --- sw-166 CHARACTER DSUB (to-partition + single-index).
    # Killers: char_subscript, ctoi_invalid_digit(__b), h3b_charsub
    # (all promoted this seam). ---
    ("h3l_ctp_gate_off", H3L,
     "if ins.operands[0].qual == QUAL_SYT && ins.tag == 2 && cnt >= 3 && ins.operands[1].tag1 == 2 {",
     "if false {"),
    # sw-169 re-pin (anchor count=2 after sw-168's
    # LIT-base twin): SYT-base block span (gate -> slice line).
    ("h3l_ctp_offby1_sym", H3L,
     'if ins.operands[0].qual == QUAL_SYT && ins.tag == 2 && cnt >= 3 && ins.operands[1].tag1 == 2 {\n        let cbase = ins.operands[0].data as usize;\n        ensure(it, cbase);\n        let src = it.syt[cbase].char_value.clone();\n        let len = src.len() as i32;\n        let mut oi = 1usize;\n        let start = match to_partition_bound(it, ins, &mut oi, len) {\n            Ok(v) => v,\n            Err(()) => {\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let end = match to_partition_bound(it, ins, &mut oi, len) {\n            Ok(v) => v,\n            Err(()) => {\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let start = start.max(1);\n        let end = end.min(len);\n        let width = (end - start + 1).max(0) as usize;\n        let sub = src.get((start - 1) as usize..(start - 1) as usize + width).unwrap_or(&[]).to_vec();',
     'if ins.operands[0].qual == QUAL_SYT && ins.tag == 2 && cnt >= 3 && ins.operands[1].tag1 == 2 {\n        let cbase = ins.operands[0].data as usize;\n        ensure(it, cbase);\n        let src = it.syt[cbase].char_value.clone();\n        let len = src.len() as i32;\n        let mut oi = 1usize;\n        let start = match to_partition_bound(it, ins, &mut oi, len) {\n            Ok(v) => v,\n            Err(()) => {\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let end = match to_partition_bound(it, ins, &mut oi, len) {\n            Ok(v) => v,\n            Err(()) => {\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let start = start.max(1);\n        let end = end.min(len);\n        let width = (end - start + 1).max(0) as usize;\n        let sub = src.get(start as usize..start as usize + width).unwrap_or(&[]).to_vec();'),
    # kill owner reformat_csz (LIT base).
    # sw-169 re-pin: LIT-base block span (gate -> slice line).
    ("h3l_ctp_offby1_lit", H3L,
     'if ins.operands[0].qual == QUAL_LIT {\n        if ins.tag != 2 || cnt < 3 || ins.operands[1].tag1 != 2 {\n            it.fail(ins, "DSUB: unsupported subscript shape on a literal/CONSTANT base".into());\n            it.pc = pc0 + 1;\n            return;\n        }\n        let basev = match it.resolve_operand(&ins.operands[0], ins) {\n            Ok(v) => v,\n            Err(()) => {\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let src = match &basev {\n            Value::Str(s) => s.clone(),\n            _ => {\n                it.fail(ins, "DSUB: literal base is not a CHARACTER constant".into());\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let len = src.len() as i32;\n        let mut oi = 1usize;\n        let start = match to_partition_bound(it, ins, &mut oi, len) {\n            Ok(v) => v,\n            Err(()) => {\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let end = match to_partition_bound(it, ins, &mut oi, len) {\n            Ok(v) => v,\n            Err(()) => {\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let start = start.max(1);\n        let end = end.min(len);\n        let width = (end - start + 1).max(0) as usize;\n        let sub = src.get((start - 1) as usize..(start - 1) as usize + width).unwrap_or(&[]).to_vec();',
     'if ins.operands[0].qual == QUAL_LIT {\n        if ins.tag != 2 || cnt < 3 || ins.operands[1].tag1 != 2 {\n            it.fail(ins, "DSUB: unsupported subscript shape on a literal/CONSTANT base".into());\n            it.pc = pc0 + 1;\n            return;\n        }\n        let basev = match it.resolve_operand(&ins.operands[0], ins) {\n            Ok(v) => v,\n            Err(()) => {\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let src = match &basev {\n            Value::Str(s) => s.clone(),\n            _ => {\n                it.fail(ins, "DSUB: literal base is not a CHARACTER constant".into());\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let len = src.len() as i32;\n        let mut oi = 1usize;\n        let start = match to_partition_bound(it, ins, &mut oi, len) {\n            Ok(v) => v,\n            Err(()) => {\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let end = match to_partition_bound(it, ins, &mut oi, len) {\n            Ok(v) => v,\n            Err(()) => {\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let start = start.max(1);\n        let end = end.min(len);\n        let width = (end - start + 1).max(0) as usize;\n        let sub = src.get(start as usize..start as usize + width).unwrap_or(&[]).to_vec();'),
    # sw-169 re-pin: SYT-base block span (gate -> width line).
    ("h3l_ctp_width_sym", H3L,
     'if ins.operands[0].qual == QUAL_SYT && ins.tag == 2 && cnt >= 3 && ins.operands[1].tag1 == 2 {\n        let cbase = ins.operands[0].data as usize;\n        ensure(it, cbase);\n        let src = it.syt[cbase].char_value.clone();\n        let len = src.len() as i32;\n        let mut oi = 1usize;\n        let start = match to_partition_bound(it, ins, &mut oi, len) {\n            Ok(v) => v,\n            Err(()) => {\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let end = match to_partition_bound(it, ins, &mut oi, len) {\n            Ok(v) => v,\n            Err(()) => {\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let start = start.max(1);\n        let end = end.min(len);\n        let width = (end - start + 1).max(0) as usize;\n        let sub = src.get((start - 1) as usize..(start - 1) as usize + width).unwrap_or(&[]).to_vec();',
     'if ins.operands[0].qual == QUAL_SYT && ins.tag == 2 && cnt >= 3 && ins.operands[1].tag1 == 2 {\n        let cbase = ins.operands[0].data as usize;\n        ensure(it, cbase);\n        let src = it.syt[cbase].char_value.clone();\n        let len = src.len() as i32;\n        let mut oi = 1usize;\n        let start = match to_partition_bound(it, ins, &mut oi, len) {\n            Ok(v) => v,\n            Err(()) => {\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let end = match to_partition_bound(it, ins, &mut oi, len) {\n            Ok(v) => v,\n            Err(()) => {\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let start = start.max(1);\n        let end = end.min(len);\n        let width = (end - start).max(0) as usize;\n        let sub = src.get((start - 1) as usize..(start - 1) as usize + width).unwrap_or(&[]).to_vec();'),
    # sw-169 re-pin: LIT-base block span (gate -> width line).
    ("h3l_ctp_width_lit", H3L,
     'if ins.operands[0].qual == QUAL_LIT {\n        if ins.tag != 2 || cnt < 3 || ins.operands[1].tag1 != 2 {\n            it.fail(ins, "DSUB: unsupported subscript shape on a literal/CONSTANT base".into());\n            it.pc = pc0 + 1;\n            return;\n        }\n        let basev = match it.resolve_operand(&ins.operands[0], ins) {\n            Ok(v) => v,\n            Err(()) => {\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let src = match &basev {\n            Value::Str(s) => s.clone(),\n            _ => {\n                it.fail(ins, "DSUB: literal base is not a CHARACTER constant".into());\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let len = src.len() as i32;\n        let mut oi = 1usize;\n        let start = match to_partition_bound(it, ins, &mut oi, len) {\n            Ok(v) => v,\n            Err(()) => {\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let end = match to_partition_bound(it, ins, &mut oi, len) {\n            Ok(v) => v,\n            Err(()) => {\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let start = start.max(1);\n        let end = end.min(len);\n        let width = (end - start + 1).max(0) as usize;\n        let sub = src.get((start - 1) as usize..(start - 1) as usize + width).unwrap_or(&[]).to_vec();',
     'if ins.operands[0].qual == QUAL_LIT {\n        if ins.tag != 2 || cnt < 3 || ins.operands[1].tag1 != 2 {\n            it.fail(ins, "DSUB: unsupported subscript shape on a literal/CONSTANT base".into());\n            it.pc = pc0 + 1;\n            return;\n        }\n        let basev = match it.resolve_operand(&ins.operands[0], ins) {\n            Ok(v) => v,\n            Err(()) => {\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let src = match &basev {\n            Value::Str(s) => s.clone(),\n            _ => {\n                it.fail(ins, "DSUB: literal base is not a CHARACTER constant".into());\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let len = src.len() as i32;\n        let mut oi = 1usize;\n        let start = match to_partition_bound(it, ins, &mut oi, len) {\n            Ok(v) => v,\n            Err(()) => {\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let end = match to_partition_bound(it, ins, &mut oi, len) {\n            Ok(v) => v,\n            Err(()) => {\n                it.pc = pc0 + 1;\n                return;\n            }\n        };\n        let start = start.max(1);\n        let end = end.min(len);\n        let width = (end - start).max(0) as usize;\n        let sub = src.get((start - 1) as usize..(start - 1) as usize + width).unwrap_or(&[]).to_vec();'),
    ("h3l_csidx_offby1", H3L,
     "vec![src[idx as usize - 1]]",
     "if idx < src.len() as i32 { vec![src[idx as usize]] } else { Vec::new() }"),
    ("h3l_csidx_gate_off", H3L,
     "if ins.operands[0].qual == QUAL_SYT && cnt == 2 && ins.tag == 2 && ins.operands[1].tag1 == 1 {",
     "if false {"),
    # CSZ `#`-relative bound arithmetic: only reformat_csz's `C(1 TO
    # #-DECIMALS)` reaches it and that deck stays DEFERRED (BFNC 40).
    ("h3l_csz_sign_swap", H3L,
     "1 => Ok(len + adj),\n            2 => Ok(len - adj),",
     "1 => Ok(len - adj),\n            2 => Ok(len + adj),"),
    # Assumed-size (ARRAY(*)) sized-from-argument arm: vsum's VSUM(V) is
    # the only negative-dim-sentinel binding in the corpus.
    ("h3l_assumed_bind_off", H3L,
     "if pc != n && pc != 0 && !assumed {",
     "if pc != n {"),
    # --- sw-168 residual tier. Killers: reformat_csz (promoted),
    # unit_vcrs_fpu_leak, vsum (promoted). ---
    # LIT/CONSTANT-base to-partition arm off (interp.c 6703-6741).
    ("h3l_litbase_gate_off", H3L,
     "if ins.operands[0].qual == QUAL_LIT {",
     "if false {"),
    # AOV row/col shape seed off: `V N:` falls to the (rows x 1) El arm.
    ("h3l_aov_seed_off", H3L,
     "if !e.aom && e.rows > 0 && e.cols > 1 {",
     "if false {"),
    # FCAL RTRN SYT-container gate off (first disjunct): vsum's
    # vector return degrades to the scalar read.
    ("h3l_rtrn_cont_off", H3L,
     "let whole = (o[0].qual == QUAL_SYT",
     "let whole = (false || false && o[0].qual == QUAL_SYT"),
    # '*' row-slice materialization off the QUAL_VAC container resolve:
    # xADD over V N: fails "container operand expected" again.
    ("h3l_rowmat_off", INT,
     "if let Some(h3lite::DsubRef::Row { syt, base, count }) = self.h3l.refs.get(&(op.data as usize)) {",
     "if let Some(h3lite::DsubRef::Row { syt, base, count }) = self.h3l.refs.get(&(op.data as usize)).filter(|_| false) {"),
    # Row-materialize bounds guard off (raw index): restores the
    # sw-168: the stock vac-ref bounds (interp.c 982-990) on the
    # materialized-column read: dropping the Option-guarded index for a
    # raw one revives the sched3c matrix_col_assign panic (pre-fix deck
    # verdict: whole interp_hal binary abort, len 4096 index 4131). If
    # current decks always hit the entry, the fail arm is defensive and
    # this survives as such.
    ("h3l_rowmat_empty_guard_off", INT,
     "                        match self.h3l.els.get(&syt).and_then(|e| e.get(base + i)) {",
     "                        match Some(&self.h3l.els[&syt][base + i]) {"),
    # --- sw-169: RTRN ret_whole_xpt disjunct (interp.c 13274-13292).
    # Kill owner: outer_struct (promoted sw-169) — gate off degrades
    # `RETURN X.V` to the scalar path, reviving the w#61 zeros.
    ("h3l_rtrn_xpt_off", H3L,
     "|| (o[0].qual == QUAL_XPT\n                            && super::h3ops2::xpt_slot(it, &o[0]).map_or(false, |(_, f, _, _)| {\n                                it.sym_of(f).map_or(false, |s| s.hal_class == 4 && s.cols > 0)\n                            }));",
     "|| false;"),
    # --- sw-170 silent-red arming, one per fix; kill owners: bit_index /
    # bit_index__b (bitpart scalar offset -1 per stock interp.c 1016-1032,
    # 7557-7577), mismatch_array (Row replay resolve = container
    # [arrayed_index % count], stock 1052-1099), array_of_vector (AOV
    # (rows,cols) shape from the entry, stock 1707-1739), and
    # h3ops2::tests::phantom_vac_read_fails_loud (lost-store guard, stock
    # 1072-1083 silent-zero-is-a-bug comment). ---
    ("h3l_bitpart_scalar_off", H3L,
     "it.vac.insert(ins.index, VacSlot::BRef(base_syt, position, 1, -1));",
     "it.vac.insert(ins.index, VacSlot::BRef(base_syt, position, 1, 0));"),
    ("h3l_rowreplay_head", H3L,
     "let idx = *base + (it.arrayed_index as usize) % *count;",
     "let idx = *base;"),
    ("h3l_aov_shape_off", H3L,
     "if e.rows > 0 && e.cols > 0 {",
     "if false {"),
    ("h3l_hook_phantom_silent", INT,
     'self.fail(ins, format!("VAC slot {slot} read before any assignment (lost store?)"));',
     "return Ok(Value::Int(0));"),
    # sw-170b (bitconcat257 scope): the two array-BIT bitpart arms. Both
    # element-SELECT payloads (elem→const/-1/permute) are DATA-EQUIVALENT on
    # this deck, PROVEN (see oracle/h3lite/poison-run-20261217-sw170.log):
    #  (1) `INITIAL(HEX'3BE2')` broadcasts one word to all 3 elements, so any
    #      element select reads the same 0x3BE2;
    #  (2) the stock golden is `AVERAGE= 0000...0` — the BIT$(5 AT #-4)(...)
    #      placements truncate to zero inside BIT(16) REGARDLESS of the SUM
    #      input (probe: reads returning 0x3BE2 and reads returning 0 both
    #      match byte-exact), so the axis arm's value channel is unobservable.
    # The axis arm's ONLY observable channel is its range guard, so that is
    # what its payload flips (valid 5-bit ranges abort => deck rc 1 vs golden
    # rc 0). elemidx keeps a value mutation (its AND-chain term DOES survive
    # truncation): width 1→2 makes DATA$(i:16)=2 instead of 0.
    # Kills (single-mutant isolation, rc=101): bitconcat257 in h3b_engine.
    ("h3l_bitpart_axis_elem_off", H3L,
     "if width < 0 || width > 32 || position < 1 || position + width - 1 > decl {",
     "if width < 0 || width > 4 || position < 1 || position + width - 1 > decl {"),
    ("h3l_bitpart_elemidx_off", H3L,
     "it.vac.insert(ins.index, VacSlot::BRef(base_syt, position, 1, elem as i32));",
     "it.vac.insert(ins.index, VacSlot::BRef(base_syt, position, 2, elem as i32));"),
    # sw-170c: dsub column slice loses its writable stride — the VASN
    # scatter becomes contiguous (matrix_col_assign writes wrong cells).
    # Kill: matrix_col_assign (stdout diff).
    ("h3l_colwref_stride_off", H3L,
     "wref: (base_syt, c as usize, rc.1 as usize) },",
     "wref: (base_syt, c as usize, 1) },"),
]

# sw-161: handles_nodsub is NO LONGER equivalent — the sw-161 goldens
# (bit_array_dsub 1-D `,*`) distinguish h3lite dsub from h3int inline
# dispatch; the sweep at 8bccf4f shows rc=101 (KILLED).
# sw-166 expected survivors (proven-equivalent on every GREEN deck; each
# names the deferred deck that is its only kill owner):
#  h3l_csz_sign_swap — flips `#+k`/`#-k` CSZ bound arithmetic; the only
#    CSZ operand in the corpus is reformat_csz's `C(1 TO #-DECIMALS)`
#    (tests/h3b_engine.rs DEFERRED: BFNC selector 40 lands first at #96).
#  h3l_assumed_bind_off — restores the shape-conformance check for
#    unallocated/assumed-size parameters; the only negative-dim-sentinel
#    binding is vsum's VSUM(V) (tests/h3b_engine.rs DEFERRED: stalls at
#    #49 "container operand expected", the AOV row-slice/FCAL-VECTOR
#    return residual).
# sw-168: h3l_csz_sign_swap and h3l_assumed_bind_off LEFT the set —
# their named kill owners reformat_csz and vsum were promoted byte-exact
# (sw-168), and the sweep confirms both flip those decks red.
EXPECTED_SURVIVORS = {"h3l_nest_push_off", "h3l_rowmat_empty_guard_off",
                      "h3l_ctp_offby1_lit", "h3l_aov_seed_off",
                      "h3l_aov_shape_off"}
# q1516-fold additions (reach-probes q1516-probe.py / q1516-probe2.py,
# unmutated + mutated scratch builds, full loader suite serial):
# h3l_ctp_offby1_lit — PROVEN data-equivalence: the LIT ctp slice site
#   executes exactly 2x suite-wide, both h3b/interp reformat_csz, site
#   vals=(len=20, start=1, width=2, uniform=true): off-by-one shifts to
#   get(1..3) inside a uniform 20-char ZEROS run -> byte-identical slice.
# h3l_aov_seed_off — DEAD-PATH on the folded tree: sw-168's SytEntry
#   fallback branch (h3lite/mod.rs:785, `!aom && rows>0 && cols>1`)
#   executes 0x across the whole suite (probe 1: SEED206 15 hits,
#   FALLBACK785 0 hits) — sw-170's ensure() shape seed already covers
#   every deck that reached it on the sw-168 base.
# h3l_aov_shape_off — PROVEN redundancy (the fold's "guards must not
#   double-count" case): with seeding gated off, FALLBACK785 fires for
#   the SAME decks (array_of_vector/vsum, probe 2) carrying the SAME
#   (rows,cols)=(3,3) values SEED206 logged on the unmutated tree;
#   suite stays green because the two arms are one logical recipe.
#   When a deck needs a shape NEITHER arm covers, both mutants go red.
# h3l_nest_push_off — DEAD-PATH on every green deck (sw-166 reach-probe,
# NOTES "h3l_nest_push_off disposition"): the mutated nested-CALL frame
# push executes 0 times across all green decks in every suite; its ONE
# suite-wide execution is deferred outer170_vecinit (pc=40), which is
# red regardless — its kill owner is the outer170_vecinit DEFERRED pin
# (FCAL VECTOR return residual, NOTES seam 2). Remove this entry when
# outer170_vecinit is promoted.
# h3l_rowmat_empty_guard_off (sw-169 disposition) — PROVEN-equivalent
# (q10 bucket): the mutated raw index differs from the Option-guarded
# read ONLY when the composite column entry is missing, and no green
# deck reaches a missing entry (loud BOUNDS fail there is a red-deck
# path; the h3b harness catch_unwinds it to the same deferred-red).
# Live-site proof: serial full-suite sweep rc=0 with the mutant live
# under the global POISON.lock, every green golden byte-identical
# (receipt oracle/h3lite/poison-run-20261216-sw169.log; pre-lock runs
# 2026-12-16 are VOID per the OOM incident rule, not cited). Kill
# owner: deferred
# matrix_col_assign WRITE side (write_vac DsubRef::Row strided arm,
# sw-168 residual 3). Remove this entry when matrix_col_assign is
# promoted.
# h3l_dsub_clamp_r / h3l_dsub_clamp_c / h3l_dsub_clamp1d (sw-158) — KILLED.
# clamp_r/clamp_c by the negwrap golden (2-D below-extent reads land wrong);
# clamp1d by the negwrap1d golden (1-D ARRAY(3) INITIAL(101,102,103), variable
# subscript 0/-1 -> stock clamp lands element 1 (interp.c 7796-7797); 5 ->
# flat 4 %3 wraps to element 2 (7802); write-back proves the ref is clamped).
# The 1-D fallback IS language-reachable (variable subscripts are not
# PASS1-checked; only LITERAL out-of-extent subscripts abort SR4/P8), so the
# mutant is pinned by golden, not by written proof.
# h3l_handles_nodsub — PROVEN-equivalent (q10 bucket), NOT a coverage gap:
# dropping OP_DSUB from h3lite::handles() routes every corpus DSUB through
# h3int's inline exec_dsub (interp.rs `OP_DSUB => return self.exec_dsub(ins)`
# — port of the stock yaHALMAT2 interp.c inline subscript engine: same
# element-address arithmetic against the same SYT container store both
# tiers now share). Live-site proof: full `cargo test` rc=0 with the
# mutant live (sweep 2026-12-15 KILLED=19/20 + standalone re-run,
# sw155v2-proven-handles_nodsub.log) — every deck golden, incl.
# test_arr2d_nonsq (off-diagonal + row-slice + wrap), byte-identical on
# both tiers ⇒ indistinguishable on the corpus.


def sweep_orphans(scratch):
    """SIGKILL cargo/test orphans referencing this scratch dir (lock hazard)."""
    me, parent = os.getpid(), os.getppid()
    for d in glob.glob("/proc/[0-9]*/cmdline"):
        pid = int(d.split("/")[2])
        if pid in (me, parent):
            continue
        try:
            cmd = open(d, "rb").read().replace(b"\0", b" ").decode(errors="replace")
        except OSError:
            continue
        if scratch in cmd:
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass


def run_mutant(name, rel, old, new, logf):
    scratch = tempfile.mkdtemp(prefix=f"sw155_poison_{name}_")
    crate = os.path.join(scratch, "crate")
    shutil.copytree(CRATE, crate, ignore=shutil.ignore_patterns("target"))
    path = os.path.join(crate, rel)
    src = open(path).read()
    if src.count(old) != 1:
        line = f"[{name}] SKIP (pattern count={src.count(old)})"
        print(line); logf.write(line + "\n"); logf.flush()
        shutil.rmtree(scratch, ignore_errors=True)
        return None
    open(path, "w").write(src.replace(old, new, 1))
    # Shared target dir (opt-in, serial matrices only; h3b-harness parity):
    # the crate has zero deps, so per-mutant rebuild is one crate. NEVER
    # share across CONCURRENT lanes.
    shared = os.environ.get("Q10_SHARED_TARGET")
    env = dict(os.environ,
               CARGO_TARGET_DIR=shared or os.path.join(scratch, "target"),
               RUST_TEST_THREADS="1")
    # Build gate (h3b-harness parity): a mutant that does not COMPILE was
    # previously counted as a kill (cargo test rc=101 covers compile
    # errors too). A non-compiling mutant tests nothing — SKIP it.
    with open(os.path.join(scratch, "build.err"), "wb") as berr:
        b = subprocess.run(["cargo", "build", "--tests", "-j2"], cwd=crate,
                           env=env, stdout=subprocess.DEVNULL, stderr=berr,
                           start_new_session=True, timeout=BUDGET_S)
    if b.returncode != 0:
        line = f"[{name}] SKIP (build-fail; mutant does not compile)"
        print(line); logf.write(line + "\n"); logf.flush()
        sweep_orphans(scratch)
        shutil.rmtree(scratch, ignore_errors=True)
        return None
    out_path = os.path.join(scratch, "cargo-test.out")
    sweep_orphans(scratch)
    with open(out_path, "wb") as outf:
        proc = subprocess.Popen(
            ["cargo", "test", "-j2", "--", "--test-threads=1"],
            cwd=crate, env=env, stdout=outf, stderr=subprocess.STDOUT,
            start_new_session=True)
        kind = "test"
        try:
            rc = proc.wait(timeout=BUDGET_S)
        except subprocess.TimeoutExpired:
            kind = "timeout"
            try:
                os.killpg(os.getpgid(proc.pid), signal.SIGKILL)
            except OSError:
                pass
            proc.wait()
            rc = -9
    # Non-vacuity gate (q10 parity): a verdict from zero executed tests
    # is not a verdict.
    try:
        tout = open(out_path, errors="replace").read()
    except OSError:
        tout = ""
    n_tests = sum(int(m_) for m_ in re.findall(r"test result: \w+\. (\d+) passed", tout)) \
        + sum(int(m_) for m_ in re.findall(r"(\d+) failed", tout))
    if n_tests == 0 and rc == 0:
        kind = "VACUOUS-zero-tests"
    sweep_orphans(scratch)
    shutil.rmtree(scratch, ignore_errors=True)
    line = f"[{name}] rc={rc} ({kind}) tests={n_tests}"
    print(line); logf.write(line + "\n"); logf.flush()
    return rc


def main():
    killed = total = proven = 0
    with open(LOG, "w") as logf:
        survivors = []
        for name, rel, old, new in MUTATIONS:
            if name in SKIP:
                continue
            total += 1
            rc = run_mutant(name, rel, old, new, logf)
            if rc is None:
                total -= 1
                continue
            if rc != 0:
                killed += 1
            elif name in EXPECTED_SURVIVORS:
                proven += 1
                logf.write(f"[{name}] expected-equivalent survivor (see NOTES)\n")
            else:
                survivors.append(name)
        logf.write(f"KILLED={killed}/{total} PROVEN={proven} UNEXPLAINED={len(survivors)} DONE\n")
        if survivors:
            logf.write(f"SURVIVORS: {' '.join(survivors)}\n")
    print(f"KILLED={killed}/{total} PROVEN={proven} UNEXPLAINED={len(survivors)}")
    if survivors:
        print("SURVIVORS:", " ".join(survivors))
        sys.exit(1)


if __name__ == "__main__":
    main()