# FOLLOW-ON MERGE MEMO — everything queued between master 471a213 and the NEXT master push (#48 batch sw-150/151)

Baseline: `origin/master = 471a213` (merge hold/sw-151-extcorpus). All SHAs re-verified
against `git ls-remote origin` 2026-12-15. Merge-order note: rehearsal merge of
cpucore+deckplan is green at `fleet/deckreg-merge@18f6e9b` (2b37796 + 18f6e9b, no conflicts).

## 1. Branch inventory (pushed, unmerged vs 471a213 — queued for next master push)

| branch | SHA | ahead | contents | status / action |
|---|---|---|---|---|
| sw-150-cpucore | a3c4a64 | 4 | yashuttle-cpucore: check-entry seam, mask-bit/IU decks, hw2 shadow decks, full poison matrix rerun — anchor preflight **18/18** unique, control green (parent-verified 18/18) | MERGE — ⚠ **strip stanza at merge** (§2) |
| sw-150-cputest | e234389 | 1 | yashuttle-cputest deck replay spine, 8 stock-oracle decks byte-0-diff | MERGE (base of deckplan; already an ancestor of c8fef80) |
| sw-150-deckplan | c8fef80 | 2 | cputest: deck-registration seam plan + fixture replayability map | MERGE (pulls e234389 in) |
| sw-151-h5 | 61599e7 | 1 | halmat2-recon/H5-EVIDENCE.md dossier (row 15) | MERGE (doc-only) |
| sw-150-docs3 | b8a25dd | 1 | docs: post-merge batch state (row 13/15) | MERGE after the above (it documents them) |
| fix/age-ci-tz | 6f2f413 | 1 | yashuttle-age deterministic error-path golden under CI (workspace bin-name collision root cause) | MERGE |

## 2. cpucore `[workspace]` stanza — CONFIRMED PRESENT, strip at merge

`git show a3c4a64:yashuttle-cpucore/Cargo.toml`:

- **line 8**: `[workspace]`
- **lines 9–11**: comment block ("standalone until the parent adds … DELETE this stanza at merge time")
- (line 12 blank, separating it from `[dependencies]` at line 13)

**ACTION AT MERGE: delete lines 8–12** of `yashuttle-cpucore/Cargo.toml` and add
`"yashuttle-cpucore"` to root `Cargo.toml` `[workspace] members` in the same merge
commit. The stanza exists only so `cargo test` runs pre-merge (its own comment says so).
This is the known CACHED-VERIFY issue — not a blocker, just a merge-time edit.

## 3. PENDING (in flight, not pushed — do NOT expect them in this push)

| expected branch | local state | note |
|---|---|---|
| sw-151-h3plan | local `fleet/h3-brief` on branch sw-151-h3plan @ 471a213, 0 commits, not pushed | plan-only branch, nothing to merge yet |
| sw-151-h3a | local `fleet/ragc-sw151-h3a` @ 2415c06 (2 ahead: WIP checkpoint on top of sw-150-h1 c53fd08) | yashuttle-halmat-loader H3a **WIP** — checkpoint commit, not verified |
| sw-151-h4 | local `fleet/ragc-sw151-h4` on branch sw-151-h4 @ 471a213, 0 commits, not pushed | branch cut, work not started |
| sw-150-deckreg | not on origin; rehearsal merge exists at `fleet/deckreg-merge` @ 18f6e9b | real branch expected to be cut from the rehearsal once owner approves |
| fix/poison-harness-A / -B / -C | local branches @ 471a213, 0 commits (`fleet/poisonfix-A/B/C`) | hygiene tiers A/B/C; hygiene-A carries the universe-rs survivor exit-gate (§4) |

## 4. Decisions to record (verbatim, as ruled)

1. **exec-bodies seam home = cpucore** — cputest consumes `trace::run_fixture`.
2. **universe-rs harness gets survivor exit-gate in hygiene-A** (fix/poison-harness-A).
3. **H5 recommendation: hardcode the 2 derive_expected strings per
   halmat2-recon/H5-EVIDENCE.md** — `X=               2      Y=               1` (simple_do)
   and `Y=               6` (proc), with a comment citing the dossier (§3 caveat: pinned
   public REF_YAHALMAT build ABENDs S0C4, derive step not publicly reproducible).
4. **Row 14 close-as-dup still PENDING OWNER SIGN-OFF (do not apply)** — the
   ledger-sw150/NOTES.md recommendation stands unapplied; issue body untouched.
5. **Ledger: row 13 stays [x]; cpucore/cputest-deck get tallies appended to the row-13
   parenthetical at merge** — cpucore "anchor preflight 18/18 unique" + cputest
   "8 decks byte-0-diff" go into the row-13 parenthetical in the same merges.

## 5. Suggested merge order

1. sw-150-cpucore (strip Cargo.toml lines 8–12 + root members add)
2. sw-150-deckplan (includes e234389 cputest)
3. fix/age-ci-tz
4. sw-151-h5
5. sw-150-docs3 last (documents post-merge state)

Row-13 parenthetical appends (§4.5) land with merges 1–2. PENDING branches in §3
queue after their authors push.
