# enet-rs — port of VirtualAGC's bundled `enet` (libenet 1.3.3 fork)

Task: quartztester/ragc#48 row 2 ("enet"). Stock tree (READ-ONLY source of
truth): `/home/erik/workspace/agc-tools-virtualagc/enet/` — 18 `.c` files,
~4.9k LoC, autotools. This crate ports the deterministic wire/state subset
and validates it byte-for-byte against a C oracle linked against the stock
sources compiled **verbatim**.

## Build facts (stock, on this box)

* No SDL dependency. `Makefile.am` builds `libenet.a` from the 18 `.c`
  files with `-Iinclude`; plain `gcc -c` per TU suffices (no autotools
  needed for the oracle; see `oracle/build.sh`).
* Fork-specific quirks found (all encoded in goldens):
  * `ENetPeerState` ordering differs from upstream 1.3.x:
    `DISCONNECTED=0 … CONNECTED=5 … ZOMBIE=9` (`include/enet/enet.h:172-181`).
  * `commandSizes[12] == sizeof(ENetProtocolSendFragment)` (unreliable
    fragment reuses the fragment struct; 24-byte frame).
  * Command numbering: 8 = SEND_FRAGMENT (24 B), 9 = SEND_UNSEQUENCED (8 B).
  * The checksum seed (peer `connectID`) is memcpy'd into the checksum slot
    as **raw host-order bytes** (no `htonl`); the CRC therefore covers
    host-order seed bytes. Dup-connect check compares `peer->connectID`
    against the wire bytes reinterpreted as a native u32 — golden D10
    captures the resulting endianness-sensitive accept/reject behavior.
  * The sender computes the CRC over header + **uncompressed** command
    frames even when the packet is then compressed and carries the
    compressed payload on the wire (goldens E3, D8).
  * `enet_protocol_handle_*` and `enet_protocol_command_size` are
    file-static in this fork → the oracle `#include`s `protocol.c`
    directly (kept verbatim) instead of forking signatures.

## Stock-C → Rust module mapping

| stock file | Rust module | status |
|---|---|---|
| `packet.c` (enet_crc32 + ENetPacket) | `src/crc.rs`, `src/packet.rs` | ported; CRC goldens |
| `compress.c` (order-2 PPM range coder) | `src/codec.rs` | ported; compress+decompress goldens |
| `protocol.h` (layouts, sizes, flags) | `src/wire.rs` | ported; cmdsize+structs goldens |
| `protocol.c` send framing (header/checksum/compress path) | `src/wire.rs::PacketBuilder` | ported; encode goldens (E1/E2/E3) |
| `protocol.c` `handle_incoming_commands` + handlers acknowledge/connect/disconnect/ping/bandwidth-limit/throttle-configure | `src/protocol.rs` | ported; decode goldens (17 scenarios) |
| `peer.c` (peer/channel state, ack queue + reliable-window policy, RTT/throttle, reset/queue paths) | `src/peer.rs` | ported; exercised by decode goldens |
| `unix.c` / `win32.c` (socket OS glue) | `src/transport.rs` | structural `std::net` port, **no goldens** (pure OS glue; only `ENetAddress` conversion is deterministic and is explicit there) |
| `host.c` (host lifecycle, service loop, send_outgoing_commands, timer) | — | **document-skip**: event-loop/timer/alloc surface around the ported pieces; send framing extracted to `wire::PacketBuilder` and golden-validated anyway |
| `list.c` | std `Vec`/order-preserving removals | document-skip |
| `callbacks.c` | trait-free direct calls (`crc`, `codec`) | document-skip |

### Partial-port boundaries (protocol.rs)

* `Send*` commands (6,7,8,9,12) and `VerifyConnect`: frame decode + payload
  advance + bounds checks ported exactly; channel queueing / fragment
  reassembly / handshake side effects **not** ported. No golden scenario
  asserts those effects; callers get the decoded command + payload.
* `host.c`-level retry/timeout timer math (`enet_host_service`) is not
  ported; per-peer timeout fields (`nextTimeout`, window bookkeeping) are
  maintained by the ported handlers and compared in goldens.

## Oracle (`oracle/`)

* `build.sh`: compiles the stock TUs verbatim + `probe.c` (which
  `#include`s `protocol.c` to reach the file-statics; `protocol.o` is
  excluded from the link). Output: `$ENET_ORACLE_BUILD/probe`.
* `probe` subcommands: `compress`, `decompress`, `crc`, `cmdsize`,
  `structs`, `encode`, `decode` — all deterministic (fixed serviceTime, no
  sockets, no wall clock).
* `run_goldens.sh`: regenerates `tests/golden/*.txt` (payloads from
  `tests/gen_payloads.py`).

## Goldens → tests

`tests/golden.rs` re-implements each oracle scenario in Rust and asserts
0-diff:

* `cmdsize.txt` — 13-entry commandSizes table.
* `structs.txt` — per-command wire byte layouts incl. the two union-quirk
  dumps (cmd 8 as fragment, cmd 12 size==fragment).
* `crc.txt` — 7 CRC cases (empty, multi-buffer, payload files). Note: the
  golden records the oracle's `printf("%08x")` of the native u32 return;
  wire bytes are that value's host-order image (test converts explicitly).
* `compress.txt` / `decompress.txt` — 11 + 15 codec cases over 8
  deterministic payloads (empty, text, zeros, LCG pseudo-random, binary
  0x00-0xFF), incl. output-limit overflow (RET=0), truncated input
  (stock emits deterministic garbage — compared exactly), tight limit.
* `encode.txt` — 3 full wire packets (plain+CRC+sentTime, multi-command,
  compressed with CRC over uncompressed).
* `decode.txt` — 17 receive scenarios × full KEY=VALUE state dump
  (event, all 4 peers, all queue/window/RTT/throttle fields, host tail):
  accept/checksum-reject/session-reject/address-reject, ack processing
  (sent-command removal + RTT/variance/epoch math), disconnect variants
  (zombie vs ackingDisconnect), bandwidth+throttle pair, compressed
  accept, truncated command, connect dup-check + accept (verifyConnect
  queued into `outgoingReliableCommands`), ack-without-sentTime loop break,
  reliable-window drop policy, null-peer framing break, peerID overflow.

## Verification

```sh
sh oracle/run_goldens.sh          # regenerate (needs stock tree at ENET_SRC)
cargo test --workspace --release  # 0-diff against committed goldens
```

## done / next

* done: codec (compress+decompress), crc, wire framing+encode,
  handle_incoming_commands receive path, ack/window/RTT/throttle state,
  connect accept, transport structural port, oracle + goldens + harness.
* next (if the module-parity row is extended): Send* command queueing
  (fragment reassembly, channel incoming lists), verifyConnect client-side
  accept, `enet_host_service` timer/retry loop, send_outgoing_commands
  batching with the window/throttle gate.

## 2026-12-15 harness P0 rebuild (#48, fix/harness-p0)

- `oracle/poison.sh` replaced by `oracle/poison.py` (same 14 mutants,
  models-io2 house template). The shell: hard-coded /home/erik checkout,
  `git checkout --` restore (eats uncommitted work), never exited nonzero,
  no timeout, fixed shared log. Python: scratch-copy isolation (zero
  live-checkout writes), timeout 600 s + killpg (hang = KILLED), baseline
  gate, name filter + zero-selection guard (exit 2), survivors exit 1,
  unique per-run log `logs/sw155_poison_enet.<pid>.log`.
- Proof: full sweep 14/14 KILLED rc=0 (logs/sw155_poison_enet.2921681.log);
  tracked-file dirty probe: zero checkout changes during+after.
