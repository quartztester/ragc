#!/usr/bin/env python3
"""Comment/whitespace-stripped section diff of DISPLAY_INTERFACE_ROUTINES
labels between Luminary131 and Comanche055 (shared-classification per the
ledger's rule: verbatim / alias-names-only / differs)."""
import re
import sys

PAL = "/home/erik/workspace/agc-tools-virtualagc"
LBL = "DISPLAY_INTERFACE_ROUTINES.agc"

LABELS = ["ENDOUT", "OKTOENT", "TERMATE", "PROCEED", "TIMECHEK", "MARKRET",
          "MARKOVER", "NORMRET", "MARSLEEP", "ISITPRIO", "REST", "ISITN00",
          "PERFCHEK", "GOANIDLE", "1STOR2ND", "LINUSCHR", "LOADITIS",
          "NVDSP1", "NV50DSP", "V50PASTE", "UNSETR1", "IMMEDRET"]

def lines(path):
    return open(path, errors="replace").read().split("\n")

def is_code(l):
    return l and l[0] not in " *#\t" and len(l.split()) >= 2

def sections(path):
    """label -> list of normalized code-line tokens until next col-1 label."""
    L = lines(path)
    out = {}
    i = 0
    for i, l in enumerate(L):
        if is_code(l):
            label = l.split()[0]
            body = []
            j = i
            while j < len(L):
                s = L[j]
                if j > i and is_code(s):
                    break
                if s and s[0] not in "#*" and s.strip():
                    # strip comment part
                    parts = s.split("#")[0]
                    toks = parts.split()
                    if toks:
                        body.append(toks)
                j += 1
            out[label] = body
    return out

def norm(body):
    # mnemonic + operand symbol, lowercase-insensitive; drop opcode-only diffs? keep raw
    return [" ".join(t[:2]) for t in body]

lum = sections(f"{PAL}/Luminary131/{LBL}")
com = sections(f"{PAL}/Comanche055/{LBL}")

for lab in LABELS:
    a, b = lum.get(lab), com.get(lab)
    if a is None or b is None:
        print(f"{lab}: MISSING (lum={a is not None} com={b is not None})")
        continue
    na, nb = norm(a), norm(b)
    if na == nb:
        # operand symbols equal too?
        ta = [" ".join(t) for t in a]
        tb = [" ".join(t) for t in b]
        if ta == tb:
            print(f"{lab}: verbatim ({len(na)} lines)")
        else:
            diffs = [(x, y) for x, y in zip(ta, tb) if x != y]
            print(f"{lab}: symbol-diffs {len(diffs)}: {diffs[:4]}")
    else:
        print(f"{lab}: DIFFERS\n  L131: {ta}\n  C055: {tb}")
