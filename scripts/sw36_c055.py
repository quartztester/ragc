#!/usr/bin/env python3
"""sw-36: comment/whitespace-stripped section diff of the batch-5 roots'
home modules between Luminary131 and Comanche055 (shared-classification per
the ledger's rule: verbatim / alias-names-only / differs)."""
import re
import sys

PAL = "/home/erik/workspace/agc-tools-virtualagc"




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


GROUPS = [
    ("LUNAR_LANDING_GUIDANCE_EQUATIONS.agc", ["+AZ", "-AZ", "-EL", "+EL"]),
    ("DAP_INTERFACE_SUBROUTINES.agc", ["SETMAXDB", "CALLACCS"]),
    ("Q,R-AXES_RCS_AUTOPILOT.agc", ["TSNEXTS"]),
    ("P-AXIS_RCS_AUTOPILOT.agc", ["SKIPPAXS"]),
    ("LANDING_ANALOG_DISPLAYS.agc", ["DATAOUT"]),
    ("AOTMARK.agc", ["XMKRUPT"]),
    # cross-module name collision: SETMAXDB exists in Comanche055 only as
    # the DIFFERENT P40-P47 routine -> must classify DIFFERS, not shared.
    ("P40-P47.agc", ["SETMAXDB"]),
]
for LBL, labels in GROUPS:
    import os
    if not os.path.exists(f"{PAL}/Comanche055/{LBL}"):
        print(f"== {LBL}: COMANCHE-ABSENT module (all {len(labels)} labels: {labels})")
        continue
    lum = sections(f"{PAL}/Luminary131/{LBL}")
    com = sections(f"{PAL}/Comanche055/{LBL}")
    print(f"== {LBL}")
    for lab in labels:
        a, b = lum.get(lab), com.get(lab)
        if a is None or b is None:
            print(f"{lab}: MISSING (lum={a is not None} com={b is not None})")
            continue
        ta = [" ".join(t) for t in a]
        tb = [" ".join(t) for t in b]
        if ta == tb:
            print(f"{lab}: verbatim ({len(ta)} lines)")
        elif [t.split()[:2] for t in a] == [t.split()[:2] for t in b] and len(a) == len(b):
            diffs = [(x, y) for x, y in zip(ta, tb) if x != y]
            print(f"{lab}: alias-names-only, {len(diffs)} operand-symbol diffs: {diffs[:4]}")
        else:
            print(f"{lab}: DIFFERS\n  L131: {ta}\n  C055: {tb}")
