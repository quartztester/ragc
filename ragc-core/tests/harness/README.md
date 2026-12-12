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

Rope provenance (C055): Comanche055.binsource from the public-domain
virtualagc tree (yaYUL-assembled first draft of the Comanche 055 source,
bank-checksum-proofed) converted with Tools/oct2bin. The converted binary
is sha256 2ba31de9291cd10fb351a64d261bae8514a1cb75b4651bfa6a135dfa821a2d79; the ragc-side copy is
ragc-ropes/res/COMANCHE055.ROM (same 36 x 1024-word file layout the stock
loader consumes, bank order 2,3,0,1 per agc_engine.c:172-217).

Dump contract (sw111): one line per Z-changing agc_engine call,
`pc A L Q EB FB` (%05o entry-Z masked to 0o7777, A/L/Q masked 0o77777,
EB/FB %06o). Golden fixtures live in ../golden/.
