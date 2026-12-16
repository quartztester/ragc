# ragc fleet roster triage — 2026-12-16

Method: `git ls-remote --heads` (79 branches) vs live tips: master/q13=6e35c6f, q14=0b41959 (27 ahead of master), q12=e59f9b1 — all verified. Containment via `git merge-base --is-ancestor <sha> origin/master`; ahead/diff vs newest queue tip the branch descends from (q14→master→q12→q11→q10→q9, else master merge-base). sw-167/sw-168 not yet in ls-remote (in flight, off q14/6e35c6f) — nothing to prune there.

| branch | sha | ahead | unique-files | category | recommendation | notes |
|---|---|---|---|---|---|---|
| master | 6e35c6f | 0 | 0 | already-contained | keep-hold | protected trunk |
| batch-merge-prep2 | 0963fb1 | 2 | 47 | code-change-needs-review | q-later | code diff, needs review |
| batch-merge-prep6 | d6af172 | 17 | 1376 | code-change-needs-review | q-later | code diff, needs review |
| batch-merge-prep7 | 322785c | 2 | 133 | code-change-needs-review | q-later | code diff, needs review |
| batch-merge-queue10 | 0b5548e | 0 | 0 | already-contained | prune | work contained in master |
| batch-merge-queue11 | b5a9641 | 0 | 0 | already-contained | prune | work contained in master |
| batch-merge-queue12 | e59f9b1 | 0 | 0 | already-contained | keep-hold | referenced in brief; content already in master |
| batch-merge-queue13 | 6e35c6f | 0 | 0 | already-contained | keep-hold | landed queue marker (same sha as master) |
| batch-merge-queue14 | 0b41959 | 27 | 43 | code-change-needs-review | keep-hold | ACTIVE fix lane (27 ahead of master) — do not merge/prune per brief |
| batch-merge-queue9 | f7fbce8 | 0 | 0 | already-contained | prune | work contained in master |
| develop | d65b517 | 7 | 39 | code-change-needs-review | keep-hold | long-lived non-fleet branch |
| docs/ledger-memo | 318b2eb | 1 | 1 | docs-logs-only-safe | fold-now | docs-only diff |
| docs/lint-inventory | a0946a5 | 0 | 0 | already-contained | prune | work contained in master |
| docs/mdm-tag-close | 81dc24e | 0 | 0 | already-contained | prune | work contained in master |
| docs/prune-plan | b035b35 | 1 | 1 | docs-logs-only-safe | fold-now | docs-only diff |
| docs/readme-q12 | 0c6ab20 | 0 | 0 | already-contained | prune | work contained in master |
| docs/readme-refresh | 6a63755 | 0 | 0 | already-contained | prune | work contained in master |
| fix/harness-decode | 5b88bd8 | 0 | 0 | already-contained | prune | work contained in master |
| fix/harness-p0 | 3972d0b | 0 | 0 | already-contained | prune | work contained in master |
| fix/io2-env-lock | efbd51d | 1 | 1 | code-change-needs-review | q-later | code diff, needs review |
| fix/lint-correctness | 997e393 | 0 | 0 | already-contained | prune | work contained in master |
| fix/mdm-log | 6e442d9 | 0 | 0 | already-contained | prune | work contained in master |
| fix/models-io-ci | 2aa747c | 1 | 2 | code-change-needs-review | q-later | code diff, needs review |
| fix/poison-enet | 852147b | 0 | 0 | already-contained | prune | work contained in master |
| fix/poison-harness-D | aa1dd27 | 0 | 0 | already-contained | prune | work contained in master |
| fix/poison-harness-sh2py | e63bf47 | 1 | 3 | code-change-needs-review | keep-hold | adds sw155 poison log not on master (evidence); incl. code changes |
| fix/poison-logs-decode21 | 8b166bc | 1 | 1 | docs-logs-only-safe | keep-hold | adds sw155 poison log not on master (evidence-only diff); logs-only diff but un-committed-elsewhere evidence log |
| fix/poison-pultorak | 5c01a84 | 0 | 0 | already-contained | prune | work contained in master |
| fix/pultorak-triage | fbedf9b | 1 | 1 | docs-logs-only-safe | fold-now | docs-only diff |
| fix/tapebuild-evidence | 11e4b9b | 0 | 0 | already-contained | prune | work contained in master |
| q11-lint-inventory | 39acf6d | 0 | 0 | already-contained | prune | work contained in master |
| q12-geminicatchup | 453fd4b | 0 | 0 | already-contained | prune | work contained in master |
| q12-hygiene | 941c059 | 0 | 0 | already-contained | prune | work contained in master |
| q12-prep | 3ea9e18 | 0 | 0 | already-contained | prune | work contained in master |
| rp2040 | 7d8ad2a | 12 | 37 | code-change-needs-review | keep-hold | non-fleet/upstream name |
| sw-150-branchaudit | 354ff63 | 1 | 1 | docs-logs-only-safe | fold-now | docs-only diff |
| sw-151-h3b | 1e3cf25 | 0 | 0 | already-contained | prune | work contained in master |
| sw-151-h3c | 91f802d | 0 | 0 | already-contained | prune | work contained in master |
| sw-151-h3own | c2748fb | 1 | 1 | docs-logs-only-safe | fold-now | docs-only diff |
| sw-151-h3plan | c89411b | 0 | 0 | already-contained | prune | work contained in master |
| sw-151-h3prep | 88ef2e4 | 1 | 152 | code-change-needs-review | q-later | code diff, needs review |
| sw-152-bcenet-poison | 4fbdd14 | 3 | 9 | code-change-needs-review | keep-hold | adds sw152 poison log not on master (evidence); incl. code changes |
| sw-152-gemini-audit | e6128b5 | 0 | 0 | already-contained | prune | work contained in master |
| sw-152-prune-pkg | 44600c4 | 1 | 2 | code-change-needs-review | q-later | code diff, needs review |
| sw-152-rope-pin | 684c498 | 1 | 1 | docs-logs-only-safe | fold-now | docs-only diff; near-name-twin of sw-152-ropes-pin but different sha/content |
| sw-152-ropes-pin | 50f8db6 | 1 | 60 | code-change-needs-review | q-later | code diff, needs review; near-name-twin of sw-152-rope-pin but different sha/content |
| sw-153-deck2 | 0c583ea | 0 | 0 | already-contained | prune | work contained in master |
| sw-153-entryaero-allow | 0ca156c | 0 | 0 | already-contained | prune | work contained in master |
| sw-153-ledgerfinal | e9ecf62 | 0 | 0 | already-contained | prune | work contained in master |
| sw-153-lvdcasm3a | 8c14fca | 0 | 0 | already-contained | prune | work contained in master |
| sw-153-lvdcasm3b | 6bd45fa | 0 | 0 | already-contained | prune | work contained in master |
| sw-153-recon | f745ea0 | 1 | 1 | docs-logs-only-safe | fold-now | docs-only diff |
| sw-153-tostr | 236f370 | 0 | 0 | already-contained | prune | work contained in master |
| sw-153-wave3-scope | 54859c6 | 0 | 0 | already-contained | prune | work contained in master |
| sw-154-h3int | 870cbd7 | 0 | 0 | already-contained | prune | work contained in master |
| sw-155-h3cdeferred | ca7584c | 0 | 0 | already-contained | prune | work contained in master |
| sw-155-h3lite | d0db909 | 2 | 58 | code-change-needs-review | keep-hold | adds sw155 poison log not on master (evidence); incl. code changes |
| sw-155-h3lite-v2 | 259e1a6 | 0 | 0 | already-contained | prune | work contained in master |
| sw-155-h3liteadj | d289559 | 0 | 0 | already-contained | prune | work contained in master |
| sw-155-ops1 | 9ad00f0 | 0 | 0 | already-contained | prune | work contained in master |
| sw-155-ops1-q12 | e9d8cf9 | 0 | 0 | already-contained | prune | work contained in master |
| sw-155-ops2 | 1c952ea | 0 | 0 | already-contained | prune | work contained in master |
| sw-155-ops2-q12 | e22c2f2 | 0 | 0 | already-contained | prune | work contained in master |
| sw-155-tablememo | 5f963d7 | 1 | 1 | docs-logs-only-safe | fold-now | docs-only diff |
| sw-156-h3cdefer | eed736c | 0 | 0 | already-contained | prune | work contained in master |
| sw-157-negwrap | 6248db4 | 0 | 0 | already-contained | prune | work contained in master |
| sw-158-negclamp | 92f38af | 0 | 0 | already-contained | prune | work contained in master |
| sw-159-h3casync | 2dbfe2d | 0 | 0 | already-contained | prune | work contained in master |
| sw-160-h3cdefer2 | 8564c0a | 1 | 2 | code-change-needs-review | q-later | code diff, needs review |
| sw-161-halmlast | 28ccebf | 0 | 0 | already-contained | prune | work contained in master |
| sw-162-h3bdefer-probe | 631e350 | 1 | 3 | code-change-needs-review | keep-hold | staged post-q14 fold — hold for q14 closeout |
| sw-163-midpathextn | 714a419 | 2 | 29 | code-change-needs-review | keep-hold | staged post-q14 fold — hold for q14 closeout |
| sw-164-bfnc-selectors | d0722e2 | 6 | 8 | code-change-needs-review | keep-hold | staged post-q14 fold — hold for q14 closeout |
| sw-165-container-ops | bb5625e | 11 | 7 | code-change-needs-review | keep-hold | staged post-q14 fold + new poison-run log not on master; incl. code changes |
| sw-166-h3litedsub | 157eb3f | 5 | 7 | code-change-needs-review | keep-hold | staged post-q14 fold + new poison-run logs not on master; incl. code changes |
| sw-170-obcfix | 9ccce2f | 1 | 2 | docs-logs-only-safe | keep-hold | adds l4-obc-evidence.log not on master; sw-170 lane status unconfirmed; logs-only diff but un-committed-elsewhere evidence log |
| verify/mdm-log | 6e442d9 | 0 | 0 | already-contained | prune | work contained in master; duplicate of fix/mdm-log (identical sha) |
| verify/sw-153-lvdcasm3a | 8c14fca | 0 | 0 | already-contained | prune | work contained in master; duplicate of sw-153-lvdcasm3a (identical sha) |
| verify/sw151-h3a | 5eb43a9 | 2 | 1334 | code-change-needs-review | q-later | code diff, needs review |

## Counts (79 branches)

Recommendation: fold-now=8, keep-hold=16, prune=45, q-later=10
Category: already-contained=48, code-change-needs-review=21, docs-logs-only-safe=10

## fold-now:
- docs/ledger-memo
- docs/prune-plan
- fix/pultorak-triage
- sw-150-branchaudit
- sw-151-h3own
- sw-152-rope-pin
- sw-153-recon
- sw-155-tablememo
## prune (already contained in master; 45 branches — duplicates safe to delete):
- batch-merge-queue10
- batch-merge-queue11
- batch-merge-queue9
- docs/lint-inventory
- docs/mdm-tag-close
- docs/readme-q12
- docs/readme-refresh
- fix/harness-decode
- fix/harness-p0
- fix/lint-correctness
- fix/mdm-log
- fix/poison-enet
- fix/poison-harness-D
- fix/poison-pultorak
- fix/tapebuild-evidence
- q11-lint-inventory
- q12-geminicatchup
- q12-hygiene
- q12-prep
- sw-151-h3b
- sw-151-h3c
- sw-151-h3plan
- sw-152-gemini-audit
- sw-153-deck2
- sw-153-entryaero-allow
- sw-153-ledgerfinal
- sw-153-lvdcasm3a
- sw-153-lvdcasm3b
- sw-153-tostr
- sw-153-wave3-scope
- sw-154-h3int
- sw-155-h3cdeferred
- sw-155-h3lite-v2
- sw-155-h3liteadj
- sw-155-ops1
- sw-155-ops1-q12
- sw-155-ops2
- sw-155-ops2-q12
- sw-156-h3cdefer
- sw-157-negwrap
- sw-158-negclamp
- sw-159-h3casync
- sw-161-halmlast
- verify/mdm-log
- verify/sw-153-lvdcasm3a
## keep-hold: batch-merge-queue12, batch-merge-queue13, batch-merge-queue14, develop, fix/poison-harness-sh2py, fix/poison-logs-decode21, master, rp2040, sw-152-bcenet-poison, sw-155-h3lite, sw-162-h3bdefer-probe, sw-163-midpathextn, sw-164-bfnc-selectors, sw-165-container-ops, sw-166-h3litedsub, sw-170-obcfix

Not found in ls-remote (expected, in flight): sw-167-*, sw-168-*.
