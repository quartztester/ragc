# PRUNE-PLAN — owner-approval package for branch deletion (#48 batch-end hygiene)

Recomputed 2026-12-15 against **current `origin/master` = `13d831c`** (fresh clone;
ZOO-TRIAGE.md audited the stale tip `e255b62` — since then `merge-queue-7` landed (`a03ee39`,
gate green 316 suites) and `batch-merge-queue8` landed (`13d831c`, gate green 321 suites:
yaasm + rope corpus `ade2888` + tablefix/gemini/halfc-manifest docs memos)).
Method: `git merge-base --is-ancestor origin/<branch> origin/master` per branch, all 93 origin
branches recomputed — not recalled. NOTE: ZOO §1 header says 64; its enumerated set is 58.

Counts: **58 safe-delete (is-ancestor PASS at recompute)** · 3 content-landed adds HELD by the
runtime guard (tip not ancestor) · **1 moved to hold** (newly divergent) · **3 excluded upstream
legacy** · 18 not-proposed holds · 9 newly contained (fell into safety; not in this package's list).

## A. Proposed deletions (61) — re-verify at apply time via `scripts/prune-branches.sh`

### A1. Re-verified contained in current master (57) — zero content loss
Every zoo §1 branch except `fix/poison-harness-C` (moved to hold, §B). No tip moved except C.

| branch | tip | verdict |
|---|---|---|
| `batch-merge-prep5` | `4e9d26e` | re-verified contained |
| `fix/age-ci-tz` | `6f2f413` | re-verified contained |
| `fix/asm101s-a2e-order` | `bc6d82d` | re-verified contained |
| `fix/deu-ci-red` | `99af63b` | re-verified contained |
| `fix/env-skip-goldens` | `65eeb08` | re-verified contained |
| `fix/goldens-ci-skip` | `1f798e8` | re-verified contained |
| `fix/iop-probe-name` | `9af5a25` | re-verified contained |
| `fix/poison-harness-A` | `24a6cbc` | re-verified contained |
| `fix/reloc-paths` | `abd1880` | re-verified contained |
| `merge-queue-6` | `948c5e9` | re-verified contained |
| `sw-149-bcenet` | `f08a42b` | re-verified contained |
| `sw-149-cpuea` | `afe52bb` | re-verified contained |
| `sw-149-decode` | `5b3d65a` | re-verified contained |
| `sw-149-fp` | `ed428fd` | re-verified contained |
| `sw-149-halucp` | `8808fba` | re-verified contained |
| `sw-149-iop` | `a548561` | re-verified contained |
| `sw-149-mdm` | `7b6ea28` | re-verified contained |
| `sw-149-recon` | `38a672a` | re-verified contained |
| `sw-149-timing` | `5855c81` | re-verified contained |
| `sw-149-vehdyn` | `4815428` | re-verified contained |
| `sw-150-adta` | `8011ab0` | re-verified contained |
| `sw-150-age` | `56ea26c` | re-verified contained |
| `sw-150-ap101` | `a965b15` | re-verified contained |
| `sw-150-bus` | `998ce2e` | re-verified contained |
| `sw-150-cpucore` | `a3c4a64` | re-verified contained |
| `sw-150-cputest` | `e234389` | re-verified contained |
| `sw-150-datetime` | `6120ccd` | re-verified contained |
| `sw-150-deckplan` | `c8fef80` | re-verified contained |
| `sw-150-deckreg` | `1214ce6` | re-verified contained |
| `sw-150-docs` | `a4170b0` | re-verified contained |
| `sw-150-docs2` | `5ddbcf6` | re-verified contained |
| `sw-150-docs3` | `b8a25dd` | re-verified contained |
| `sw-150-entryaero` | `28a5e92` | re-verified contained |
| `sw-150-env` | `5c00579` | re-verified contained |
| `sw-150-followon-memo` | `9c60d38` | re-verified contained |
| `sw-150-goldens` | `3fd1dca` | re-verified contained |
| `sw-150-h1` | `c53fd08` | re-verified contained |
| `sw-150-halmat2-recon` | `b30a39f` | re-verified contained |
| `sw-150-integration` | `baf3692` | re-verified contained |
| `sw-150-io2` | `717f787` | re-verified contained |
| `sw-150-ledger` | `ecfae38` | re-verified contained |
| `sw-150-ledger2` | `026639a` | re-verified contained |
| `sw-150-models-io` | `598ca50` | re-verified contained |
| `sw-150-models-mem` | `ef1ccae` | re-verified contained |
| `sw-150-passdata` | `29c79f8` | re-verified contained |
| `sw-150-pultorak2` | `e11c00c` | re-verified contained |
| `sw-150-sensors` | `f09212c` | re-verified contained |
| `sw-150-support` | `efbc21e` | re-verified contained |
| `sw-150-symtab` | `efcc575` | re-verified contained |
| `sw-150-sysconfigs` | `0779cc8` | re-verified contained |
| `sw-151-extcorpus` | `8ffb73c` | re-verified contained |
| `sw-151-h2` | `5af7108` | re-verified contained |
| `sw-151-h3plan` | `c89411b` | re-verified contained |
| `sw-151-h5` | `61599e7` | re-verified contained |
| `sw-151-h5-enable` | `0e261ca` | re-verified contained |
| `sw-151-halfixtures` | `6da49f7` | re-verified contained |
| `sw-152-recon` | `e308111` | re-verified contained |

### A2. Superseded merge vehicles — contents landed (verified)
| branch | tip | verification |
|---|---|---|
| `merge-queue-7` | `75d1dfc` | tip IS ancestor of master; landed whole as `a03ee39` "land merge-queue-7 (gate green: 316 suites)". **Passes runtime guard.** |

### A3. Content-landed but tip NOT ancestor — listed per task rule, runtime guard will HOLD (owner override call)
| branch | tip | verification | runtime guard |
|---|---|---|---|
| `batch-merge-prep7` | `322785c` | both members landed individually (`fix/env-races` `ef672cf`, `sw-151-h4` `dd8edc6` both ancestors of master); `git cherry origin/master`: 0 unlanded patches — unique payload = 2 merge commits only | HELD (not ancestor) |
| `sw-152-rope-pin` | `684c498` | task condition met: kept corpus `ade2888` IS ancestor of master (`c130d2a` queue8 step3). Unique diff vs master: NOTES.md +31 (verification memo; corpus data landed via ade2888) | HELD (not ancestor) |
| `sw-152-ropes-pin` | `50f8db6` | same condition (`ade2888` ancestor). Unique diff: duplicate-corpus layout, 60 files +291; 130 .bin blobs byte-identical to landed corpus (zoo md5-of-blob-IDs receipt) | HELD (not ancestor) |

## B. Moved to hold — do NOT delete (newly divergent since zoo audit)
| branch | tip | reason |
|---|---|---|
| `fix/poison-harness-C` | `1b22cc3` (was `a3f7e77`) | tip moved: adds "mdm poison harness: gate the 3 NOTES-proven survivors" (2 files +11/-3) — payload exists ONLY on branch, not in master. Old tip `a3f7e77` remains an ancestor (its landed portion is safe). |

## C. Not-proposed holds — payload lives only on branch (recomputed; excluded from delete list)
| branch | tip | reason |
|---|---|---|
| `fix/poison-harness-B` | `92ba020` | asm101s crafted-fixture poison set; tip moved since audit (`be68cc7`→`92ba020`); no master equivalent |
| `fix/oracle-env-paths` | `d782d1b` | `${ORACLE:?}` env-required hardening not on master |
| `fix/stock-path-defaults-D` | `0444406` | tier-D `${YAGPC2_ROOT:?}` hardening; master still has stale `$HOME/workspace/virtualagc` defaults |
| `sw-152-lvdcasm` | `751d6e4` | whole LVDC assembler port (86 files +82,266); lvdcasm-rs not on master |
| `sw-151-readdeck` | `57ad8af` | READ-stdin decks for h3b (in-flight, not on origin elsewhere) |
| `sw-151-readdeck2` | `35aa762` | new since zoo audit; not an ancestor; unjudged — hold |
| `sw-151-h3own` | `c2748fb` | H3-OWNERSHIP.md feeds in-flight h3b/h3c |
| `sw-151-h3prep` | `88ef2e4` | H3c execution kit (origin-side kit; h3c local-only) |
| `sw-152-halfc-scope` | `7323bca` | HALFC owner decision brief not on master |
| `sw-152-ledgerpass` | `36cfc3a` | new since zoo audit; not an ancestor; unjudged — hold |
| `sw-150-docs4` | `e04f45a` | RECON NOTES post-queue7 rows not on master |
| `sw-150-branchaudit` | `354ff63` | FOLLOWON-BRANCHES.md not on master; merge-or-drop owner call |
| `sw-153-recon` | `f745ea0` | new since zoo audit; not an ancestor; unjudged — hold |
| `verify/sw151-h3a` | `5eb43a9` | receipt commits unique to tip (not ancestor) |
| `batch-merge-prep2` | `0963fb1` | superseded (patches landed per zoo) but tip NOT ancestor — guard holds; same category as A3, add only on explicit owner override |
| `batch-merge-prep6` | `d6af172` | superseded (patches landed per zoo) but tip NOT ancestor — same as above |
| `fix/io2-env-lock` | `efbd51d` | superseded variant landed as `6211fc6` but tip NOT ancestor — same as above |
| `fix/models-io-ci` | `2aa747c` | superseded variant landed as `99af63b` but tip NOT ancestor — same as above |

## D. Excluded — upstream legacy, out of #48 scope, never touched by this package
`develop` `d65b517`, `rp2040` `7d8ad2a`, `nop-logs` `ec420ca`.

## E. Newly contained since zoo audit — dropped into safety (verified ancestors of `13d831c`; NOT in this package's list — owner may add)
`batch-merge-queue8` `ad54a82` (retired vehicle, landed whole), `fix/env-races` `ef672cf`,
`sw-151-h3a` `1663e6f`, `sw-151-h4` `dd8edc6`, `sw-152-ropes` `ade2888`, `sw-152-yaasm` `17d9ad9`,
`sw-152-gemini-audit` `e6128b5`, `sw-152-tablefix` `55e1a73`, `sw-152-halfc-manifest` `82af396`.

## How to run
`scripts/prune-branches.sh` — **dry-run by default**; deletions happen only with explicit
`--apply`. At run time each ref is re-checked with `merge-base --is-ancestor` against a freshly
fetched `origin/master`; anything failing (including all A3 rows) is HELD and reported, never
deleted. Tags and D-list refs are not in the script's list and are never touched.
