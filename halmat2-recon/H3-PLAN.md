# H3b / H3c executable split brief — yaHALMAT2 interpreter, opcode classes 1–8 + scheduler (#48 row 15, batch sw-151)

Planning only, no Rust. Source of truth: stock `interp.c` 15,054 LoC
(`$SCRATCH_ROOT/virtualagc/yaShuttle/yaHALMAT2/src/interp.c`, read-only copy),
opcode classes = the 179 per-opcode docs in `reengineered-documentation/class-0..8`
(1:1 against the 179 `case OP_*` labels in interp.c — verified programmatically,
zero orphans either way). Predecessor: `halmat2-recon/NOTES.md` §4 rows 3–5.
In flight: `sw-151-h3a` = interp dispatch loop + class-0 core (`yashuttle-halmat-loader::interp`,
WIP 2415c06: `Interp`/`run()`/`scalar.rs` + a few class-5/6/7 seeds — waves must
rebase against the branch tip, not this doc's line numbers, when claiming arms).

Ownership split (recon §4, sharpened here): **H3a** dispatch loop + class-0 minus
I/O/procedures/scheduler; **H3b** classes 1–6 + I/O + procedures; **H3c** classes
7–8 + scheduler/pacing. Class-0 is shared by all three — exact carve below.

## 1. Per-class table (line spans / LoC / dependencies)

Case LoC = sum of `case OP_*` block extents in `exec_one` (5547–14150) +
`op_cost_ticks` (5181–5503, per-op tick-cost arms, 31 grouped entries).
Spans interleave: classes 3/4/5/6/8 alternate 7811–9953 (shared scalar engine),
conversions share 9481–9936. "tick" = small op_cost_ticks arm at the listed line.

| class | kind | ops | case LoC | interp.c case spans (exec_one unless noted) | H2 math API | loader tables | external state |
|---|---|---|---|---|---|---|---|
| 1 | BIT arith/assign/convert | 13 | 358 | 9317–9441, 9575–9808 (tick 5202) | none | SYT widths (BCAT/BNOT via symtab) | none |
| 2 | CHARACTER | 6 | 171 | 9481–9575, 9836–9912 (tick 5203) | `halmat_scalar_format` (STOC) | SYT + LIT + symtab (BTOC) | none |
| 3 | MATRIX | 11 | 131 | 8023–8221, 8380–8397 (tick 5205) | `halmat_scalar_multiply/zero` (MMPR/VVPR); matrix_invert/det/mult are interp-local (1860–2116) | SYT shapes via resolve_container | none |
| 4 | VECTOR | 10 | 431 | 7812–8115, 8221–8354 (tick 5204) | `halmat_scalar_{add,sub,mul,div,neg,to_double,zero}` | SYT shapes | none |
| 5 | SCALAR | 14 | 483 | 8354–8380, 8859–9101, 9145–9317, 9451–9468, 9912–9936 (tick 5200) | heaviest: full `halmat_scalar_*` set + **`hal_qdedr_double`** (SSDV 8913, H2 hal_transcendental) | SYT/LIT | ERON fixup only |
| 6 | INTEGER | 10 | 146 | 8799–8859, 9101–9145, 9441–9481, 9936–9953 (tick 5201) | `halmat_scalar_to_double` (STOI only) | SYT precision | none |
| 7 | compare/branch | 28 | 201 | 6376–6486, 8397–8421, 9808–9836 | `halmat_scalar_sub` (SLT/VNEQ) | resolve_container (MEQU/MNEQ/VEQU/VNEQ) | none |
| 8 | initialize / bit-substring | 13 | 450 | 5727–5811, 8421–8799 (tick 5185–5197) | `halmat_scalar_from_ibm_words` (SINT) | SYT + symtab (SINT/TINT), `xint_offset_run`/`tint_locate_slot` (1629/655) | none |
| **H3b sum** | 1–6 | 64 | **1,720** | | | | |
| **H3c sum** | 7–8 | 41 | **651** | | | | |

The `halmat_scalar_*` API is value.c = already Rust in `yashuttle-halmat-math`
(H2 crate) — but H3a's convention is its own `interp::Scalar`/`scalar.rs`;
consume that, keep the H2 crate as differential oracle, do not re-port.

### class-0 carve (6,572 case LoC)

| owner | ops | case LoC | spans |
|---|---|---|---|
| **H3a** (in flight) | markers/labels/loops/branches/declarations/structure/shaping/BFNC+LFNC engines: SMRK IMRK PXRC XREC IFHD LBL CLBL BRA FBRA DCAS ECAS DTST ETST CTST DFOR EFOR CFOR AFOR DSMP ESMP ADLP IDLP DLPE NOP EDCL MDEF CDEF UDEF TDCL ERON ERSE TASN TEQU TNEQ TSUB NASN NNEQ DSUB SFST SFAR SFND ISHP VSHP SSHP MSHP + BFNC 10247–11261 (1,184) + LFNC 10105–10247 (143) | **3,469** | 5183–7811 + tail islands (BFNC/LFNC/shaping) |
| **H3b** | I/O + procedures: WRIT READ RDAL FILE IDEF ICLS CLOS PCAL FCAL RTRN EXTN PDEF FDEF XXAR XXST XXND PMHD PMAR PMIN | **2,534** | 12077–12203 (WRIT/FILE), 12203–12686 (RDAL), 12686–12853 (XXND), 12853–13048 (PDEF/TDEF/PCAL/FCAL/ICLS), 13048–13380 (RTRN), 13380–13519 (CLOS), 11261–12077 (XXST/XXAR call-arg engine), 5566–5654 (EXTN), 14089–14150 (PM*) |
| **H3c** | scheduler: SCHD WAIT CANC SGNL TERM PRIO | **569** | 13519–14089 contiguous tail block |

## 2. Machinery outside exec_one (per-wave function blocks)

| block | LoC | functions | owner |
|---|---|---|---|
| I/O device mechanics | 1,109 | dm_* / flush_write / write_structure_fields / format_bit_field / page-break / fscanf_refill_* / read_skip_separator / io_pending_reserve_item / resolve_to_partition_bound / io_error_redirect_on_eof (3768–4761 + odds) | **H3b** |
| procedure mechanics | 805 | bind_call_argument / resolve_call_target / resolve_param_syt / external-call glue (4761–4968) / close_current_process (4968–5181) / arithmetic_error_should_apply_fixup | **H3b** |
| scheduler | 552 | sched_pick_next / wake_{waiting,on_events,dependents,exclusive} / cancel_dormant / advance_to_next_wake / swap_task_context / exclusive_* (5503–5547) / error-handler table (688–787) / schd_seconds_to_ticks | **H3c** |
| pacing / runners | 519 | interp_step / run_burst / run_signal / run / monotonic_seconds / sleep_seconds / peek_next* (14536–15055) | **H3c** |
| operand/value engine | 1,502 | resolve_operand / resolve_container / ensure_container / write_destination / write_syt_entry / struct-field helpers / rv_to_* / fail* / store_resolved_to_vac (309–2341) | **H3a ships; both waves consume** |

New-LoC per wave ≈ **H3b 6.2k** (1,720 + 2,534 + 1,109 + 805), **H3c 2.3k**
(651 + 569 + 552 + 519).

## 3. Cross-wave shared helpers → H3b provides, H3c consumes

Used by both H3b-owned and H3c-owned code (helper-usage scan over case blocks);
these land in H3b (earlier wave), H3c codes against them, never forks them:

| helper | line | LoC | H3b callers | H3c consumers |
|---|---|---|---|---|
| close_current_process | 4968 | 213 | RTRN/CLOS | TERM |
| arithmetic_error_should_apply_fixup | 1910 | 83 | classes 1/3/4/5/6 | (via ERON table, classes 7/8 overflow paths) |
| resolve_container / resolve_operand / write_destination / rv_to_integer / rv_to_scalar / ensure_container / dup_string / current_copy_index | (H3a engine) | — | all 1–6 | 7/8 — consume H3a's Rust verbatim, extend only in place |

Class-8-only helpers (`tint_locate_slot`, `write_syt_entry`, `xint_offset_run`)
are H3c-owned outright. Two file-level merge points both waves edit: the
`op_cost_ticks` arm table and the `Interp` state struct — keep entries keyed
by opcode/field name so the H3c patch applies after H3b without conflict.
Contract seam H3b must stub for H3c: `TaskCtx` fields that CLOS creates today
as a plain process frame; H3c's scheduler fills in wake/priority fields later.

## 4. Golden deck per wave (from halmat2-fixtures corpus)

Opcode→fixture mapping built by disassembling every stock `tests/hal` source:
HALSFC-compile + `yaHALMAT2 --disasm` per fixture (237/243 compile standalone;
the 6 failures are the multi-unit ext/p176 sources, covered by pair runners),
merged with `halmat2-fixtures/extension/manifest.tsv` `contributed_opcodes`.
Regenerate: `halmat2-fixtures/extension/scripts/run_one.sh` looped over
`tests/hal/*.hal`, or the batch copy at `$SCRATCH_ROOT/h3-brief-decode/decode_all.sh`.

Coverage verdict: **all 105 class-1–8 opcodes have ≥1 fixture** in stock ∪ ext
corpus. Gaps are deck-shape, not coverage:

- **H3b deck**: min set-cover = 25 stock fixtures (array_of_vector, bit,
  bit_conv, bitconcat257, char_conv, errfix_matrix, file, idef, int_arith2,
  matrix_col_assign, matvec, mtom, outer170_vecinit, read_skip_column,
  reformat_csz, scalar_exp, scalar_sub, stos, subbit, subbit_assign,
  subbit_scalar, unit_vcrs_fpu_leak, vec, vsum, vtov) + 6 ext fixtures
  (ext01/04/04c/05/06; ext10 b-side is the FAIL trio, see below) + the READ-stdin deck (24 run_read_fixture
  cases, baseline.tsv block A) + 21 stdin-failing block-B sources. Write-format
  surface is the tail risk: 230/237 fixtures touch WRIT — pin the full
  local-fixture stdout set, not just the cover.
- **H3c deck**: min set-cover = 14 stock fixtures (arrinit_types, better222,
  bit_array_dsub, char, demo_users_manual, eint, examplen180, init8,
  integer_wrap, matrix_identity_init, prio, scalar_cmp, sched_self_on,
  tint_null_terminal) + **38 scheduler-op fixtures** (full list: sched_*×16,
  wait_*×4, canc*/self_cancel×5, sgnl, prio, exclusive_*×2, eron_event,
  on_error_scope_task, reentrant_automatic, runtime, realtime_wait, datetime,
  countup2, repeat_after_until, nested_task_schedule) + ext03/03b/08/02 c-side.
  Scheduling goldens must run virtualized (`--time-scale`, burst pacing) —
  realtime/walltime runners stay co-run-only.
- Overlap: 155/237 fixtures touch both waves' opcodes. H3b pins first;
  H3c reuses the byte pins (no re-generation), adds only its 38+14 delta.
- Known stock landmine: **PMHD/PMAR/PMIN** are covered only by `test_ext10_percent`
  whose baseline is **FAIL rc=1** (manifest row) — pin the failing behavior or
  defer the trio; do not block a wave on fixing stock.

## 5. Poison (mutant) estimates

Anchors: H1 loader 49 mutants / ~2.3k LoC; H2 math 38 / 4.05k (33 killed,
5 proven-equivalent listed in poison.py) — convention per
`yashuttle-halmat-{loader,math}/oracle/poison.py` (fresh scratch copy, own
target dir, hang == killed, EXPECTED_SURVIVORS with proof pointers).

| wave | new LoC | est. mutants | basis |
|---|---|---|---|
| H3b | ~6.2k | **75–105 (plan 90)** | I/O formatting is branch-dense (H1 density 21/KLoC floor) but many ops are thin assign/convert arms (H2 density 9.4/KLoC floor) |
| H3c | ~2.3k | **35–55 (plan 45)** | scheduler state machines: per-arm mutants on wake/cancel/priority branches + pacing seam; expect equivalents on monotonic/wall clock pair (stock has duplicated non-overlapping monotonic_seconds/sleep_seconds, 14650 vs 14670) |

## 6. Order of operations

1. Land H3a (in flight). 2. H3b: classes 1–6 with min-cover deck, then I/O +
   procedures with stdout pins; ships §3 helpers + TaskCtx stub. 3. H3c:
   scheduler tail 13519–14089 + §2 blocks, reusing H3b pins. Each wave =
   poison matrix + run_all-layer regression of prior pins before merge.
