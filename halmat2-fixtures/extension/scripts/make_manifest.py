#!/usr/bin/env python3
"""Assemble extension-corpus goldens + manifest.tsv from a build_goldens.py run."""
import glob, hashlib, os, re, shutil

G = os.environ.get("GOLDEN_OUT") or (os.environ.get("SCRATCH_ROOT", "/tmp") + "/extcorpus-goldens")
REPO = os.environ.get("REPO") or os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MAN = {
    "test_ext01_scale": (["test_ext01_scale.hal"], "STOS ITOI VTOV"),
    "test_ext02_init": (["test_ext02_init.hal"], "TINT MINT NINT"),
    "test_ext03_cmp": (["test_ext03_cmp.hal"], "CGT CNEQ CNGT CNLT INEQ INGT SNLT BNEQ"),
    "test_ext03b_cmpv": (["test_ext03b_cmpv.hal"], "VEQU VNEQ MEQU MNEQ"),
    "test_ext04_neg": (["test_ext04_neg.hal"], "MNEG MSUB VNEG"),
    "test_ext04c_products": (["test_ext04c_products.hal"], "MSPR MTRA VSPR MVPR VMPR VVPR"),
    "test_ext05_exp": (["test_ext05_exp.hal"], "SEXP"),
    "test_ext06_subbit": (["test_ext06_subbit.hal"], "STOQ BTOQ CTOQ"),
    "test_ext07_shape": (["test_ext07_shape.hal"], "ISHP"),
    "test_ext08_term": (["test_ext08_term.hal"], "TERM"),
    "test_ext09_loops": (["test_ext09_loops.hal"], "CFOR AFOR"),
    "test_ext10_percent": (["test_ext10_percent.hal"], "PMHD PMAR PMIN"),
    "ext11_pair": (["test_ext11a_pool.hal", "test_ext11b_prog.hal"], "CDEF"),
}
EXPECT39 = set("TINT MINT CDEF ISHP SEXP BTOQ STOQ STOS VSPR VTOV CFOR MVPR AFOR BNEQ "
               "CGT CNEQ CNGT CNLT CTOQ INEQ INGT ITOI MEQU MNEG MNEQ MSPR MSUB MTRA "
               "NINT PMAR PMHD PMIN SNLT TERM VEQU VMPR VNEG VNEQ VVPR".split())


def sha(path):
    return hashlib.sha256(open(path, "rb").read()).hexdigest()


rows, gaps = [], set()
for fx, (srcs, ops) in MAN.items():
    d = os.path.join(G, fx + "_r2")
    stem = "g" if os.path.exists(d + "/g.stdout") else fx
    shutil.copy(f"{d}/{stem}.stdout", f"{REPO}/goldens/{fx}.stdout")
    shutil.copy(f"{d}/{stem}.stderr", f"{REPO}/goldens/{fx}.stderr")
    rc = re.search(r"rc=(\S+)", open(d + "/runlog.txt").read())
    rc = rc.group(1) if rc else "?"
    disasm = set(re.findall(r"0x[0-9A-F]+ ([A-Z]+)", open(f"{d}/{stem}.disasm").read()))
    gaps |= set(ops.split()) - disasm
    argv = ("HALSFC <src>; timeout 60 yaHALMAT2 halmat.bin" if len(srcs) == 1
            else "HALSFC per unit in own dir; timeout 60 yaHALMAT2 @list")
    rows.append("\t".join([fx, "+".join(srcs), argv, "PASS" if rc == "0" else "FAIL", rc,
                           sha(f"{REPO}/goldens/{fx}.stdout"),
                           sha(f"{REPO}/goldens/{fx}.stderr"), ops]))

hdr = ("fixture\tsources\targv_schema\tresult\trc\tstdout_sha256\tstderr_sha256\t"
       "contributed_opcodes")
open(f"{REPO}/manifest.tsv", "w").write(hdr + "\n" + "\n".join(rows) + "\n")
new = set()
for _, (_, ops) in MAN.items():
    new |= set(ops.split())
print("rows:", len(rows), "new opcodes:", len(new))
print("set == expected39:", new == EXPECT39, "| gaps:", sorted(gaps) or "none")
