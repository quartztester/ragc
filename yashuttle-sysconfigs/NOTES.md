# yashuttle-sysconfigs — VERDICT: SKIP-PHANTOM (no crate, no goldens, no poison)

Assignment (#48 row 13, batch sw-150): port `src/sysconfigs.c/h` "~1.5k LoC
embedded config tables" from stock `~/workspace/virtualagc/yaShuttle/yaGPC2`.

**Verdict: the named files do not exist in the stock tree. There is nothing to
DATA-port. This crate dir intentionally contains only this NOTES.md — no
Cargo.toml, no src/, no oracle/, so the parent adds no workspace member.**

## Receipts (run 2026-12-14 against stock clone at origin/master tip)

Stock repo: github.com/virtualagc/virtualagc, `HEAD == origin/master ==
f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4` (after `git fetch origin`; clone was
already current).

1. `ls yaGPC2/src/ | grep -i sys` → zero hits (full 98-file listing checked;
   no sysconfigs.c, no sysconfigs.h).
2. `find ~/workspace/virtualagc -iname '*sysconfig*'` → zero hits (whole repo,
   incl. yaHALMAT2, yaHAL-S, "Source Code").
3. `grep -rlni sysconfig ~/workspace/virtualagc` → only `enet/configure` and
   `enet/m4/libtool.m4` (autotools `AM_CONFIG_HEADER` boilerplate; unrelated).
4. `git grep -il sysconfig origin/master` → same two libtool files.
5. `docs/PORTING_LEDGER.md` and issue #48 body contain no "sysconfig" tier.
   Row-13 (yaShuttle) tiers per yashuttle-RECON/NOTES.md are: floatIBM FP,
   timing, IOP/BCENet, MDM/discretes, halUCP/gpcops, symtab/debugger — no
   "sysconfigs".
6. No sibling sw-150 branch (adta, age, ap101, bus, goldens, integration,
   ledger, models-io, models-mem, pultorak2, support) references sysconfigs.

## Nearest real DATA-table candidates (in case the brief meant one of these)

| file | LoC | already owned? |
|---|---|---|
| entryaero.h (entry-aero data tables) | 2779 | NOTES.md: "DATA with vehdyn skip" (EVIDENCE-SKIP family) |
| fcbustable.h | 141 | IOP/T3 tier per NOTES.md (bus/IOP branches own it) |
| startable.h (star catalog) | 108 | startrk/model tier per NOTES.md |
| adtatables.h + adtatables30.h | 116 | adtaair/adta tier |
| timing.c INST→TIMES() tables | 741 | T2 timing tier |
| ebcdic.c tables | 54 | T1 deps tier |

None matches "sysconfigs.c/h ~1.5k LoC"; no ~1.5k-LoC table file exists
(`wc -l` sweep of yaGPC2/src headers: next-largest pure tables are
schedule.h 817 and fcbustable.h 141).

## Why no crate was scaffolded

Preamble v2 requires oracle-dumped goldens; an oracle for a nonexistent file
would have to be invented, which is fabricated data. Per fleet precedent
(jWiz evidence-skip / handoff "verify every named artifact exists"), the
correct deliverable is this cited verdict, not a phantom crate.

## Recommendation to ledger owner

Retarget row-13 tier "sysconfigs" to a real file set (sensible DATA pick:
entryaero.h if the vehdyn skip is revisited, else fold fcbustable/startable/
adtatables goldens into the owning tiers), or drop the row. If re-dispatched
with real filenames, the DATA-port recipe here stands: stock-as-oracle probe
dumps every table verbatim, Rust embeds + validates against committed goldens
with checksums, any accessor logic gets poison treatment.
