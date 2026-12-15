# H3-REMAINDER — post-H3a interp.c remainder inventory + H3-lite deck_parity slice (#48 row 15, batch sw-153)

Recon only, no Rust. Sources: stock `interp.c` 15,054 LoC
(`$SCRATCH_ROOT/virtualagc/yaShuttle/yaHALMAT2/src/interp.c`, read-only COPY),
master `yashuttle-halmat-loader` @ 13d831c (H3a landed), `halmat2-recon/H3-PLAN.md`
(assignment of record — sw-151-h3b/h3c are porting to it now; their trees NOT
consulted), `halmat2-fixtures/` corpus, oracle `$SCRATCH_ROOT/halmat2-oracle`
(shim-farm-proven stock binaries).

Headline: **~2,975 case-LoC (21 class-0 opcodes) that H3-PLAN carved to H3a never
landed in sw-151-h3a and is claimed by no live wave** — that is the unmapped
remainder, plus ~1.1k LoC of init/precompute never assigned (mostly already
mirrored in Rust). And empirically **deck_parity 15/15 needs only 15 unlanded
opcodes (≈500–700 Rust LoC)** — 8 of the 15 h5 deck rows already replay byte-green
on master's interp today.

## 0. Measurement commands (reproducible)

```
wc -l <stock>/src/interp.c                                  # 15,054
# 115 function defs, LoC = def line .. next def (python walk of column-0 defs):
python3 - <<'EOF' # h3rest-scan.py in $SCRATCH_ROOT
pat = r'^[A-Za-z_][A-Za-z0-9_ \t\*]*\b(\w+)\s*\([^;]*\)\s*\{\s*$'  # over the file
EOF
# 197 case labels / 179 distinct OP_* inside exec_one (5547..14183):
awk 'NR>5546 && NR<14184' interp.c | grep -cE '^\s+case OP_[A-Z0-9]+:'   # 197
# 66 opcode arms landed in master's Rust interp:
grep -oE 'OP_[A-Z0-9]+ (=>|\|)' loader/src/interp.rs | grep -oE 'OP_[A-Z0-9]+' | sort -u | wc -l  # 66
# per-fixture opcode sets: HALSFC-compile + stock `yaHALMAT2 --disasm` every
# halmat2-fixtures/h5/*.hal and every tests/hal/*.hal (h3-brief-decode/*.disasm).
# class of each opcode = its file under reengineered-documentation/class-0..8/.
```

Totals: function bodies 14,746 + 308 preamble/statics. `exec_one` 8,637
(5547–14183) holds 8,618 LoC of case blocks; machinery outside exec_one 6,109.
Case-block arithmetic: **1,982 LoC landed (66 ops), 6,636 unlanded (113 ops)**.
H3-PLAN's per-class sums (8,943 incl. tick arms) double-count tick lines vs my
extent sum; the plan stays the source of assignment, my LoC the source of size.

## 1. Class-by-class inventory (measured case-LoC; assignment per H3-PLAN)

Plan §1/§4 assignment; "landed" = case-extent of ops with a Rust arm in
master interp.rs (H3a landed its dispatch + a subset; classes as H3a seeds
count under their plan owner).

| class | owner | plan LoC | meas case LoC | landed | REMAINDER | unlanded ops (remainder) |
|---|---|---|---|---|---|---|
| 1 BIT arith | H3b | 358 | 357 | 0 | **357** | all 13 |
| 2 CHARACTER | H3b | 171 | 170 | 0 | **170** | all 6 (CASN CCAT ITOC BTOC CTOC STOC) |
| 3 MATRIX | H3b | 131 | 130 | 0 | **130** | all 11 (+ interp-local invert/det/mult 249 fn-LoC) |
| 4 VECTOR | H3b | 431 | 430 | 0 | **430** | all 10 |
| 5 SCALAR | H3b | 483 | 481 | 216 | **265** | SSDV SSPR SNEG SEXP SIEX SPEX BTOS CTOS STOS VDOT |
| 6 INTEGER | H3b | 146 | 144 | 33 | **111** | BTOI CTOI IPEX ITOI STOI |
| 7 compare/branch | H3c | 201 | 162 | 118 | **44** | CAND CNOT COR MEQU MNEQ VEQU VNEQ |
| 8 initialize | H3c | 450 | 444 | 144 | **300** | STRI ETRI BINT MINT NINT TINT VINT SLRI ELRI |
| 0 control (H3a carve) | H3a | 3,469 | 3,288 | 313 | **2,975** | **21 ops — UNOWNED, see §2** |
| 0 I/O+procedures | H3b | 2,534 | 2,441 | 1,135* | **1,306** | READ RDAL FILE IDEF ICLS PCAL FCAL RTRN EXTN PDEF FDEF PMHD PMAR PMIN (14) |
| 0 scheduler | H3c | 569 | 569 | 23 | **546** | SCHD WAIT CANC SGNL PRIO (TERM arm landed) |
| 0 orphans | — | — | 2 | 0 | **2** | NEQU TDEF |
| op_cost_ticks | per class | (in rows) | 322 | partial | ~180 | arms of unlanded ops; virtual_time not stdout-observable |
| machinery fn blocks | §2 | 4,487 | — | — | see §2/§3 | H3b I/O 1,109 + proc 805; H3c sched 552 + pacing 519 |

\* H3b-landed case-0 arms: WRIT CLOS XXAR XXST XXND (the class-5/6 seeds above
count in their own class rows).
Sum check: 8,618 case + 6,109 non-exec_one fns + 308 preamble + 19 glue = 15,054.

## 2. The unowned remainder — H3a-planned, not landed, not in H3b/H3c

`yashuttle-halmat-loader/src/interp.rs` header states they were deliberately
left as loud failures: arrayed-paragraph replay, structures, error handlers.
H3-PLAN §1 carved them to H3a; H3a landed without them; H3b/H3c briefs do not
claim them. 21 ops, 2,975 case LoC + ~135 helper fn LoC (`resolve_xpt_field`
78, `find_or_create_struct_field` 24, `reset_struct_param_fields` 33).
Deck coverage = disasm of all 237 stock fixtures ∩ baseline.tsv rows (501 data
rows, 456 PASS):

| cluster | ops | case LoC (measured) | stock fixtures | baseline.tsv rows (PASS) | difficulty |
|---|---|---|---|---|---|
| builtin-function engines | BFNC LFNC | 1,156 | 54 | 54 (50) | med — fn table + arg eval; arms are thin H2-math wrappers |
| subscript/arrayed-paragraph engine | ADLP IDLP DLPE DSUB | 1,163 (DSUB 6651–7810 is a 1,160-LoC inline subscript engine — single-index/asterisk/at-partition kinds; ADLP/IDLP/DLPE are 1-LoC fall-through arms whose replay body is `precompute_arrayed_paragraphs` 291 + the `interp_step` hook) | 69 | 69 (64) | med |
| paragraph fetch | SFST SFAR SFND | 49 arms (shared engines elsewhere) | 20 | 20 (20) | med-small |
| shaping | ISHP VSHP SSHP MSHP | 103 (VSHP/SSHP fall through to MSHP) | 13 | 13 (13) | small |
| struct/name ops | TASN TEQU TNEQ TSUB NASN NNEQ | 322 | 11 | 11 (10) | med — needs resolve_xpt_field |
| error handlers | ERON ERSE | 182 | 10 | 10 (10) | med — find_error_handler/task_return_unwind (99) |
| orphans (plan lists neither) | NEQU TDEF | 2 | 0 | 0 | trivial — NEQU≡NNEQ alias, TDEF≡PDEF variant (plan's PDEF span text names TDEF) |
| **sum** | 21+2 | **2,977** | | 177 rows | |

Never-assigned function territory (H3-PLAN §2 blocks span 309–2341, 3768–5181,
5503–5547, 14184–15055; the gap 2643–3768 is nobody's):

| cluster | LoC | status |
|---|---|---|
| precompute_* (loop targets, arrayed paragraphs, labels, for-loops, case, subprograms, paging) + item_is_struct_replay_continuation | 713 | Rust mirrors 4 of 8 already in `interp.rs::precompute` (159 Rust LoC); arrayed-paragraph/subprogram precompute waits on §2's replay + procedure ops |
| setup/teardown: interp_set_* (device/wallclock/symtab/units/pacing), free_syt_container, device_emit_line, interp_cleanup | 392 | mostly Rust `Interp::new`/Drop equivalents; wallclock override + device paging still unmapped |
| preamble (typedefs, statics, prototypes) 1–308 | 308 | struct fields in the Rust port; no standalone work |

## 3. Deck coverage of the ASSIGNED remainder (owned by live waves)

H3b remainder (case 2,769 − §2 share + I/O 1,109 + proc 805): H3b's deck per
H3-PLAN §4 is the 25+6 min-cover fixtures + 24 READ-stdin + 21 block-B rows;
baseline.tsv READ/RDAL family = 24 fixtures, only 3 PASS today (stdin-runner
rows). Procedures cluster 43 fixtures/43 rows (34 PASS). Write surface: 230/237
fixtures touch WRIT — H3b's tail risk, already pinned as its stdout set.
H3c remainder (case 890 + sched 552 + pacing 519 + exclusive 44): scheduler ops
= 38 fixtures / 38 baseline rows (all PASS in stock) — its 14+38+4 deck; needs
`--time-scale` virtualized goldens.

## 4. H4 CLI gate: which minimal class subset flips deck_parity 15/15

H4 seam on master: `yashuttle-halmat-cli/src/main.rs` `Outcome::Execute(plan)`
prints "awaits the H3 interpreter tier" — structurally 0/15 until wired.
The deck is the 15 h5 rows (`halmat2-fixtures/h5/manifest.tsv`, 9 stock + 6
from the sw-153-h5ext extension). Method: HALSFC-compile each, disasm with
stock `yaHALMAT2 --disasm`, diff op set vs the 66 landed arms; then REPLAYED
all 15 through master's `Interp::run()` against stock-captured goldens
(temporary `tests/interp_h5_tmp.rs`, not committed — 8 byte-green PASS).

| h5 row | status on master | missing opcodes (first hard-fail) |
|---|---|---|
| simple_do, ifelse, while, discrete_for, case, nested, goto_if, exit_label | **PASS 8/15** | — (DO/IF/labels/loops/arith-int/WRIT already satisfy these) |
| array | FAIL | DSUB (0x019) |
| matrix | FAIL | DSUB |
| arith_edge | FAIL | SSDV (0x5AE) — scalar divide |
| char_ops | FAIL | CASN CCAT ITOC (class-2, first 0x202) |
| proc | FAIL | FCAL FDEF RTRN (first 0x02C) |
| proc_valname | FAIL | PCAL PDEF (first 0x02D) |
| arr2d_ops | FAIL | STRI (0x801) ETRI ADLP DLPE DSUB SSPR |

**H3-lite slice = 15 opcodes**, all small arms or deck-path subsets of shared
engines (measured C extent → deck-reachable Rust estimate):
- DSUB, ADLP, DLPE (§2 subscript/arrayed-paragraph territory — H3a-remainder,
  not in H3b/H3c): the h5 rows exercise only single-index + 2-index MATRIX
  flattening out of the 1,160-LoC engine, plus the 291-LoC paragraph replay
  ≈ 270 Rust
- CASN, CCAT, ITOC (class-2 subset, 44 C) ≈ 45 Rust — **H3b**
- SSDV, SSPR (class-5 subset, 48 C) ≈ 45 Rust — **H3b**
- STRI, ETRI (class-8 init subset, 32 C) ≈ 25 Rust — **H3c** (seeded like IINT/CINT already are)
- PCAL, PDEF, FCAL, FDEF, RTRN (507 C; RTRN arm's task-unwind half is H3c
  contract, a simple frame pop suffices) + by-value/by-name binding subset of
  `bind_call_argument` (no struct-arg path) ≈ 300 Rust — **H3b proc scope**
- CLI seam: `main.rs` one call site — build `Interp::new(&plan…)` + `run()` ≈ 20 Rust LoC — **H4**

≈ 500–700 new Rust LoC, deck-path-scoped. Everything else is NOT gating: READ/RDAL (no h5 row
reads stdin), BFNC/LFNC (no h5 row), scheduler/pacing (no h5 row), shaping,
ERON/ERSE, matrices (MINV etc. — matrix.hal is DSUB-only), I/O device mechanics
beyond the landed WRIT subset (h5 goldens are plain stdout lines; the 8 PASSes
prove the emit path).

## 5. Recommendation

1. **Now (H3-lite, independent of live waves, 1–2 days):** CLI seam + DSUB/ADLP/DLPE
   + SSDV/SSPR + STRI/ETRI + char trio → deck_parity **13/15** with zero overlap
   into H3b's procedure machinery. Then a *thin* procedure slice (5 ops, no
   struct args, no recursion stress) → **15/15**. Land as `sw-153-h3lite`; it is
   a strict subset extraction — H3b/H3c rebase over it, never fork it.
2. **Sequence fallback:** if H3b lands first, its classes 1–6 + procedures
   already cover 14/15 (only class-8 STRI/ETRI + the class-0 trio stay open) —
   H3-lite ops must then be delivered as H3b's first deck-gated commits, and
   whoever extracts the trio+STRI/ETRI decides between H3-lite rebase or H3b tail.
3. **Remainder ownership must be claimed explicitly** (currently unowned §2:
   BFNC/LFNC 1,156 + subscript/arrayed-paragraph + SF-fetch 1,212 + struct/name
   322 + ERON/ERSE 182 + shaping 103 ≈ 3.0k case LoC + 713 precompute gap):
   recommend a fourth slice "H3d class-0-completion" after H3b (paragraphs/
   shaping feed class-3/4 fixtures; BFNC feeds 54), so the 456 PASS baseline.tsv
   rows have an owner instead of falling between waves.
