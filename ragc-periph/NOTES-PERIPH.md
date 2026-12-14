# ragc-periph peripheral-port notes (tracker #47, batch sw-139)

Stock baseline: pinned `/home/erik/workspace/agc-tools-virtualagc` HEAD.
Oracle rebuild: `oracle/build.sh` (STOCK env override; outputs to
`oracle/bin/`, never /tmp). Goldens: `tests/golden/*.in|.out`, diffed by
`tests/sw139_stock_diff.rs`.

## yaACA3 — DONE (protocol tier)

- Ported core (`src/aca3.rs`): `Translate()` raw→±57 deadzone/scaling,
  `UpdateJoystick()` change dispatch, `PrintJoy()` ch31 status word +
  ch170/166/167 1's-complement emission + ch431 mask packet + local
  display line, `ServiceJoystick_sdl()` init/attach state machine with
  axis-parameter derivation (midpoint/deadzone/divisor), `PulseACA()`
  connection manager. SDL/sockets are arguments/events, not code.
- Oracle: stock `yaACA3.c` linked VERBATIM (`-Dmain=stock_main`,
  nanosleep/recv/send/CallSocket renamed to shims, fake `SDL.h` — SDL
  dev headers ABSENT on this machine). 12-tick scripted joystick session,
  0-diff: `aca3_stock_stream_diff`.
- Stock quirk pinned: the ch431 mask packet aliases onto ch31 through the
  stock 8-bit `ParseIoPacket` view (bit 8 = u-bit), so the golden shows
  two `O 0031` packets per status change. yaagc-protocol's parse masks
  0x3F and does NOT reproduce this — the test keeps a stock-faithful
  0x1F replica instead.
- Skipped (GUI/hardware, named): `ServiceJoystick_sdl`'s literal SDL
  calls (device enumeration; modeled), `--pitch/--roll/--yaw` cfg-file
  read/write and the CLI arg parser (env plumbing), the stdout banner's
  `__DATE__/__TIME__` lines (stripped from goldens).

## yaUplinkBlock1 — DONE

- Ported core (`src/uplink_b1.rs`): ASCII→Block-1 keycode map (stock
  main lines 181-204), `OutputKeycode()` ch41 encoding
  `Keycode | ((Keycode^037)<<5) | (Keycode<<10)`, pre-loop + in-loop
  dial state machine.
- Oracle: stock `yaUplinkBlock1.c` linked VERBATIM in `--batch` mode
  (fake `ncurses.h` — ncurses headers ABSENT here; send/usleep/
  CallSocket shimmed). Full 36-line keystroke stream 0-diff:
  `uplink_b1_stock_stream_diff`. Note the stock 8-byte send carries only
  the trailing FormIoPacket initialized (mask line commented out in
  stock); the capture decodes bytes [4..8).
- Skipped (GUI, named): the interactive ncurses branch (`initscr`/
  `getch`; batch mode is the deterministic path), `--port` parsing.

## yaDEDA — non-GTK core DONE; rest of app document-skipped

- `callbacks.c` holds the whole deterministic core: keypad FSM
  (`ProcessDigit` per-key position legality, `OperatorError`, all
  `on_Key*` handlers incl. the `NumOutPacket=10` "CLR not pressed"
  sentinel and the READOUT-after-HOLD revival), the DEDA shift-out path
  (type 040 discrete → ch7 nibble, ch5 READ OUT/ENTR release, 1 s
  virtual-clock timeout → 0x0f fill), and telemetry in (type 027 nibbles
  → 9-packet → 3-digit/sign/5-digit display; in-packet timeout resets).
- Ported in `src/deda.rs`; the `my_gtk_image_set_from_file` HalfSize
  basename scan is ported as `half_size_insert_point`. GTK widget
  plumbing = `DedaEvent::Image` (basename observable).
- Oracle: stock `callbacks.c` compiled VERBATIM against fake `gtk/gtk.h`
  (gtk+-2.0 ABSENT on this machine — `pkg-config --exists gtk+-2.0` →
  GTK2_NO; same typedef-shim precedent as `dsky-rs/oracle/cfg_oracle.c`),
  times()/sysconf()/send() renamed via -D. Two goldens 0-diff:
  `deda_stock_stream_diff` (entry/ENTR/shift-out/telemetry/timeouts/
  OPR-ERR/overflow/READOUT+HOLD) and `deda_halfsize_stock_stream_diff`
  (h-prefix scan).
- Document-skipped (pure GTK app shell, named evidence): `main.c`
  (gtk_init/socket connect loop), `interface.c` + `hCreateMainWindow.c`
  + `support.c` (glade window/widget/pixmap machinery), `Backtrace.c`
  (crash printer). No further deterministic channel logic exists in them:
  every channel/telemetry path lives in `callbacks.c` (verified by
  reading all 6 files; only callbacks.c references FormIoPacketAGS /
  OutputData / ActOnIncomingIO).
- Not ported from callbacks.c: `LocateWidgets`/`ClearTheDisplay` widget
  lookups (NULL-widget semantics), `ShowPackets` malformed-packet hex
  dump (oracle feeds only well-formed packets), the win32 `times()`
  shim, `--relative-pixmaps` prefix switch (prefix invisible to the
  basename-capturing oracle; basename semantics covered).

## Engine co-run tier — why not used here

All three peripherals are socket clients OUTSIDE the AGC (they push
packets to yaAGC over TCP like yaDSKY does), unlike the in-engine
downrupt/dsky Cell-routing peripherals: no `cpu.write_io` channel writes
exist in the stock sources, so the correct differential tier is the
yaAGC/AGS packet-stream 0-diff above (sw-120 `O <ch> <val>` output-twin
contract), not a scripted CPU co-run.

## Mutation kills (sw-139)

8/8 first-pass KILLED (rc=101 + exact `... FAILED` line each), log:
`~/.hermes/cache/scratch/logs/sw139_poison.log` —
aca3_new31_mask, aca3_deadzone, uplink_encode, uplink_map,
deda_sign_slot, deda_entr_word, deda_shift_fill, deda_timeout;
post-restore solo run GREEN rc=0, `git diff --exit-code` clean.
