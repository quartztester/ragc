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
