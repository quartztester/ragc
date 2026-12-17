#!/usr/bin/env python3
"""sw-155 q12 poison matrix (row-15 tail: 15 conversion/comparison
arms + SFAR helper, src/h3ops/ + the interp.rs SubRef seam; extended at
L2 with the sw-155-ops2 control/file family: 10 exec-arm + 9 interp-union
dispatch mutants + 8 behavior mutants, src/h3ops2/).

One mutation per run into a FRESH scratch copy of the crate (repo checkout
never mutated); each MUST turn `cargo test` red (rc=101) or HANG (killed at
budget — hang counts as detected). Build-gate first (a mutant that does not
compile tests nothing — SKIP), non-vacuity gate per mutant (tests>0), one
process group per mutant, killpg on timeout, sequential. Three-bucket
register (q10 convention): KILLED / PROVEN-equivalent (EXPECTED_SURVIVORS,
live-site proof) / RETIRED-superseded (RETIRED_SUPERSEDED, citation), gate
UNEXPLAINED=0 EXIT=0.

Kill paths: the green h3b subbit decks (ext06_subbit/subbit/subbit_assign/
subbit_scalar), the live oracle/h3ops nameeq deck, the in-crate h3ops unit
pins, and tests dispatch_table_covers_every_arm (exec_h3ops ownership of
every arm — kills dispatch-routing mutants even for DEFERRED decks whose
replay needs sw-155-ops2's SFST/SFND/EXTN brackets).

usage: python3 poison_h3ops.py <path-to-yashuttle-halmat-loader-crate> [--lane=i/n] [--max=N]
Log: $POISON_LOG or ~/.hermes/cache/scratch/logs/sw155ops1q12_poison_h3ops.log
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
BUDGET_S = 300
LOG = os.environ.get("POISON_LOG") or os.path.expanduser(
    "~/.hermes/cache/scratch/logs/sw155ops1q12_poison_h3ops.log")
os.makedirs(os.path.dirname(LOG), exist_ok=True)

# name, file, old, new  (str.replace, first occurrence; old must be unique)
MUTATIONS = [
    # ---- dispatch ownership, one per arm (kill: dispatch_table_covers_every_arm) ----
    ("h_o1_disp_btoq", "src/h3ops/mod.rs",
     "OP_BTOQ | OP_CTOQ | OP_STOQ | OP_ITOQ => qcvt::op_qcvt(it, ins),",
     "OP_CTOQ | OP_STOQ | OP_ITOQ => qcvt::op_qcvt(it, ins),"),
    ("h_o1_disp_ctoq", "src/h3ops/mod.rs",
     "OP_BTOQ | OP_CTOQ | OP_STOQ | OP_ITOQ => qcvt::op_qcvt(it, ins),",
     "OP_BTOQ | OP_STOQ | OP_ITOQ => qcvt::op_qcvt(it, ins),"),
    ("h_o1_disp_stoq", "src/h3ops/mod.rs",
     "OP_BTOQ | OP_CTOQ | OP_STOQ | OP_ITOQ => qcvt::op_qcvt(it, ins),",
     "OP_BTOQ | OP_CTOQ | OP_STOQ => qcvt::op_qcvt(it, ins),"),
    ("h_o1_disp_itoq", "src/h3ops/mod.rs",
     "OP_BTOQ | OP_CTOQ | OP_STOQ | OP_ITOQ => qcvt::op_qcvt(it, ins),",
     "OP_BTOQ | OP_CTOQ | OP_STOQ => qcvt::op_qcvt(it, ins),"),
    ("h_o1_disp_sfar", "src/h3ops/mod.rs",
     "        OP_SFAR => shaping::op_sfar(it, ins),\n", ""),
    ("h_o1_disp_vshp", "src/h3ops/mod.rs",
     "OP_VSHP | OP_SSHP | OP_ISHP => shaping::op_flat_shaping(it, ins),",
     "OP_SSHP | OP_ISHP => shaping::op_flat_shaping(it, ins),"),
    ("h_o1_disp_sshp", "src/h3ops/mod.rs",
     "OP_VSHP | OP_SSHP | OP_ISHP => shaping::op_flat_shaping(it, ins),",
     "OP_VSHP | OP_ISHP => shaping::op_flat_shaping(it, ins),"),
    ("h_o1_disp_ishp", "src/h3ops/mod.rs",
     "OP_VSHP | OP_SSHP | OP_ISHP => shaping::op_flat_shaping(it, ins),",
     "OP_VSHP | OP_SSHP => shaping::op_flat_shaping(it, ins),"),
    ("h_o1_disp_mshp", "src/h3ops/mod.rs",
     "        OP_MSHP => shaping::op_mshp(it, ins),\n", ""),
    ("h_o1_disp_tsub", "src/h3ops/mod.rs",
     "        OP_TSUB => structs::op_tsub(it, ins),\n", ""),
    ("h_o1_disp_tasn", "src/h3ops/mod.rs",
     "        OP_TASN => structs::op_tasn(it, ins),\n", ""),
    ("h_o1_disp_tequ", "src/h3ops/mod.rs",
     "        OP_TEQU | OP_TNEQ => structs::op_tequality(it, ins),",
     "        OP_TNEQ => structs::op_tequality(it, ins),"),
    ("h_o1_disp_tneq", "src/h3ops/mod.rs",
     "        OP_TEQU | OP_TNEQ => structs::op_tequality(it, ins),",
     "        OP_TEQU => structs::op_tequality(it, ins),"),
    ("h_o1_disp_nasn", "src/h3ops/mod.rs",
     "        OP_NASN => names::op_nasn(it, ins),\n", ""),
    ("h_o1_disp_nequ", "src/h3ops/mod.rs",
     "        OP_NEQU | OP_NNEQ => names::op_nequality(it, ins),",
     "        OP_NNEQ => names::op_nequality(it, ins),"),
    ("h_o1_disp_nneq", "src/h3ops/mod.rs",
     "        OP_NEQU | OP_NNEQ => names::op_nequality(it, ins),",
     "        OP_NEQU => names::op_nequality(it, ins),"),
    # ---- qcvt family behavior (kill: green subbit decks + unit pins) ----
    ("h_o1_q_bits_zero", "src/h3ops/qcvt.rs",
     "    let bits: u32 = match &a {\n        Value::Bits(b) => *b,",
     "    let bits: u32 = match &a {\n        Value::Bits(_b) => 0,"),
    ("h_o1_q_int_zero", "src/h3ops/qcvt.rs",
     "        Value::Int(i) => *i as u32,",
     "        Value::Int(_i) => 0,"),
    ("h_o1_q_strtoul9", "src/h3ops/qcvt.rs",
     "acc = acc.saturating_mul(10).saturating_add((s[i] - b'0') as u32);",
     "acc = acc.saturating_mul(9).saturating_add((s[i] - b'0') as u32);"),
    ("h_o1_q_tag1_flip", "src/h3ops/qcvt.rs",
     "it.vac.insert(ins.index, VacSlot::SubRef(o[0].data as usize));",
     "it.vac.insert(ins.index, VacSlot::SubRef(o[0].data as usize ^ 1));"),
    ("h_o1_basn_int_zero", "src/h3ops/qcvt.rs",
     "            it.syt[target].value = bits as i32;",
     "            it.syt[target].value = 0;"),
    ("h_o1_basn_bit_zero", "src/h3ops/qcvt.rs",
     "            it.syt[target].bit_value = bits;",
     "            it.syt[target].bit_value = 0;"),
    ("h_o1_basn_scl_flip", "src/h3ops/qcvt.rs",
     "            it.syt[target].scalar = Scalar::from_ibm_words(bits, 0, false);",
     "            it.syt[target].scalar = Scalar::from_ibm_words(bits ^ 1, 0, false);"),
    ("h_o1_seam_target_off", "src/interp.rs",
     "                return h3ops::qcvt::write_subbit_target(self, target, val, ins);",
     "                return h3ops::qcvt::write_subbit_target(self, target + 1, val, ins);"),
    # ---- shaping family behavior (kill: mshp/VSHP unit pins + SFAR bracket pin) ----
    ("h_o1_sfar_gate_inv", "src/h3ops/shaping.rs",
     "    if !it.h3ops.shape_active {",
     "    if it.h3ops.shape_active {"),
    ("h_o1_flat_len_off", "src/h3ops/shaping.rs",
     "    if result.len() != length as usize {",
     "    if false && result.len() != length as usize {"),
    ("h_o1_mshp_rows_shift", "src/h3ops/shaping.rs",
     "    let rows = ((descriptor >> 8) & 0xFF) as usize;",
     "    let rows = ((descriptor >> 4) & 0xFF) as usize;"),
    ("h_o1_mshp_cols_off", "src/h3ops/shaping.rs",
     "    let cols = (descriptor & 0xFF) as usize;",
     "    let cols = ((descriptor & 0xFF) + 1) as usize;"),
    # ---- struct family behavior (kill: tsub_forms/tasn_deep_copies/tequ_tneq unit pins) ----
    ("h_o1_tsub_copyoff", "src/h3ops/structs.rs",
     "it.vac.insert(ins.index, VacSlot::CopyRef { base: o[0].data, copy: copy_number - 1 });",
     "it.vac.insert(ins.index, VacSlot::CopyRef { base: o[0].data, copy: copy_number });"),
    ("h_o1_tsub_ast2", "src/h3ops/structs.rs",
     "            if it.arrayed_index >= 0 { it.arrayed_index + 1 } else { 1 }",
     "            if it.arrayed_index >= 0 { it.arrayed_index + 1 } else { 2 }"),
    ("h_o1_tasn_copy_mis", "src/h3ops/structs.rs",
     "        .filter(|((b, _, c, _), _)| *b == src_base && *c == src_copy)",
     "        .filter(|((b, _, c, _), _)| *b == src_base && *c == src_copy + 1)"),
    ("h_o1_tasn_default", "src/h3ops/structs.rs",
     "(*f, v.entry.clone(), v.elements.clone(), v.cols)",
     "(*f, SytEntry::default(), v.elements.clone(), v.cols)"),
    ("h_o1_tequ_union", "src/h3ops/structs.rs",
     "        if base != lhs_base && base != rhs_base {",
     "        if base != lhs_base {"),
    ("h_o1_tequ_cmp_always", "src/h3ops/structs.rs",
     "                diff.msw == 0 && diff.lsw == 0",
     "                true"),
    ("h_o1_tequ_polarity", "src/h3ops/structs.rs",
     "    let result = if ins.opcode == OP_TEQU { all_equal } else { !all_equal };",
     "    let result = if ins.opcode == OP_TEQU { !all_equal } else { all_equal };"),
    # ---- name family behavior (kill: nameeq deck + nasn_nequ_nneq unit pin) ----
    ("h_o1_nasn_data", "src/h3ops/names.rs",
     "    let target = if o[0].qual == QUAL_SYT { o[0].data } else { HALMAT_NAME_NULL };",
     "    let target = o[0].data;"),
    ("h_o1_nasn_swap", "src/h3ops/names.rs",
     "    let target = if o[0].qual == QUAL_SYT { o[0].data } else { HALMAT_NAME_NULL };",
     "    let target = if o[0].qual != QUAL_SYT { o[0].data } else { HALMAT_NAME_NULL };"),
    ("h_o1_nequ_value", "src/h3ops/names.rs",
     "    let equal = it.syt[a].name_target == it.syt[b].name_target;",
     "    let equal = it.syt[a].value == it.syt[b].value;"),
    ("h_o1_nequ_polarity", "src/h3ops/names.rs",
     "    let result = if ins.opcode == OP_NEQU { equal } else { !equal };",
     "    let result = if ins.opcode == OP_NEQU { !equal } else { equal };"),
    # ---- sw-155-ops2 dispatch ownership, one per family arm ----
    # (kill: h3ops2::tests::dispatch_owns_every_arm — a deleted arm falls
    # into `_ => true`, silent, which every observable-effect pin catches)
    ("h_o2_disp_extn", "src/h3ops2/mod.rs",
     "        OP_EXTN => op_extn(it, ins),\n", ""),
    ("h_o2_disp_idef", "src/h3ops2/mod.rs",
     "        OP_IDEF => op_idef(it, ins),\n", ""),
    ("h_o2_disp_icls", "src/h3ops2/mod.rs",
     "        OP_ICLS => op_icls(it, ins),\n", ""),
    ("h_o2_disp_file", "src/h3ops2/mod.rs",
     "        OP_FILE => op_file(it, ins),\n", ""),
    ("h_o2_disp_eron", "src/h3ops2/mod.rs",
     "        OP_ERON => op_eron(it, ins),\n", ""),
    ("h_o2_disp_erse", "src/h3ops2/mod.rs",
     "        OP_ERSE => op_erse(it, ins),\n", ""),
    ("h_o2_disp_sfst", "src/h3ops2/mod.rs",
     "        OP_SFST => op_sfst(it, ins),\n", ""),
    ("h_o2_disp_sfnd", "src/h3ops2/mod.rs",
     "        OP_SFND => op_sfnd(it, ins),\n", ""),
    ("h_o2_disp_lfnc", "src/h3ops2/mod.rs",
     "        OP_LFNC => op_lfnc(it, ins),\n", ""),
    ("h_o2_disp_bfnc", "src/h3ops2/mod.rs",
     "        OP_BFNC => op_bfnc(it, ins),\n", ""),
    # ---- sw-155-ops2 interp-level routing (kill: live promoted decks;
    # SFAR is deliberately NOT in this union — h3ops owns it, see
    # h_o1_disp_sfar) ----
    ("h_o2_union_extn", "src/interp.rs",
     "            h3ops2::OP_EXTN\n", ""),
    ("h_o2_union_idef", "src/interp.rs",
     "            | h3ops2::OP_IDEF\n", ""),
    ("h_o2_union_icls", "src/interp.rs",
     "            | h3ops2::OP_ICLS\n", ""),
    ("h_o2_union_file", "src/interp.rs",
     "            | h3ops2::OP_FILE\n", ""),
    ("h_o2_union_eron", "src/interp.rs",
     "            | h3ops2::OP_ERON\n", ""),
    ("h_o2_union_erse", "src/interp.rs",
     "            | h3ops2::OP_ERSE\n", ""),
    ("h_o2_union_sfst", "src/interp.rs",
     "            | h3ops2::OP_SFST\n", ""),
    ("h_o2_union_sfnd", "src/interp.rs",
     "            | h3ops2::OP_SFND\n", ""),
    ("h_o2_union_bfnc", "src/interp.rs",
     "            | h3ops2::OP_LFNC\n            | h3ops2::OP_BFNC => return h3ops2::exec(self, ins),",
     "            | h3ops2::OP_LFNC => return h3ops2::exec(self, ins),"),
    # ---- sw-155-ops2 behavior (kills: promoted h3b/h3c decks + unit pins) ----
    # EXTN copy-ref loses the explicit TSUB copy index (kill:
    # extn_consumes_tsub_copyref)
    ("h_o2_extn_copy_zero", "src/h3ops2/mod.rs",
     "                        copy: *copy,", "                        copy: -1,"),
    # EOF hook redirects only SYSTEM handlers, never GOTO (kill:
    # read_eof_onerror)
    ("h_o2_eof_sys", "src/h3ops2/mod.rs",
     "        Some(h) if h.action == ERRACT_GOTO => {",
     "        Some(h) if h.action == ERRACT_SYSTEM => {"),
    # inline FUNCTION RTRN drops the result (kill: inline_rtrn pin + idef deck)
    ("h_o2_inline_zero", "src/h3ops2/mod.rs",
     "        it.set_vac(vac_index, v);", "        it.set_vac(vac_index, Value::Int(0));"),
    # SFST stops clearing the pending list (kill: shaping deck accumulates)
    ("h_o2_sfst_noclear", "src/h3ops2/mod.rs",
     "    it.h3ops.shape_active = true;\n    it.h3ops.shape_items.clear();",
     "    it.h3ops.shape_active = true;"),
    # BFNC RUNTIME reads a frozen clock (kill: h3c runtime deck ordering pin)
    ("h_o2_rt_clock_zero", "src/h3ops2/mod.rs",
     "            let seconds = it.ops2.rt_clock as f64 / TICKS_PER_SECOND;",
     "            let seconds = (it.ops2.rt_clock - 2) as f64 / TICKS_PER_SECOND;"),
    # FILE record addressing off by one (kill: file deck raf round-trip)
    ("h_o2_file_rec_off", "src/h3ops2/mod.rs",
     "    let position = (record_size as i64) * (record_num as i64);",
     "    let position = (record_size as i64) * (record_num as i64 + 1);"),
    # handler lookup ignores task scoping (kill: on_error_scope_task deck)
    ("h_o2_find_task_all", "src/h3ops2/mod.rs",
     "            if h.task != self.cur_task {",
     "            if false && h.task != self.cur_task {"),
    # GOTO-form handler body start off by one instruction (kill:
    # return_on_error / read_eof_onerror handler bodies)
    ("h_o2_eron_gooff", "src/h3ops2/mod.rs",
     "            it.ops2.register(group, member, ERRACT_GOTO, it.pc + 1, false, 0, 0, depth);",
     "            it.ops2.register(group, member, ERRACT_GOTO, it.pc + 2, false, 0, 0, depth);"),
    # ---- sw-155-ops2-q12 (L2) fold-seam mutants ----
    # whole-STRUCTURE WRITE template marker check (kill: tsub deck — a
    # non-0x3E field symbol aborts the capture)
    ("h_o3_sw_tmpl_off", "src/interp.rs",
     "if !self.sym_of(sr.1).map(|s| s.hal_class == 0x3E).unwrap_or(false) {\n                        self.fail(ins, \"WRITE/CALL: structure argument must be a whole (unqualified) structure reference\".into());",
     "if !self.sym_of(sr.1).map(|s| s.hal_class == 0x0A).unwrap_or(false) {\n                        self.fail(ins, \"WRITE/CALL: structure argument must be a whole (unqualified) structure reference\".into());"),
    # RTRN routing seam (H3LITE WIRING): without the yield, an RTRN made
    # below h3lite (inline IDEF body / CALL-bracket call_stack) dies in
    # the h3lite arm (kill: idef + return_on_error decks)
    # ---- sw-164 BFNC selector ports ----
    # TRIM scans back over tabs instead of blanks (kill: outer164/
    # read_skip_column/read_tab — VNAME never matches 'PHI' etc.)
    ("h_o2_trim_char", "src/h3ops2/mod.rs",
     "            while len > 0 && s[len - 1] == b' ' {",
     "            while len > 0 && s[len - 1] == b'\\t' {"),
    # TRIM strips one char too many (kill: same three decks)
    ("h_o2_trim_off", "src/h3ops2/mod.rs",
     "            while len > 0 && s[len - 1] == b' ' {",
     "            while len > 1 && s[len - 2] == b' ' {"),
    # ---- sw-168 BFNC residual tier ----
    # LJUST/RJUST justify direction flipped (kill: reformat_csz —
    # RJUST(S||...,WIDTH) right-justification drives the whole format).
    ("h_o2_rjust_swap", "src/h3ops2/mod.rs",
     "            if sel == 31 {",
     "            if sel != 31 {"),
    # UNIT magnitude via libm sqrt instead of the AP-101S port (kill:
    # unit_vcrs_fpu_leak — DB id 71/73 single-precision digits).
    ("h_o2_unit_sqrt_libm", "src/h3ops2/mod.rs",
     "Scalar::to_double(crate::hmatrix::sqrt_single(sum, &mut it.ops2.fpu))",
     "Scalar::to_double(sum).sqrt()"),
    # LENGTH off-by-one (kill: reformat_csz — ZEROS pad width wrong)
    ("h_o2_len_off", "src/h3ops2/mod.rs",
     "            it.vac.insert(ins.index, VacSlot::Int(s.len() as i32));",
     "            it.vac.insert(ins.index, VacSlot::Int(s.len() as i32 - 1));"),
    # LENGTH clamped to 4 chars (kill: reformat_csz — DECIMALS pad logic)
    ("h_o2_len_cap", "src/h3ops2/mod.rs",
     "            it.vac.insert(ins.index, VacSlot::Int(s.len() as i32));",
     "            it.vac.insert(ins.index, VacSlot::Int(s.len().min(4) as i32));"),
    ("h_o3_rtrn_route", "src/interp.rs",
     "if (h3lite::handles(op) && !(op == OP_RTRN && !self.h3l.in_call()))\n                    || (op == OP_CLOS && self.h3l.in_call())",
     "if h3lite::handles(op) || (op == OP_CLOS && self.h3l.in_call())"),
    # TRANSPOSE writes (r,c) instead of (c,r) — identity instead of flip
    # (kill: h3b_matops VAL = C(1,2) prints 2.0 not 3.0)
    ("h_o2_transpose_id", "src/h3ops2/mod.rs",
     "                    out[c * rows as usize + r] = els[r * cols as usize + c];",
     "                    out[r * cols as usize + c] = els[r * cols as usize + c];"),
    # TRANSPOSE element lands outside the flip (kill: h3b_matops)
    ("h_o2_transpose_dim", "src/h3ops2/mod.rs",
     "                    out[c * rows as usize + r] = els[r * cols as usize + c];",
     "                    out[r * rows as usize + c] = els[r * cols as usize + c];"),
    # INVERSE singular fixup returns the INPUT instead of the identity
    # (kill: errfix_matrix INVERSE(SNG)/SNG**(-1) rows)
    ("h_o2_inverse_id", "src/h3ops2/mod.rs",
     "                    crate::hmatrix::fill_identity(&els, n)",
     "                    els.clone()"),
    # MM14SN N==2 singular check disabled (kill: errfix_matrix — SNG
    # inverts with a zero-det divide instead of the App. C 27 fixup)
    ("h_o2_inv2_det", "src/hmatrix.rs",
     "        let det = det_ext.msw;\n        if det == 0 {\n            return None;",
     "        let det = det_ext.msw;\n        if det == 0 && false {\n            return None;"),
    # UNIT error-28 fixup value corrupted: input pass-through replaced
    # by ones (kill: errfix_matrix UNIT(VZ) row). NOTE: skipping the
    # mag==0 branch outright is EQUIVALENT (from_double(0.0/0.0)=NaN
    # normalizes to zero — scalar.rs from_double's frac==0 exit), which
    # is why this value-mutant, not the branch-mutant, carries the pin.
    ("h_o2_unit_fixval", "src/h3ops2/mod.rs",
     "                out.copy_from_slice(&els);",
     "                out.iter_mut().for_each(|o| *o = Scalar::from_double(1.0, false));"),
    # MINV negative exponent never inverts (kill: errfix_matrix M2**(-1))
    ("h_o2_minv_negbase", "src/interp.rs",
     "                let base = if exponent < 0 {",
     "                let base = if false {"),
    # MINV result lands one VAC slot late (kill: errfix_matrix M2**2)
    ("h_o2_minv_storepc", "src/interp.rs",
     "                // errfix_matrix deck (its only user) died at w#55.\n                self.store_container_result(ins.index, els, ra, ca);",
     "                // errfix_matrix deck (its only user) died at w#55.\n                self.store_container_result(ins.index + 1, els, ra, ca);"),
    # VAC matrix WRITE prints flat instead of row-per-line (kill:
    # errfix_matrix all six matrix rows)
    ("h_o2_vacvec_off", "src/interp.rs", # q14: site is sw-163 stock-11871 tag form
     "                                vecmat: o[0].tag1 == 3 || o[0].tag1 == 4,",
     "                                vecmat: false,"),
    # sw-170: ABVAL sel 28 regressed to the libm sqrt shortcut (stock case
    # 28, interp.c 10870+: "must not shortcut through libm sqrt", id 67
    # lsb reds). Kill: array_of_vector goldens (1.0488089 / 5.3851652 lsb).
    # q1516 re-pin: sw-170's UNIT path adds a second sqrt_single call; the
    # line-start-anchored pattern keeps count==1 (ABVAL arm, kill owner
    # array_of_vector ABVAL sel 28).
    ("h_o2_abval_libm", "src/h3ops2/mod.rs",
     "\n                crate::hmatrix::sqrt_single(sum, &mut it.ops2.fpu)\n",
     "\n                Scalar::from_double(Scalar::to_double(sum).sqrt(), false)\n"),
]

# Mutants proven SEMANTICALLY EQUIVALENT (each names its live-site proof).
EXPECTED_SURVIVORS = {
    "h_o1_q_bits_zero": "Site LIVE (panic probe, value-print: 2 hits — val=0000002A in unit qcvt_tag0_raw_bits CTOQ slot-reread, which asserts nothing downstream, and val=41280000 in ext06_subbit B2=SUBBIT(B1)). The observable BTOQ store target is BIT(16): both b and 0 truncate to 0x0000 at the width-16 store, matching the stock golden (oracle/h3b/goldens/test_ext06_subbit.out 'BTOQ 0000 0000 0000'), so every green-corpus observable is byte-identical. A distinguishing pin would need a full-width (>=18-bit) BTOQ display — no current-corpus deck emits one.",
}

# Retired-superseded with citation (reach probe 0 hits or superseded site).
RETIRED_SUPERSEDED = {
}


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
    scratch = tempfile.mkdtemp(prefix=f"sw155ops1q12_poison_{name}_")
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
    # Shared target dir (opt-in, serial matrices only): the crate has zero
    # deps, so per-mutant rebuild is one crate. NEVER share across CONCURRENT lanes.
    shared = os.environ.get("Q10_SHARED_TARGET")
    env = dict(os.environ,
               CARGO_TARGET_DIR=shared or os.path.join(scratch, "target"),
               RUST_TEST_THREADS="1")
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
    # Non-vacuity gate (q10): a verdict from zero executed tests is not a
    # verdict. Count executed tests from the captured stream.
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
    lane, lanes, maxn = 0, 1, 0
    for a in sys.argv[2:]:
        if a.startswith("--lane="):
            lane, lanes = (int(x) for x in a.split("--lane=", 1)[1].split("/"))
        elif a.startswith("--max="):
            maxn = int(a.split("--max=", 1)[1])
    if "--verify" in sys.argv[2:] or "--verify" in sys.argv[1:2]:
        seen = {}
        for lf in sorted(glob.glob(LOG + ".lane*")):
            for m in re.finditer(r"^\[([\w]+)\] rc=(-?\d+)", open(lf).read(), re.M):
                nm = m.group(1)
                if nm in seen:
                    sys.exit(f"MERGE-FAIL: {nm} in both {seen[nm]} and {lf}")
                seen[nm] = lf
        table = {n for n, _, _, _ in MUTATIONS}
        missing, extra = table - set(seen), set(seen) - table
        if missing or extra:
            sys.exit(f"MERGE-FAIL missing={sorted(missing)} extra={sorted(extra)}")
        print(f"MERGE OK: {len(seen)}/{len(MUTATIONS)} mutants, no dupes, lanes reassemble to full table")
        return
    killed = total = retired = proven = 0
    log = LOG + (f".lane{lane}" if lanes > 1 else "")
    with open(log, "w") as logf:
        survivors = []
        for i, (name, rel, old, new) in enumerate(MUTATIONS):
            if i % lanes != lane:
                continue
            if maxn and total >= maxn:
                break
            if name in RETIRED_SUPERSEDED and os.environ.get("Q10_TRUST_RETIRE") == "1":
                total += 1
                retired += 1
                logf.write(f"[{name}] retired-superseded (trust-retire): "
                           f"{RETIRED_SUPERSEDED[name]}\n")
                continue
            total += 1
            rc = run_mutant(name, rel, old, new, logf)
            if rc is None:
                total -= 1
                continue
            if rc != 0:
                killed += 1
                if name in RETIRED_SUPERSEDED:
                    logf.write(f"[{name}] WARN retired-but-killed: site still LIVE "
                               f"(retire note stale — see NOTES) \u2192 counted as kill\n")
            elif name in RETIRED_SUPERSEDED:
                retired += 1
                logf.write(f"[{name}] retired-superseded: {RETIRED_SUPERSEDED[name]}\n")
            elif name in EXPECTED_SURVIVORS:
                proven += 1
                logf.write(f"[{name}] expected-equivalent survivor (see NOTES.md)\n")
            else:
                survivors.append(name)
        logf.write(f"KILLED={killed}/{total} PROVEN={proven} RETIRED={retired} "
                   f"UNEXPLAINED={len(survivors)} DONE\n")
        if survivors:
            logf.write(f"SURVIVORS: {' '.join(survivors)}\n")
    print(f"KILLED={killed}/{total} PROVEN={proven} RETIRED={retired} UNEXPLAINED={len(survivors)}")
    if survivors:
        print("SURVIVORS:", " ".join(survivors))
        sys.exit(1)


if __name__ == "__main__":
    main()
