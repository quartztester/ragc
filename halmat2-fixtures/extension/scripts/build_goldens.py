#!/usr/bin/env python3
"""Golden builder for the halmat2 extension corpus (sw-151).
Per fixture: two fresh compile+run cycles; compare stdout/stderr/rc bytes.
MISMATCH -> third cycle to classify stable-vs-flake. Emits summary JSON.
"""
import subprocess, os, glob, json, hashlib, shutil
_scratch = os.environ.get("SCRATCH_ROOT", "/tmp")
W=os.environ.get("WORK_DIR", _scratch+"/extcorpus-work"); G=os.environ.get("GOLDEN_OUT", _scratch+"/extcorpus-goldens")
shutil.rmtree(G, ignore_errors=True); os.makedirs(G)
SINGLES=["test_ext01_scale","test_ext02_init","test_ext03_cmp","test_ext03b_cmpv",
 "test_ext04_neg","test_ext04c_products","test_ext05_exp","test_ext06_subbit",
 "test_ext07_shape","test_ext08_term","test_ext09_loops","test_ext10_percent"]
PAIR=("test_ext11a_pool.hal","test_ext11b_prog.hal","ext11_pair")
def h(p): return hashlib.sha256(open(p,'rb').read()).hexdigest()[:16] if os.path.exists(p) else "absent"
def cycle(name, r, is_pair=False):
    d=f"{G}/{name}_r{r}"; os.makedirs(d, exist_ok=True)
    if is_pair: cmd=[W+"/run_pair.sh", f"{W}/src/{PAIR[0]}", f"{W}/src/{PAIR[1]}", d, "g"]
    else: cmd=[W+"/run_one.sh", f"{W}/src/{name}.hal", d, "g"]
    out=subprocess.run(cmd,capture_output=True,text=True).stdout
    rc=[l for l in out.splitlines() if l.startswith("rc=") or "HALSFC-FAIL" in l]
    open(f"{d}/runlog.txt","w").write(out)
    return rc[0] if rc else "NORC"
summary={}
jobs=[(n,False) for n in SINGLES]+[(PAIR[2],True)]
for name,isp in jobs:
    r1=cycle(name,1,isp); r2=cycle(name,2,isp)
    def key(r): 
        d=f"{G}/{name}_r{r}"; tag="g"
        return tuple(h(f"{d}/g.{s}") for s in ("stdout","stderr"))
    stable = (r1==r2) and key(1)==key(2)
    status="STABLE"
    if not stable:
        r3=cycle(name,3,isp)
        stable = (r2==r3) and key(2)==key(3)
        status = "STABLE-FAIL-AFTER-RERUN" if stable else "FLAKE"
    d=f"{G}/{name}_r2"
    summary[name]={"rc_run1":r1,"rc_run2":r2,"status":status,
        "stdout_sha":h(f"{d}/g.stdout"),"stderr_sha":h(f"{d}/g.stderr")}
    print(name,status,r1,r2,flush=True)
json.dump(summary,open(f"{G}/summary.json","w"),indent=1)
