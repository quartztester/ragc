# FOLLOWON-BRANCHES — origin+local branch audit (#48 batch-end hygiene)

Audited 2026-12-15 vs origin/master @ 471a213. ahead/behind = `git rev-list --left-right --count origin/master...B`.
Method: unmerged-branch inventory + tree/ancestry cross-checks; local refs fetched from /home/coder/workspace/ragc (hold/*→h/, verify/*→v/, batch-merge-prep*→p/).

## Origin branches (21 unmerged)

| branch | ahead/behind | content | owner | disposition |
|---|---|---|---|---|
| batch-merge-prep5 | 16/0 (FF-able) | integration: cpucore+cputest+deckplan+docs3+sw-152-recon+fix/age-ci-tz+workspace plumbing | fleet | **READY — merge as batch vehicle** |
| fix/poison-harness-A | 1/0 | harness exit-gate/killpg: universe,env,support,symtab,sw122 (test-fix) | fix/poison-harness-A | **READY** |
| fix/poison-harness-B | 1/0 | harness fixes: asm101s,age,decode,timing,vehdyn (test-fix) | fix/poison-harness-B | **READY** |
| fix/poison-harness-C | 1/0 | harness fixes: sw142,fp,halucp,iop,mdm,models-mem (test-fix) | fix/poison-harness-C | **READY** |
| fix/goldens-ci-skip | 1/0 | goldens evidence-skip on runners (test-fix+memo) | fix/goldens-ci-* | **READY** |
| fix/oracle-env-paths | 1/0 | env-required oracle paths, 6 scripts (fixtures hygiene, home-NFS) | fix/oracle-* | **READY** (merge before reloc-paths; newer, 01:15:58Z) |
| fix/reloc-paths | 1/0 | env-driven stock paths, 5 files (fixtures hygiene) | fix/reloc-* | **NEEDS-REBASE** on fix/oracle-env-paths — siblings on 471a213, 5 shared files (run_one/run_pair/gen_hal_goldens/make_manifest/build.sh); port gen_ebcdic.py/gen_help.py hunks |
| sw-151-h3plan | 1/0 | H3b/H3c split brief, 1 doc (memo) | sw-151-* row 15 | **READY** (memo-only content) |
| sw-151-h5 | 1/0 | H5 evidence dossier, 1 doc (memo) | sw-151-* row 15 | **STALE-DUP-of-sw-151-h5-enable** (ancestor of it) |
| sw-151-h5-enable | 2/0 | 9 vendored H5 fixtures + goldens + scripts (fixtures) | sw-151-* row 15 | **READY** (includes sw-151-h5) |
| sw-150-cpucore | 4/147 | yashuttle-cpucore crate+oracle+poison log (crates) | sw-150-* row 13 | merge via **prep5** (a3c4a64 ∈ prep5); else STALE, 147 behind |
| sw-150-cputest | 1/147 | yashuttle-cputest deck replay (crates) | sw-150-* row 13 | merge via **prep5** (e234389 ∈ prep5) |
| sw-150-deckplan | 2/147 | cputest + DECK-PLAN.md (crates+memo) | sw-150-* row 13 | merge via **prep5** (874cb5a direct merge) |
| sw-150-docs3 | 1/0 | RECON post-merge state doc (memo) | sw-150-* row 13/15 | merge via **prep5** (713f1d3 direct merge) |
| sw-152-recon | 1/0 | NEXT-BATCH.md scoping (memo) | sw-152 prep | merge via **prep5** (e308111 ∈ prep5) |
| fix/age-ci-tz | 1/0 | mem_probe rename, deterministic golden (test-fix) | fix/*-ci-* | **STALE-DUP-of-batch-merge-prep5** (6f2f413 ∈ prep5) |
| sw-150-followon-memo | 1/0 | FOLLOWON.md (memo) | sw-150 followon | **MEMO-ONLY** — lineage base for this audit; keep branch |
| batch-merge-prep2 | 2/31 | models-mem crate prep — already merged via sw-150-models-* | fleet | **STALE-DUP-of-master** — prune after batch lands |
| develop | 7/482 | upstream 2023 ragc-periph/targets | none (#48) | LEGACY — do not merge, out of scope |
| nop-logs | 1/482 | upstream 2022 temp branch | none (#48) | LEGACY — do not merge |
| rp2040 | 12/482 | upstream 2022 snapshot | none (#48) | LEGACY — do not merge |

READY list: batch-merge-prep5, fix/poison-harness-A, fix/poison-harness-B, fix/poison-harness-C, fix/goldens-ci-skip, fix/oracle-env-paths, sw-151-h3plan, sw-151-h5-enable. (poison-A/B/C, goldens-ci-skip, oracle-env-paths, h3plan, h5-enable all file-disjoint from prep5 and each other → merge in any order after prep5.)

## Local refs (fetched from /home/coder/workspace/ragc)

- **Holds (h/*)**: all 12 unmerged holds (fix-age-ci, fix-oracle-env, fix/goldens-ci-skip, poison-harness-A/B/C, sw-150-cputest, sw-150-docs3, sw-150-followon-memo, sw-151-h3plan, sw-151-h5, sw-151-h5-enable) are **SHA-identical to their origin counterparts** → no unpushed hold content. Remaining 37 h/* + p/2,p/3,p/4 all merged into master.
- **Verifies (v/*) not on github**: v/fix-age-ci, v/sw150-cpucore, v/sw150-h1, v/sw151-h2 carry 8 commits unreachable from any origin ref. Content-safety breakdown:
  - No **file content** is orphaned: every non-marker commit is a merge whose content is reachable on origin (v/sw150-cpucore's 93-file diff == origin/sw-150-cpucore; v/fix-age-ci merge tree == origin/fix/age-ci-tz; v/sw150-h1 adds nothing vs master; v/sw151-h2's h1/h2 sources c53fd08/5af7108 are in master and its Cargo.toml delta is already master's state).
  - **FLAG (low-sev)**: 3 empty marker commits recording verification proofs are local-only: `c44e585` (cpucore 18/18 exact), `413777d` (h1 49/50, st_tabs_6 audited), `592aa68` (h2 33/33 + 5 equivalences). The proof lives only in local commit messages → push v/* refs or copy evidence into crate NOTES before fleet cleanup.
- **Github branches with no local mirror**: sw-150-deckplan, sw-152-recon, batch-merge-prep5 (p/ has 2/3/4 only); sw-150-cpucore has only a local *verify* (v/), no hold. Legacy develop/nop-logs/rp2040 exempt.

## Recommended sequence
1. Merge batch-merge-prep5 (fast-forward: absorbs cpucore/cputest/deckplan/docs3/sw-152-recon/fix-age-ci-tz).
2. Merge fix/poison-harness-{A,B,C}, fix/goldens-ci-skip, fix/oracle-env-paths (disjoint, clean on master).
3. Merge sw-151-h5-enable (+h3plan doc); h5 branch then redundant.
4. Rebase fix/reloc-paths onto merged oracle-env-paths; port remaining gen_*.py hunks.
5. Push v/* (or NOTES-port the 3 proof commits' messages); prune prep2; decide legacy develop/nop-logs/rp2040 policy; delete merged holds per fleet rule.
