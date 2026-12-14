cd "$(dirname "$0")/../.." || exit 9#!/bin/bash
cd "$(dirname "$0")/../.." || exit 9# sw148 pultorak-rs poison matrix: each mutant must FAIL the suite (rc=101).
cd "$(dirname "$0")/../.." || exit 99
cd "$(dirname "$0")/../.." || exit 9LOG=${POISON_LOG:-/home/erik/.hermes/cache/scratch/logs/sw148_poison.log}
cd "$(dirname "$0")/../.." || exit 9: > "$LOG"
cd "$(dirname "$0")/../.." || exit 9run_poison() {
cd "$(dirname "$0")/../.." || exit 9  local id="$1" file="$2" re="$3" rep="$4"
cd "$(dirname "$0")/../.." || exit 9  cp "$file" /home/erik/.hermes/cache/scratch/poison_bak.tmp
cd "$(dirname "$0")/../.." || exit 9  perl -0pi -e "s|$re|$rep|s" "$file"
cd "$(dirname "$0")/../.." || exit 9  if cmp -s "$file" /home/erik/.hermes/cache/scratch/poison_bak.tmp; then
cd "$(dirname "$0")/../.." || exit 9    echo "$id MUTANT-NOT-APPLIED [$re]" | tee -a "$LOG"
cd "$(dirname "$0")/../.." || exit 9    mv /home/erik/.hermes/cache/scratch/poison_bak.tmp "$file"
cd "$(dirname "$0")/../.." || exit 9    return 1
cd "$(dirname "$0")/../.." || exit 9  fi
cd "$(dirname "$0")/../.." || exit 9  local out rc failed
cd "$(dirname "$0")/../.." || exit 9  out=$(cargo test -p pultorak-rs --tests 2>&1); rc=$?
cd "$(dirname "$0")/../.." || exit 9  failed=$(echo "$out" | grep -oE '^test [a-z_:0-9]+ \.\.\. FAILED' | awk '{print $2}' | paste -sd, -)
cd "$(dirname "$0")/../.." || exit 9  if [ $rc -eq 101 ] && [ -n "$failed" ]; then
cd "$(dirname "$0")/../.." || exit 9    echo "$id KILLED rc=$rc failed=$failed" | tee -a "$LOG"
cd "$(dirname "$0")/../.." || exit 9  else
cd "$(dirname "$0")/../.." || exit 9    echo "$id SURVIVED rc=$rc failed=${failed:-none}" | tee -a "$LOG"
cd "$(dirname "$0")/../.." || exit 9  fi
cd "$(dirname "$0")/../.." || exit 9  echo "  mutant [$re] -> [$rep] in $file" >> "$LOG"
cd "$(dirname "$0")/../.." || exit 9  mv /home/erik/.hermes/cache/scratch/poison_bak.tmp "$file"
cd "$(dirname "$0")/../.." || exit 9}
cd "$(dirname "$0")/../.." || exit 9
cd "$(dirname "$0")/../.." || exit 9R=pultorak-rs/src/regs.rs
cd "$(dirname "$0")/../.." || exit 9S=pultorak-rs/src/subsystems.rs
cd "$(dirname "$0")/../.." || exit 9E=pultorak-rs/src/eprom.rs
cd "$(dirname "$0")/../.." || exit 9
cd "$(dirname "$0")/../.." || exit 9# off-by-one in bit-field read
cd "$(dirname "$0")/../.." || exit 9run_poison P01 "$R" 'self\.slave >> \(lsb - 1\)' 'self.slave >> lsb'
cd "$(dirname "$0")/../.." || exit 9# transpose bit base
cd "$(dirname "$0")/../.." || exit 9run_poison P02 "$R" 'let ob = 16 - i as u32;' 'let ob = 15 - i as u32;'
cd "$(dirname "$0")/../.." || exit 9# parity window shrinks
cd "$(dirname "$0")/../.." || exit 9run_poison P03 "$S" 'for i in 0\.\.15 \{' 'for i in 0..14 {'
cd "$(dirname "$0")/../.." || exit 9# MASK complement dropped (RC read)
cd "$(dirname "$0")/../.." || exit 9run_poison P04 "$S" 'm\.regs\[R_B\]\.outmask\(\) & !\(m\.regs\[R_B\]\.read\(\)\)' 'm.regs[R_B].outmask() & (m.regs[R_B].read())'
cd "$(dirname "$0")/../.." || exit 9# CPM-C TP1 fall-through to TP5 removed
cd "$(dirname "$0")/../.." || exit 9run_poison P05 "$S" 'assert_pulse\(m, CLISQ\);\s*\n\s*cpm_tp5\(m\);' 'assert_pulse(m, CLISQ);'
cd "$(dirname "$0")/../.." || exit 9# "fix" the stock CLINH1 no-op quirk (must break parity with patched-stock oracle)
cd "$(dirname "$0")/../.." || exit 9run_poison P06 "$S" '// \(Mirror of oracle patch 2 in oracle/build\.sh; poison-tested\.\)' 'assert_pulse(m, CLINH1);'
cd "$(dirname "$0")/../.." || exit 9# CPM EPROM negative-logic flip removed
cd "$(dirname "$0")/../.." || exit 9run_poison P07 "$E" 'eprom\[addr as usize\] = \(!data\) & 0xff;' 'eprom[addr as usize] = data;'
cd "$(dirname "$0")/../.." || exit 9# CPM EPROM byte address stops advancing
cd "$(dirname "$0")/../.." || exit 9run_poison P08 "$E" 'eprom\[addr as usize\] = \(!data\) & 0xff;\s*\n\s*addr \+= 1;' 'eprom[addr as usize] = (!data) & 0xff;\n            addr += 0;'
cd "$(dirname "$0")/../.." || exit 9# ALU OR constant R1C widened
cd "$(dirname "$0")/../.." || exit 9run_poison P09 "$S" 'R1C => 0o177776 \| r,' 'R1C => 0o177777 | r,'
cd "$(dirname "$0")/../.." || exit 9# WSQ opcode extract shifts wrong
cd "$(dirname "$0")/../.." || exit 9run_poison P10 "$S" 'm\.regs\[R_SQ\]\.write\(m\.write_bus >> 12\)' 'm.regs[R_SQ].write(m.write_bus >> 11)'
cd "$(dirname "$0")/../.." || exit 9# F10 one-shot pokes wrong counter cell
cd "$(dirname "$0")/../.." || exit 9run_poison P11 "$S" 'm\.pc_up\[PC_TIME1\] = 1;' 'm.pc_up[PC_TIME2] = 1;'
cd "$(dirname "$0")/../.." || exit 9# SBWG parity load into G15 dropped (memory read path)
cd "$(dirname "$0")/../.." || exit 9run_poison P12 "$S" 'let p = m\.mem_parity_bus;\s*\n\s*m\.regs\[R_G15\]\.write\(p\);' 'let p = m.mem_parity_bus;\n    let _ = p;'
cd "$(dirname "$0")/../.." || exit 9# pulse-list insertion only for even pulses
cd "$(dirname "$0")/../.." || exit 9run_poison P13 "$S" 'if m\.cp\[i\] == NO_PULSE \{\s*\n\s*m\.cp\[i\] = pulse;' 'if m.cp[i] == NO_PULSE && (pulse as usize) % 2 == 0 {\n            m.cp[i] = pulse;'
cd "$(dirname "$0")/../.." || exit 9echo MATRIX_DONE
