#!/bin/sh
# sw-141 enet-rs poison matrix: one mutation per run; every poison MUST
# fail (rc=101) with the named golden test. Format: [NAME] rc=N (tests)
cd /home/erik/.hermes/cache/scratch/ragc-sw141 || exit 1
LOG=~/.hermes/cache/scratch/logs/sw141_poison.log
: > "$LOG"
poison() {
  name=$1; file=$2; from=$3; to=$4
  python3 - "$file" "$from" "$to" <<'PY'
import sys
p,f,t="enet-rs/"+sys.argv[1],sys.argv[2],sys.argv[3]
s=open(p).read()
if f not in s:
    sys.stderr.write("PATTERN NOT FOUND: %s\n"%f); sys.exit(9)
assert s.count(f)==1, "pattern not unique: %s x%d"%(f,s.count(f))
open(p,"w").write(s.replace(f,t))
PY
  if [ $? -ne 0 ]; then echo "[$name] PATTERN_FAIL" >> "$LOG"; git checkout -- "enet-rs/$file"; return; fi
  cargo test -p enet-rs --release > /dev/null 2>&1
  rc=$?
  first=$(cargo test -p enet-rs --release 2>&1 | grep -m1 "^test .* FAILED" | awk '{print $2}')
  echo "[$name] rc=$rc ($first)" >> "$LOG"
  git checkout -- "enet-rs/$file"
}

poison CRC_INIT      src/crc.rs     'let mut crc: u32 = 0xFFFF_FFFF;' 'let mut crc: u32 = 0;'
poison CRC_NOFINAL   src/crc.rs     "    (!crc).to_be_bytes()" "    (crc).to_be_bytes()"
poison CRC_POLY      src/crc.rs     '0x04c1_1db7' '0x04c1_1db8'
poison CRC_SHIFT     src/crc.rs     '(crc >> 8)' '(crc >> 4)'
poison CODEC_DELTA   src/codec.rs   'CONTEXT_SYMBOL_DELTA: u16 = 3' 'CONTEXT_SYMBOL_DELTA: u16 = 4'
poison CODEC_SUBDELTA src/codec.rs  'SUBCONTEXT_SYMBOL_DELTA: u16 = 2' 'SUBCONTEXT_SYMBOL_DELTA: u16 = 3'
poison WIRE_SIZE12   src/wire.rs    '    24, // send unreliable fragment' '    8, // send unreliable fragment'
poison WIRE_FLAGCOMP src/wire.rs    'HEADER_FLAG_COMPRESSED: u16 = 1 << 14' 'HEADER_FLAG_COMPRESSED: u16 = 1 << 13'
poison PEER_WINDOWDROP src/peer.rs    'reliable_window >= current_window + PEER_FREE_RELIABLE_WINDOWS - 1' 'reliable_window >= current_window + PEER_FREE_RELIABLE_WINDOWS + 1'
poison PEER_ACKTOT   src/peer.rs    'self.outgoing_data_total.wrapping_add(8)' 'self.outgoing_data_total.wrapping_add(9)'
poison PROTO_WRAP    src/protocol.rs '(received_sent & 0x8000) > (st & 0x8000)' '(received_sent & 0x8000) >= (st & 0x8000)'
poison PROTO_HDRSZ   src/protocol.rs 'header_size += 4;' 'header_size += 8;'
poison PROTO_IDT     src/protocol.rs 'pe.incoming_data_total.wrapping_add(total_len as u32)' 'pe.incoming_data_total.wrapping_add(0)'
poison PROTO_SESS    src/protocol.rs 'incoming_session = (incoming_session + 1) & 3;' 'incoming_session = (incoming_session + 1) & 7;'
echo DONE >> "$LOG"
cat "$LOG"
