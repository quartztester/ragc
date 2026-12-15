#!/usr/bin/env python3
# Oracle shim for the stock REPL dev-tools (arithmetic360/arithmeticIBM/
# lvdcMultiply --test, yaASMexpression --test-expressions).  Stock loops
# `while True: sys.stdin.readline()` and spins forever at EOF; this shim
# makes readline raise SystemExit(0) so the loop terminates deterministically
# at end-of-input, then runs the target script as __main__.
# Usage: python3 eof_exit.py <script.py> [script args...] < input
import runpy
import sys


_real_readline = sys.stdin.readline


def _exit_at_eof(*a, **k):
    s = _real_readline(*a, **k)
    if s == "":
        raise SystemExit(0)  # stock spins forever at EOF; end cleanly here
    return s


sys.stdin.readline = _exit_at_eof
sys.argv = sys.argv[1:]
runpy.run_path(sys.argv[0], run_name="__main__")
