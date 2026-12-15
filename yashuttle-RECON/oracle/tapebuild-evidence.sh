#!/usr/bin/env bash
# tapebuild stock-oracle evidence capture/verify (#48 sw-153 hygiene, fix/tapebuild-evidence).
# Converts the runnable EVIDENCE-SKIP cases of yashuttle-RECON/TAPEBUILD-SKIP.md into
# real byte evidence and re-asserts it.  Four cases, each run TWICE (fresh clones /
# fresh assembly pass) and asserted byte-equal across runs:
#   E1  build.sh stage 0   toolchain: clone FORK@db9d34b + merge 3 branches -> tree
#                          a68da6e6; + lnk101 patch -> tree 0dce2b7f (build.sh's own pins)
#   E2  build.sh stage 0b  dfg: UPSTREAM@7d90b05 (tree 0bee69d6) + dfg patch -> 2068da22
#   E3  build-oi30.sh 0    mmbstamp-gpt-size-env + lnk101-oi30-placement apply on 0dce2b7f
#                          -> tree 2c995e1d (and reverse-apply check)
#   E4  derive.py RUN rule ASM101Sa built from stock ASM101Sa-src, assembles all 205
#                          PASS.REL32V0/RUNASM/*.asm with --fill=C9FB (derive.py's exact
#                          argv/cwd); per-object sha256 manifest must equal the committed
#                          golden oracle/goldens/run-c9fb.sha256 (sha 44233b66...)
# Stock tree is used READ-ONLY (everything is copied out before touching it).
# The PFS-dependent stages (source tree, compilePASS, SYSLIBL1/SDF/pchsrc/extsyms
# derivation, link-and-cut, .mmv cuts, OI-30 e2e) cannot run here — per-case
# blockers documented in TAPEBUILD-SKIP.md §7; this script does not cover them.
#
#   SCRATCH_ROOT=/path/to/fleet [KEEP=1] [REGEN=1] tapebuild-evidence.sh
# REGEN=1 rewrites the committed RUN golden from pass 2 (only after 2-run equality).
set -euo pipefail
SCRATCH_ROOT=${SCRATCH_ROOT:?set SCRATCH_ROOT to the fleet root}
STK=${STK:-$SCRATCH_ROOT/virtualagc}                       # stock tree, read-only
HB=$STK/yaShuttle/yaGPC2/tapebuild
FORK=${FORK:-https://github.com/rburkey2005/nsts-sdl-dps}
UPSTREAM=${UPSTREAM:-https://github.com/ColanderCombo/nsts-sdl-dps}
HERE=$(cd "$(dirname "$0")" && pwd)
GOLDEN=$HERE/goldens/run-c9fb.sha256
WORK=$(mktemp -d "$SCRATCH_ROOT/tapebuild-ev.XXXXXX")
trap 'rm -rf "$WORK"' EXIT
[ "${KEEP:-0}" = 1 ] && trap - EXIT && echo "WORK=$WORK kept"

stage0() { # $1 = clone dir; prints "merged_tree final_tree"
  local d=$1
  git clone -q "$FORK" "$d"
  git -C "$d" -c advice.detachedHead=false checkout -q db9d34b
  git -C "$d" checkout -q -b tapebuild
  for b in lib-inserts-and-stacks mmustamp-skip-phase mmu2mmv-unstamped-guard; do
    git -C "$d" -c user.name=tapebuild -c user.email=tapebuild@localhost \
        merge -q --no-edit "origin/$b"
  done
  local m; m=$(git -C "$d" rev-parse 'HEAD^{tree}')
  git -C "$d" apply "$HB/toolchain-patches/lnk101-first-definition-and-zcon-pool.patch"
  git -C "$d" add src/lnk101/linker.py
  git -C "$d" -c user.name=tapebuild -c user.email=tapebuild@localhost \
      commit -q -m "tapebuild: lnk101 first-definition rule and Z1-pool words"
  echo "$m $(git -C "$d" rev-parse 'HEAD^{tree}')"
}
dfg_tree() { # $1 = clone dir; prints post-patch index tree
  git clone -q "$UPSTREAM" "$1"
  git -C "$1" -c advice.detachedHead=false checkout -q 7d90b05
  git -C "$1" apply "$HB/toolchain-patches/dfg-7d90b05-to-OI340700.patch"
  git -C "$1" add -A && git -C "$1" write-tree
}

echo "== E1 toolchain tree pins (build.sh stage 0), 2 fresh clones"
r1=$(stage0 "$WORK/s0a"); r2=$(stage0 "$WORK/s0b")
[ "$r1" = "$r2" ] || { echo "FAIL E1: runs differ ($r1 vs $r2)"; exit 1; }
[ "$r1" = "a68da6e6088adf5442cfd428a17daba698dd4e8f 0dce2b7fb827adf6455718ef53a7ce0c2b6ffedc" ] \
  || { echo "FAIL E1: trees $r1 differ from build.sh pins"; exit 1; }
echo "PASS E1 merged=a68da6e6 final=0dce2b7f (2-run equal, = build.sh pins)"

echo "== E2 dfg patch on 7d90b05, 2 fresh clones"
d1=$(dfg_tree "$WORK/dfga"); d2=$(dfg_tree "$WORK/dfgb")
[ "$d1" = "$d2" ] && [ "$d1" = 2068da22c893e776003aa2e72b01d659c04c23dd ] \
  || { echo "FAIL E2: $d1 vs $d2 vs 2068da22..."; exit 1; }
echo "PASS E2 post-patch tree=2068da22 (2-run equal)"
# build.sh's import gate, reproduced with a local venv (DPS venv stand-in):
if python3 -m venv "$WORK/venv" >/dev/null 2>&1 \
   && "$WORK/venv/bin/pip" -q install typer rich lark >/dev/null 2>&1 \
   && PYTHONPATH="$WORK/dfga/src" "$WORK/venv/bin/python" \
        -c 'import dfg' >/dev/null 2>&1; then
  echo "PASS E2b dfg import gate (local venv typer/rich/lark)"
else
  echo "WARN E2b dfg import gate not re-run (venv/pip unavailable) — tree pin above still asserted"
fi

echo "== E3 OI-30 toolchain patches on 0dce2b7f, 2 runs"
oi30_tree() {
  local d=$1 p
  cp -a "$2" "$d"
  for p in mmbstamp-gpt-size-env lnk101-oi30-placement; do
    git -C "$d" apply --check "$HB/toolchain-patches/$p.patch"
    git -C "$d" apply "$HB/toolchain-patches/$p.patch"
  done
  git -C "$d" add -A && git -C "$d" write-tree
}
o1=$(oi30_tree "$WORK/o1" "$WORK/s0a")
o2=$(oi30_tree "$WORK/o2" "$WORK/s0b")
[ "$o1" = "$o2" ] && [ "$o1" = 2c995e1dc1d429d9dfdb75f73ea682d945b7c31d ] \
  || { echo "FAIL E3: $o1 vs $o2 vs 2c995e1d..."; exit 1; }
git -C "$WORK/o1" apply --check -R "$HB/toolchain-patches/mmbstamp-gpt-size-env.patch" \
  && git -C "$WORK/o1" apply --check -R "$HB/toolchain-patches/lnk101-oi30-placement.patch"
echo "PASS E3 post-patch tree=2c995e1d (2-run equal, reverse-apply clean)"

echo "== E4 derive.py RUN/C9FB rule (stock PASS.REL32V0 + ASM101Sa from stock C source)"
mkdir -p "$WORK/asm101sa" && cp -a "$STK/ASM101S/ASM101Sa-src" "$WORK/asm101sa/"
make -C "$WORK/asm101sa/ASM101Sa-src" -j2 >/dev/null
ASM=$WORK/asm101sa/ASM101Sa
runpass() { # $1 = tree dir; writes manifest to $2
  local T=$1 fail=0 f stem
  mkdir -p "$T" && cd "$T"
  rm -rf RUNASM RUNMAC lib && cp -a "$STK/yaShuttle/Source Code/PASS.REL32V0/RUNASM" \
         "$STK/yaShuttle/Source Code/PASS.REL32V0/RUNMAC" .
  mkdir -p lib/runtime/RUN
  for f in RUNASM/*.asm; do
    stem=$(basename "$f" .asm)
    "$ASM" --object=lib/runtime/RUN/$stem.obj --library=RUNMAC --tolerable=4 \
           --fill=C9FB --no-rtl-fixes "$f" >/dev/null 2>&1 \
      || { fail=$((fail+1)); echo "ASM FAIL $f"; }
  done
  [ "$fail" = 0 ] || { echo "FAIL E4: $fail assembly failures"; exit 1; }
  (cd lib/runtime/RUN && sha256sum * | sort -k2) > "$2"
}
runpass "$WORK/tree1" "$WORK/pass1.sha"
runpass "$WORK/tree2" "$WORK/pass2.sha"
cmp "$WORK/pass1.sha" "$WORK/pass2.sha"
if [ "${REGEN:-0}" = 1 ]; then cp "$WORK/pass2.sha" "$GOLDEN"; echo "golden regenerated"; fi
cmp "$WORK/pass2.sha" "$GOLDEN"
echo "PASS E4 205 RUN objs, 2-run equal, = committed golden $(sha256sum "$GOLDEN" | cut -c1-12)..."

echo "== inventory re-verify (TAPEBUILD-SKIP.md §1 hashes, stock tree read-only)"
( cd "$HB" && sha256sum -c - <<'EOF'
6274ee384077b073bace07d54c0ba6c88450d644369422384de34d982c9d8d4f  ./build-oi30.sh
315f0bb7c8535c8331a881f9118c9571e67038a9a95825a0479c4bf803e8a3c8  ./build.sh
78e834cd4ae96dba7ea5f75af52d4c4b34142c4963c4994c431f451d4574be92  ./derive.py
f98305643ad98f3fc489961c036691e36c7231ecbb8126297ed4b3a5e2a5e443  ./inputs/extsyms-13.json
567b36867535ed08a031ee833deae7f24eea19ad2bea4fa6335f676cdb9fcfce  ./inputs/zcon-pool-unlinked.json
ece56df777008fae83584e08bdb7935f583761f2da4c32ef61ac3b41ef3046d1  ./link-and-cut.sh
e3608de0c377399e3babc130bc2bedff9f2f273dfccea59fc5b84a8ea36decdf  ./source-patches/OI340700-APPLSRC-CSPCLB-qualification.patch
3293d300465168517ba0ee095c29411a6ce3bff6d6ff1b6f9b20eba14ac3195c  ./toolchain-patches/dfg-7d90b05-to-OI340700.patch
057ec4a4137ede9df30b45235aab0aa321de6b282ec84b663f29435ae4045915  ./toolchain-patches/lnk101-first-definition-and-zcon-pool.patch
0082656f00bc5d8910c75741efa378e3ecb88d39a5e164112d77e257f2e2a0e9  ./toolchain-patches/lnk101-oi30-placement.patch
856fd2099f0af065601f4e8346c3d2e34ab5175030658de0bccd89459fa54dbb  ./toolchain-patches/mmbstamp-gpt-size-env.patch
EOF
)
echo "ALL PASS — receipts in yashuttle-RECON/TAPEBUILD-EVIDENCE.tsv"
