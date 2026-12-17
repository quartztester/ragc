# H3-lite adjudication on master 39acf6d (sw-155-h3liteadj, #48 row 15)

Verdict: **LIVE-SITE-PORT** for the DSUB family; the sw-155-h3lite engine
tier itself is **superseded** by sw-154-h3int inline dispatch (never port
`src/h3lite/` — the module and its 18 OP_ sites do not exist on master and
must not be re-added).

## Supersession map (master 39acf6d, yashuttle-halmat-loader/src/interp.rs)

Every h3lite op family already dispatches inline (all citations verified
against the tree, `grep -n`):

| h3lite site (branch)                 | master live superseding site |
|--------------------------------------|------------------------------|
| DsubRef::{El,Row,...} (h3lite mod)   | exec_one `OP_DSUB => exec_dsub` interp.rs:4186; body `fn exec_dsub` interp.rs:4542 |
| ADLP/IDLP/DLPE markers               | interp.rs:1460 (no-op marker consume) |
| CASN / CCAT / ITOC                   | interp.rs:3554 / 3567 / 3604 |
| SSPR / SSDV                          | interp.rs:3634 / 3641 |
| STRI                                 | interp.rs:4189 |
| FDEF / PDEF                          | interp.rs:4196 |
| FCAL / PCAL                          | interp.rs:4206 |
| RTRN                                 | interp.rs:4250 |

The h3lite mutant table's wiring-seam entries (h3l_handles_nodsub,
h3l_adlp_fall, etc.) target seams that are dead-path-superseded: the seams
do not exist on master, so their mutants have no anchor — retire with the
citations above (mount = sw-154-h3int inline dispatch, per the branch's own
H3LITE-NOTES.md merge-resolution section).

## DSUB flatten: the live sites + fixture port

Master `exec_dsub` has the exact logic the two survivor-triage mutants
targeted, and it is LIVE (deck fixtures test_h3b_bit_array_dsub,
test_arr2d_ops, test_matrix_col_assign etc. already replay through it)
  — STALE claim, corrected by sw-170c (sw-172 re-probe): sched_step
  claims DSUB unconditionally via h3lite::handles(op) (interp.rs:2099 ∋
  OP_DSUB, h3lite/mod.rs:172), so exec_dsub (exec_h3b fallback) is
  UNREACHABLE from the main loop; these decks run through h3lite dsub().
  The CRef/stride logic below was ported INTO h3lite dsub() per the
  sw-172 fold recipe (matrix_col_assign promoted sw-170c):

- flatten (h3l_dsub_flatten equivalent): interp.rs:4710-4723
  `if rows > 0 && num == 2 { … let off = (r * cols + c) as usize % ec; }`
- rowbase / row slice (h3l_dsub_rowbase equivalent): interp.rs:4650-4657
  `els[r * cols as usize..(r + 1) * cols as usize]` +
  `wref: (base_syt, r * cols as usize, 1)`
- fixed-subscript swap (h3l_dsub_fixed_swap equivalent): interp.rs:4647
  `let other = 1 - ast_axis as usize;`

Ported the discriminating fixture (tree-independent test assets, byte-exact
from sw-155-h3lite d0db909):

- `yashuttle-halmat-loader/tests/fixtures/test_dsub_flat/` (halmat.bin,
  litfile0.bin, COMMON0.out, COMMON0.out.bin.gz — stock captures)
- `yashuttle-halmat-loader/tests/golden/interp_dsub_flat.out` — stock
  oracle stdout, sha256 3689cbc4d90ad50d624dfa8a7c4fb1c2161da3d066d4c22c3bfc882196aba9a8
  (V=50 / 1.0E+01 7.0E+00), 2-run stable on the branch
- `oracle/h3lite/hal/test_dsub_flat.hal` + `halmat2-fixtures/h5/test_dsub_flat.hal`
  (src sha256 cf003867102b8091576fcea1c4d022b4d1ec0bfb1dab64336606aee3a3fc9087)
- h5 `manifest.tsv` line + `provenance.tsv` line (branch's provenance row
  was glued to the exit_label row by a missing newline — repaired here).
- deck registration: `tests/interp_hal.rs` `#[test] fn interp_dsub_flat()`
  via the existing H3a `check()` (tests/fixtures/test_dsub_flat +
  tests/golden/interp_dsub_flat.out) — same convention the branch harness
  copied.

Pass receipt: the case replays byte-exact on MASTER's exec_dsub (see
logs/sw155h3liteadj_deck.log committed alongside) — which is itself the
live-site proof: a superseded/dead DSUB path would fail load or hit the
"DSUB subscript form not ported" loud-fail instead of the stock golden.

## Proposed poison entries (for the parent's box-serial matrix — NOT run here)

Anchors are count==1 on 39acf6d (grep-verified); target file
`yashuttle-halmat-loader/src/interp.rs`; expected kill =
`interp_hal::interp_dsub_flat` rc=101, all other tests green.

1. `h3m_dsub_flatten` (retarget of h3l_dsub_flatten)
   old: `let off = (r * cols + c) as usize % ec;`
   new: `let off = (c * cols + r) as usize % ec;`
   kill vector: write A(1,2)/read A(3,1) on asymmetric 3×2 → golden
   `V=50` becomes `V=7` (branch targeted-run receipt: rc=101).
2. `h3m_dsub_rowbase` (retarget of h3l_dsub_rowbase)
   old: `self.syt[base_syt].els[r * cols as usize..(r + 1) * cols as usize].to_vec();`
   new: `self.syt[base_syt].els[(r + 1) * cols as usize..(r + 2) * cols as usize].to_vec();`
   kill vector: `WRITE A$(RW,*)` prints row 2 (30,40) instead of row 1
   (10,7) → golden mismatch.
3. `h3m_dsub_fixed_swap` (retarget of h3l_dsub_fixed_swap, bonus)
   old: `let other = 1 - ast_axis as usize;`
   new: `let other = ast_axis as usize;`
   kill vector: `A$(1,*)` gathers a column slice → golden mismatch.

Harness reminder per fleet rules: `cargo build --tests` gate before
counting a kill (rc=101 covers build errors).

## sw-172 re-probe: matrix_col_assign (container-WRITE side) — cut back, fold note for sw-170

Re-probed on master b2d2a14 (deck stays DEFERRED in both ledgers, refreshed
reasons there). The deck (TEST_MATRIX_COL_ASSIGN: `M = MM;` then
`M$(*,J) = C MM$(*,J);`, golden = C×MM column 2 written into M column 2)
stops at w#38 VSPR `container operand expected (not a plain value)`: VSPR's
source slot (VAC#34) is EMPTY — the deck's two DSUB words (#30 `M$(*,J)`
receiver / #34 `MM$(*,J)` source; SYT2=MM, SYT3=M, MASN is source-first per
stock 7813-7814) never write `self.vac` at all. Verified by disassembly of
the fixture halmat.bin plus a live eprintln probe (exec_dsub never runs).

Chain of custody (b2d2a14 lines):
1. sched_step claims DSUB unconditionally for the h3lite tier:
   `h3lite::handles(op)` (interp.rs:2099) ∋ OP_DSUB (h3lite/mod.rs:172).
   `exec_dsub` (arm interp.rs:4946, inside exec_h3b's fallback) is
   UNREACHABLE from the main loop — this makes this file's own older claim
   (section "DSUB flatten", "test_matrix_col_assign … already replay
   through" exec_dsub) stale since the sw-155-h3lite claim landed.
2. h3lite dsub()'s AST column slice (h3lite/mod.rs:612-625) materializes
   the strided column into synthetic storage
   `h3l.els[HALMAT_SYT_MAX + ins.index + 1]` (key: mod.rs:624) and
   registers a snapshot-only `DsubRef::Row` — no offset/stride write-back
   descriptor exists on DsubRef, and resolve_container/store_container_dest
   (interp.rs:3329 / 3476) consult `self.vac` only. So neither the VSPR
   read nor the VASN strided write can ever reach the slice.
3. Receiver shape: M's (rows,cols) exists only at runtime (w#25 MASN →
   store_container_dest QUAL_SYT sets SytEntry rows/cols, interp.rs:
   3569-3573), but h3lite ensure() registers only symtab-declared shapes
   (h3lite/mod.rs:183-200), so DSUB #30 does not take the column-slice
   branch and misfires into the `rc.1 <= 1` scalar `DsubRef::El` branch
   (mod.rs:628).

The store side needs NO port. exec_dsub's
`VacSlot::CRef{wref:(base_syt, c, cols)}` (interp.rs:5550-5559) and the
store_container_dest QUAL_VAC stride scatter (interp.rs:3486-3505) are a
byte-faithful port of stock: column select ref_offset=c / ref_stride=cols
(interp.c 6886-6910, stride at 6907), is_container_ref tail (7287-7346,
7325-7327), MASN/VASN QUAL_VAC receiver scatter
(`rbase->elements[off + k*stride]`, 7831-7897, loop 7892-7896), and
dest-shape coercion `dest->rows = src_rows; dest->cols = src_cols;`
(8018-8019; the port gates it `if rows > 0`/`if cols > 0` — equivalent for
every flipped deck). ADLP arrayed read via the same wref (1560) is also
already ported.

Minimal fix recipe for sw-170 (all sites in your zone; deck promotion then
= deleting the two DEFERRED lines, both goldens already pinned):
(a) in dsub()'s num==2 AST column branch, `it.vac.insert(ins.index,
    VacSlot::CRef { els, rows: rc.0, cols: 1, is_int: false,
    wref: (base_syt, c, rc.1) })` — the same mechanism as row branch
    (`wref: (base_syt, r*rc.1, 1)`) — the consumers are ALREADY live and
    tested-adjacent (dsub's to-partition branches already insert real
    VacSlot::Cont at mod.rs:668/695, so vac-side container emission is an
    established pattern; DsubRef::Row may stay for the xxar row-capture
    consumers);
(b) land runtime shape for MASN'd symbols: either have the store side call
    a shape-sync when it sets SytEntry rows/cols, or let ensure() fall back
    to SytEntry rows/cols when h3l.shape lacks the syt.
No store-side change lands here; matrix_col_assign promotion is yours.
