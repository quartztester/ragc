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

---

## sw-157-negwrap: 2-D below-extent subscript behavior (negwrap)

`test_negwrap.hal` (added by sw-157-negwrap) probes out-of-extent subscripts
on a 2-D `ARRAY(2,3)` via the `$` subscript syntax, using INTEGER variables
whose runtime values fall below-extent (0 and -1) and above-extent (3, 4).

Stock-oracle observed behavior (golden `goldens/negwrap.stdout`):

* Below-extent (row or col <= 0): CLAMPED to 1 on that dimension (interp.c
  7788-7789: `if (r < 0) r = 0;`), so `A$(I,ONE)` and `A$(ONE,I)` with I=0
  both land on element (1,1)=11; a write to a below-extent subscript writes
  element (1,1) too (A11 observes 99).
* Above-extent (row 4 or col 4 on a 2x3): the flat offset wraps modulo
  element_count (6) — row 4 -> element 1, col 4 -> element 4 — matching the
  1-D `offset %= base->element_count` at interp.c 7802.

This pins the "wrap via MOD element-count" claim (interp.c 7789-7802) for
the above-extent direction only; the below-extent direction in stock is
CLAMP, not wrap, and is now golden-locked. Zero/out-of-extent LITERAL subscripts are unreachable
in-language (PASS1 aborts: SR4 "INDEX VALUE ... LESS THAN 1" for literal 0,
SR3 for above-extent literals — verified), so the clamp branch is only
reachable via INTEGER-variable subscripts computed at run time.
