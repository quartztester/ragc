# H5 language-coverage extension notes (#48 row 15, wave sw-153-h5ext)

Six new fixtures (proc_valname, arr2d_ops, char_ops, goto_if, arith_edge,
exit_label) authored in-repo 2026-12-15; provenance.tsv rows say so (no
external fetch, hence `authored-here` in the commit column). Grammar oracles:
in-tree `yaHALMAT2/src/tests/hal/` corpus (243 stock cases) + HALSFC PASS1
reports; nothing here is invented syntax — every construct appears verbatim
or by direct analogy in a stock fixture, and every file compiles rc=0 through
the stock PASS.REL32V0 HALSFC in the oracle.

Deck-gap record: zero candidates dropped — all six compiled after the
grammar fixes below. Grammar facts learned the hard way (PASS1 error codes,
useful for future fixture authors):

* `*` between scalars is ILLEGAL (E4: dot/cross product only); scalar
  multiply is juxtaposition (`R = V K + 1;`, per stock test_scalar_muldiv).
* Unary minus on a literal is ILLEGAL (P8 at `-7`); use a declared symbol
  or `0 - X`.
* `INTEGER / INTEGER` promotes to SCALAR — no integer truncation division
  (`7 / 2` prints 3.5000000E+00). arith_edge pins that observed truth.
* M$/S$ lines are strictly columnar: an S subscript must start at
  (operand token end + 1) and must not touch the next token's column,
  else MS3 "S-LINE OVERLAPS M-LINE" cascades into DU1/P8 spurious errors.
  Column layout of stock test_array2d.hal is the reference.
* Name parameters use `PROCEDURE(IN) ASSIGN(OUT)` + `CALL P(IN) ASSIGN(OUT);`
  (stock test_examplen184.hal, Programming in HAL/S p.184); scalar formal
  `DECLARE`s inside the procedure observe value semantics — pinned by
  proc_valname (`A` unchanged by `R = V K + 1`).
* Labeled DO + `EXIT label` is stock syntax (test_exit_dfor_label.hal);
  plain `GO TO label;` is stock (test_bit_illegal_char.hal).

Goldens are byte-stable across 2 consecutive runs (rc, stdout, stderr); no
golden was hand-edited. check_all.py + check_provenance.py green over all
15 rows; corruption of a scratch copy flips check_provenance red (proven).
