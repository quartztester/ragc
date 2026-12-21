# oracle-include/ — shared fake header shims for the C oracle builds

Fake wx/GTK/SDL/ncurses/Allegro headers so pinned stock VirtualAGC sources
compile VERBATIM on boxes without those GUI dev packages (see each crate's
oracle/build.sh header comments). Consolidated from the three per-crate
`oracle/include/` trees (issue #55 item 3); md5sum census 2026-12-21 proved
these 16 headers byte-identical wherever they were duplicated:

- `wx/*.h` (12: file, filename, image, intl, joystick, sizer, spinctrl,
  stdpaths, textfile, timer, utils, wx) — every one is the single line
  `#include "_shim.h"`; shared by dsky-rs, dskyb1-rs and/or ragc-periph.
- `SDL.h`, `allegro.h`, `gtk/gtk.h`, `ncurses.h` — identical between
  dskyb1-rs and ragc-periph.

Build scripts pass `-I<repo>/oracle-include` FIRST, then the crate's own
`oracle/include` (per-crate leftovers). The forwarded `_shim.h` still
resolves per-crate: quoted include misses in this dir, then hits the
crate's own `-I` dir.

## Conflicting same-name headers kept per-crate (NOT merged)

- `wx/_shim.h` — three DIFFERENT variants, one per crate, each extended
  for that crate's widget surface (dsky-rs 486 lines: yaDSKY2 DSKY +
  wxLabelCapture; dskyb1-rs 399 lines: yaDSKYb1 tagged-bitmap widgets;
  ragc-periph 435 lines: yaPanel probe hooks wxShimDCW/DCH/wxShimLastPanel
  per sw-145). Merging would break the crate whose surface is missing.
  Kept: `dsky-rs/oracle/include/wx/_shim.h`,
  `dskyb1-rs/oracle/include/wx/_shim.h`,
  `ragc-periph/oracle/include/wx/_shim.h`.
- dsky-rs-only wx headers (app, datetime, dcbuffer, event, events, filefn,
  glade, longlong, settings, stopwatch, tooltip, validate — each also
  `#include "_shim.h"`) stay in `dsky-rs/oracle/include/wx/`: no other
  crate names them, so sharing buys nothing.
