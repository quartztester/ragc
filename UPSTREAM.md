# Upstream reference pin

All port work, oracle builds, and differential goldens were produced against:

- Repo: https://github.com/virtualagc/virtualagc
- Branch: `master` (upstream develops on master only)
- Commit: `83f2031` (2026-12-08, "STS-81: day-of-launch MECO velocity VDMAG 25,868 ... (ledger #370)")
- Local read-only clone: `/home/erik/workspace/agc-tools-virtualagc`

Pinned artifact hashes (ragc-ropes provenance.tsv, geminicatchup provenance.tsv,
ropedump provenance.tsv) bind the *data* inputs; the commit above binds the *source* oracle.

## Upstream drift audit @ 2026-12-21 (180 commits, `83f2031..origin/master`)

- Pinned ROM/PAL data files (Luminary099/116/131, Comanche055, Gemini, rope dumps): **0 changed** — all provenance pins remain valid.
- Engine code delta touching ported crates: 9 files / +211 / -51, confined to `yaShuttle/yaGPC2/src` (`adtaair.c`, `landaids.c/h`, `mdmdev.c`, `vehdyn.c/h`) + stock's own 2 test files → maps to yashuttle-adta, yashuttle-entryaero (landaids), yashuttle-mdm, yashuttle-vehdyn.
- Remaining drift: 45 `.py` + 17 `.json` (yaShuttle scenario/tooling scripts, discretePanel churn — evidence-skip/fixture-data domain), 1 `yaAGC/ddd-version-aliases.tsv`, `VirtualAGC.cpp/h` launcher (evidence-skip), Makefile + CI glue.

## Re-sync recipe (when we choose to move the pin)

1. `git -C /home/erik/workspace/agc-tools-virtualagc pull` (tree stays read-only in usage)
2. Rebuild stock oracle binaries from the new tree (per-crate `oracle/build*.sh`)
3. Re-run all differential/golden suites; failures name the drifted ports exactly
4. Expected blast radius: the 4 yashuttle crates above; regenerate goldens only where scenario-data inputs changed
5. Re-run poison matrices for any touched port; update this file's commit + audit sections
