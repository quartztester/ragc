# sw-113 stock-yaAGC oracle harnesses

These are the STOCK-side halves of the co-runs asserted by the ragc tests
in this directory's parent. They compile against an unmodified yaAGC
checkout (virtualagc `yaAGC/`), with the dump gate living in the harness
(not the engine):

    gcc -O1 -I<yaAGC-dir> -o c055_dump c055_dump.c \
        <yaAGC-dir>/agc_engine.c <yaAGC-dir>/NullAPI.c -lm
    ./c055_dump Comanche055.bin 200000 > c055_yaagc.txt   # stdout = dump

    gcc -O1 -I<yaAGC-dir> -o tc_probe tc_probe.c \
        <yaAGC-dir>/agc_engine.c <yaAGC-dir>/NullAPI.c -lm
    ./tc_probe > sw113_tc_stock.txt                        # issue #45 vectors

l099_dump.c is the same generic dump gate compiled under a second name for
the sw-114 Luminary099 fourth rope:

    gcc -O1 -I<yaAGC-dir> -o l099_dump l099_dump.c \
        <yaAGC-dir>/agc_engine.c <yaAGC-dir>/NullAPI.c -lm
    ./l099_dump Luminary099.bin 200000 > l099_yaagc.txt

c055_key_harness.c is the c055 launch-checklist key-campaign co-run
(200k warm-up, ch30 seed, V37E01E keys one per 30k, ch32 PRO press/
release, 3M tail; NIGHT WATCHMAN neutralized per its own comment):

    gcc -O1 -I<yaAGC-dir> -o c055kh c055_key_harness.c \
        <yaAGC-dir>/agc_engine.c <yaAGC-dir>/NullAPI.c -lm
    ./c055kh COMANCHE055.bin > run1.out

ragc twin: ../c055_oracle_dump.rs `keys_campaign` (--ignored; emits the
same contract to /tmp/keys_ragc.txt, CH10 trace omitted). Observed
(verdict pinned in the twin's doc header): byte-identical modulo the
+-1-retire grant-phase class; the post-PROG MODECADR stall storm
(TC 0 <-> TC 1602 ping-pong, blank digit display) is stock Comanche055
behavior on idle channels — IMU sector I/O never completes, MODECDR
sleeps at STALL (IMU_MODE_SWITCHING_ROUTINES.agc:815-836).

l116_dump.c is the same dump gate for the sw-115 Luminary116 fifth rope:

    gcc -O1 -I<yaAGC-dir> -o l116_dump l116_dump.c \
        <yaAGC-dir>/agc_engine.c <yaAGC-dir>/NullAPI.c -lm
    ./l116_dump Luminary116.bin 200000 > l116_yaagc.txt

Rope provenance (L116): Luminary116.binsource from the public-domain
virtualagc tree (octal listing of the Luminary 116 executable, pages
1581-1724; Tesseract-OCR'd, parity/bank-checksum-corrected, then proofed
with ProoferBox.py per the file header; all 36 bank checksums verified by
Tools/oct2bin, exit 0, no residual errors). Converted binary sha256
97e3889303728577aa13bec11117a9ff2469bd6f5a74a8a98af841b51ba1fba4, stored
as ragc-ropes/res/LUMINARY116.ROM (36 x 1024-word layout, bank order
2,3,0,1 per agc_engine.c:172-217). ragc is 0-diff vs stock across the
full 200k-retire stream on first run (golden
sw115_l116_yaagc_200k.txt, sha256
126a3eb7c09a454c14a191bf4730717ec41eb76417e57beeb1f25a342a3a128a) —
no engine fixes were needed; the L116 lineage runs entirely inside the
walls already fixed for L099/C055.

Rope provenance (L099): Luminary099.binsource from the public-domain
virtualagc tree (octal listing of the Luminary 099 executable, pages
1590-1733; all 36 bank checksums verified by Tools/oct2bin; octally
identical to the independently OCR'd and fully proofed AP11ROPE.binsource
in the same directory). Converted binary sha256
1f5326e038de5b741b2f27b01ec949dbd688cf1906994e997402587c8628f40e, stored
as ragc-ropes/res/LUMINARY099.ROM (same 36 x 1024-word layout, bank
order 2,3,0,1 per agc_engine.c:172-217).

Rope provenance (C055): Comanche055.binsource from the public-domain
virtualagc tree (yaYUL-assembled first draft of the Comanche 055 source,
bank-checksum-proofed) converted with Tools/oct2bin. The converted binary
is sha256 2ba31de9291cd10fb351a64d261bae8514a1cb75b4651bfa6a135dfa821a2d79; the ragc-side copy is
ragc-ropes/res/COMANCHE055.ROM (same 36 x 1024-word file layout the stock
loader consumes, bank order 2,3,0,1 per agc_engine.c:172-217).

Dump contract (sw111): one line per Z-changing agc_engine call,
`pc A L Q EB FB` (%05o entry-Z masked to 0o7777, A/L/Q masked 0o77777,
EB/FB %06o). Golden fixtures live in ../golden/.

sw-114 outcome: L099 reaches full 200k-retire 0-diff
(golden/sw114_l099_yaagc_200k.txt, sha256
8dd958b880e8be23c80079a9eb9428c5e709aebb485b82f49936fa857ab1b4ca —
byte-identical to the ragc stream, `cmp` clean against a fresh
stock-engine rebuild). The first L099 run needed three engine fixes,
each re-verified against the three existing goldens:

1. INDEX register-source loading applies stock OverflowCorrected
   (agc_engine.c:1043-1047, 2851-2862, 2884-2892), plain INDEX masks
   its operand to 10 bits, and INDEX performs NO editing read-back
   (pure `*WhereWord` read; ragc's fetch-side check_editing wrote
   phantom normalized values into cells 0o20..0o23). Wall @640/@2411.
2. The INDEX fold into the instruction word at fetch replicates
   OC(AddSP16(SE(IndexValue), SE(*WhereWord))) exactly
   (agc_engine.c:2472-2475, SignExtend :1000-1004, AddSP16 :1142-1152):
   ragc's plain s15_add disagreed by +-1 for bit15-set operands.
   Wall @1343.
3. Cells 0o32..0o60 (CDU/OPT/PIPA/RHC/INLINK/OUTLINK/ALTM) are plain
   Erasable[0] cells in the engine (FindMemoryWord :2444-2447 +
   Assign :879-883); the hardware side-effects ride on channel events
   only. ragc dropped writes to them and returned synthesized zeros.
   Wall @585->1343 (TS 0052 -> CA 0052 pair).


## sw-178 demo-rope tier: TicTacToe + GamePack triage

Rope provenance (TicTacToe): `TicTacToe/MAIN.agc` (upstream 357ffb6)
assembled by the stock C yaYUL, plain flow
`yaYUL --unpound-page MAIN.agc >MAIN.agc.lst` (rc=0; no EXTRA_YAYUL_ARGS,
the Makefile itself is stock).  Output MAIN.agc.bin, sha256
75ac8b91d75fe6536327c905942fceaba2bdc79130c7f9113df0938c3bb5ec2e
(73,728 B, 36 x 1024 BE words, lsb parity, file order 2,3,0,1,4.. —
yul emits the agc_load_binfile order natively, so
ragc-ropes/res/TICTACTOE.ROM is the yul output byte-verbatim).  Gate:

    gcc -O1 -I<yaAGC-dir> -o ttt_dump ttt_dump.c \
        <yaAGC-dir>/agc_engine.c <yaAGC-dir>/NullAPI.c -lm
    ./ttt_dump TICTACTOE.ROM 12225 > sw178_tictactoe_s12225.txt

ragc is 0-diff across the window on first run (ragc-core
`tests/ttt_oracle_dump.rs`, golden `sw178_tictactoe_s12225.txt`).
Window = maximal byte-exact prefix: at retire index 12225 (dec) a
periodic RUPT is granted — stock at the fetch boundary after pc=04162
(ZRUPT shows 04164), ragc one retire later (after 04164, shows 04165);
both then walk the identical 04000 power-up reboot (the game vector table
at 04000 boots off any restart entry).  Same already-documented class as
the sw109 header's "remaining ExtraDelay / instruction-phase grant drift"
lead — first rope where the idle loop exposes it; new bug candidate for
the timer-semantics work item, NOT silently windowed away (this note is
the pin).

Documented skips (Contributed/GamePack, verdict: dialect-incompatible,
no stock-toolchain golden):
* `agcgames_f.asm`, `memgame_e.asm`, `tic_e.asm` are John Pultorak
  simulator `.asm` format, stock-for-name only.  Stock yaYUL at 357ffb6
  fatals on all three (872 / 45 / 39 errors respectively):
  (1) comment markers are `;` in column 1 and bare prose header blocks
  ("Version:", "Author:", ...) with no comment marker at all — yaYUL
  comments are `#` and wants no undelimited prose; (2) `DS` storage
  pseudo-op is not in yaYUL's Block-II reserved set (35x / 27x).
  `agcgames_f` additionally assumes the Luminary EXEC system context
  (PROGRAM 77 / EXEC job+task chains, "P77") — it is an EXEC fragment,
  not a standalone bootable rope, so even a dialect-translated listing
  needs a host Luminary image to run.  Skips here are final per the
  sw-178 brief (add clean-assembling only); translation = new port
  work, out of scope.
