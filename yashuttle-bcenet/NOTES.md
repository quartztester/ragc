# yashuttle-bcenet — port of yaGPC2 BCENet (bcenet_framer + bcenet_transport)

Task: quartztester/ragc#48 row 13, batch sw-149, tier `bcenet`.
Stock tree (READ-ONLY source of truth): `/home/coder/workspace/virtualagc/yaShuttle/yaGPC2/src`
(`bcenet_framer.c/h` 562 LoC + `bcenet_transport.c/h` 1612 LoC ≈ 2174; there is
no APRING in yaShuttle — the comms framing is BCENet).

## Recon verdict

* **`bcenet_framer.c/h` — EVIDENCE-PORT (golden-gated).** The framer is a
  pure state machine over six `bcenet_transport_*` entry points plus one
  cached `getenv`; every observable (transmit datagram framing, receive
  queueing, fan-out, clear semantics) is deterministic once that seam is
  pinned. The oracle links the **verbatim** stock framer against a
  deterministic transport mock (probe.c) and the Rust port replays the same
  scenarios through the same seam (`transport::Wire`, stock's link-time
  interface kept as a trait). All 7 transcripts are byte-0-diff.
* **`bcenet_transport.c/h` — EVIDENCE-SKIP** (per recon narrowing; batch-119
  jWiz precedent in #48). The transport is sockets + threads + wall clock;
  no deterministic oracle exists against the stock code without editing it,
  which the fleet forbids. Exact unportable call sites (stock
  `bcenet_transport.c`):
  * POSIX sockets: `socket()` 530, 633; `setsockopt` 547/549/560/594/599/
    609/612/643/644/645; `bind()` 571, 639; `getsockname()` 642;
    `fcntl(O_NONBLOCK)` 614–615; `sendto()` 798; `sendmmsg()` 927;
    `poll()` 1101; `recvfrom()` 1154.
  * threads: `pthread_mutex_lock/unlock` 417–431; kqueue watcher thread
    `kqueue()` 451, `kevent()` 402/697, `pthread_create` 701; transmit
    thread `pthread_create` 729–736, `pthread_join` 469/475.
  * wall clock: token bucket `yagpc_monotonic_seconds()` 944, 996–1001,
    1038; `yagpc_sleep_seconds()` 1055; and in the framer itself
    `clock_gettime(CLOCK_MONOTONIC)` 227–231 with `nanosleep` 449 (the
    peer-wait hold loop).
  * stock's own receive check is stale: `test/bcenet_recv_check.c` calls
    `bcenet_transport_create()` (0 args), 2-arg `open_bus`, and a 7-arg
    `recv`, none matching the current header — the stock smoke path
    (`test/bcenet_smoke.sh`) additionally requires a live
    `nsts-sim-gpc`/node checkout and real multicast, and skips without it.
    That is the evidence the tier was never deterministically testable.
* The transport **is** ported anyway as **best-effort, not golden-gated**
  (`src/transport.rs`): port/slot table, OutDatagram FIFO + wraparound,
  wall-time token bucket pump, big-endian datagram codec, IUA filter,
  self-echo-by-source-port drop with byte-exact fallback, and a
  structural `std::net` socket backend. No golden asserts its socket
  behavior; `build_datagram()`'s byte layout is pinned only by a direct
  codec test mirroring stock `transport_send_now()`.
  Deviations vs stock: no `SO_REUSEADDR`/`SO_RCVBUF` (safe std exposes
  neither, so one bind per bus port per process); no pthread transmit
  thread (pump is inline, as stock without `HAVE_PTHREADS`); Socket-mode
  `poll_ready` is the pessimistic branch (stock's own no-`poll()` fallback);
  no `set_multicast_if_v4` (not in stable std), iface pinning skipped.
  The `Fabric` backend reproduces multicast-loopback delivery semantics
  in-process if a future scenario needs it.

## Oracle (`oracle/`)

* `stock/` — verbatim copies of the 4 tier files. `build.sh` compiles
  `bcenet_framer.c` (linked) and `bcenet_transport.c` (build-check only) +
  verbatim `envcache.c` + `probe.c`; probe.c supplies the six transport
  entry points as a recorder/injector (prints `TX …` lines per send,
  pops pre-injected datagrams per bus) — the framer's C code is untouched.
* `run_goldens.sh` regenerates all transcripts:
  `YAGPC_SRC=/path/to/yaShuttle ./oracle/run_goldens.sh`.
* Rust goldens (`tests/golden.rs`) mirror probe.c's mock (`MockWire`) and
  print format exactly; each test is a full-transcript string equality.

| golden | scenario (framer behavior pinned) |
|---|---|
| `cmd_codec.txt` | 24-bit cmd left-justified across two halfwords `[(c>>8),(c&0xff)<<8]`, `& 0xffffff` mask, out-of-range bus ⇒ zeroed output |
| `words.txt` | each `XMIT_WORD` = its own 1-word datagram; IUA = last cmd's address, fallback 0 before any cmd |
| `recv_queue.txt` | drain keeps datagram → word-order; FIFO across datagrams; exhaust ⇒ avail=0 |
| `cmd_clear.txt` | `XMIT_CMD` discards stale queued words (new transaction) |
| `fanout.txt` | ≥2 registered framers: drain fans every datagram to all framers on buses 1–23; commander's cmd re-enters listeners cleared queue as `cmd24|0x80000000` (busword.h CMD_SYNC); sender never sees its own cmd word |
| `clear_input.txt` | `clear_input` returns words dropped |
| `peer_wait.txt` | hold only when a reply is owed; word-present true fast path; full-budget timeout consumes `cmdPending` and marks peer gone; `trust_peers_once` after spend is inert |
| `queue_full.txt` | 17x1024-word datagrams over `RECV_QUEUE_WORDS`: quiet observer queue is RESTARTED (keeps only the last 1024) while our own DROPS the overflow (keeps 16384); pins the quiet flag + cap constant |
| `pw_owes.txt` | live peer + unsolicited word but no cmd owed: `peer_wait` returns false WITHOUT draining (word still queued after) |

## Stock quirks pinned (framer)

* `FRAMER_IS_SHUTTLE_BUS` is `false` (framer.c:51): no IUA header on the
  wire. Stock history: an earlier `true` shifted every real MEDS message by
  one word (`[0x0100, 0xbeef]` instead of `[0xbeef]`).
* The `xmitBuf`/`flush_bus` batch path is **dead code**: `xmitCount` is
  never written (framer.c:58–59, 188–194) — `XMIT_WORD` has sent one
  datagram per word directly since the per-word fix. Not reproduced in Rust.
* `XMIT_CMD` fan-out marks the command word for listeners with
  `YAGPC_BUSWORD_CMD_SYNC` (0x8000_0000) and clears their queues first;
  the commander's own queue is cleared too but never receives the mark.
* `bcenet_framer_create` (framer.c:132–142) doesn't check `malloc` and
  registers in `g_framers[gpcId]` only for gpcId 1..=5, one slot per GPC —
  gpcId 0 framers never fan.
* `ensure_bus` marks the bus used **even if the transport open failed**
  (framer.c:177–179), so a bus with no port mapping is still "used" and
  keeps trying nothing forever after. Reproduced.
* `peer_wait` treats a peer as live once it has **ever** answered
  (`lastPeerWall > 0`, framer.c:425), not the documented PEER_LIVE_SECONDS
  window — comment admits the change (ledger #362). Reproduced.
* Out-of-range `busID` in `service()` ⇒ all-zero output, indistinguishable
  from no servicer (framer.c:242).
* stock `transport.h` doc vs impl: recv header says an IUA-mismatched
  message is "silently discarded, not queued" — verified in impl; the
  shuttle receive filter **drops** it (a later poll for the right IUA does
  not see it).

## Poison matrix (`oracle/poison.py`, executable — sw-152, #48 completeness gap)

25 mutants over real semantic sites (thresholds, constants, bit ops) in
`src/framer.rs` + the golden-pinned `build_datagram` codec, run strictly
sequentially: whole-table anchor count==1 pre-flight, per-mutant mkdtemp +
own `CARGO_TARGET_DIR` under `SCRATCH_ROOT`, `start_new_session` + killpg on
timeout, `cargo -j2 RUST_TEST_THREADS=1`. Each mutant must turn >=1 golden
red (rc=101). Smoke modes: `--only NAME`, `--survivor-check` (clean tree must
run green so rc==0 detection is proven). Log: `logs/sw152_poison_bcenet.log`.

Result: **24/25 killed**. One proven-unobservable survivor:

* `pw_no_spend` (delete `bs.cmd_pending = false;` in the peer_wait timeout
  tail): `cmd_pending`'s only reader is peer_wait's own gate, and stock
  clears it exclusively where `held_since_cmd >= budget_full` (or budget<=0).
  With the clear deleted, the next `peer_wait` passes the gate but its
  budget check (`budget_full - held_since_cmd <= 0`) independently returns
  the same `(false, 0)` and re-clears the flag; every other observable
  (drain side effects, `held_since_cmd`, `last_peer_wall`) runs identically,
  and no scenario can reach cmd_pending=true with budget>0 except a fresh
  XmitCmd, which sets both together. State divergence never reaches the
  printed surface.

The earlier aspirational recipe table (this section, sw-149) under-claimed
coverage in three places, now settled empirically by added fixtures:
`fan_noclear` needed the fanout stale-word step (added), `pw_nocmd_ok` and
the queue-full quiet path needed the `pw_owes`/`queue_full` scenarios (added,
goldens regenerated from the stock oracle), and `cmd24_no_mask` survives the
TX split alone (mask bits are disjoint from the two halfword reads) but is
KILLED by the fan-out mark step (a >24-bit commander cmd must mark observers
`0x80abcdef`, not `0xffabcdef`).

## Verification

* `cargo test` (edition 2021, `#![forbid(unsafe_code)]`, no deps): 10 tests,
  10 pass — 9 byte-0-diff stock-oracle transcripts + 1 datagram-codec pin.
* Committed Cargo.toml carries **no `[workspace]` table** (fleet rule: the
  parent adds the member at merge). To run tests standalone, copy the crate
  out of the ragc clone (or temporarily append an empty `[workspace]`).
