#!/usr/bin/env python3
# Mutation poison for lvdcasm-rs: flip one semantic constant/format at a time
# and require the golden suite to go red. KILLED = goldens caught it.
# Runs the whole sweep in a private mkdtemp copy with its own target dir,
# sequentially, killing the whole process group on timeout.
#
#   python3 oracle/poison.py            full sweep
#   ONLY=<id[,id]> python3 oracle/poison.py   subset (appends nothing; use for smoke)
#   SURVIVOR_CHECK=1 python3 oracle/poison.py  run only the known-equivalent mutant (must SURVIVE)
import os, shutil, signal, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
CRATE = os.path.dirname(HERE)
SCRATCH = os.environ.get("SCRATCH_ROOT", "/tmp/opencode/workspace/fleet")
TIMEOUT = int(os.environ.get("POISON_TIMEOUT", "600"))

# id, file, old (unique), new
MUTANTS = [
    ("oct-pack",   "src/state.rs", "(value << 2) & 0o77774", "(value << 1) & 0o77774"),
    # (was: equivalent-mutant replacement — see NOTES)
    ("hop-loc",    "src/state.rs", "(h.loc as i128) << 7", "(h.loc as i128) << 6"),
    ("nameless-key", "src/state.rs", "\"%o_%02o_%s\"", "\"%o_%02o_%o\""),
    ("exm-limit",  "src/emit.rs", "if a76 > 3 || a5 > 1 || a41 > 15", "if a76 > 2 || a5 > 1 || a41 > 15"),
    # (was: equivalent-mutant replacement — see NOTES)
    ("residual-bit", "src/emit.rs", "assembled |= (loc << 5) | (residual << 4);", "assembled |= (loc << 5) | (residual << 3);"),
    ("err-sep",    "src/emit.rs", "pyfmt(\"%d: %s\"", "pyfmt(\"%d!%s\""),
    # (was: equivalent-mutant replacement — see NOTES)
    ("nomem-msg",  "src/state.rs", "Error: No memory available at current location", "Error: No memory available here"),
    ("star-pos",   "src/emit.rs", "char_index(&r2, m + 3)", "char_index(&r2, m + 2)"),
    ("bci-us",     "src/emit.rs", "i_dollar].replace('_', \" \")", "i_dollar].replace('-', \" \")"),
    ("col-width",  "src/tables.rs", "let column_width = 38usize", "let column_width = 40usize"),
    ("summary-pad", "src/tables.rs", "Errors:                 %d", "Errors:                %d"),
    ("shl-one",    "src/emit.rs", "loc = 1 << (loc - 1);", "loc = 1 << loc;"),
    # ---- wave-2: defineMacros + standalone tools ----
    ("mac-zero-arg", "src/discover.rs", "map(|m| m.num_args == 0)", "map(|m| m.num_args <= 2)"),
    ("mac-space",  "src/lex.rs", "fields[1] == \"SPACE\" &&", "fields[1] == \"SPACE2\" &&"),
    ("pp-argquotes", "src/preprocess.rs", "format!(\"'{}'\", a)", "format!(\"\\\"{}\\\"\", a)"),
    ("expr-str-repr", "src/expr.rs", "Tok::Sym(s) => s.clone(),", "Tok::Sym(s) => format!(\"'{}'\", s),"),
    ("float-tiebreak", "src/pyfmt.rs", "wd.as_bytes()[l] == b'5'", "wd.as_bytes()[l] == b'6'"),
    ("ibm-round",  "src/ibm.rs", "0.5f64 + value * sys.max_fraction1()", "0.4f64 + value * sys.max_fraction1()"),
    ("ibm-shift",  "src/ibm.rs", "(25 - sys.mant_bits) + 1", "(24 - sys.mant_bits) + 1"),
    ("ibm-sxor",   "src/ibm.rs", "vi ^= 0o777777776;", "vi ^= 0o777777777;"),
    ("lvdcmul-const", "src/bin/lvdcMultiply.rs", "&[FmtArg::I(0o777777776)]", "&[FmtArg::I(0o777777777)]"),
    ("unop-op16",  "src/bin/unOP.rs", "if op == 0o16 {", "if op == 0o15 {"),
    ("unop-shf-mask", "src/bin/unOP.rs", "& 0o63", "& 0o77"),
    ("unhop-im",   "src/bin/unHOP.rs", "(hop >> 25) | ((hop & 0o3) << 1)", "(hop >> 25) | ((hop & 0o3) << 2)"),
    ("leftseq-cmp", "src/bin/leftSequence.rs", "if number < seq {", "if number <= seq {"),
    ("checkdup-syll", "src/bin/checkDuplex.rs", "sector as usize][1 - j]", "sector as usize][j]"),
    ("checkdup-report", "src/bin/checkDuplex.rs", "for m in [0i128, 2, 4, 6]", "for m in [0i128, 1, 4, 6]"),
    # ---- wave-3a: html tier ----
    ("html-va-sm", "src/html.rs", "if ctx.sym_data.contains(op) { \"va\" } else { \"sm\" }", "if ctx.sym_data.contains(op) { \"sm\" } else { \"va\" }"),
    ("html-span-tag", "src/html.rs", "<span class=\\\"%s\\\">%s</span>", "<span class=%s>%s</span>"),
    ("html-anchor-id", "src/html.rs", "<a id=\\\"%s\\\"></a>", "<a id=\\\"%s\\\">"),
    ("html-anchor-href", "src/html.rs", "<a href=\\\"#%s\\\">", "<a href=\\\"%s\\\">"),
    ("html-opcode-cla", "src/html.rs", "\"EXM\", \"CLA\",", "\"EXM\", \"CLA2\","),
    ("html-form-lhs", "src/html.rs", "else if opcode_s == \"FORM\" {", "else if opcode_s == \"FORMZ\" {"),
    ("html-form-anchor", "src/html.rs", "ctx.form_anchor.insert(k.clone(), pyfmt(\"a%d\"", "ctx.form_anchor.insert(k.clone(), pyfmt(\"f%d\""),
    ("html-alias-first", "src/html.rs", "hop_anchor[idx] = Some(pyfmt(\"a%d\", &[FmtArg::I(n as i128)]));", "if hop_anchor[idx].is_none() { hop_anchor[idx] = Some(pyfmt(\"a%d\", &[FmtArg::I(n as i128)])); }"),
    ("html-equalsH", "src/html.rs", "if op.starts_with(\"=H'\") {", "if op.starts_with(\"=Hx\") {"),
    ("html-flow-j", "src/emit.rs", "tail == \"J\"", "tail == \"Q\""),
    ("html-mo-esc", "src/emit.rs", "let mo_line = msg.replace('<', \"&lt;\");", "let mo_line = msg.replace('<', \"&gt;\");"),
    ("html-err-fe", "src/emit.rs", "if pre.starts_with(\"Error\")", "if pre.starts_with(\"Errer\")"),
    ("html-tra-wn", "src/emit.rs", "if n == lf.tra && field.starts_with('W') {", "if n == lf.tra && field.starts_with('w') {"),
    ("html-page-hr", "src/emit.rs", "if page_number > 0 {", "if page_number < 0 {"),
    ("html-tbl-pad", "src/tables.rs", "self.html_line.push_str(&pad);", "self.html_line.push_str(\" \");"),
    ("html-firsthr", "src/tables.rs", "if !first_page {", "if false && !first_page {"),
    ("html-tpl-footer", "src/main.rs", "h.footer = footer; // replayed at exit (H24)", "h.footer = String::new();"),
    # ---- wave-3b: macro-html sites (H5 anchor loop, H8/H10 macro branches) ----
    ("html-mac-anchor", "src/html.rs", "ctx.mac_anchor.insert(k.clone(), pyfmt(\"a%d\"", "ctx.mac_anchor.insert(k.clone(), pyfmt(\"m%d\""),
    ("html-mac-order", "src/html.rs", "for k in st.macros.keys() {", "for k in { let mut v = st.macros.keys().to_vec(); v.reverse(); v } {"),
    ("html-ma-symbol", "src/html.rs", "if let Some(a) = ctx.mac_anchor.get(op) {", "if let Some(a) = ctx.form_anchor.get(op) {"),
    ("html-mac-lhs", "src/html.rs", "else if opcode_s == \"MACRO\" {", "else if opcode_s == \"MACROZ\" {"),
    ("html-mac-op", "src/html.rs", "|| ctx.mac_anchor.contains_key(&opcode_s)", "|| false"),
    # ---- wave-4: flowchart generators (yaASMflowchart / flowchart2) ----
    ("fc1-shape-def", "src/bin/yaASMflowchart.rs", "(\"style=rounded\", \"\", \"shape=diamond height=1\", \"shape=parallelogram height=1\")", "(\"style=box\", \"\", \"shape=diamond height=1\", \"shape=parallelogram height=1\")"),
    ("fc1-idfmt",  "src/bin/yaASMflowchart.rs", "\"\\tn{:08}_{:03} [{}]\\n\"", "\"\\tn{:07}_{:02} [{}]\\n\""),
    ("fc1-yesno-msg", "src/bin/yaASMflowchart.rs", "\"Yes/No at line {} is not TMI/TNZ: {}\"", "\"Yes/No line {} is not TMI/TNZ: {}\""),
    # pins the stock quirk: duplicated-Y prints "Duplicated N"
    ("fc1-dupn-msg", "src/bin/yaASMflowchart.rs", "\"Duplicated N at line {} for Query\"", "\"Duplicated Y at line {} for Query2\""),
    ("fc1-unknown-msg", "src/bin/yaASMflowchart.rs", "Unknown directive {} in line \\\"{}\\\"", "Unknown directive {} in line {}"),
    ("fc1-port-s", "src/bin/yaASMflowchart.rs", "id0.push_str(\":s\");", "id0.push_str(\":s2\");"),
    ("fc1-hyphen", "src/bin/yaASMflowchart.rs", "i += 2; // hyphen stays in this chunk; break after it", "i += 1; // hyphen stays in this chunk; break after it"),
    ("fc1-font",   "src/bin/yaASMflowchart.rs", "{ \"inconsolata\" } else { \"courier\" }", "{ \"courier\" } else { \"inconsolata\" }"),
    ("fc1-qwidth", "src/bin/yaASMflowchart.rs", "format_text(n.text.as_deref().unwrap_or(\"\"), &n.heading, 12, self.left_justify)", "format_text(n.text.as_deref().unwrap_or(\"\"), &n.heading, 11, self.left_justify)"),
    # the duplicated-J startLine leak from printFlowchart's global lineNumber
    ("fc2-startline-leak", "src/bin/yaASMflowchart2.rs", "start_line = app.line_number;", "start_line = line_number;"),
    ("fc2-sdl-shape", "src/bin/yaASMflowchart2.rs", "\"shape=sdl_start peripheries=0\", \"shape=sdl_call peripheries=0\",", "\"shape=sdl_start2 peripheries=0\", \"shape=sdl_call peripheries=0\","),
    ("fc2-dec2",   "src/bin/yaASMflowchart2.rs", "decision_shape2: \"shape=diamond height=1.33 margin=0.1\",", "decision_shape2: \"shape=diamond height=1.5 margin=0.1\","),
    ("fc2-thru",   "src/bin/yaASMflowchart2.rs", "if heading.starts_with(\"THRU \") {", "if heading.starts_with(\"THRUZ \") {"),
    ("fc2-suffixA", "src/bin/yaASMflowchart2.rs", "prior.borrow_mut().key = Some(format!(\"{}A\", oldkey));", "prior.borrow_mut().key = Some(format!(\"{}B\", oldkey));"),
    ("fc2-nodeguard", "src/bin/yaASMflowchart2.rs", "if nodes.len() < 2 {", "if nodes.len() < 3 {"),
    ("fc2-fallthrough-one", "src/bin/yaASMflowchart2.rs", "node.borrow_mut().fallthrough = 1;", "node.borrow_mut().fallthrough = 2;"),
    ("fc2-selfloop-swap", "src/bin/yaASMflowchart2.rs", "if a0 == a1 {", "if false {"),
    ("fc2-err71-msg", "src/bin/yaASMflowchart2.rs", "\"Cannot interpret {} notation\"", "\"Cannot parse {} notation\""),
    ("fc2-help-text", "src/bin/yaASMflowchart2.rs", "Flowchart creator for properly marked-up LVDC source code.", "Flowchart creator for mark'd-up LVDC source code."),
    # known-equivalent control: a comment-only edit must SURVIVE (proves the
    # sweep reports survivors honestly)
    ("equiv-control", "src/emit.rs", "//! Pass 4: assembly + listing", "//! Pass 4: assembly & listing"),
]

def env_for(d):
    e = dict(os.environ)
    e["CARGO_HOME"] = os.environ.get("CARGO_HOME", os.path.expanduser("~/.cargo"))
    e["CARGO_TARGET_DIR"] = os.path.join(d, "target")
    e["RUST_TEST_THREADS"] = "1"
    # golden.rs scratch is $TMPDIR/lvdcasm-gold-<case>, a FIXED name: concurrent
    # sweeps sharing TMPDIR delete/rewrite each other's dirs mid-compare
    # (golden.rs:106 NotFound panic -> rc=101). Pin a per-sweep TMPDIR so only
    # the mutant under test can redden the suite.
    e["TMPDIR"] = os.path.join(d, "tmp")
    return e

def run_tests(root, env):
    p = subprocess.Popen(
        ["cargo", "test", "-j2", "--release", "--test", "golden"],
        cwd=root, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        preexec_fn=os.setsid)
    try:
        return p.wait(timeout=TIMEOUT)
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), signal.SIGKILL)
        p.wait()
        return "TIMEOUT"

def main():
    names = [m[0] for m in MUTANTS]
    # pre-flight: every anchor must be present exactly once
    for mid, rel, old, new in MUTANTS:
        txt = open(os.path.join(CRATE, rel)).read()
        n = txt.count(old)
        if n != 1:
            sys.exit("ANCHOR PRE-FLIGHT FAIL: %s appears %d times in %s" % (mid, n, rel))
    print("anchors OK: %d mutants" % len(MUTANTS))

    only = os.environ.get("ONLY", "")
    survivor_check = os.environ.get("SURVIVOR_CHECK") == "1"
    d = tempfile.mkdtemp(prefix="lvdcasm-poison-", dir=SCRATCH)
    root = os.path.join(d, "lvdcasm-rs")
    shutil.copytree(CRATE, root, ignore=shutil.ignore_patterns("target"))
    env = env_for(d)
    rc = run_tests(root, env)  # build once; green baseline
    if rc != 0:
        shutil.rmtree(d, ignore_errors=True)
        sys.exit("BASELINE NOT GREEN (rc=%r)" % rc)
    print("baseline green")

    survived, applied_fail = [], []
    for mid, rel, old, new in MUTANTS:
        if survivor_check and mid != "equiv-control":
            continue
        if only and mid not in only.split(","):
            continue
        p = os.path.join(root, rel)
        orig = open(p).read()
        # audit trail: print the exact edit before it lands (diff capture was
        # missing when the wave-3a control failure had to be root-caused)
        print("%-14s edit %s: %r -> %r" % (mid, rel, old, new))
        open(p, "w").write(orig.replace(old, new, 1))
        try:
            rc = run_tests(root, env)
        finally:
            open(p, "w").write(orig)
        if mid == "equiv-control":
            # anchor is line 1 of src/emit.rs (pure //! doc comment), verified
            # inert: ONLY=equiv-control on a fresh clone is rc=0. A red run
            # here means harness/env trouble (shared-TMPDIR races, timeouts),
            # not the edit — hence printing the raw rc instead of asserting
            # "changed behavior" (the old label misfired on TMPDIR races).
            verdict = "SURVIVED(expected-equivalent)" if rc == 0 else "KILLED"
            if rc == 0:
                print("%-14s %s" % (mid, verdict))
            else:
                survived.append(mid + "(control-not-equivalent? killed)")
                print("%-14s KILLED (control failed: rc=%r — check env contention before blaming the anchor)" % (mid, rc))
            continue
        if rc == 0:
            survived.append(mid)
            print("%-14s SURVIVED" % mid)
        elif rc == 101 or isinstance(rc, int) and rc != 0:
            print("%-14s KILLED (rc=%s)" % (mid, rc))
        else:
            print("%-14s KILLED? rc=%r" % (mid, rc))
    shutil.rmtree(d, ignore_errors=True)
    print("survived: %d %s" % (len(survived), survived))
    sys.exit(0 if not survived and not applied_fail else 1)

if __name__ == "__main__":
    main()