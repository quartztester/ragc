# LINT POLICY DOSSIER — clippy noise classes + house policy proposal (#48, sw-153 scoping)

Toolchain: clippy 0.1.100 (rustc 1.100.1, 2026-11-25). Method: `cargo clippy -j2 -p <crate> --all-targets
--message-format=json` rerun on each of the 5 heaviest new-batch crates (counts reproduce
`fleet/clippy-scan-summary.json` exactly), then one real `cargo clippy --fix` pass per crate in a scratch
clone (residual counts measured by rescan; tree reverted). Baselines: vehdyn 268, iop 112, sensors 96,
halmat-math 66, age 64. CI today runs build+test only (`.github/workflows/ci.yml`) — clippy is fleet
tooling, so this dossier sets the contract *before* a gate lands.

## 1. Classification (per-crate warning counts, pre-fix)

| class | vehdyn | iop | sensors | halmat-math | age |
|---|---|---|---|---|---|
| **AUTO-FIX-SAFE** — `cargo clippy --fix` applies these and none of the touchstones below | 22 (redundant_closure 6, new_without_default 4, manual_pattern_char_comparison 4, manual_range_contains 2, needless_return 2, unused_imports 2, unused_mut 2) | 10 (manual_range_contains 4, derivable_impls 2, manual_range_patterns 2, new_without_default 2) | 32 (manual_range_contains 20, needless_late_init 8, double_parens 2, assign_op_pattern 2) | 18 (double_parens 6, needless_late_init 4, assign_op_pattern 2, unnecessary_cast 2, manual_swap 2, unused_mut 2) | 2 (needless_late_init 2) |
| **PORT-NOISE-KEEP** — 1.100 can auto-fix most of these; applying them *diverges from stock* (see §2) | 104 (char_lit_as_u8 88, approx_constant 6, large_const_arrays 6, excessive_precision 4) | 90 (unusual_byte_groupings 88, identity_op 2) | 32 (excessive_precision 16, approx_constant 16) | 0 (its 3 approx_constant emits live in `tests/golden.rs`, outside the 66) | 1 (identity_op) |
| **JUDGMENT** — no machine fix exists, or the fix changes semantics; keep + note | 142 (dead_code 70, needless_range_loop 38, manual_clamp 14, too_many_arguments 6, unused_assignments 4, manual_memcpy 4, redundant_guards 2, manual_strip 2, non_snake_case 2†) | 12 (needless_range_loop 6, unnecessary_sort_by 4, dead_code 2) | 32 (needless_range_loop 20, manual_clamp 12) | 48 (needless_range_loop 30, redundant_locals 8*, doc_lazy_continuation 4, should_implement_trait 4, manual_memcpy 2) | 61 (needless_range_loop 54, field_reassign_with_default 5, if_same_then_else 2) |

† non_snake_case is judgment-class but crate-allowed anyway (§2), so it disappears from the working queue.

\* halmat-math `redundant_locals` (matrix.rs:51 `let n = n`) mirrors loop-counter aliasing in the stock
routine; auto-fixable but rewrites audited lines — treat as judgment until module audit.

### Why each PORT-NOISE-KEEP class is dangerous to "fix" in a byte-parity codebase
Empirically verified: a blind `--fix` pass on vehdyn rewrote

- `pub(crate) const VD_PI: f64 = 3.14159265358979323846;` → `3.141_592_653_589_793` (**excessive_precision**:
  same f64 value, different *literal text* — the literal is the transcription of the stock constant; once
  rewritten, future audits can no longer diff the constant against the stock listing).
- `'A' as u8` → `b'A'` in the `Jet!` macro (**char_lit_as_u8**: 88 sites in vehdyn alone; value identical,
  provenance lost — the cast form documents "this byte is this character in the stock listing").
- `pub const EA_D_ELEVON: [[[[f32;3];10];26];24]` → `pub static` (**large_const_arrays**: const→static is an
  API-visible change — breaks any caller using the table in a const context. Never blind-fix this).
- **approx_constant** (deny-level: `clippy::correctness`): it *errors* the build — vehdyn 3, sensors 7,
  halmat-math golden test 2 sites; that is why `cargo clippy` exits 101 today even with green code. Its
  "fix" substitutes `std::f64::consts::PI` for the stock value — the stock value is an *approximation of*
  PI, so substituting changes numeric behavior. Divergence by definition. Only correct action: allow + note.
- **unusual_byte_groupings** (iop 88): digit grouping of octal/hex literals mirrors stock-listing byte
  boundaries; reformatting churns 88 audited lines for zero semantics.
- **identity_op** (`x | 0`, `x * 1`): mirrors stock arithmetic expression shape (`| 0` marks a 16-bit
  truncation point in several ports); deleting removes a documented parity marker.

### Why the JUDGMENT classes stay warning-level, unfixed
- **unused_assignments** (fleet 440): ports deliberately preserve stock dead stores. Archetype:
  `yalvdc-rs/src/repl.rs:1104` `self.hs = self.hs; // unchanged (stale in C as well)`. "Fixing" deletes the
  evidence that the dead store is intentional. Keep; one NOTES line at crate level.
- **manual_clamp** (vehdyn 14, sensors 12): `f64::clamp` has different NaN propagation than the hand-written
  min/max sequence in the stock code; applying it changes results on NaN inputs — exactly the input class a
  physics port must reproduce bit-for-bit.
- **needless_range_loop** (148 across the 5 crates): index variables carry stock register/axis provenance
  (`for en in 0..e.eng.len()` mirrors the stock loop bound). Iterator rewrite loses it. Not machine-
  applicable anyway; fix opportunistically only while auditing that module.
- **dead_code** (vehdyn 70): stock routines ported but not yet wired in — a port backlog signal, not noise.
- **manual_memcpy / manual_swap**: index-copy loops mirror stock copy loops (see above).
- **should_implement_trait** (halmat-math 4): `Scalar::add` deliberately does *not* implement `std::ops::Add`
  — the stock op has non-standard (rounding/trap) semantics a trait impl would misrepresent.
- **if_same_then_else** (age 2, json.rs:88): could be a faithful transcription or a real port bug — needs a
  human against the stock source. Track as a candidate finding, not a lint to silence.

## 2. House policy — ONE recommendation

**Per-crate top-of-file allow list in each ported crate's `lib.rs`, exact lint names, each justified by
exactly one `// NOTES:` line.** (Option "workspace lints" = `[workspace.lints]` in root Cargo.toml; note
`lints.toml` is not a cargo mechanism. Option "inline per-site allow" = hundreds of sites.)

Rejected alternatives, one line each:
- *Workspace-wide lints*: over-allows — harness/tool/test crates (golden*, *_differential) are not parity
  code and would silently lose real findings; also hides the per-crate justification that an auditor needs.
- *Inline per-site allows*: ~500 extra attributes across vehdyn+iop+sensors alone; provenance scattered,
  copy-pasted by future porters into crates that don't need them.

Crate-level list is the one place a reviewer can see the whole parity contract, it greps (`grep -rn
'#![allow(clippy' */src/lib.rs`), it survives `--fix`, and new lints stay visible because no catch-all
(`clippy::all`, `clippy::correctness`) is ever allowed. Deny-level stays ON by default: the only
correctness-group lint we allow is `approx_constant`, and only in crates that transcribe stock float
literals — with the one-line reason. Procedure rule: **set the allow list BEFORE ever running
`cargo clippy --fix`** (a blind fix pass demonstrably rewrote stock literals and const→static'd public
tables, §1), and run `--fix` at most once per crate at its merge boundary, never repeatedly.

Proposed lists (exact names, one NOTES line each):

```rust
// yashuttle-vehdyn/src/lib.rs
#![allow(clippy::char_lit_as_u8)]      // NOTES: 'X' as u8 spelling transcribes stock char-to-byte tables; fix keeps value, loses listing provenance
#![allow(clippy::approx_constant)]     // NOTES: VD_PI et al. are stock approximation constants; std consts would change numeric behavior
#![allow(clippy::excessive_precision)] // NOTES: literal digits copied verbatim from stock constants
#![allow(clippy::large_const_arrays)]  // NOTES: tables intentionally const-static; fix would change const→static (API-visible)
#![allow(non_snake_case)]              // NOTES: identifiers mirror stock routine names for auditability

// yashuttle-iop/src/lib.rs
#![allow(clippy::unusual_byte_groupings)] // NOTES: literal digit grouping mirrors stock listing byte boundaries
#![allow(clippy::identity_op)]            // NOTES: x|0 / x*1 marks stock truncation/arithmetic shape

// yashuttle-sensors/src/lib.rs
#![allow(clippy::approx_constant)]        // NOTES: stock instrument constants are approximations, not std consts (also unblocks clippy exit 0)
#![allow(clippy::excessive_precision)]    // NOTES: literals copied verbatim from stock DADC/angle constants

// yashuttle-halmat-math/tests/golden.rs
#![allow(clippy::approx_constant)]        // NOTES: test tolerances deliberately use approx PI/2, PI/4

// yashuttle-age/src/lib.rs
#![allow(clippy::identity_op)]            // NOTES: stock expression shape preserved (one site)
```

Everything else — `manual_clamp`, `unused_assignments`, `dead_code`, `needless_range_loop`, all of
`clippy::correctness` except `approx_constant` — stays at default level as a standing work queue.

## 3. --fix-safe reduction estimate (one line per crate, allow-list applied first)

- **vehdyn**: −22/268 (8%) safe `--fix`; allow list suppresses a further −106; residual ~140 judgment (blind fix claimed −120 — 98 of those touch stock literals, deny constants, or public API).
- **iop**: −10/112 (9%) safe `--fix`; −90 allow; residual ~12.
- **sensors**: −32/96 (33%) safe `--fix`; −32 allow (also clears the 16 deny-level errors); residual ~32.
- **halmat-math**: −18/66 (27%) safe `--fix`; crate itself needs no allow (approx_constant lives in the golden test); residual ~48.
- **age**: −2/64 (3%) safe `--fix`; −1 allow; residual ~61 (54 × needless_range_loop, audit-time work).

Total across the 5 (606 emits): ~84 auto-fix-safe, ~227 allow-suppressed, ~295 judgment residual.

## 4. Legacy deny-level sites — disposition options ONLY (no fixes in this PR)

Five unique sites (never_loop re-emits once per compilation pass → the 6th message). Each option in one
line; recommended marked →.

**agc-sw-support/src/lib.rs:20775 — `clippy::never_loop`** (`loop { match skip {...} }` stock dispatcher; every arm leaves)
- fix-port: rewrite to if/else chain — touches an audited dispatch block for style, forces re-audit. ✗
- allow+document → site-local `#[allow(clippy::never_loop)] // NOTES: stock dispatcher shape, all arms return`
- leave-legacy-exempt: do nothing until a clippy CI gate makes it red.

**yalvdc-rs/src/lib.rs:1044 — `clippy::absurd_extreme_comparisons`** (`form_hop` field-width checks)
- fix-port: drop the "always false" arm — removes the mask that documents a hardware field width. ✗
- allow+document → `// NOTES: checks encode stock hardware field widths; keep even where type makes arm vacuous`
- leave-legacy-exempt.

**yalvdc-rs/src/virtualwire.rs:110 — `clippy::eq_op`** (identical operands to `&` in stock register mask)
- fix-port: collapse `x & x` → `x` — only if the stock listing provably has one mask; needs recon. ✗ for now
- allow+document → `// NOTES: faithful transcription of stock mask expression`
- leave-legacy-exempt.

**yalvdc-rs/src/lib.rs:1624 — `clippy::self_assignment`** (`delta_cycles = delta_cycles; // EXM re-entry would ++ here`)
- fix-port: delete the statement — deletes the parity annotation for the EXM re-entry seam. ✗
- allow+document → allow already carries its own NOTES comment inline.
- leave-legacy-exempt.

**yalvdc-rs/src/repl.rs:1104 — `clippy::self_assignment`** (`self.hs = self.hs; // unchanged (stale in C as well)`)
- fix-port: delete — breaks the deliberate C-stale-variable mirror. ✗
- allow+document → `// NOTES: mirrors stale hs in stock C error path`
- leave-legacy-exempt.

(6th message = never_loop duplicate from the second compilation pass; same disposition as site 1.)

## 5. Side findings for the owner
- `cargo clippy` already exits 101 on vehdyn/sensors/halmat-math (deny `approx_constant`), so any future
  clippy CI gate needs §2 allow lists merged first, or it starts red.
- Fleet scan counts are per-emit (lib compiled as dep + as self duplicates most warnings); true unique
  site counts are ~half. Policy should be judged against per-emit counts since that is what clippy prints.

## 6. Inventory pass 1 — full-workspace clippy census (b6eab01, #48 item 4)

Per-crate results in `scripts/lint-inventory.tsv` (crate, total_warnings, top-5 lints,
transcription_risk, clippy_exit, pass1_blocked). No fixes applied; no src touched.
Method: `cargo clippy -j2 --release -p <crate> -- -D warnings` sequentially per member (rustc
1.100.1 / clippy 0.1.100), merged with a `--workspace -- -A clippy::correctness` pass and a
`-A warnings -D clippy::correctness` probe: the `-D warnings` trailing args propagate to
workspace *dependencies*, and deny-default `clippy::correctness` sites (§4) abort dependent
compiles — 8 of 53 crates were never reached by the bare per-crate run (`pass1_blocked=1`).
lib+bin targets only (no `--all-targets`), so test/bench emits (e.g. halmat-math golden-test
approx_constant) are excluded here.

Totals (53 members): **6 clean** (comanche055-rs, luminary099-rs, luminary116-rs,
yashuttle-cputest, yashuttle-goldens, yashuttle-passdata), **47 dirty**, **1667 warnings**.
**Transcription-risk findings (LINT-POLICY §1 damage classes): 211** — identity_op 83,
unusual_byte_groupings 51, char_lit_as_u8 44, approx_constant 16, excessive_precision 11,
large_const_arrays 6. Concentration: agc-sw-support 53, vehdyn 52, iop 45, ragc-core 25,
sensors 16. These 211 gate any future `--fix` adoption: allow lists (§2) must merge first.
Deny-level correctness sites fleet-wide: approx_constant 16, absurd_extreme_comparisons 6,
eq_op 3, self_assignment 3, never_loop 1 — consistent with §4/§5; a clippy CI gate still
starts red without the §2 allow lists.


## 7. Addendum — post-q10 drift after lint-correctness fold (997e393, q11 restack)

§6 is a frozen pass-1 census of base b6eab01. Master has since folded `fix/lint-correctness`
(997e393, #48 item 4b): 28 per-site `#[allow(clippy::…)]` attributes across 19 files / 15 crates
(deny-class: approx_constant 16, absurd_extreme_comparisons 6, eq_op 3, self_assignment 3,
never_loop 1), each with a stock-transcription reason line. Post-fold per-crate clippy re-scan of
the 10 affected crates: deny-class warnings 57 → 0 emit sites; transcription-risk class total
290 → 256 (approx_constant fully allowed inline); total clippy warnings 1117 → 1082.
`scripts/lint-inventory.tsv` totals are therefore stale wherever these crates overlap §6 — treat
the tables as point-in-time, regenerate before acting on any row. The 28 inline allows are
site-specific with reasons; §2 per-crate header lists must still be set before any `--fix` run.
