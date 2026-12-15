#!/bin/bash
# Mutation sweep for yashuttle-cpuea (#48 row 13, sw-149; scripts/sw142_poison.py
# precedent). Each mutant must turn the goldens red (cargo rc != 0); restore is
# cp-based (works pre-commit too). Run from the crate root: bash oracle/poison.sh
set -u
cd "$(dirname "$0")/.." || exit 1
source ~/.cargo/env 2>/dev/null
LOG=${1:-logs/sw149_poison.log}
mkdir -p "$(dirname "$LOG")"; : > "$LOG"
fail=0

mut() { # name file old new
  local name=$1 file=$2 old=$3 new=$4
  cp "$file" "${TMPDIR:-/tmp}/poison_backup.$$"
  python3 - "$file" "$old" "$new" <<'PY' || { echo "[$1] MISS" | tee -a "$LOG"; fail=1; exit; }
import sys
p,o,n=sys.argv[1:4]; s=open(p).read()
assert o in s, f"pattern not found: {o[:60]}"
open(p,'w').write(s.replace(o,n,1))
PY
  cargo test -q >/dev/null 2>&1; local rc=$?
  cp "${TMPDIR:-/tmp}/poison_backup.$$" "$file"; rm -f "${TMPDIR:-/tmp}/poison_backup.$$"
  if [ $rc -ne 0 ]; then echo "[$name] rc=$rc KILLED" | tee -a "$LOG"
  else echo "[$name] SURVIVED" | tee -a "$LOG"; fail=1; fi
}

mut P01_ic16_sub src/cpu.rs \
  "self.psw.ic16().wrapping_sub(pea), OPTYPE_BRCH" "self.psw.ic16().wrapping_add(pea), OPTYPE_BRCH"
mut P02_b3_noexpand src/cpu.rs \
  "ea = self.g_expand(pea, v.op_type);" "ea = pea;"
mut P03_no_dse src/cpu.rs \
  "let has_dse = v.df_has(b'b') && b != 3;" "let has_dse = false;"
mut P04_xc_flip src/cpu.rs \
  "let ea16 = if xc == 0 { (address16 + regx) & 0xffff } else { address16 };" \
  "let ea16 = if xc == 1 { (address16 + regx) & 0xffff } else { address16 };"
mut P05_effdsr src/cpu.rs \
  "let eff_dsr = if c == 0 { ptr_dsr } else { self.psw.dsr() };" \
  "let eff_dsr = self.psw.dsr();"
mut P06_regx_align src/cpu.rs \
  "(self.r(idx) >> 16) << (v.index_width - 1);" "(self.r(idx) >> 16) << (v.addr_width - 1);"
mut P07_writeback_ea src/cpu.rs \
  "let modified_addr = ((self.r(idx) >> 16) + modifier) & 0xffff;" \
  "let modified_addr = (ea + modifier) & 0xffff;" # NB: (ea+modifier)&0xffff already exists in g_ea_16; first occurrence = g_ea
mut P08_cc_lt_flip src/cpu.rs \
  "} else if s1 < s2 {" "} else if s1 > s2 {"
# NOTE: `<` -> `<=` is an EQUIVALENT mutant (unreachable: s1==s2 is caught by
# the first branch) — it must NOT be expected to die. Retargeted 2026-12-14.
mut P09_expand_dsr_bsr src/cpu.rs \
  "return (self.psw.dsr() << 15) + (ea & 0x7fff);
            } else {
                return (self.psw.bsr() << 15) + (ea & 0x7fff);" \
  "return (self.psw.bsr() << 15) + (ea & 0x7fff);
            } else {
                return (self.psw.dsr() << 15) + (ea & 0x7fff);"
mut P10_ea16_mask src/cpu.rs \
  "ea = (indirect_hw + regx) & 0xffff;" "ea = indirect_hw + regx;"
# NOTE: the g_ea_16 SRS-tail `& 0xffff` is DEAD vs this corpus (max base+disp =
# 65405 across all 4000 ea16 fixtures) — dropping it survives; P10 retargeted to
# the indexed-indirect sum where the mask IS live (regx can reach 0x3fffc).
mut P11_cclogical src/cpu.rs \
  "self.psw.set_cc(if result == 0 { 0 } else { 3 });" \
  "self.psw.set_cc(if result == 0 { 3 } else { 0 });"
mut P12_shiftcnt src/cpu.rs \
  "if ins_bits > 55 {" "if ins_bits > 54 {"
mut P13_pb_shift_first src/pb.rs \
  "let shift = if last_idx == -1 { w1.len() as i32 } else { w1.len() as i32 - last_idx - 1 };" \
  "let mut first_idx = -1i32; for (i2, &w) in w1.iter().enumerate() { if w == ci { first_idx = i2 as i32; break; } } let shift = if first_idx == -1 { w1.len() as i32 } else { w1.len() as i32 - first_idx - 1 };"
mut P14_get32_mask src/mem.rs \
  "let addr = (addr & 0x7_fffe) as u32;" "let addr = (addr & 0x7_ffff) as u32;"

echo "poison: $(grep -c KILLED "$LOG") killed, $(grep -c SURVIVED "$LOG") survived" | tee -a "$LOG"
exit $fail
