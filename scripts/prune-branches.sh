#!/usr/bin/env bash
# Gated branch prune (#48 batch-end hygiene) — receipts: yashuttle-RECON/PRUNE-PLAN.md.
# DRY-RUN by default; deletions require --apply. Never trusts this list: every ref is
# re-checked with merge-base --is-ancestor against freshly fetched origin/master at run time.
set -euo pipefail
[ $# -le 1 ] && { [ "${1:-}" = "--apply" ] || [ $# -eq 0 ]; } || { echo "usage: $0 [--apply]" >&2; exit 2; }
APPLY=0; [ "${1:-}" = "--apply" ] && APPLY=1
cd "$(git rev-parse --show-toplevel)"
git fetch -q --prune origin
BRANCHES=(
  "batch-merge-prep5"
  "fix/age-ci-tz"
  "fix/asm101s-a2e-order"
  "fix/deu-ci-red"
  "fix/env-skip-goldens"
  "fix/goldens-ci-skip"
  "fix/iop-probe-name"
  "fix/poison-harness-A"
  "fix/reloc-paths"
  "merge-queue-6"
  "sw-149-bcenet"
  "sw-149-cpuea"
  "sw-149-decode"
  "sw-149-fp"
  "sw-149-halucp"
  "sw-149-iop"
  "sw-149-mdm"
  "sw-149-recon"
  "sw-149-timing"
  "sw-149-vehdyn"
  "sw-150-adta"
  "sw-150-age"
  "sw-150-ap101"
  "sw-150-bus"
  "sw-150-cpucore"
  "sw-150-cputest"
  "sw-150-datetime"
  "sw-150-deckplan"
  "sw-150-deckreg"
  "sw-150-docs"
  "sw-150-docs2"
  "sw-150-docs3"
  "sw-150-entryaero"
  "sw-150-env"
  "sw-150-followon-memo"
  "sw-150-goldens"
  "sw-150-h1"
  "sw-150-halmat2-recon"
  "sw-150-integration"
  "sw-150-io2"
  "sw-150-ledger"
  "sw-150-ledger2"
  "sw-150-models-io"
  "sw-150-models-mem"
  "sw-150-passdata"
  "sw-150-pultorak2"
  "sw-150-sensors"
  "sw-150-support"
  "sw-150-symtab"
  "sw-150-sysconfigs"
  "sw-151-extcorpus"
  "sw-151-h2"
  "sw-151-h3plan"
  "sw-151-h5"
  "sw-151-h5-enable"
  "sw-151-halfixtures"
  "sw-152-recon"
  "merge-queue-7"
  "batch-merge-prep7"
  "sw-152-ropes-pin"
  "sw-152-rope-pin"
)
ok=0 held=0 gone=0
for b in "${BRANCHES[@]}"; do
  if ! git rev-parse -q --verify "refs/remotes/origin/$b" >/dev/null; then
    echo "GONE   origin/$b (already deleted)"; gone=$((gone+1)); continue
  fi
  if git merge-base --is-ancestor "origin/$b" origin/master; then
    if [ "$APPLY" = 1 ]; then git push origin --delete "$b"; echo "DELETED $b"; else echo "DELETE origin/$b (dry-run)"; fi
    ok=$((ok+1))
  else
    echo "HELD   origin/$b — not an ancestor of origin/master at run time (refused)"; held=$((held+1))
  fi
done
echo "summary: deletable=$ok held=$held gone=$gone apply=$APPLY"
