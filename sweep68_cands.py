#!/usr/bin/env python3
"""Sweep: unported Luminary131 labels -> rom_locate --symtab selfcheck -> rank."""
import re, subprocess, sys, os

REPO = "/home/erik/.hermes/cache/scratch/ragc-sw68"
PAL = os.path.expanduser("~/workspace/agc-tools-virtualagc/Luminary131")

src = open(REPO + "/scripts/porting_ledger.py").read()
ns = {}
exec(compile(src.split("if __name__")[0], "ledger", "exec"), ns)
PORTED = set(ns["PORTED"])
OPS = ns["OPS"]
PSEUDO = ns["PSEUDO"]

# DEFER/SUBSUMED-named labels from ledger comments = skip list
skip = set()
for line in src.splitlines():
    if line.strip().startswith("#"):
        for tok in re.findall(r"\b[A-Z][A-Z0-9/+,]{2,}\b", line):
            for part in tok.split(","):
                for p in part.split("/"):
                    if p in ("DEFER", "DEFERRED", "SUBSUMED", "SKIPPED", "SW", "S",
                             "ROM", "PAL", "RUST", "TEST", "TC", "TS", "Q", "A", "B",
                             "XCH", "INDEX", "AD", "CS", "CA", "P51", "P52", "P53",
                             "P20", "P25", "CM", "LM", "AGC", "R29", "T3RUPT", "T4RUPT",
                             "DANZIG", "MPAC", "BANK_IDX_REF", "FBANK", "EBANK", "BBANK",
                             "EXTEND", "DXCH", "DCS", "LXCH", "TCF", "RESUME", "EXIT",
                             "CADR", "DSALMOUT", "DSKY", "SYM", "OK", "FAIL", "NOT",
                             "IN", "AND", "OR", "THE", "FIX", "EQU", "OCT", "DEC",
                             "CONSTANT", "SETLOC", "BANK", "COUNT", "VERB", "VERBS"):
                        continue
                    if p.startswith("V") and p[1:].isdigit():
                        continue
                    skip.add(p)

def code_labels(path):
    """col-1 labels with an opcode body; returns {label: (line, section_lines)}"""
    lines = open(path).read().splitlines()
    out = {}
    labels = []
    for i, l in enumerate(lines):
        if not l or l[0].isspace() or l.startswith("#"):
            continue
        name = l.split("#")[0].split()[0] if l.split("#")[0].split() else None
        if name and not name[0].isdigit() or (name and name[0].isdigit()):
            parts = l.split("#")[0].split()
            if len(parts) >= 2 and parts[1].rstrip("$*").upper() in OPS:
                labels.append((name, i))
            elif len(parts) == 1:
                # label-only line: check next non-blank
                for j in range(i + 1, min(i + 3, len(lines))):
                    body = lines[j].split("#")[0]
                    if body.strip():
                        p2 = body.split()
                        if not lines[j][0].isspace() and len(p2) >= 2 and p2[1].rstrip("$*").upper() in OPS:
                            labels.append((name, i))
                        break
    # section size: lines with code until next col-1 label
    for k, (name, i) in enumerate(labels):
        end = labels[k + 1][1] if k + 1 < len(labels) else len(lines)
        n = sum(1 for l in lines[i:end] if l.split("#")[0].strip() and not l.split("#")[0].strip() in (name,))
        out[name] = (i + 1, n)
    return out

# all unported labels across modules, with source line + size
all_lbl = {}
for f in sorted(os.listdir(PAL)):
    if not f.endswith(".agc") or f in ("MAIN.agc",):
        continue
    for name, (line, n) in code_labels(os.path.join(PAL, f)).items():
        if name in PORTED or name in skip:
            continue
        all_lbl[name] = (f, line, n)

CULLED = set("""AUG3 LASTSEG PIPUSE1 ONEBASE EXBRAK DGOODCHK EIGHTEEN NEGTHRST LOOPRATE ISWCALL SWCALL STMIN USPRCADR SOPTION DSPCOM3 NVCOM SENDID DO1 NET INTLZE MANUOFF JETSOFF PRODUCT DSP2DEC SGNCOM ABCLOAD CGOTO TIX LODNNTAB SFRUTMIX CHKVISFZ ENDNMTST LONGGYRO NEWLIST DSPFMEM PFAILOK ABLOAD NVSUBSY1 XCHSLEEP DOWNFLAG DECDSP DSPA R04X R04L ENDNUM QUIKDSP MAKEPRIO NVMONOPT DSPCOM2 ENTPASHI SCALDONE ALLDC OC SOPT OKTOPLAY PUTNORM LANDISP STORTORK BITSOFF SIGN SQRT DDV BDDV T4RUPT VMEASCHK MKREJ SIDLOOP LEFTNCOM NOUNTEST SENDPULS P2CHK POSGN P62-P72A IFLEGAL SIGNTEST UPEND72 V37RET TSTAB DSPDCGET GOTOERS GENSHFT2 SAVEOCR XMIN 2EBANK E134567B P32 P32A P34 P34A P36A P40 P40A P42 P42A P44 P44A P46 P46A P48 P50 P50A P52 P54 P54A P56 P56A P58 P58A P60 P60A P62A P64A P66A P68A P70A P72A 1-NETMIN FAIL- DSPB DSPC DSPDC2NR DSPDECWD DSPDECNR SAVELOC STILLRCS ALTROUT LASTLDT UNZ2 IMUZERO2 ISSWON TURNON VBPROC 27TO30 MODESLP TCGETCAD COARS CHANBITS NOUN INTERPRETX RVQ GENSCL POWRSERS ACOSSHR RR1AXIS CHECKP TEMPOK DOT6RUPT EXIT ENDTSLC ZEROANS RIGHT- DPMODE AFTRGUID NEWPHASE PREGUIDE WHATDISP WHATGUID OKTOCOPY V SC1 MIXNN2 DSPMMJB MAKEMARK ENTER RECAL1 DCTSTCYC LEGALTST PRSHRTMP LASTOK CONTINU R02BOTH IRIGX IRIGY IRIGZ IMUPULSE 5BLANK1 MOVEACSM FLASHSUB RELDSP1 VBRQEXEC V1STO2S 2V1STO2S DSPDECVN CHANDSP GOQTRIMG TSSR GSHIFT DSQ BPL BUF DECSGN RROUT2 VARADAR DANZIG MPAC UP LODMIXNN FETCH2WD TJETLAW BLOAD CLOAD MASSMON EJ1 PRERRORS HIGATCHK PUTXY R29DODES GTS TIMEGMBL SPSRCS COMPTST1 NVSBWAIT ALL3DEC DFRNT DVCNTSET V82GOFLP TIMEDIDL ITSLIKEB CHKCORS RADIN SETUP70 2BLANK GRP2OFF NOVAC3 NOTPLAN N99LOOP +DOWN NUDIRECT ACCEPTWD DNDUMPI NEXTINSL NEXTINCL REDESMON CHEKBITS SETRRECR ERCOM N45PROC TSNUMBRT MONREPOS DECEND LOADLV P3XORP7X LRPOSOUT AGSINIT SHORTT SHORTV""".split())
for c in CULLED: all_lbl.pop(c, None)
for c in ("R61C+L1","MUNG?10","MUNG?11","1/PIPA"): all_lbl.pop(c, None)
cands = sorted(all_lbl)
print(f"# unported not-skipped: {len(cands)}", file=sys.stderr)
# batch rom_locate
res = subprocess.run([sys.executable, REPO + "/scripts/rom_locate.py", "--symtab"] + cands,
                     capture_output=True, text=True, cwd=REPO)
out = res.stdout
ok = {}
cur = None
for line in out.splitlines():
    m = re.match(r"^(\S+): bank (\S+) win (\S+) row (\d+) off (\S+) -> entry (\S+) \((.*)\) (SELFCHECK-\w+)", line)
    if m:
        cur = m.group(1)
        if m.group(8) == "SELFCHECK-OK":
            ok[cur] = (m.group(2), m.group(3), m.group(6), m.group(7))
rows = []
for name, info in ok.items():
    f, line, n = all_lbl[name]
    rows.append((n, name, f, info))
rows.sort()
for n, name, f, (bank, win, entry, via) in rows:
    if 15 <= n <= 30:
        print(f"{n:3d}  {name:12s} {f[:42]:42s} bank {bank} win {win} entry {entry} ({via})")
print(f"# SELFCHECK-OK total: {len(rows)}", file=sys.stderr)