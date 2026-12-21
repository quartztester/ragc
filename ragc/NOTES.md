# ragc — release binary crate: notes

## Web DSKY (`--dsky-web`)

`ragc validation --dsky-web` starts, in addition to the headless sockets,
an HTTP server serving a single embedded DSKY panel; open
`http://127.0.0.1:8080/` in a browser.

```
ragc validation --dsky-web                  # panel on :8080
ragc luminary131 --dsky-web --dsky-web-port 9000
ragc validation --dsky-web --dsky-web-port 0   # ephemeral port, printed on stdout
```

* `--dsky-web-port PORT` sets the port (default 8080; `0` = ephemeral, the
  bound address is printed on stdout as `Web DSKY listening on
  http://127.0.0.1:PORT`).
* Headless remains the default: without the flag nothing binds and no HTTP
  code runs. The existing sockets (DSKY 127.0.0.1:19697, DOWNRUPT
  127.0.0.1:19637 / `--downlink-port`) are untouched and keep running
  alongside the panel.
* The panel is one self-contained HTML file (`web-dsky/index.html`,
  `include_str!`-embedded at compile time — the release binary needs zero
  runtime files). Touch `ragc/src/webdsky.rs` after editing the HTML to
  force a rebuild (no build.rs fingerprint for it, deliberately).
* `GET /status` returns JSON counters (`downlink_packets`,
  `display_packets`, `uplink_frames`, `clients`) plus the `dsky-rs` ASCII
  dump — handy for scripted checks without a browser.

### How it is wired (no protocol fork)

The web server is a *client* of the same yaAGC-protocol DSKY socket a real
yaDSKY would connect to (127.0.0.1:19697, hardcoded there in
`ragc-periph`): incoming 4-byte IO packets are parsed with
`dsky_rs::wire::parse_io_packet` and fed to `dsky_rs::display::Dsky` (the
golden-tested state machine); JSON snapshots of that machine go over the
WebSocket to the browser. Browser keystrokes are mapped through
`dsky_rs::dsky2::key_by_name` and encoded with
`dsky_rs::keys::press_frames` / `pro_frames` and written to the socket.
The crate-level rule holds: the wire codec lives only in `dsky-rs`.
Because `DskyDisplay` accepts one DSKY-socket client at a time, the panel
and a desktop yaDSKY cannot both be connected simultaneously (the DOWNRUPT
telemetry socket is independent and both may run).

### Why no dependencies (HTTP/WS hand-rolled)

All the server needs is: `GET /` + `GET /status`, one RFC 6455 upgrade,
small text frames. That is ~250 lines over `std::net` (request parse,
SHA-1 + base64 for the handshake `Sec-WebSocket-Accept`, masked client
frame decode, unmasked server frame encode, ping→pong). `tungstenite`
pulls rand/sha1/base64/byteorder/utf-8 for the same job, and the workspace
lock has none of them. Hand-rolled glue is unit-poisoned in
`webdsky::tests` against the RFC 3174/6455 and RFC 4648 vectors, and the
e2e test (`tests/webdsky_e2e.rs`) checks the accept hash with the fixed
RFC 6455 §1.3 key, so a codec break fails loudly.

Known ceilings (deliberate): single-shot HTTP/1.1 (`Connection: close`,
no keep-alive), frames ≤64 KiB (keystrokes/snapshots are tiny), fragments
rejected, no TLS — bind to localhost or put a real proxy in front.

### Known quirks

* Debug (`cargo test` without `--release`) hits a pre-existing
  `ragc-core` signed-add overflow in the validation ROM
  (`ragc-core/src/instr/arith.rs:614`), so `web_dsky_end_to_end` is
  `#[cfg_attr(debug_assertions, ignore)]`. CI runs release anyway.
* The bridge retries the 19697 socket forever; if something else owns the
  port the panel renders *that* engine instead — one ragc per host.
