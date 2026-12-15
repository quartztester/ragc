# PRUNE-PLAN — ragc remote branches, PASS 1 (dry-run, NO deletions)

Repo: https://github.com/quartztester/ragc · 126 remote heads · date 2026-12-15
Anchors: origin/master `13d831c` · origin/batch-merge-queue9 `b6eab01`
Method: `git ls-remote --heads` + `git merge-base --is-ancestor <sha> <anchor>` in a fresh bare clone.

## Classes
- **MERGED** — sha is ancestor of master. Safe to delete now.
- **queued9-merged** — sha ancestor of queue9 only. Safe to delete only AFTER queue9 merges to master.
- **HELD** — `verify/*`/`hold/*` parent verdict receipts. NEVER prune.
- **LIVE** — in-flight: sw-153-lvdcasm3b, sw-151-h3c, fix/pultorak-triage, fix/poison-logs-w1c. Do not prune.
- **SUPERSEDED** — (c) is a subset of (a) by construction (ancestor-of-ancestor is an ancestor), so no branch classifies here separately: **0**.
- **SURPRISE** — no ancestry in master or queue9, not held/live → kept, needs parent ruling.

## Summary counts
- HELD: 3
- LIVE: 1
- MERGED: 67
- PROTECTED: 1
- QUEUE-TIP: 1
- SURPRISE: 21
- queued9-merged: 32

Delete batch (MERGED + queued9-merged) = **99** branches.

## Branch table
| branch | sha | class | evidence |
|---|---|---|---|
| verify/mdm-log | `6e442d9` | HELD | verdict receipt — never prune [same sha as fix/mdm-log] |
| verify/sw-153-lvdcasm3a | `1b082a7` | HELD | verdict receipt — never prune |
| verify/sw151-h3a | `5eb43a9` | HELD | verdict receipt — never prune |
| fix/poison-logs-w1c | `2f6b34a` | LIVE | in-flight — do not prune |
| batch-merge-prep5 | `4e9d26e` | MERGED | ancestor of master 13d831c |
| batch-merge-queue8 | `ad54a82` | MERGED | ancestor of master 13d831c |
| fix/age-ci-tz | `6f2f413` | MERGED | ancestor of master 13d831c |
| fix/asm101s-a2e-order | `bc6d82d` | MERGED | ancestor of master 13d831c |
| fix/deu-ci-red | `99af63b` | MERGED | ancestor of master 13d831c |
| fix/env-races | `ef672cf` | MERGED | ancestor of master 13d831c |
| fix/env-skip-goldens | `65eeb08` | MERGED | ancestor of master 13d831c |
| fix/goldens-ci-skip | `1f798e8` | MERGED | ancestor of master 13d831c |
| fix/iop-probe-name | `9af5a25` | MERGED | ancestor of master 13d831c |
| fix/poison-harness-A | `24a6cbc` | MERGED | ancestor of master 13d831c |
| fix/reloc-paths | `abd1880` | MERGED | ancestor of master 13d831c |
| merge-queue-6 | `948c5e9` | MERGED | ancestor of master 13d831c |
| merge-queue-7 | `75d1dfc` | MERGED | ancestor of master 13d831c |
| sw-149-bcenet | `f08a42b` | MERGED | ancestor of master 13d831c |
| sw-149-cpuea | `afe52bb` | MERGED | ancestor of master 13d831c |
| sw-149-decode | `5b3d65a` | MERGED | ancestor of master 13d831c |
| sw-149-fp | `ed428fd` | MERGED | ancestor of master 13d831c |
| sw-149-halucp | `8808fba` | MERGED | ancestor of master 13d831c |
| sw-149-iop | `a548561` | MERGED | ancestor of master 13d831c |
| sw-149-mdm | `7b6ea28` | MERGED | ancestor of master 13d831c |
| sw-149-recon | `38a672a` | MERGED | ancestor of master 13d831c |
| sw-149-timing | `5855c81` | MERGED | ancestor of master 13d831c |
| sw-149-vehdyn | `4815428` | MERGED | ancestor of master 13d831c |
| sw-150-adta | `8011ab0` | MERGED | ancestor of master 13d831c |
| sw-150-age | `56ea26c` | MERGED | ancestor of master 13d831c |
| sw-150-ap101 | `a965b15` | MERGED | ancestor of master 13d831c |
| sw-150-bus | `998ce2e` | MERGED | ancestor of master 13d831c |
| sw-150-cpucore | `a3c4a64` | MERGED | ancestor of master 13d831c |
| sw-150-cputest | `e234389` | MERGED | ancestor of master 13d831c |
| sw-150-datetime | `6120ccd` | MERGED | ancestor of master 13d831c |
| sw-150-deckplan | `c8fef80` | MERGED | ancestor of master 13d831c |
| sw-150-deckreg | `1214ce6` | MERGED | ancestor of master 13d831c |
| sw-150-docs | `a4170b0` | MERGED | ancestor of master 13d831c |
| sw-150-docs2 | `5ddbcf6` | MERGED | ancestor of master 13d831c |
| sw-150-docs3 | `b8a25dd` | MERGED | ancestor of master 13d831c |
| sw-150-entryaero | `28a5e92` | MERGED | ancestor of master 13d831c |
| sw-150-env | `5c00579` | MERGED | ancestor of master 13d831c |
| sw-150-followon-memo | `9c60d38` | MERGED | ancestor of master 13d831c |
| sw-150-goldens | `3fd1dca` | MERGED | ancestor of master 13d831c |
| sw-150-h1 | `c53fd08` | MERGED | ancestor of master 13d831c |
| sw-150-halmat2-recon | `b30a39f` | MERGED | ancestor of master 13d831c |
| sw-150-integration | `baf3692` | MERGED | ancestor of master 13d831c |
| sw-150-io2 | `717f787` | MERGED | ancestor of master 13d831c |
| sw-150-ledger | `ecfae38` | MERGED | ancestor of master 13d831c |
| sw-150-ledger2 | `026639a` | MERGED | ancestor of master 13d831c |
| sw-150-models-io | `598ca50` | MERGED | ancestor of master 13d831c |
| sw-150-models-mem | `ef1ccae` | MERGED | ancestor of master 13d831c |
| sw-150-passdata | `29c79f8` | MERGED | ancestor of master 13d831c |
| sw-150-pultorak2 | `e11c00c` | MERGED | ancestor of master 13d831c |
| sw-150-sensors | `f09212c` | MERGED | ancestor of master 13d831c |
| sw-150-support | `efbc21e` | MERGED | ancestor of master 13d831c |
| sw-150-symtab | `efcc575` | MERGED | ancestor of master 13d831c |
| sw-150-sysconfigs | `0779cc8` | MERGED | ancestor of master 13d831c |
| sw-151-extcorpus | `8ffb73c` | MERGED | ancestor of master 13d831c |
| sw-151-h2 | `5af7108` | MERGED | ancestor of master 13d831c |
| sw-151-h3a | `1663e6f` | MERGED | ancestor of master 13d831c |
| sw-151-h3plan | `c89411b` | MERGED | ancestor of master 13d831c |
| sw-151-h4 | `dd8edc6` | MERGED | ancestor of master 13d831c |
| sw-151-h5 | `61599e7` | MERGED | ancestor of master 13d831c |
| sw-151-h5-enable | `0e261ca` | MERGED | ancestor of master 13d831c |
| sw-151-halfixtures | `6da49f7` | MERGED | ancestor of master 13d831c |
| sw-152-gemini-audit | `e6128b5` | MERGED | ancestor of master 13d831c |
| sw-152-halfc-manifest | `82af396` | MERGED | ancestor of master 13d831c |
| sw-152-recon | `e308111` | MERGED | ancestor of master 13d831c |
| sw-152-ropes | `ade2888` | MERGED | ancestor of master 13d831c |
| sw-152-tablefix | `55e1a73` | MERGED | ancestor of master 13d831c |
| sw-152-yaasm | `17d9ad9` | MERGED | ancestor of master 13d831c |
| master | `13d831c` | PROTECTED | default branch |
| batch-merge-queue9 | `b6eab01` | QUEUE-TIP | QUEUE-TIP — active merge queue pending master merge; excluded from delete batch. |
| batch-merge-prep2 | `0963fb1` | SURPRISE | no ancestry in master or queue9 |
| batch-merge-prep6 | `d6af172` | SURPRISE | no ancestry in master or queue9 |
| batch-merge-prep7 | `322785c` | SURPRISE | no ancestry in master or queue9 |
| develop | `d65b517` | SURPRISE | SURPRISE — long-lived integration branch, no master/queue9 ancestry. Keep. |
| fix/harness-decode | `5dbd254` | SURPRISE | no ancestry in master or queue9 |
| fix/io2-env-lock | `efbd51d` | SURPRISE | no ancestry in master or queue9 |
| fix/mdm-log | `6e442d9` | SURPRISE | SURPRISE — sha identical to HELD verify/mdm-log; held-adjacent, keep. [same sha as verify/mdm-log] |
| fix/models-io-ci | `2aa747c` | SURPRISE | no ancestry in master or queue9 |
| nop-logs | `ec420ca` | SURPRISE | SURPRISE — no ancestry in master or queue9. Keep pending parent ruling. |
| rp2040 | `7d8ad2a` | SURPRISE | SURPRISE — no ancestry in master or queue9. Keep pending parent ruling. |
| sw-150-branchaudit | `354ff63` | SURPRISE | no ancestry in master or queue9 |
| sw-151-h3b | `1e3cf25` | SURPRISE | SURPRISE — not an ancestor of local sw-151-h3c tip (== sw-151-h3a tip). Keep pending h3c outcome. |
| sw-151-h3own | `c2748fb` | SURPRISE | no ancestry in master or queue9 |
| sw-151-h3prep | `88ef2e4` | SURPRISE | no ancestry in master or queue9 |
| sw-152-bcenet-poison | `4fbdd14` | SURPRISE | no ancestry in master or queue9 |
| sw-152-prune-pkg | `44600c4` | SURPRISE | no ancestry in master or queue9 |
| sw-152-rope-pin | `684c498` | SURPRISE | no ancestry in master or queue9 |
| sw-152-ropes-pin | `50f8db6` | SURPRISE | no ancestry in master or queue9 |
| sw-153-lintscope | `d016a3c` | SURPRISE | no ancestry in master or queue9 |
| sw-153-lvdcasm3a | `8c14fca` | SURPRISE | SURPRISE — has HELD verify receipt verify/sw-153-lvdcasm3a; tip ⊂ unpushed live sw-153-lvdcasm3b (2f84050). Keep pending verdict. |
| sw-153-recon | `f745ea0` | SURPRISE | no ancestry in master or queue9 |
| fix/entryaero-equiv-wire | `0ca156c` | queued9-merged | ancestor of queue9 b6eab01 [same sha as sw-153-entryaero-allow] |
| fix/harness-p0 | `3972d0b` | queued9-merged | ancestor of queue9 b6eab01 |
| fix/oracle-env-paths | `d782d1b` | queued9-merged | ancestor of queue9 b6eab01 |
| fix/poison-harness-B | `92ba020` | queued9-merged | ancestor of queue9 b6eab01 |
| fix/poison-harness-C | `1b22cc3` | queued9-merged | ancestor of queue9 b6eab01 |
| fix/poison-harness-D | `aa1dd27` | queued9-merged | ancestor of queue9 b6eab01 |
| fix/poison-logs-w1a | `79f141b` | queued9-merged | ancestor of queue9 b6eab01 |
| fix/poison-logs-w1b | `1b5daca` | queued9-merged | ancestor of queue9 b6eab01 |
| fix/pultorak-poison | `3960445` | queued9-merged | ancestor of queue9 b6eab01 |
| fix/stock-path-defaults-D | `0444406` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-150-docs4 | `e04f45a` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-151-readdeck | `57ad8af` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-151-readdeck2 | `35aa762` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-152-halfc-scope | `7323bca` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-152-ledgerpass | `36cfc3a` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-152-ledgerpass2 | `49427c9` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-152-lvdcasm | `751d6e4` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-152-lvdcasm2 | `136c019` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-153-ci-decks | `130c05e` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-153-ci-decks2 | `5ee1148` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-153-cli-deck | `a7180a3` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-153-deck2 | `0c583ea` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-153-entryaero-allow | `0ca156c` | queued9-merged | ancestor of queue9 b6eab01 [same sha as fix/entryaero-equiv-wire] |
| sw-153-h3rest | `44943eb` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-153-h5ext | `932612d` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-153-h5guard | `01354b1` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-153-ledgerfinal | `e9ecf62` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-153-lm131 | `e1a07cb` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-153-readme | `c49a796` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-153-tapebuild | `9f497c4` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-153-tostr | `236f370` | queued9-merged | ancestor of queue9 b6eab01 |
| sw-153-wave3-scope | `54859c6` | queued9-merged | ancestor of queue9 b6eab01 |

## Notes / surprises
- `sw-153-lvdcasm3b`, `sw-151-h3c`, `fix/pultorak-triage` are **not on the remote** (live work, unpushed; `fix/pultorak-triage` found in no local clone either).
- `sw-153-lvdcasm3a` (8c14fca) ⊂ unpushed live sw-153-lvdcasm3b (2f84050) and has HELD verify receipt → keep.
- `sw-151-h3c` local tip == remote `sw-151-h3a` tip (1663e6f); h3c has not advanced yet.
- Duplicate-sha pairs exist (see table evidence); both members land in the same class, delete batch unaffected.
- `batch-merge-queue9` excluded from delete batch (it is the ancestry anchor itself and the active queue).
- 21 SURPRISE branches retained: see table.

## Delete batch (PASS 2 — execute ONLY after queue9 merges to master; dry-run: this is text only)
```
git push origin --delete batch-merge-prep5 batch-merge-queue8 fix/age-ci-tz fix/asm101s-a2e-order fix/deu-ci-red fix/entryaero-equiv-wire fix/env-races fix/env-skip-goldens fix/goldens-ci-skip fix/harness-p0 fix/iop-probe-name fix/oracle-env-paths fix/poison-harness-A fix/poison-harness-B fix/poison-harness-C fix/poison-harness-D fix/poison-logs-w1a fix/poison-logs-w1b fix/pultorak-poison fix/reloc-paths fix/stock-path-defaults-D merge-queue-6 merge-queue-7 sw-149-bcenet sw-149-cpuea sw-149-decode sw-149-fp sw-149-halucp sw-149-iop sw-149-mdm sw-149-recon sw-149-timing sw-149-vehdyn sw-150-adta sw-150-age sw-150-ap101 sw-150-bus sw-150-cpucore sw-150-cputest sw-150-datetime sw-150-deckplan sw-150-deckreg sw-150-docs sw-150-docs2 sw-150-docs3 sw-150-docs4 sw-150-entryaero sw-150-env sw-150-followon-memo sw-150-goldens sw-150-h1 sw-150-halmat2-recon sw-150-integration sw-150-io2 sw-150-ledger sw-150-ledger2 sw-150-models-io sw-150-models-mem sw-150-passdata sw-150-pultorak2 sw-150-sensors sw-150-support sw-150-symtab sw-150-sysconfigs sw-151-extcorpus sw-151-h2 sw-151-h3a sw-151-h3plan sw-151-h4 sw-151-h5 sw-151-h5-enable sw-151-halfixtures sw-151-readdeck sw-151-readdeck2 sw-152-gemini-audit sw-152-halfc-manifest sw-152-halfc-scope sw-152-ledgerpass sw-152-ledgerpass2 sw-152-lvdcasm sw-152-lvdcasm2 sw-152-recon sw-152-ropes sw-152-tablefix sw-152-yaasm sw-153-ci-decks sw-153-ci-decks2 sw-153-cli-deck sw-153-deck2 sw-153-entryaero-allow sw-153-h3rest sw-153-h5ext sw-153-h5guard sw-153-ledgerfinal sw-153-lm131 sw-153-readme sw-153-tapebuild sw-153-tostr sw-153-wave3-scope
```
Excluded from the batch: all `verify/*`/`hold/*`, the 4 LIVE branches, `master`, `batch-merge-queue9`.
