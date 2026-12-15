# LVDC corpus notes (wave-3, #48 sw-153)

Date: 2026-12-15. Assembler: stock `$SCRATCH_ROOT/virtualagc/yaASM.py/yaASM.py` (python3, read-only tree).
Manifest: `fleet/lvdc-corpus-manifest.tsv` (all sha256/size verified programmatically after write).
Run receipts: `fleet/lvdc-corpus-run/` (per-run listings, stderr, and 2-run artifact dirs `art-*A/` vs `art-*B/`).

## Counts

- **Candidates: 3** — these are the ONLY real LVDC/PTC-dialect assembler inputs in the stock tree
  (exhaustive find for `*.lvdc*` + content grep for LVDC mnemonics `TNZ/TMI/BDM`).
- **Clean: 3** (rc=0, 0 errors, listing + `yaASM.tsv/src/sym` byte-identical across 2 runs).
- **Error-path: 0** — no stock LVDC program errors.
- **Vendoring threshold (>=5 clean): NOT MET. No branch taken, nothing vendored.**

## Candidates & why nothing else qualified

1. `yaASM.py/sample-1967.lvdc` — abridged LVDC AS-206RAM (1967) flight program, guidance code stripped
   (ITAR-safe). The dialect showcase: 6 MACRO/ENDMAC definitions (deepest expression nesting in the
   corpus: 7 paren levels), relative TNZ/TMI. Macros are defined but never invoked — call-site macro
   coverage does NOT exist anywhere in the stock tree.
2. `PTC-ADAPT-Self-Test-Program/PTC-ADAPT-Self-Test-Program.lvdc8` — 1965 PTC ADAPT ground self-test,
   transcribed from listings; canonical command per its Makefile (`--ptc <file>.tsv`). Only program with
   a passing octal-comparison golden (0 mismatches vs its shipped .tsv) — highest-value golden source.
3. `yaLVDC/PAST.lvdc` — emulator-patched variant of #2; exactly 2 FIX_EMULATOR diffs
   (`TNZ L11P33` → `TNZ *+1`). `yaLVDC/PAST.tsv` is NOT a valid yaASM octal-comparison file (warning
   "Cannot open octal-comparison file"); treat mismatches as unchecked, or compare against the PTC .tsv
   knowing the 2 patched words will mismatch.

Non-qualifying near-misses (checked, different assemblers/dialects):
- `yaASM/*.obc`, `GeminiCatchUpandRendezvousProgram/*.s|.f`, `FP6|FP8/*.aea`,
  `yaLEMAP/SampleCodeAGS.aea` — Gemini OBC / AGS dialects (C yaASM, yaLEMAP, FORTRAN mix), not
  yaASM.py LVDC input.
- No LUMBER-type dumps exist in the tree. No flowchart-block source exists either —
  `yaASMflowchart*.py` fixtures are absent; flowchart coverage must be synthetic.
- `docs/yalvdc-rs-plan.md` (in ragc repo) names only PAST.* — already covered.
- `$SCRATCH_ROOT/ragc-sw152-lvdcasm*/.../fixtures/*.lvdc*` are synthetic probes owned by the
  sw-152 agent — out of scope (real-programs-only rule + other-agent ownership).

## Stock-run verdicts (2 runs each, rc + message summary)

| program | cmd | rc | errors | warnings | mismatches | rollovers | stable |
|---|---|---|---|---|---|---|---|
| sample-1967.lvdc | `yaASM.py < src` | 0 | 0 | 0 | unchecked | 1 | yes |
| PTC…lvdc8 | `yaASM.py --ptc <tsv> < src` | 0 | 0 | 1* | 0 | 1 | yes |
| PAST.lvdc | `yaASM.py --ptc PAST.tsv < src` | 0 | 0 | 2 | unchecked | 1 | yes |

* PTC's single warning appears in the summary count only, no message line in the listing; source
header claims "assembles 100% error/warning free". PAST's warnings include the octal-file-open one.
"Rollovers: 1" is present for all three — benign, consistent, part of expected golden output.

## Recommendation

3 < 5, so no vendoring branch this wave. If wave-4 wants goldens now, vendor these 3 (they're the
complete real-program universe; more do not exist in stock). To reach 5+ clean the corpus must grow
synthetically (flowchart blocks, macro call sites, `--past-bugs` mode, `--newer` AS-512/513 mode are
all UNexercised by any real program — each is a natural synthetic-fixture axis, but that's sw-152's
lane). All three programs plus their sidecars (`PTC…tsv`, listings) are the seed set when the branch
happens; record the exact stock_cmd column from the manifest as provenance.
