# H3c execution kit — scheduler + classes 7/8 (#48 row 15, batch sw-151)

Prep-only deliverable (branch `sw-151-h3prep`, `sw-151` seed): fixture deck,
manifest, and the merge contract so the H3c port agent can start the hour
H3b lands. **Zero crate code here.** Docs reference `halmat2-recon/H3-PLAN.md`
(branch `sw-151-h3plan` @ `c89411b`) and `halmat2-recon/H3-OWNERSHIP.md`
(branch `sw-151-h3own` @ `c2748fb`) — both unmerged at kit-build time; cite
branch+commit, re-read at claim time. All interp.c line spans below were
re-verified against the stock copy; arms must still be re-grepped by `OP_*`
name against the live H3b tip (PLAN lines 9–10 policy).

## 1. What's staged (`halmat2-fixtures/h3c/`)

- `src/` — 50 stock `.hal` sources: the H3-PLAN §4 H3c deck, 38 scheduler-op
  fixtures + 14 class-7/8 stock fixtures, minus 2 overlaps (`prio`,
  `sched_self_on` count in both lists) = 50 unique files. Copied verbatim from
  `$SCRATCH_ROOT/virtualagc/.../yaHALMAT2/src/tests/hal/`.
- `goldens/` — `<fixture>.stdout` / `.stderr` captured with the **current
  stock binary** `$SCRATCH_ROOT/halmat2-oracle/yaHALMAT2/src/yaHALMAT2` under
  **`--time-scale 100000`** (virtualized pacing, PLAN §4: "scheduling goldens
  must run virtualized"). HALSFC compile: 50/50 OK. Run rc=0: **50/50**.
- `manifest.tsv` — one row per fixture: deck group (SCHD / 78 / BOTH / EXT),
  H3c-class opcodes covered (from `--disasm` opcode sets), full opcode list
  per fixture, golden class, run note, golden path.

### Golden classes

**All 50 stock goldens are `full-run`** (compile OK, rc=0 to completion, empty
stderr pins). **Zero `pre-halt-prefix` goldens were needed**: with
`--time-scale 100000` no fixture hung or halted mid-run, including the
wall-time trio `runtime` / `realtime_wait` / `datetime`. Note for the port
agent: PLAN §4 keeps "realtime/walltime runners co-run-only" — these three
pins are only meaningful under virtualized scale; do not re-pin at
`--time-scale 1`.

4 `EXT` rows are **pin-reuse only** (`test_ext02_init`, `test_ext03_cmp`,
`test_ext03b_cmpv`, `test_ext08_term`): goldens already byte-pinned on master
under `halmat2-fixtures/extension/goldens/`; per PLAN §4 H3c reuses those
byte pins, no re-generation.

Regeneration recipe (same mechanics as
`halmat2-fixtures/extension/scripts/run_one.sh`, PATH = `halmat2-oracle`
`XCOM-I` + `Source Code/PASS.REL32V0` + `ported/PASS1.PROCS`):
HALSFC compile in a temp dir, then
`timeout 60 yaHALMAT2 --time-scale 100000 halmat.bin`.

## 2. H3c scope — exact case line-spans (stock `interp.c`, 15,054 LoC)

From H3-PLAN §1/§2, re-verified (exec_one arms unless noted):

| block | span | LoC | content |
|---|---|---|---|
| class 7 compare/branch (28 ops) | **6376–6486, 8397–8421, 9808–9836** | 201 | MNEQ/MEQU/VNEQ/VEQU + CAND/COR/CNOT are the FREE arms; the other 21 (C/S/I compare families, BTRU, BEQU/BNEQ) are OWNED-BY-H3A — extend in place |
| class 8 init/bit-substring (13 ops) | **5727–5811, 8421–8799** | 450 | tick arms 5185–5197; FREE: STRI SLRI ELRI ETRI BINT MINT VINT NINT TINT; OWNED-BY-H3A: IINT/SINT/CINT/EINT |
| **scheduler tail (6 ops)** | **13519–14089 contiguous block** | 569 | SCHD 13519 → WAIT/CANC/SGNL/TERM/PRIO, ends exactly where the PM* block begins (~14089; verified: 13519 = `case OP_SCHD`, 14089 = `case OP_PMAR`, H3b-owned). FREE: SCHD WAIT CANC SGNL PRIO; TERM arm exists as H3a primal-halt stub (interp.rs:1686) — extend in place |
| scheduler machinery | 5503–5547 (`symbol_is_exclusive`/`exclusive_*`), 688–787 (error-handler table), `sched_pick_next`/`wake_*`/`cancel_dormant`/`advance_to_next_wake`/`swap_task_context`, `schd_seconds_to_ticks` (487) | 552 | whole-block H3c-owned |
| pacing / runners | **14536–15055** | 519 | `interp_step` (14536) / `run_burst` / `run_signal` / `run` / `monotonic_seconds` vs `sleep_seconds` (14650 vs 14670 — expect poison equivalents here) / `peek_next*` |

H3c new-LoC budget ~2.3k (651 case + 569 scheduler + 552 machinery + 519
pacing); poison plan 35–55 (plan 45). Stock `--time-scale` flag is the pacing
contract H3c's `run_burst` must reproduce (help text: wall-clock divisor for
SCHEDULE/WAIT throttling).

### SCHD block merge notes (13519–14089)

- Contiguous: starts at 13519 (`case OP_SCHD`), ends where PM* starts.
  Neighbors are **H3b-owned**: CLOS ends at 13519 (CLOS 13380–13519), PM*
  begins 14089–14150. So H3c's insert point is a pure *between-H3b-arms*
  seam: if Rust arms are keyed by opcode (`match op` / separate arms), the
  H3b→H3c patch touches no H3b lines.
- The scheduler consumes H3b's `close_current_process` (4968) via TERM and
  the ERON fixup path (`arithmetic_error_should_apply_fixup`, 1910) via
  `eron_event`/`on_error_scope_task` fixtures — do not fork; both land with
  H3b (PLAN §3).
- Class-8-only helpers H3c owns outright: `tint_locate_slot` (655),
  `xint_offset_run` (1629), `write_syt_entry`.

## 3. Merge contract: `op_cost_ticks` + `TaskCtx` (H3b → H3c seam)

Per H3-PLAN §3 + H3-OWNERSHIP "Merge-point guidance"; state at H3a tip
(`origin/sw-151-h3a`, interp.rs) verified 2026-12-15: **no `op_cost_ticks`
exists; `struct Interp` (interp.rs:208) has zero task/scheduler fields;
`run()` (interp.rs:903) is single-process with no tick accounting;
`SCHD/WAIT/CANC/SGNL/PRIO` have no `OP_*` constants** (die in catch-all
`fail("H3a: opcode 0x… not ported")` interp.rs:1693).

1. **`op_cost_ticks`** (stock interp.c 5181–5503, 31 grouped arms): whoever
   lands first (H3b) creates it as **one standalone `match op` keyed by the
   `OP_*` consts** (interp.rs:31–97 const style), never inline `+=` inside
   case arms. H3c **appends** its arms by opcode name — class-8 tick arms
   5185–5197 plus scheduler/pacing costs — appending keyed entries cannot
   conflict with H3b's lines. H3c must not create it if H3b beat it to it,
   and must not fork a second cost function.
2. **`TaskCtx`** (PLAN §3 seam): H3b **stubs** it with the fields CLOS creates
   today as a plain process frame (interp.c CLOS 13380–13519, Rust side: the
   CLOS arm interp.rs:1669 + `IoFrame`/`DeviceMech` scaffold); H3c fills in
   wake/priority fields **as new named fields only** — no rename/retype of
   H3b fields, so `patch H3b → H3c` applies clean (PLAN §6 order).
3. **Ownership at H3c start** (H3-OWNERSHIP verdicts): FREE-FOR-H3C = 21 ops
   (7 class-7 + 9 class-8 + SCHD WAIT CANC SGNL PRIO). OWNED-BY-H3A arms in
   H3c's classes (21 class-7 compare + IINT/SINT/CINT/EINT + TERM stub) are
   extended in place only. `scalar.rs` is delete-on-H2-merge — consume
   `Scalar` as-is, add nothing there; H2 `yashuttle-halmat-math` stays the
   differential oracle.
4. Rebase against the **H3b branch tip**, not this doc, not h3a tip; re-grep
   arms by `OP_*` name before claiming.

## 4. PMHD/PMAR/PMIN landmine + recommended disposition

PLAN §4: the PM trio is covered **only** by `test_ext10_percent`, whose
extension-manifest baseline is **FAIL rc=1** (verified on master's
`halmat2-fixtures/extension/manifest.tsv`). The trio's case arms are
14089–14150 — **H3b-owned**, adjacent to (but outside) H3c's SCHD block;
`op_cost_ticks` already groups them at stock 5190.

**Recommended disposition: defer the trio; pin the FAIL baseline, do not fix
stock.** Concretely: H3c keeps `test_ext10_percent` out of its deck delta
(it already has a golden, pinned as FAIL in the extension corpus), the trio's
tick arm may be appended when H3b adds the PM* cases, and no wave's merge
gates on making it pass — per PLAN §4 "pin the failing behavior or defer the
trio; do not block a wave on fixing stock." If a future wave adopts PM*,
re-pin ext10 from FAIL to PASS as its own reviewed change.

## 5. Deck → arm start order (suggestion, not a constraint)

1. `eint`/`init8`/`arrinit_types`/`integer_wrap` (class-8 init on H3a-seeded
   arms, exercises TINT/NINT FREE arms; all full-run goldens ready).
2. class-7 FREE arms (`scalar_cmp`, `bit_array_dsub`, …) + CAND/COR/CNOT.
3. SCHD/WAIT with pacing stub, deck order `sched_at` → `sched_every*` →
   `sched_on*`/`sched_until*`/`sched_while*` → `wait_*`.
4. CANC/SGNL/TERM/PRIO + `exclusive_*` + machinery, then the cancel/self-cancel
   quintet and `prio`/`nested_task_schedule`.
Every arm landing = run this deck's goldens as pins + prior-wave pins
regression + poison matrix (PLAN §6).
