# yaShuttle GUI + ported/ — EVIDENCE-SKIP memo (ragc #48 row 13, batch sw-150)

Non-module inventory closing out the two tiers the sw-149 recon flagged but did
not itemize: the GUI trees and `ported/`. Precedent: jWiz, batch 119
(`ragc-tools/NOTES.md:164-181`) — GUI/widget shells with no deterministic
compute surface are documented + skipped, not ported. No Rust, no goldens here.

All counts measured 2026-12-14 on the stock read-only tree
`~/workspace/virtualagc/yaShuttle` (`find | wc -l`, `wc -l`, `grep`).

## 1. GUI trees — EVIDENCE-SKIP (jWiz precedent)

| item | files | LoC | toolkit (evidence) | verdict |
|---|---|---|---|---|
| discretePanel/ (root+data, excl portview) | 273 total; 87 .py excl portview | 63,137 py (excl portview) | tkinter — discretePanel.py:37-38, manager.py:54-55; 9 root .py import tkinter | EVIDENCE-SKIP |
| discretePanel/portview.py | 1 | 6,030 | PyQt6 QOpenGLWidget + PyOpenGL raw GL — portview.py:223-225, 1981-1982 (48 QOpenGL/glTexImage/glGet hits) | EVIDENCE-SKIP |
| discretePanel/portview/ | 66 (64 .py, 1 .md, 1 .gitignore) | 14,226 py | offline asset pipeline (msfs_cgl.py, fetch_assets.py, pack_archives.py — MSFS CGL texture convert/pack) | EVIDENCE-SKIP |
| panelO6/ | 6 (4 .py + 2 .md) | 12,893 py | tkinter — panelO6.py:45; MEDS2.py, stsKeyboard.py, panelO6-paddle.py | EVIDENCE-SKIP |
| shuttleCrewInterface.py | 1 | 440 | OpenCV cv2+numpy — shuttleCrewInterface.py:95-96 (NOT tkinter) | EVIDENCE-SKIP |
| yaPASS.py | 1 | 116 | launcher wrapper; imports shuttleCrewInterface (yaPASS.py:19) | EVIDENCE-SKIP |
| root images (arrow.png, knob.png, MDU.jpg, "philips screw head.png", ShuttleKeyboard600.jpg) | 5 | 248 KB binary | GUI texture assets | EVIDENCE-SKIP |

discretePanel .py grand total = 83,393 LoC (63,137 + 6,030 + 14,226), tree
18 MB incl 10 encrypted/plain .7z data tapes (OI340700-OPS*, STS134/STS81
snapshots; 6.9 MB) + 117 files under data/ examples/ config/ textures/.

Why EVIDENCE-SKIP, per jWiz: these are widget shells + run orchestration.
Every code path terminates in a Tk/Qt/cv2 widget, a socket/subprocess to
yaGPC2, or a wall-clock-paced panel refresh — there is no stdout/stderr/
exit-code surface to diff against an oracle, and no input->output function a
golden could pin. The deterministic compute they display lives in yaGPC2/src
and is ported by the ledger's own tiers, not here.

Correction to recon carried forward (yashuttle-RECON/NOTES.md:87-91): the
toolkit is **pure tkinter + PyQt/PyOpenGL/cv2, NOT wx** —
`grep -rl "import wx" discretePanel panelO6 *.py` -> 0 hits. The only "wx"
grep hits are GLSL `vec4 wx` shader locals in discretePanel/portview.py
(4 substring hits, e.g. the spline shader at :2956-2958) and window-coordinate
locals in discretePanel/windowLayout.py:288-358. Second correction: recon's
"~53,000 py + 3,150 py portview/" undercounts the measured tree (actual 83,393
incl both portview trees) — direction only; the skip verdict is unaffected
because it rests on toolkit + absence of observable surface, not LoC.

One-line verdicts: discretePanel — EVIDENCE-SKIP (tkinter panel sim + run
orchestration, no deterministic core). portview (both trees) — EVIDENCE-SKIP
(Qt/OpenGL 3D viewport + its offline texture-asset pipeline). panelO6 —
EVIDENCE-SKIP (tkinter glass cockpit). shuttleCrewInterface.py —
EVIDENCE-SKIP (cv2 crew-input GUI driver). yaPASS.py — EVIDENCE-SKIP
(threaded launcher). images — EVIDENCE-SKIP (art assets).

## 2. ported/ — DATA / legacy-skip

`ported/` = exactly 203 files (recon §3 breakdown confirmed): **191 .py**
(38,677 LoC), **3 .json PASS-library data** (ported/ACCESS.json,
ported/ERRORLIB.json, ported/TEMPLIB.json), 2 .sh, 2 .md, 3 .hal
(ported/PASS1.PROCS/{HELLO,SIMPLE,TEST}.hal), 1 CURRENT
(ported/PASS1.PROCS/CURRENT), 1 .txt.

The 191 .py are the author's legacy dev-time Python port of HAL/S-FC PASS1
compiler tooling, explicitly superseded by HALSFC/ per ported/README.md:1
("Refer to the HALSFC/ folder instead"). Not a yaGPC2 port; no parity owed.

Consumers — verified by grep, nothing at runtime:
- `grep -rn "ported/" yaGPC2/src yaGPC2/Makefile` -> 0 hits; no `import
  ported`/`from ported` anywhere outside ported/ -> 0 hits;
  `grep "ACCESS.json|ERRORLIB.json|TEMPLIB.json" yaGPC2/src yaHALMAT2/src` -> 0.
- Test-side provenance only: yaGPC2/test/fixtures/build_hal_fixtures.sh:18,354
  reads ported/PASS1.PROCS/HELLO.hal as the provenance source of
  test/fixtures/hello.fcm (a fixture input, like "Source Code/" DATA);
  yaGPC2/test/test_gen_source_map.py:12 cites ported/sdfpkg/test_sdfpkg.py in
  a style comment only.
- yaHALMAT2/src/tests/run_all.sh:1275 and run_py_fixture.sh:10 invoke
  ported/PASS1.PROCS/HAL_S_FC.py — author-absolute paths
  (/home/rburkey/...), dev-time fixture generators, and yaHALMAT2 is its own
  #48 ledger row, out of scope here (recon:80).

One-line verdict: ported/ — DATA/legacy-skip: 3 PASS-library JSONs are pinned
data; 191 .py are superseded dev tooling with zero runtime consumers.

## 3. Ledger effect

Row 13 GUI + ported/ surface is now fully inventoried and dispositioned;
remaining port work on row 13 is exactly the yashuttle-RECON tier plan
(CPU core -> schedule/timing -> IOP -> halUCP -> discretes/models ->
ageharness). No new crates, no goldens from this batch.
