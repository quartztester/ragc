# ragc-ropes — Rope-Module Dump Library corpus (RAGC #48 row I, batch sw-152)

## What lives here

`testdata/ropedump/` vendors the stock `Rope-Module Dump Library/` verbatim:
all 57 `.bin` module dumps (606,208 B; the recon's "60 .bin, 976 KB" counted
the folder's README + 2 images too). `provenance.tsv` pins each dump:
`path  bytes  sha256  upstream  parity  what_it_is` (description one-liners
from the stock README; parity verdict measured, not assumed). Test-only: no
product code changed. Copies `cmp`-verified against the read-only stock tree
at copy time; sha256 re-proved by `tests/rope_dump_corpus.rs`.

`testdata/lm131r1/` vendors the stock `LM131R1/` folder verbatim (95 files: 88
`.agc` PAL listings, 63,871 LoC, + Makefile/annotations/logo/module-dump): LM131
Rev-1 Luminary PAL source drop, RAGC #48 **DATA** (recon53 row L1), pinned
per-file by its own `provenance.tsv` (`path bytes sha256 upstream loc
what_it_is`) and re-proved by `tests/rope_dump_corpus.rs::lm131r1_dump_matches_provenance`.

## The dump format (measured; pins in tests/rope_dump_corpus.rs)

* 16-bit **big-endian** words, whole banks of 1024 words (2048 B): BlockI
  modules dump 4 banks (8192 B), BLK2/AGC modules 6 banks (12288 B).
* "Hardware with parity": every **nonzero** word has odd 16-bit popcount;
  all-zero words are unused locations and carry even parity by design.
  44 dumps (clean + repaired) pass; **all 13 raw dumps named defective in
  their filename fail** — the poison-corpus goldens: 3 Sunrise raw dumps
  (`BadStrand7_BrokenCore167`, `BadStrand6Parity`, `BadBit2`), 4 Corona 261
  raw dumps, 5 Sunspot bad-diode raw dumps, 1 Retread `BadBits` raw dump.
* Stock README bit numbers are 1-based (`bit n == mask 1<<(n-1)` in the BE
  word); bit 15 (mask 0x4000) is the parity bit. Each raw defect dump is
  pinned word-for-word against its repaired twin: the diff set matches the
  README exactly (e.g. BadStrand6Parity = 273 words, every XOR 0x4000 —
  parity bit only; BadBit2 = 2238 words, every XOR 0x0002).

## Quirks kept verbatim

Two byte-identical pairs under different P/N (`2003053-061`≡`2003972-011`,
`2003053-181`≡`2003972-111`); `2003733-221_BlockI…` uses `_` not `-`; the
stock README header for `1003733-241` misnames the module B24 (the file is
B22).

## API gaps / follow-ons (this batch is data-only)

1. **No dump parser in ragc-ropes.** The crate is only full-rope statics
   (`[[u16; 1024]; 36]`, 73,728 B); these are 4-/6-bank partial-module files,
   so validation lives in test code. Follow-on: `fn load_module_dump(bytes)
   -> Result<[u16; N], ParityFault>` with `ParityFault { word_index, xor_mask }`
   so the yaagcb1/ropes poison harness can feed these dumps directly.
2. **res/*.ROM word format is mixed** — `RETREAD50.ROM` and `LUMINARY131.ROM`
   retain the dumps' hardware-parity format (every nonzero word odd-popcount)
   but `COMANCHE055/LUMINARY099/LUMINARY116/VALIDATION.ROM` are 15-bit
   parity-stripped words. A bank-selecting loader must normalize per rope;
   not assumed here.
3. Per `yashuttle-RECON/NEXT-BATCH.md` §1 row I these dumps are the intended
   **yaagcb1-rs/ropes poison corpus** (drop-in corrupt-ROM cases); the
   mutation harness itself belongs on that side, not in this crate.

## res/TICTACTOE.ROM (sw-178)

Stock-yaYUL output for upstream `TicTacToe/MAIN.agc` (virtualagc
357ffb6), assembled `yaYUL --unpound-page MAIN.agc`, sha256
75ac8b91d75fe6536327c905942fceaba2bdc79130c7f9113df0938c3bb5ec2e,
73,728 B.  Word format: yul-native 2-byte BE words, lsb = parity,
banks in file order 2,3,0,1,4.. — same lineage as
COMANCHE055/LUMINARY099/LUMINARY116 (15-bit + parity lsb, `from_be >>1`
in ragc-core rom.rs; the "mixed format" caveat above applies only to
RETREAD50/LUMINARY131).  Static: `TICTACTOE_ROPE`.  Consumed by
ragc-core `tests/ttt_oracle_dump.rs` (sw-178 demo tier).
