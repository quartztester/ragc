# yashuttle-RECON/LEDGER-PASS.md — batch-end ledger pass, #48 (branch sw-152-ledgerpass2; refresh of sw-152-ledgerpass @ 36cfc3a)

Base: origin/master @ **13d831c** (`land batch-merge-queue8 on master`; written at a03ee39 = queue-7, refreshed post-queue8).
Every MERGED claim below carries a receipt: `git merge-base --is-ancestor <sha> origin/master` → rc=0,
run on a fresh clone of <https://github.com/quartztester/ragc> at 13d831c, 2026-12-15.
Nothing is claimed merged without that rc=0 line. Items claimed NOT-ancestor carry rc=1 (branch pushed, unmerged).

**Landing log:** a03ee39 (queue-7, gate 316/0, CI green 49444824375) · 13d831c (queue-8, gate 321/0, CI green 49445971642 — pending when this refresh was drafted, verified success before push).
**FINAL-ASSEMBLY UPDATE (sw-153-ledgerfinal, 2026-12-15):** live `origin/master` re-fetched and still **13d831c** — zero new landings since; **every one of the 13 sw-152/153 wave tips is rc=1 = PENDING queue9** (loop receipts in the FINAL ASSEMBLY addendum at the foot of this file).

---

## EDIT 1 — Status flips, landing sha a03ee39 (queue-7 landing; content commits per receipts)

### 1a. Row 15 (yaHALMAT2) — tier states now MERGED

**Replace** the row beginning `- [ ] yaHALMAT2 (~26.9k LoC C HAL/S interpreter engine` with:

```markdown
- [ ] yaHALMAT2 (~26.9k LoC C HAL/S interpreter engine; separate module sharing yaGpcIntegration.h — own row per yashuttle-RECON/NOTES.md) — **IN PROGRESS — H1/H2/H3a/H4 + fixture corpus MERGED on master @ a03ee39 (queue-7)**: H1 loader yashuttle-halmat-loader **MERGED** @ c53fd08 (poison 48/49 + 1 proven-equiv); H2 math yashuttle-halmat-math **MERGED** @ 5af7108 (33/33 + 5 sweep-proven-equiv); H3a interp core **MERGED** @ 1663e6f (7 class-0 stock-stdout goldens, BRA-polarity fix, 19/19 kills; landed 5cf6b94); H4 CLI yashuttle-halmat-cli **MERGED** @ dd8edc6 (main.c + debug color, stock-oracle byte goldens + 33/33 poison; landed 98e07ab); fixture corpus halmat2-fixtures **MERGED** @ 6da49f7 (baseline) + 8ffb73c (extension; 179/179 documented opcodes = 100% coverage); H3b/H3c split brief **MERGED** @ c89411b. REMAINING: H3b/H3c executable tiers (NO h3b/h3c branches on origin yet — only merged split brief c89411b); READ-stdin deck for H3b file-IO verified-pending, queue-8 passed WITHOUT it (sw-151-readdeck @ 57ad8af still rc=1 vs 13d831c)
```

Receipts (all rc=0, ancestor of a03ee39): `c53fd08` `5af7108` `1663e6f` `dd8edc6` `6da49f7` `8ffb73c` `c89411b`.
Pending (rc=1 vs 13d831c, branch origin/sw-151-readdeck): `57ad8af`.

### 1b. Deckreg + cpucore spines MERGED (row 13, batch sw-150)

**Append to row 13 (yaShuttle/yaGPC2), before the closing parenthesis of the tally:**

```markdown
, + deckreg/cpucore spines MERGED @ a03ee39 (cpucore full poison rerun a3c4a64: anchor preflight 18/18 unique, control green, 18/18 KILLED 0 survivors; cpu-instr-exec deck registered via cpucore seam 1214ce6; verify tip 240ab33)
```

Receipts: `a3c4a64` rc=0 · `1214ce6` rc=0 · `240ab33` rc=0.

### 1c. Fleet hygiene A/B/C + ENV_LOCK + reloc-paths MERGED

**Paste under the `### Queue` heading as a landing note:**

```markdown
> **Fleet infra MERGED @ a03ee39 (queue-7):** poison-harness hygiene A/B/C (24a6cbc, 7703b73, a3f7e77: anchor pre-flight + exit gates + killpg + isolated per-mutant targets, + abd1880 env-driven stock paths / no home writes); ENV_LOCK test-only env serialization fleet-wide (ef672cf) incl. models-io co_run (99af63b) and models-io2 pre-emptive (b472116); reloc-paths absorbed (merge 3764566, tip abd1880). CI gate at landing: 316 suites, 0 failed.
```

Receipts: `24a6cbc` `7703b73` `a3f7e77` `abd1880` `ef672cf` `99af63b` `b472116` all rc=0.

---

## EDIT 2 — Member / poison-verified count refresh (master @ 13d831c)

`Cargo.toml` **members = 52** (enumerated from the live file at 13d831c; 51 at a03ee39 + `yaasm-rs` added by queue-8): agc-sw-support, asm101s-rs, comanche055-rs,
dsky-rs, dskyb1-rs, enet-rs, lemap-rs, luminary099-rs, luminary116-rs, pultorak-rs, ragc, ragc-core,
ragc-periph, ragc-ropes, ragc-tools, universe-rs, xcom-rs, yaagc-protocol, yaagcb1-rs, yaags-rs,
yaasm-rs, yalvdc-rs, yaobc-rs, yayul-rs + **28 yashuttle-\*** (adta age ap101 bcenet bus cpucore cpuea cputest
decode entryaero env fp goldens halmat-cli halmat-loader halmat-math halucp iop mdm models-io
models-io2 models-mem passdata sensors support symtab timing vehdyn).

**Parent-verified-poison crates on master = 31** (30 at a03ee39 + yaasm-rs via queue-8), every parent fact re-verified present as a committed
poison harness on master (`oracle/poison.py`, `scripts/poison.py`, or `scripts/sw1NN_poison.py`):

- 21 yashuttle sw-149/150 (tallies already in row 13): support 41/41, bus 40/40, age 22/22, adta 30/30,
  ap101 21/21, symtab 72/72, env 36/36, entryaero 46/46, models-io2 25/25, models-io 21/21,
  models-mem 20/20, passdata 22/22, fp 20/20, timing 24/24, cpuea 14/14, halucp 17/17, vehdyn 15/15,
  sensors 15/15, decode 11/13+2 proofs, iop 10/13+3 proofs, mdm 22/25+3 proofs.
- 5 older parent facts, harness presence re-verified: universe-rs (`universe12`), asm101s-rs,
  yaagcb1-rs (`sw142` → scripts/sw142_poison.py, header "poison matrix for yaagcb1-rs"),
  agc-sw-support + comanche055-rs (`sw122` → scripts/sw122_poison.py, batch-95 ports).
- 4 landing at a03ee39 (receipts in EDIT 1): yashuttle-cpucore (18/18), halmat-loader (48/49+1, H3a 19/19),
  halmat-math (33/33+5), halmat-cli (33/33).

Not poison-counted: bcenet (framer-golden), goldens (DATA), cputest (deck-replay harness).
**Parent fact `vehcable` NOT FOUND on master** (zero hits in `git ls-files`; no crate, no fixture) — excluded
from the count; owner should confirm whether it was a stale note or a dropped module (vehdyn is separate).

**Landed at 13d831c (queue-8) + still-pending (receipts rc=0/rc=1 vs 13d831c):**
yaasm → **MERGED** @ 17d9ad9 via 13d831c step2 (rc=0; crate member registered as **yaasm-rs**, Cargo.toml line 23;
49/49 poison kills `yaasm-rs/oracle/poison.py` + log, byte-golden vs stock-C oracle — supersedes row 26's
"unpushed as of 2026-12-15"); rope corpus → **MERGED** @ ade2888 via 13d831c step3 (rc=0; owner picked
`sw-152-ropes` of the three parallel branches — `sw-152-ropes-pin` @ 50f8db6 and `sw-152-rope-pin` @ 684c498
remain rc=1, superseded, safe to delete); readdeck → `sw-151-readdeck` @ 57ad8af **still rc=1** (sibling
`sw-151-readdeck2` @ 35aa762 also pushed, rc=1).
**Stale sha correction:** issue row I cites `sw-152-ropepin @ acefb98` — object does not exist on origin
(`git cat-file -e acefb98` fails); replace `acefb98` with merged `ade2888` (queue-8 landed it; no branch citation needed).

**Paste-ready row-13 head replacement** (old: `23 workspace members (21 poison-verified crates + bcenet framer-golden + goldens DATA spine): …`):

```markdown
- [x] yaShuttle/yaGPC2 -> yashuttle-* (master @ 13d831c: 52 workspace members, 28 yashuttle-* + yaasm-rs; 31 parent-verified-poison crates workspace-wide — the original 21 + cpucore + halmat-loader + halmat-math + halmat-cli landed a03ee39 + yaasm-rs landed 13d831c; bcenet framer-golden + goldens DATA spine + cputest deck-replay spine not poison-counted) — DONE batches sw-149/sw-150 @ 471a213
```

(keep the existing parenthetical tallies + the EDIT 1b append after this head).

---

## EDIT 3 — Corrections block

### 3a. GeminiCatchUp row downgraded to EVIDENCE-SKIP (DATA-row claim was FALSE)

**Replace** the row `- [ ] GeminiCatchUpandRendezvousProgram (3,868 code LoC …` with (wording per audit §4):

```markdown
- GeminiCatchUpandRendezvousProgram (35 files: 20 .f FORTRAN II + 10 .s IBM 7090/7094 BAL + 4 .c + Makefile, 134,923 B): **EVIDENCE-SKIP** (corrects the earlier DATA-row claim) — 1965 Gemini 7/6 catch-up/rendezvous **ground simulation for the IBM 7090/7094** (Makefile + SELFLD.s headers); yaobc-rs consumes **zero** files (grep-zero repo-wide; no fixtures, no path strings, no .obc derivable — .s is IBM BAL, not OBC asm). No Rust, no vendored data, no tests. Provenance-only pin available on request (draft provenance.tsv, all 35 sha256s, in gemini-audit/NOTES.md; NOT vendored). Evidence: gemini-audit/NOTES.md @ e6128b5 (MERGED on master via queue-8 @ 13d831c). NEXT-BATCH.md §1 H / §4.
```

Receipt: audit content exists @ e6128b5 (`git show e6128b5:gemini-audit/NOTES.md`; verdict "FALSE CLAIM",
consumption grep zero across yaobc-rs/yaags-rs/dsky-rs/dskyb1-rs). **e6128b5 is now MERGED** — rc=0, ancestor
of 13d831c (queue-8 step5; `gemini-audit/NOTES.md` is on master) — paste citing master, no branch merge needed.

### 3b. SyntaxHighlight = 11 editor families, not 9

**In the GamePack/SyntaxHighlight DATA row replace** `SyntaxHighlight = editor configs for 9 editor families (Atom, CodeBlocks, Eclipse, jEdit, Kate, Prettify, ProgrammersNotepad, SublimeText, TextPad)` **with:**

```markdown
SyntaxHighlight = editor configs for 11 editor families (Atom, CodeBlocks, Eclipse, jEdit, Kate, Prettify, ProgrammersNotepad, SublimeText, TextPad, Vim, VSCode)
```

Receipt: live `ls` of stock `Contributed/SyntaxHighlight/` = 11 editor dirs + EnableSyntaxAGC.odt (Vim and
VSCode were the two missed by the count of 9).

### 3c. DebugScripts composition = 3 Unix + 4 .bat

**Replace** the row `- Contributed/DebugScripts (7 CodeBlocks wrapper scripts agc-gdb/agc-yul/agc-lnk + .bat twins, + README/doc) — EVIDENCE-SKIP: …` **with:**

```markdown
- Contributed/DebugScripts (CodeBlocks wrappers: 3 Unix scripts agc-gdb/agc-lnk/agc-yul + 4 .bat (twins of the three + lgc-gdb.bat; agc-lnk.bat and agc-yul.bat are 0 bytes), + README.txt + doc/CodeBlocksAGC.odt) — EVIDENCE-SKIP: shell wrappers around stock binaries, no logic to port.
```

Receipt: live `ls` of stock `Contributed/DebugScripts/CodeBlocks/bin/` = exactly agc-gdb, agc-gdb.bat,
agc-lnk, agc-lnk.bat (0 B), agc-yul, agc-yul.bat (0 B), lgc-gdb.bat. (lgc-gdb.bat is a fourth script,
not a "twin" — the old "7 … + .bat twins" phrasing mis-split it.)

---

## EDIT 4 — Pending decisions block (HAL/S-FC, row K)

**Replace** the row status `**NEW ROW NEEDED — OWNER DECISION PENDING (…)**` **with:**

```markdown
- [ ] HAL/S-FC compiler (yaShuttle/Source Code/PASS.REL32V0 + ported/PASS1.PROCS) — **RULING D PROPOSED: EVIDENCE-SKIP with receipts (+C-lite sha256 manifest pin); OWNER SIGN-OFF PENDING** — dossier yashuttle-RECON/HALFC-SCOPE.md @ 7323bca (branch sw-152-halfc-scope): crux = grep-zero — NO master test/consumer executes HALSFC; every test replays committed compiler *outputs* (halmat.bin/pass1.rpt/symtab/goldens), CI is bare `cargo build/test --workspace --release`. Build truth proven: full stock chain rebuilt rc=0 (7 HALSFC-* binaries) and `test_repeat.hal` recompiled **byte-identical** to the committed fixture (cmp clean). Option D = row K closed citing dossier + $SCRATCH_ROOT/halfc-build receipts; C-lite add-on = sha256 manifest test over committed compiler-output fixtures (~0.5 agent); full port A (124.8k XPL + 11.6k C patches, 15+ batches) logged as backlog **product** decision, zero parity dependency; B declined (worst size/value ratio). (added sw-152 recon e308111; dossier 7323bca)
```

Receipts: dossier `7323bca` exists (`git show 7323bca:yashuttle-RECON/HALFC-SCOPE.md`) but is **NOT an ancestor of
master** (rc=1 vs 13d831c; branch `sw-152-halfc-scope` still branch-only) — merge the dossier branch with the
sign-off, or paste citing the branch. **HALFC receipts manifest `82af396` IS merged** (rc=0; queue-8 step6 —
`yashuttle-RECON/HALSFC-RECEIPTS.tsv` + `halmat2-fixtures/h5/scripts/check_provenance.py` on master), so the
ruling's receipts are citable on master even while the full dossier waits.

---

## Receipt ledger (machine-checked 2026-12-15 vs origin/master @ 13d831c, fresh clone, `git merge-base --is-ancestor X origin/master`)

| claim | sha | rc | verdict |
|---|---|---|---|
| H1 loader MERGED | c53fd08 | 0 | ancestor of 13d831c (re-checked post-queue8) |
| H2 math MERGED | 5af7108 | 0 | ancestor |
| H3a MERGED (landed 5cf6b94) | 1663e6f | 0 | ancestor |
| H4 cli MERGED (landed 98e07ab) | dd8edc6 | 0 | ancestor |
| fixtures baseline / extension | 6da49f7 / 8ffb73c | 0 / 0 | ancestor / ancestor |
| H3b/H3c brief MERGED | c89411b | 0 | ancestor |
| cpucore spine MERGED | a3c4a64 | 0 | ancestor |
| deckreg MERGED (merge 3777767) | 1214ce6 | 0 | ancestor |
| cpucore verify tip | 240ab33 | 0 | ancestor |
| hygiene A / B / C | 24a6cbc / 7703b73 / a3f7e77 | 0 | ancestors |
| reloc/oracle-paths (merge 3764566) | abd1880 | 0 | ancestor |
| ENV_LOCK fleet / models-io / io2 | ef672cf / 99af63b / b472116 | 0 | ancestors |
| h5 rename (`.sh`→`.py` + shebang) | 0e261ca | 0 | MERGED — landed EARLY via merge-queue-6 (`b7074dc`), already ancestor of a03ee39; not a queue-8 arrival |
| yaasm MERGED (queue-8 step2; member `yaasm-rs`) | 17d9ad9 | 0 | ancestor of 13d831c (was rc=1 vs a03ee39) |
| rope corpus MERGED (queue-8 step3; owner picked sw-152-ropes) | ade2888 | 0 | ancestor of 13d831c (was rc=1 vs a03ee39) |
| superseded rope pins | 50f8db6 / 684c498 | 1 / 1 | NOT ancestors (sw-152-ropes-pin, sw-152-rope-pin — obsolete, delete) |
| table-fix memos MERGED (queue-8 step4) | 55e1a73 (+ledger rows 091691b) | 0 | ancestor (sw-152-tablefix tip fully merged) |
| gemini audit MERGED (queue-8 step5) | e6128b5 | 0 | ancestor of 13d831c (was rc=1 vs a03ee39) |
| HALFC receipts manifest MERGED (queue-8 step6) | 82af396 | 0 | ancestor of 13d831c (sw-152-halfc-manifest tip merged) |
| HAL/S-FC dossier (ruling cite) | 7323bca | 1 | NOT ancestor (sw-152-halfc-scope still branch-only) |
| readdeck pending | 57ad8af | 1 | NOT ancestor (sw-151-readdeck pushed) |
| readdeck2 sibling pending | 35aa762 | 1 | NOT ancestor (sw-151-readdeck2 pushed) |
| lvdcasm wave-1 pending | 751d6e4 | 1 | NOT ancestor (sw-152-lvdcasm pushed) |
| this memo | 36cfc3a / sw-152-ledgerpass2 | 1 | NOT ancestor (branch-only by design) |
| H3b / H3c branches | — | — | **NO h3b/h3c branches exist on origin** (`git ls-remote` grep zero) — only the merged split brief c89411b |
| stale ropepin sha | acefb98 | — | OBJECT MISSING on origin |

---

# FINAL ASSEMBLY — sw-152/153 wave (branch sw-153-ledgerfinal; supersedes nothing above, extends it)

All receipts re-run **2026-12-15** on a fresh clone of <https://github.com/quartztester/ragc>,
loop `git merge-base --is-ancestor <sha> origin/master; echo $?`, live `origin/master` = **13d831c**
(still queue-8 tip; zero new landings since the section above was written — `git log --oneline -1 origin/master`).
**Result: all 13 wave tips rc=1 → PENDING queue9.** This memo's own base 49427c9 (sw-152-ledgerpass2) is likewise rc=1 (branch-only by design).
Wave branch base: every single-commit wave branch sits directly on 13d831c except
`sw-153-h5ext`/`sw-153-cli-deck` (h5ext 1 commit; cli-deck stacks on h5ext @ 932612d — merge h5ext first),
`sw-153-ci-decks2` (stacks on ci-decks @ 130c05e — merge ci-decks first), and **lvdcasm (older base — see Discrepancy D3)**.

## EDIT 5 — Paste-ready queue9 pending register (one block; all rc=1 vs 13d831c)

```markdown
> **sw-152/153 wave — PENDING queue9 (13 branch tips, each verified `merge-base --is-ancestor` rc=1 vs origin/master 13d831c, 2026-12-15):**
> H5 corpus extension 9→15 fixtures `sw-153-h5ext` @ **932612d**; h5 ORACLE-guard restore `sw-153-h5guard` @ **01354b1** (stack-order note: message cites a queue9-step3 clobber not yet on master — see ledger); LM131R1 rope-adjacent PAL dump vendoring (95 hash-pinned data files) `sw-153-lm131` @ **e1a07cb**; deck-hash CI tests `sw-153-ci-decks` @ **130c05e** (3 tests) + `sw-153-ci-decks2` @ **5ee1148** (4th test: orphan-golden); CLI deck-parity probe + H3-seam finding (0/15 MATCH, all one signature = exec seam, NOT an H4 misport) `sw-153-cli-deck` @ **a7180a3**; tapebuild EVIDENCE-SKIP dossier + row `sw-153-tapebuild` @ **9f497c4** (row text quoted below); LVDC wave-1 `sw-152-lvdcasm` @ **751d6e4** + wave-2 `sw-152-lvdcasm2` @ **136c019** (poison 27/27 KILLED per crate NOTES; flowchart/html EVIDENCE-SKIP receipts in same NOTES — crate NOT yet registered in Cargo.toml, see ledger); pultorak REVOKED-then-reverified `fix/pultorak-poison` @ **3960445** (first REAL matrix 17 KILLED + 1 proven-equiv; master's poison.sh was broken-by-construction); H3-remainder inventory 2,975 case-LoC / 21 unowned class-0 opcodes + H3-lite 15-op slice `sw-153-h3rest` @ **44943eb**; lvdcasm wave-3 scope 3a/3b split `sw-153-wave3-scope` @ **54859c6**; README crate census 52 members `sw-153-readme` @ **c49a796**. Harness-audit findings: SCRATCH_ROOT-only artifact `fleet/harness-audit-report.md` (master @ 13d831c sweep of all 34 poison harnesses; P0 checkout-mutation fixes, pultorak broken-sh proof, silent-zero audit) — NOT a git object; owner to relocate before closing.
```

**tapebuild row text** (verbatim from `git show 9f497c4:yashuttle-RECON/TAPEBUILD-SKIP.md` l.120 — paste-ready):

```markdown
- yaShuttle/yaGPC2/tapebuild (658 sh/py LoC: build.sh 212 + link-and-cut.sh 185 + derive.py 151 + build-oi30.sh 110; + 704 patch lines in source-patches/ + toolchain-patches/, + 2 inputs/*.json) — EVIDENCE-SKIP: build-time tape/card production pipeline that mints the OI340700 mass-memory .mmv volumes; the repo pins none of its outputs and no yashuttle-* fixture embeds one (artifact-name grep: 1 hit, volsource.h comment), row-13 parity ends at compiled behavior, and the consuming tape-data tier is already ruled skip (yashuttle-RECON/NOTES.md l.78, yashuttle-support/NOTES.md l.29). Receipts yashuttle-RECON/TAPEBUILD-SKIP.md. (added sw-153 recon)
```

**pultorak status flip** (row 12): the sw-148 "poison-verified" status is **REVOKED** — master's
`pultorak-rs/oracle/poison.sh` is broken-by-construction (every line prefixed `cd … || exit 9`: 57 no-op
cds, zero mutants, exit 0; harness audit P1-6 corroborates by raw-byte dump). **Reverified** on
`fix/pultorak-poison` @ 3960445: rebuilt `oracle/poison.py`, first real 18-mutant matrix = **17 KILLED
(rc=101) + 1 proven-equivalent** (`p03_writeshift_d0_forces_zero`, mechanism-proven in crate NOTES), log
committed at `pultorak-rs/logs/sw148_poison_pultorak.log`. Flip the row to REVERIFIED-on-branch,
PENDING queue9; do not count pultorak in master's poison-verified tally until 3960445 lands.

## EDIT 6 — Counts refresh (live master unchanged: 13d831c)

- Workspace members on master **remain 52** (`git show origin/master:Cargo.toml | grep -c '^    "'` → 52) — the sw-153 README census c49a796 says exactly 52, matches live master.
- **If queue9 lands lvdcasm as-is, members stay 52, NOT 53**: `lvdcasm-rs` is absent from the wave-2 branch's own Cargo.toml (`git show 136c019:Cargo.toml | grep lvdcasm` → zero hits) — owner must register the crate at merge time.
- Parent-verified-poison count **stays 31** (EDIT 2 stands — pultorak was never in the list), **minus any revoked claims**: per the pultorak flip, treat pultorak as *excluded-and-flagged* on master until 3960445 lands (+1 → 32 on landing).

## Receipt ledger addendum (machine-checked 2026-12-15 vs origin/master @ 13d831c, loop rc)

| claim | branch | tip sha | rc | verdict |
|---|---|---|---|---|
| H5 corpus 9→15 fixtures (9→15 re-counted: `git ls-tree -r test_*.hal` @ base vs tip) | sw-153-h5ext | 932612d | 1 | PENDING queue9 |
| h5 required-ORACLE guard restore | sw-153-h5guard | 01354b1 | 1 | PENDING queue9 |
| LM131R1 PAL dump, 95 hash-pinned data files (provenance.tsv 95 rows; 88 .agc = 63,871 LoC, recomputed) | sw-153-lm131 | e1a07cb | 1 | PENDING queue9 |
| deck-hash CI tests (3 test fns) | sw-153-ci-decks | 130c05e | 1 | PENDING queue9 |
| orphan-golden test (4th fn; 130c05e is its parent) | sw-153-ci-decks2 | 5ee1148 | 1 | PENDING queue9 |
| CLI deck-parity probe: 0/15 MATCH, 15/15 DIFF, single exec-seam signature | sw-153-cli-deck | a7180a3 | 1 | PENDING queue9 (stacked on h5ext) |
| tapebuild EVIDENCE-SKIP dossier (142-line TAPEBUILD-SKIP.md) | sw-153-tapebuild | 9f497c4 | 1 | PENDING queue9 |
| LVDC wave-1 (12/12 poison per crate NOTES) | sw-152-lvdcasm | 751d6e4 | 1 | PENDING queue9 (base ad727d3 — stale Cargo.toml, D3) |
| LVDC wave-2 (27 mutants all KILLED + flowchart/html EVIDENCE-SKIP, both in lvdcasm-rs/NOTES.md) | sw-152-lvdcasm2 | 136c019 | 1 | PENDING queue9 |
| pultorak real matrix 17 KILLED + 1 proven-equiv | fix/pultorak-poison | 3960445 | 1 | PENDING queue9 |
| H3-remainder 2,975 case-LoC / 21 ops + H3-lite 15-op slice | sw-153-h3rest | 44943eb | 1 | PENDING queue9 |
| wave-3 scope 3a/3b split | sw-153-wave3-scope | 54859c6 | 1 | PENDING queue9 |
| README census 52 members | sw-153-readme | c49a796 | 1 | PENDING queue9 |
| harness audit report | — (SCRATCH_ROOT fleet/harness-audit-report.md, 62 lines) | n/a | — | NOT a git object; cite as scratch artifact |
| this final memo | sw-153-ledgerfinal (off 49427c9) | see tip | 1 | branch-only by design |

## Discrepancies vs the sha list handed to this assembly

- **D1 — "deck-hash CI tests x4":** 130c05e alone defines **3** test fns (`deck_golden_hashes_match_manifest`,
  `deck_stdout_matches_expected_stdout`, `h5_corpus_provenance`); the 4th (`no_orphan_goldens`) arrives only with
  5ee1148. "x4" holds for the merged pair, not for 130c05e.
- **D2 — "95 files" (lm131):** true for vendored *data* files (provenance.tsv = 95 rows), but the commit touches
  **98** files (adds `ragc-ropes/NOTES.md` + `ragc-ropes/tests/rope_dump_corpus.rs`) and the data dir itself holds
  96 entries (95 + provenance.tsv). Fine as written if "95 files" means pinned corpus files.
- **D3 — lvdcasm base:** wave-1 751d6e4 is based on **ad727d3** (older master line), not 13d831c; its Cargo.toml
  lacks `lvdcasm-rs` AND three queue-7/8-era members (`yaasm-rs`, `yashuttle-cputest`, `yashuttle-halmat-cli`).
  An as-is merge would silently revert those registrations — rebase or resolve Cargo.toml at queue9 time.
- **D4 — lvdc poison tally:** crate NOTES record wave-1 **12/12** semantic kills (not 27/12); the 27/27 figure is the
  wave-2 combined matrix at 136c019. No contradiction, but attribute 27/27 to wave-2.
- **D5 — h5guard message** says the guard was "lost in queue9 step3 merge", yet current origin/master (13d831c) still
  carries the defaulted `ORACLE=` line in `halmat2-fixtures/h5/scripts/run.sh` and no queue9 exists in master history.
  Either queue9 already absorbed h5ext in an out-of-band landing not yet pushed, or the message anticipated a bad
  merge. Re-check ancestry at queue9 time before merging 01354b1.
