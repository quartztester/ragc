# POISON-LOG-BACKFILL-PLAN — RAGC #48 sw-154 prep (READ-ONLY scoping)

Inputs: `readme` census (HEAD c49a796), `origin/master` @ 13d831c (`git ls-tree`),
`harness-audit.tsv` + `harness-audit-report.md` (log-safety joined per harness),
`fleet/sweep-logs/results.txt` + per-run logs (q9 sweep wall timings).
No repo changes; this file and its joins are the deliverable.

**Headline: 27 crates/scripts need committed poison-log backfill; ~783 mutants;
~1.6 h compute serial (~0.5 h over the proven 3-lane sweep), +1-2 h human/commit
overhead; 6 evidence branches.** Hard gate: the 8 in-place mutators must NOT run
until their P0 checkout fixes land.

## 1. Gap table (census × audit log-safety × committed-log check)

34 poison harnesses on master carry matrices. Committed `*/logs/*poison*` on
origin/master exist for exactly **6**: ap101, bus (REPO-relative), cpuea, cpucore,
cputest, yaasm. In flight (log on branch, excluded from backfill): **pultorak-rs**
(`fix/pultorak-poison` @ 3960445 — repaired harness + `pultorak-rs/logs/sw148_poison_pultorak.log`)
and **yashuttle-bcenet** (`sw-152-bcenet-poison` — harness + committed log).

Mutants = grep anchors on the MUTANTS/MUTATIONS/MUT/MUTS tables (`^mut `/`^poison `
for the shell harnesses). "Rate" = observed s/mutant from q9 `fleet/sweep-logs/`
(results.txt START/DONE deltas ÷ mutants), else class estimate.

| harness | log-safety (audit join) | committed log? | name-collision | mutants | s/mutant (src) | est min |
|---|---|---|---|---|---|---|
| asm101s-rs | CRATE-LOCAL-SHARED | NO (audit says REPO/logs/sw147 — absent in tree) | — | 20 | GATED (P0#5) | — |
| enet-rs | HOME-FIXED-SHARED | NO | sw141 | 14 | 3.0 est (2× cargo/mutant) | 3 |
| scripts/sw122 | STDOUT-ONLY | NO | — | 8 | 4.0 (A-sw122 60s/8) | 3 |
| scripts/sw142 | HOME-FIXED-SHARED | NO | sw142 | 48 | 1.7 (C-sw142 82s/48) | 3 |
| universe-rs | HOME-FIXED-SHARED | NO | **sw148 = pultorak's** | 15 | 4.0 (A-universe 60s/15) | 3 |
| yaags-rs sw133 | STDOUT-ONLY + corrupts | NO | — | 13 | 5.0 est (no timeout/killpg) | 3 |
| yashuttle-adta | STDOUT-ONLY | NO | — | 30 | 1.5 est | 3 |
| yashuttle-age | CRATE-LOCAL-SHARED | NO (REPO/logs/sw150 — absent) | sw150 family | 25 | 4.0 (B-age 99s/25) | 4 |
| yashuttle-bus | STDOUT-ONLY | NO | — | 41 | 1.5 est | 3 |
| yashuttle-decode | CRATE-LOCAL-SHARED | NO | sw149 | 16 | GATED (P0#3) | — |
| yashuttle-entryaero | STDOUT-ONLY | NO | — | 52 | 2.0 est | 4 |
| yashuttle-env | HOME-FIXED-SHARED | NO | sw150_env | 37 | 1.8 (A-env 66s/37) | 3 |
| yashuttle-fp | HOME-FIXED-SHARED (append) | NO | sw149_fp | 20 | GATED (P0#5; q9 C-fp 520s/20=26 s/m) | — |
| yashuttle-halmat-cli | STDOUT-ONLY | NO | — | 39 | 3.0 est | 4 |
| yashuttle-halmat-loader | HOME-FIXED-SHARED | NO | sw151 | 69 | 2.0 est | 4 |
| yashuttle-halmat-math | STDOUT-ONLY | NO | — | 38 | 1.5 est | 3 |
| yashuttle-halucp | HOME-FIXED-SHARED | NO | sw149 | 17 | 0.7 (C-halucp 12s/17) | 2 |
| yashuttle-iop | HOME-FIXED-SHARED | NO | sw149_iop | 13 | 1.4 (C-iop 18s/13) | 2 |
| yashuttle-mdm | HOME-FIXED-SHARED | NO | sw149_mdm | 25 | 0.8 (C-mdm 21s/25) | 2 |
| yashuttle-models-io | STDOUT-ONLY | NO | — | 21 | 1.5 est | 3 |
| yashuttle-models-io2 | UNIQUE (model harness) | NO | — | 26 | 1.5 est | 3 |
| yashuttle-models-mem | HOME-FIXED-SHARED (append) | NO | **sw150 = ap101/cputest filename** | 21 | 1.2 (C-models-mem 25s/21) | 2 |
| yashuttle-passdata | STDOUT-ONLY | NO | — | 22 | 0.7 est | 2 |
| yashuttle-sensors | STDOUT-ONLY | NO | — | 17 | 0.9 est | 2 |
| yashuttle-support | HOME-FIXED-SHARED | NO | sw150_support | 43 | 0.7 (A-support 32s/43) | 3 |
| yashuttle-symtab | HOME-FIXED-SHARED | NO | sw150_symtab | 74 | 0.8 (A-symtab 57s/74) | 3 |
| yashuttle-timing | CRATE-LOCAL-SHARED | NO | sw149_timing | 24 | GATED (P0#1; q9 B-timing 637s/24=26 s/m) | — |
| yashuttle-vehdyn | STDOUT-ONLY + corrupts | NO | — | 15 | GATED (P0#4; q9 B-vehdyn 53s/15) | — |
| yashuttle-cpuea (sh) | CRATE-LOCAL-SHARED | NO (log committed; harness broken) | sw149 | 14 | re-run after P1 fix | 1 |

Totals needing backfill: **27 entries** (783 mutants; the 8 gated ones hold ~95
mutants of that). Note q9's observed rates (0.7–26 s/mutant, warm target-dirs,
3 lanes) are far below the task's 45–90 s assumption — that band likely comes
from cold-build in-place sweeps. Planning both:
- **Observed-rate estimate: ≈1.6 h compute serial, ≈0.6 h in 3 lanes.**
- **Conservative 45–90 s/mutant ceiling: 10–20 h serial (3–7 h /3 lanes).**
  Budget the conservative figure if any backfill runs hit cold `CARGO_TARGET_DIR`
  per-mutant rebuilds (scratch-copy harnesses do exactly this — treat per-crate
  first-build cost as ~1 extra cargo build per run, not per mutant, per q9 data).

## 2. Sequencing (audit concurrency findings → order)

**Gate G0 — fixes BEFORE batch backfill (audit P0/P1):**
The 8 in-place mutators (asm101s, enet.sh, cpuea.sh, decode, fp, timing, vehdyn,
sw133) mutate the live checkout; under the q9 evidence a second writer
permanently corrupts them (timing is worst: `rmtree(src)+copytree`). So:
1. P0 fixes land first (audit fix-list items 1–5: timing, sw133, decode, vehdyn,
   asm101s+fp incl. fp's `sweep_orphans` process-murder scoping). `fix/poison-harness-A/B/C`
   already touch these files — verify P0 coverage on those branches before landing.
2. `fix/pultorak-poison` (in flight) → pultorak needs NO backfill slot; its log
   commits on that branch. Same for bcenet on `sw-152-bcenet-poison`.
3. cpuea.sh: log is committed but harness lacks timeout/killpg (P1#15) — optional
   clean re-run after fix, otherwise skip (existing log stands as evidence).
The 26 scratch-copy/stdout-only harnesses are checkout-safe → **not gated**;
they can backfill in parallel with G0.

**Concurrency rules for the backfill batch itself:**
- **One writer per crate-log.** Pass unique log paths on every run (argv/POISON_LOG
  override where it exists). Harnesses with NO override (cputest, decode, timing,
  sw142, enet) run one-at-a-time per log name and the log is copied out
  immediately after the run; universe/models-mem must NEVER share a run-window
  with pultorak / ap101 / cputest (filename collisions, audit §P2#11).
- In-place mutators (post-fix): **exclusive checkout, zero parallelism**, killpg +
  `git status` clean-check after each (q9's CHECKOUT-DIRTY probe caught 222 dirty
  files on timing pre-fix — keep that probe).
- Everything else: 3 lanes max, exactly as q9 (results.txt pattern: A/B/C lanes,
  START/DONE/DIRTY lines) with per-lane logs + results.txt committed too.
- Fleet rules 4–5: SCRATCH_ROOT mkdtemp, own CARGO_TARGET_DIR, killpg-on-timeout,
  `cargo -j2`, `RUST_TEST_THREADS=1`, long runs background+notify.

**Wave order:**
- **Wave 1 (now, ungated):** 21 ungated crates — models-io2 (UNIQUE) + the 11
  stdout-only (tee stdout → `<crate>/logs/sw154_poison_<crate>.log` — the commit
  step is precisely what converts STDOUT-ONLY harnesses into committed evidence)
  + the 8 HOME-FIXED-SHARED with override. 3 lanes, ≈35–40 min wall.
- **Wave 2 (after P0 fixes land):** asm101s, decode, fp, timing, vehdyn, enet,
  sw133 — one lane, exclusive checkout, ≈25 min observed-rate (≈2 h cold-build
  worst case; timing+fp dominate).
- **Wave 3:** cpuea re-run (optional), final join check: every harness has ≥1
  committed `logs/*poison*` or a NOTES.md waiver.

## 3. Commit shape

- Message: `logs: commit poison matrix run evidence (#48 hygiene)`
- **One branch per ~5 crates → 6 branches** (`logs/poison-backfill-1..6`), grouped
  by family to keep merge conflicts at zero (logs are additive files):
  1. light-data: passdata, adta, sensors, models-io, models-io2
  2. support-tier: support, symtab, bus, entryaero, env
  3. halmat: halmat-cli, halmat-loader, halmat-math, sw142, sw122
  4. misc-port: universe, enet, yaags-sw133, mdm, iop
  5. halucp + leftovers: halucp, age, cpuea-rerun (if run)
  6. gated (wave 2): asm101s, decode, fp, timing, vehdyn
- Log convention: `<crate>/logs/sw154_poison_<crate>.log` (+ lane `results.txt`
  appendix) — unique-per-crate names kill the sw148/sw150 collision class at the
  same time (audit P2#11 satisfied by construction for new evidence).
- Stdout-only harnesses: commit the tee'd output verbatim; do NOT rewrite harnesses
  in these branches (harness changes belong to fix/poison-harness-* only — keeps
  evidence branches trivially reviewable).

## 4. Work-order checklist (scratch)
1. Verify P0 items 1–5 coverage on `fix/poison-harness-A/B/C`; file gaps.
2. Rebase-free clones at $SCRATCH_ROOT per lane; run Wave 1 per §2, tee logs.
3. Copy each run's log into `<crate>/logs/`, build branches 1–5, one commit each.
4. On P0-merge: Wave 2, exclusive-lane runs with dirty-check; branch 6.
5. Final join: re-run the census (`git ls-tree` logs/*poison* × harness list) —
   expect 34/34 harnesses with committed evidence (33 committed + cpuea existing).

## Not checked / risks
- Mutant counts are static table greps; if a fix branch retargets mutants, counts
  shift a few percent. Rates are warm-cache q9 numbers — cold-cache runs could hit
  the 45–90 s/mutant band (budget the 10–20 h ceiling on the calendar anyway).
- `fix/poison-harness-*` branches not diffed hunk-by-hunk against P0 list (only
  file-overlap verified); enet/sw133 rates are class estimates, not observed.
