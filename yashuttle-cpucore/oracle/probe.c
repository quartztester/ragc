/* yashuttle-cpucore stock oracle probe (ragc #48 row 13, batch sw-150).
 *
 * Links the VERBATIM stock yaGPC2 cpu.c main execution loop + interrupt/
 * trap machinery (cpu_exec1 / cpu_check_interrupts / cpu_swap_psw / the
 * signal_* latch family / cpu_advance_time_us + tick_counter / reset &
 * power-on / IU store-conflict shadow) over the real stock decode+exec
 * (cpu_instr.c) and the real stock timing model (timing.c). Only the
 * scenario driver below and oracle/stubs.c are ours (precedent:
 * yashuttle-cpuea, sw-149).
 *
 * Modes (argv-driven):
 *   probe run <scenario.txt>    replay a fixture-driven scenario against
 *                               the stock machine. Output lines:
 *     "E ..."   per-step EFFECT payload (decode result, niaIncr, origLen,
 *               duration, post-exec PSW, reg/dse/mem deltas). The Rust
 *               side feeds these into its ported loop as the private
 *               exec seam — this crate does NOT port the opcode bodies
 *               or the decode table (yashuttle-decode owns it).
 *     "T ..."   golden trace lines (PSW + pending + counters + elapsed
 *               after every loop-observable event). Committed under
 *               tests/golden/, byte-compared against the Rust replay.
 *
 * Scenario directive grammar (one per line, '#' comments, blank ok):
 *   MEM a v ...      membus_set16(a, v, false) pairs
 *   PROT a b ...     membus_set_store_protect pairs
 *   REG bank i v ... register_set32 triples
 *   DSE bank i v ...  registerfile_set_dse triples
 *   CNT n en lo hi   counter1/2 enabled + low reg; hi halfword -> MEM
 *   PSW p1 p2        cpu_load_psw (NOT a raw register load: pins the
 *                    fixed-overflow re-test, cpu.c:458)
 *   STEP             cpu_exec1 once; emits E line + T line
 *   TICK us          cpu_advance_time_us + cpu_check_interrupts
 *   PEND b ic mc e1  pending-bitmask | intCode<<20 | mcCode<<36 | e1<<52
 *   SIG k            cpu_signal_*: 0fixed 1expOvf 2expUfl 3signif 4div
 *                    5conv 6illegal 7priv 8prot 9dma 10addr
 *   SWP old new      cpu_swap_psw
 *   STOREHW a v / STOREFW a v   cpu_store_hw / cpu_store_fw
 *   SHADOW a         cpu_shadow_iu_store(a) direct (drive window arms)
 *   LOADPSW p1 p2    cpu_load_psw
 *   RESET / POWERON / SYSRESET   cpu_reset / cpu_power_on / cpu_system_reset
 *   WAKE             can_wake, NEXTTIMER             cpu_next_timer_ns
 *   SETSPROTOVR b / SETDIUDET b / SETTIMEP2 b / SETFCOS b
 *
 * Run under `env -i` (stock reads YAGPC_* env switches; the ported side
 * implements none of that instrumentation).
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "cpu.h"
#include "cpu_instr.h"
#include "cpu_instr_exec_fixtures.h"

/* Sections harvested by the HARVEST directive (streams of real hw1/hw2
 * pairs from the committed stock exec fixture deck). DIAG and ISPB are
 * deliberately excluded: their exec bodies write CPU fields (diagScanReg,
 * storeProtectOverride, counters) that this crate's ported state does not
 * model, so their deltas would not be replayable. PC is excluded too —
 * its IOP conversation lives behind a link stub, i.e. a future tier. */
#define FIXLIST \
    HV(A) HV(AE) HV(AED) HV(AEDR) HV(AER) HV(AH) HV(AHI) HV(AR) HV(AST) \
    HV(BAL) HV(BALR) HV(BC) HV(BCB) HV(BCF) HV(BCR) HV(BCRE) HV(BCT) \
    HV(BCTB) HV(BCTR) HV(BIX) HV(BVC) HV(BVCF) HV(BVCR) HV(C) HV(CBL) \
    HV(CE) HV(CED) HV(CEDR) HV(CER) HV(CH) HV(CHI) HV(CIST) HV(CR) \
    HV(CVFL) HV(CVFX) HV(D) HV(DE) HV(DER) HV(DR) HV(IAL) HV(ICR) \
    HV(IHL) HV(L) HV(LA) HV(LCR) HV(LDM) HV(LE) HV(LER) HV(LFLI) \
    HV(LFLR) HV(LFXI) HV(LFXR) HV(LH) HV(LHI) HV(LM) HV(LPS) HV(LR) \
    HV(LXA) HV(LXAR) HV(M) HV(ME) HV(MER) HV(MH) HV(MHI) HV(MIH) \
    HV(MR) HV(MSTH) HV(MVH) HV(MVS) HV(N) HV(NCT) HV(NHI) HV(NIST) \
    HV(NR) HV(NST) HV(O) HV(OHI) HV(OR) HV(OST) HV(S) HV(SB) HV(SCAL) \
    HV(SE) HV(SED) HV(SER) HV(SH) HV(SHW) HV(SLDL) HV(SLL) HV(SPM) \
    HV(SR) HV(SRA) HV(SRDA) HV(SRDL) HV(SRDR) HV(SRET) HV(SRL) HV(SRR) \
    HV(SSM) HV(SST) HV(ST) HV(STDM) HV(STE) HV(STED) HV(STH) HV(STM) \
    HV(STXA) HV(STXAR) HV(SUM) HV(SVC) HV(TB) HV(TD) HV(TH) HV(TRB) \
    HV(TS) HV(TSB) HV(X) HV(XHI) HV(XIST) HV(XR) HV(XST) HV(XUL) \
    HV(ZB) HV(ZH) HV(ZRB)

/* ---------------- machine + fixture harvest ---------------- */
static CPU cpu;
static MemoryBus bus;

/* running snapshot for per-step deltas */
static uint32_t snapRegs[3][9];
static uint32_t snapDse[3][8];
/* Memory deltas: full raw-store snapshot + diff scan (the stock MCM keeps
 * no write ledger; a byte scan is cheap at scenario scale). */
static uint8_t *snapMem = NULL;

static void snap_take(void) {
    for (int b = 0; b < 3; b++)
        for (int i = 0; i <= 8; i++)
            snapRegs[b][i] = register_get32(registerfile_r(&cpu.regFiles[b], i));
    for (int b = 0; b < 3; b++)
        for (int i = 0; i < 8; i++)
            snapDse[b][i] = registerfile_get_dse(&cpu.regFiles[b], i);
    size_t total = (size_t)cpu.mainStorage.wordCount * 4;
    if (!snapMem) snapMem = malloc(total);
    memcpy(snapMem, cpu.mainStorage.data, total);
}

static int snap_changed(uint32_t a) {   /* halfword a changed since snap */
    size_t bi = (size_t)a * 2;
    return snapMem[bi] != cpu.mainStorage.data[bi] ||
           snapMem[bi + 1] != cpu.mainStorage.data[bi + 1];
}

/* Deltas since last snapshot; then re-snapshot. Printed into the E line. */
static void snap_emit_diffs(void) {
    for (int b = 0; b < 3; b++)
        for (int i = 0; i <= 8; i++) {
            uint32_t got = register_get32(registerfile_r(&cpu.regFiles[b], i));
            if (got != snapRegs[b][i]) {
                printf(" R%d.%d=%u", b, i, got);
                snapRegs[b][i] = got;
            }
        }
    for (int b = 0; b < 3; b++)
        for (int i = 0; i < 8; i++) {
            uint32_t got = registerfile_get_dse(&cpu.regFiles[b], i);
            if (got != snapDse[b][i]) {
                printf(" S%d.%d=%u", b, i, got);
                snapDse[b][i] = got;
            }
        }
    size_t total = (size_t)cpu.mainStorage.wordCount * 4;
    for (size_t bi = 0; bi < total; bi += 2) {
        if (snapMem[bi] != cpu.mainStorage.data[bi] ||
            snapMem[bi + 1] != cpu.mainStorage.data[bi + 1]) {
            uint32_t a = (uint32_t)(bi / 2);
            printf(" M%u=%u", a, mcm_get16(&cpu.mainStorage, a));
            snapMem[bi] = cpu.mainStorage.data[bi];
            snapMem[bi + 1] = cpu.mainStorage.data[bi + 1];
        }
    }
}

/* Pending-bit wire order (fixed by the probe protocol; NOTES pins it). */
static uint32_t pend_pack(void) {
    const IntPending *p = &cpu.intPending;
    uint32_t m = 0;
    if (p->powerTransient) m |= 1u << 0;
    if (p->systemReset)   m |= 1u << 1;
    if (p->ipl)           m |= 1u << 2;
    if (p->machineCheck)  m |= 1u << 3;
    if (p->programCheck)  m |= 1u << 4;
    if (p->svc)           m |= 1u << 5;
    if (p->clk1)          m |= 1u << 6;
    if (p->clk2)          m |= 1u << 7;
    if (p->ext2)          m |= 1u << 8;
    if (p->instrMonitor)  m |= 1u << 9;
    if (p->ext3)          m |= 1u << 10;
    if (p->ext4)          m |= 1u << 11;
    if (p->iopGrp1)       m |= 1u << 12;
    if (p->iopGrp2)       m |= 1u << 13;
    if (p->iopProg)       m |= 1u << 14;
    if (p->age)           m |= 1u << 15;
    return m;
}

/* exec-side signal observability: stock exec bodies latch latches via the
 * exported cpu_signal_* family (e.g. ICR default -> illegal_op -> PGM +
 * intCode 0xC). Those struct latches are invisible to memory/reg diffs
 * when the resulting dispatch save collides with its previous contents,
 * so the linker --wrap trampoline records every signal's net pend delta
 * (before/after pack: conditional latches stay conditional, and dma
 * protect's pgm CLEAR is captured too). The E line carries sig=<set>/<clr>
 * and the port re-applies it natively before its own tick + check. */
static uint32_t g_sig_set, g_sig_clr;
/* cpu.c is compiled with -Dcpu_signal_X=real_cpu_signal_X (build.sh), so
 * the definitions below under the plain names are the ONLY entry points
 * the rest of the link (exec bodies in cpu_instr.c, the SIG directive)
 * reaches; each records the net pend delta around the real body. The
 * pack-diff form keeps conditional latches conditional and captures the
 * dma-protect signal's PGM CLEAR too. (--wrap was tried first: ld only
 * applied it to some objects' refs.) */
#define SIGTRAP(fn)                                                          \
    extern void real_##fn(CPU *);                                            \
    void fn(CPU *c) {                                                        \
        uint32_t b = pend_pack();                                            \
        real_##fn(c);                                                        \
        uint32_t a = pend_pack();                                            \
        g_sig_set |= a & ~b;                                                 \
        g_sig_clr |= b & ~a;                                                 \
    }
SIGTRAP(cpu_signal_fixed_overflow)
SIGTRAP(cpu_signal_exponent_overflow)
SIGTRAP(cpu_signal_exponent_underflow)
SIGTRAP(cpu_signal_significance)
SIGTRAP(cpu_signal_fp_divide)
SIGTRAP(cpu_signal_convert_overflow)
SIGTRAP(cpu_signal_illegal_op)
SIGTRAP(cpu_signal_privileged_op)
SIGTRAP(cpu_signal_protection_violation)
SIGTRAP(cpu_signal_dma_protect_violation)
SIGTRAP(cpu_signal_addressing_exception)

/* Check-entry pending truth. cpu.c is compiled with
 * -Dcpu_exec1_end_hook=... so the definition below is the only symbol;
 * cpu.c's post-exec call site (one line added to the oracle copy, see
 * NOTES) hands us intPending at the exact instant check_interrupts is
 * about to run. exec bodies poke the struct outside the cpu_signal_*
 * family (DIAG 0x9014 memset's it and latches six externals; ICR counter
 * writes clear clk1/clk2), so no combination of reg/MEM/sig diffs can
 * carry that state — this channel does. The psw needs no channel: exec
 * leaves it and only the tick runs between here and the check. */
static int g_chk_hit;
static uint32_t g_chkpend, g_chkic, g_chkmcc, g_chk1, g_chk2;
void cpu_exec1_end_hook(CPU *c) {
    g_chk_hit = 1;
    g_chkpend = pend_pack();
    g_chkic = c->intCode;
    g_chkmcc = c->mcCode;
    g_chk1 = register_get32(&c->psw.psw1);
    g_chk2 = register_get32(&c->psw.psw2);
}

static void pend_unpack(uint32_t m, uint32_t ic, uint32_t mc, uint32_t e1) {
    IntPending *p = &cpu.intPending;
    memset(p, 0, sizeof *p);
    p->powerTransient = (m >> 0) & 1; p->systemReset = (m >> 1) & 1;
    p->ipl = (m >> 2) & 1;            p->machineCheck = (m >> 3) & 1;
    p->programCheck = (m >> 4) & 1;   p->svc = (m >> 5) & 1;
    p->clk1 = (m >> 6) & 1;           p->clk2 = (m >> 7) & 1;
    p->ext2 = (m >> 8) & 1;           p->instrMonitor = (m >> 9) & 1;
    p->ext3 = (m >> 10) & 1;          p->ext4 = (m >> 11) & 1;
    p->iopGrp1 = (m >> 12) & 1;       p->iopGrp2 = (m >> 13) & 1;
    p->iopProg = (m >> 14) & 1;       p->age = (m >> 15) & 1;
    cpu.intCode = ic; cpu.mcCode = mc; cpu.ext1Code = e1;
}

/* The one golden line every directive ends with. */
/* Durations/elapsed ride the wire as raw IEEE-754 bits: glibc %a prints
 * at 13-hex-digit granularity, so an exact replay on the other side has
 * to see exact bits, not a re-rounded decimal. */
static uint64_t f2bits(double d) {
    uint64_t u;
    memcpy(&u, &d, sizeof u);
    return u;
}

static void tline(const char *tag) {
    /* r0 rides the T line: operand-level differences (IU shadow hits,
     * harvested-instruction operand skew) are otherwise invisible — the
     * golden would not kill mutants that fetch the wrong operand word. */
    printf("T %s psw=%08x,%08x pend=%u ic=%04x mc=%04x e1=%04x "
           "r0=%u r1=%u r2=%u r3=%u r4=%u r5=%u r6=%u r7=%u r8=%u "
           "c1=%u,%d,%d c2=%u,%d,%d tb=%llx lpf=%05x spovr=%d did=%d "
           "pd=%d spi=%d\n",
           tag,
           register_get32(&cpu.psw.psw1), register_get32(&cpu.psw.psw2),
           pend_pack(), cpu.intCode, cpu.mcCode, cpu.ext1Code,
           register_get32(&cpu.regFiles[0].regs[0]),
           register_get32(&cpu.regFiles[0].regs[1]),
           register_get32(&cpu.regFiles[0].regs[2]),
           register_get32(&cpu.regFiles[0].regs[3]),
           register_get32(&cpu.regFiles[0].regs[4]),
           register_get32(&cpu.regFiles[0].regs[5]),
           register_get32(&cpu.regFiles[0].regs[6]),
           register_get32(&cpu.regFiles[0].regs[7]),
           register_get32(&cpu.regFiles[0].regs[8]),
           cpu.counter1, (int)cpu.counter1Enabled, (int)cpu.counter1Deferred,
           cpu.counter2, (int)cpu.counter2Enabled, (int)cpu.counter2Deferred,
           (unsigned long long)f2bits(cpu.elapsedTimeUs),
           (unsigned)cpu.lastProtFaultAddr,
           (int)cpu.storeProtectOverride, (int)cpu.diagIuStoreDetect,
           (int)cpu.prevDiscont, (int)cpu.decodeFailed);
}

static void machine_init(void) {
    cpu_init(&cpu);
    bus = membus_create(&cpu.mainStorage);
    cpu.ram = &bus;
    snap_take();
}

/* Mirror of cpu.c's static iu_shadow_lookup, for the probe's E-line fetch
 * report (the ported side recomputes the same substitution and the runner
 * asserts the two agree — that is what pins the shadow path). */
static int shadow_lookup(uint32_t addr, uint16_t *out) {
    for (int i = 0; i < (int)cpu.iuShadowCount; i++) {
        if (cpu.iuShadow[i].addr == addr) { *out = cpu.iuShadow[i].val; return 1; }
    }
    return 0;
}

/* ------------------------------- driver ------------------------------- */
static unsigned long pnum(const char *s) { return strtoul(s, NULL, 0); }

int main(int argc, char **argv) {
    if (argc < 3 || strcmp(argv[1], "run")) {
        fprintf(stderr, "usage: probe run <scenario.txt>\n");
        return 2;
    }
    FILE *f = fopen(argv[2], "r");
    if (!f) { perror(argv[2]); return 2; }
    machine_init();

    char line[8192];
    while (fgets(line, sizeof line, f)) {
        if (line[0] == '#' || line[0] == '\n') continue;
        char op[32];
        if (sscanf(line, "%31s", op) != 1) continue;
        char *rest = line + strlen(op);
        /* replayability: the fixture file is scenario+transcript fused,
         * directives ride through as "#D <line>" (ignored by the probe's
         * own parser, read back by the Rust runner). */
        printf("#D %.*s\n", (int)strcspn(line, "\r\n"), line);

        if (!strcmp(op, "G32")) {
            char *tok = strtok(rest, " \t\n");
            while (tok) { printf("G32 %u %u\n", (unsigned)pnum(tok),
                                  (unsigned)membus_get32(&bus, (uint32_t)pnum(tok)));
                         tok = strtok(NULL, " \t\n"); }
        } else if (!strcmp(op, "GET")) {
            char *tok = strtok(rest, " \t\n");
            while (tok) { printf("GET %u %u\n", (unsigned)pnum(tok),
                                  (unsigned)membus_get16(&bus, (uint32_t)pnum(tok)));
                         tok = strtok(NULL, " \t\n"); }
        } else if (!strcmp(op, "MEM")) {
            char *tok = strtok(rest, " \t\n");
            while (tok) {
                uint32_t a = (uint32_t)pnum(tok);
                tok = strtok(NULL, " \t\n");
                uint32_t v = (uint32_t)pnum(tok);
                membus_set16(&bus, a, v, false);
                tok = strtok(NULL, " \t\n");
            }
        } else if (!strcmp(op, "PROT")) {
            char *tok = strtok(rest, " \t\n");
            while (tok) {
                uint32_t a = (uint32_t)pnum(tok);
                tok = strtok(NULL, " \t\n");
                int v = (int)pnum(tok);
                membus_set_store_protect(&bus, a, v != 0);
                tok = strtok(NULL, " \t\n");
            }
        } else if (!strcmp(op, "REG")) {
            char *tok = strtok(rest, " \t\n");
            while (tok) {
                int bank = (int)pnum(tok);
                int i = (int)pnum(strtok(NULL, " \t\n"));
                uint32_t v = (uint32_t)pnum(strtok(NULL, " \t\n"));
                register_set32(registerfile_r(&cpu.regFiles[bank], i), v);
                tok = strtok(NULL, " \t\n");
            }
        } else if (!strcmp(op, "DSE")) {
            char *tok = strtok(rest, " \t\n");
            while (tok) {
                int bank = (int)pnum(tok);
                int i = (int)pnum(strtok(NULL, " \t\n"));
                uint32_t v = (uint32_t)pnum(strtok(NULL, " \t\n"));
                registerfile_set_dse(&cpu.regFiles[bank], i, v);
                tok = strtok(NULL, " \t\n");
            }
        } else if (!strcmp(op, "CNT")) {
            unsigned n = pnum(strtok(rest, " \t\n"));
            int en = (int)pnum(strtok(NULL, " \t\n"));
            uint32_t lo = (uint32_t)pnum(strtok(NULL, " \t\n"));
            uint32_t hi = (uint32_t)pnum(strtok(NULL, " \t\n"));
            if (n == 1) { cpu.counter1 = lo; cpu.counter1Enabled = en != 0; }
            else        { cpu.counter2 = lo; cpu.counter2Enabled = en != 0; }
            membus_set16(&bus, n == 1 ? 0x00b0 : 0x00b1, hi, false);
        } else if (!strcmp(op, "PSW") || !strcmp(op, "LOADPSW")) {
            uint32_t p1 = (uint32_t)pnum(strtok(rest, " \t\n"));
            uint32_t p2 = (uint32_t)pnum(strtok(NULL, " \t\n"));
            cpu_load_psw(&cpu, p1, p2);
            tline(op);
        } else if (!strcmp(op, "STEP")) {
            g_sig_set = g_sig_clr = 0; g_chk_hit = 0;
            /* seam harvest: real stock decode+exec+timing inside cpu_exec1;
             * we record the loop's inputs, not the opcode bodies. The
             * RS-patch df_set block in exec1 touches only v's df fields
             * (exec/timing inputs), never niaIncr/origLen, so the plain
             * decode values here equal what the loop used. */
            uint32_t nia = psw_get_nia(&cpu.psw);
            uint32_t hw1 = membus_get16(&bus, nia);
            uint32_t hw2 = membus_get16(&bus, nia + 1);
            uint32_t shv = 0;
            {
                uint16_t held;
                if (cpu.iuShadowCount) {
                    if (shadow_lookup(nia, &held)) { hw1 = held; shv |= 1; }
                    if (shadow_lookup(nia + 1, &held)) { hw2 = held; shv |= 2; }
                }
            }
            double t0 = cpu.elapsedTimeUs;
            /* decode twice is fine: instr_decode is pure and exec1 decodes
             * again internally; this only feeds the E line. */
            DInstr dv;
            const InstrDesc *desc = instr_decode(hw1, hw2, &dv);
            uint32_t origLen = desc ? (uint32_t)desc->pb.origLen : 0;
            uint32_t niaIncr = desc ? dv.niaIncr : 0;
            cpu_exec1(&cpu);
            /* exec1 advances elapsedTimeUs by exactly instr_time_us (the
             * interval timers never touch it), so the delta IS the duration. */
            double dur = cpu.elapsedTimeUs - t0;
            printf("E step dfail=%d incr=%u len=%u dur=%llx nia=%u psw=%u,%u hw=%u,%u,%u pend=%u ic=%u",
                   (int)cpu.decodeFailed, niaIncr, origLen,
                   (unsigned long long)f2bits(dur),
                   psw_get_nia(&cpu.psw),
                   register_get32(&cpu.psw.psw1), register_get32(&cpu.psw.psw2),
                   hw1, hw2, shv, pend_pack(), cpu.intCode);
            if (g_sig_set || g_sig_clr)
                printf(" sig=%x/%x", g_sig_set, g_sig_clr);
            printf(" chk=%d,%x,%x,%x,%x,%x", g_chk_hit, g_chkpend,
                   g_chkic, g_chkmcc, g_chk1, g_chk2);
            /* vecs: old-PSW vector pairs whose BOTH words changed this
             * step => a dispatch (or exec-SVC) saved an old PSW there.
             * The saved pair IS the pre-check PSW; the port reconstructs
             * it and re-runs its own dispatch instead of swallowing ours.
             * Detected BEFORE the diff emit re-snaps. */
            if (!cpu.decodeFailed) {
                static const uint32_t cands[] = {0x0040,0x0048,0x0058,0x0060,0x0068,0x0070,0x0078,0x0080,0x0088,0x0090,0x0098};
                printf(" vecs=");
                int any = 0;
                for (size_t k = 0; k < sizeof cands / sizeof cands[0]; k++) {
                    uint32_t a = cands[k];
                    /* any halfword of the saved pair changed; a save whose
                     * four halfwords ALL coincide with the previous save is
                     * invisible and falls to the no-dispatch path. */
                    if (snap_changed(a) || snap_changed(a+1) ||
                        snap_changed(a+2) || snap_changed(a+3)) {
                        printf("%s%u", any ? "," : "", a); any = 1;
                    }
                }
                if (!any) printf("-");
            }
            if (!cpu.decodeFailed) { snap_emit_diffs(); printf("\n"); }
            else printf("\n");
            tline("STEP");
        } else if (!strcmp(op, "TICK")) {
            double us = strtod(strtok(rest, " \t\n"), NULL);
            cpu_advance_time_us(&cpu, us);
            cpu_check_interrupts(&cpu);
            tline("TICK");
        } else if (!strcmp(op, "PEND")) {
            /* "PEND bits,ic,mc,e1" — field order, not packed shifts */
            char *tok = strtok(rest, " \t\n");
            uint64_t w = strtoull(tok, NULL, 0);
            uint64_t f[3] = {0, 0, 0};
            for (int k = 0; k < 3; k++) {
                char *c = strchr(tok, ',');
                if (!c) break;
                f[k] = strtoull(c + 1, NULL, 0);
                tok = c + 1;
            }
            pend_unpack((uint32_t)(w & 0xffff), (uint32_t)(f[0] & 0xffff),
                        (uint32_t)(f[1] & 0xffff), (uint32_t)(f[2] & 0xffff));
            tline("PEND");
        } else if (!strcmp(op, "SIG")) {
            int k = (int)pnum(strtok(rest, " \t\n"));
            switch (k) {
                case 0: cpu_signal_fixed_overflow(&cpu); break;
                case 1: cpu_signal_exponent_overflow(&cpu); break;
                case 2: cpu_signal_exponent_underflow(&cpu); break;
                case 3: cpu_signal_significance(&cpu); break;
                case 4: cpu_signal_fp_divide(&cpu); break;
                case 5: cpu_signal_convert_overflow(&cpu); break;
                case 6: cpu_signal_illegal_op(&cpu); break;
                case 7: cpu_signal_privileged_op(&cpu); break;
                case 8: cpu_signal_protection_violation(&cpu); break;
                case 9: cpu_signal_dma_protect_violation(&cpu); break;
                case 10: cpu_signal_addressing_exception(&cpu); break;
            }
            printf("E sig %d\n", k);
            tline("SIG");
        } else if (!strcmp(op, "SWP")) {
            uint32_t o = (uint32_t)pnum(strtok(rest, " \t\n"));
            uint32_t n = (uint32_t)pnum(strtok(NULL, " \t\n"));
            cpu_swap_psw(&cpu, o, n);
            printf("E swp %u %u\n", o, n);
            tline("SWP");
        } else if (!strcmp(op, "STOREHW") || !strcmp(op, "STOREFW")) {
            uint32_t a = (uint32_t)pnum(strtok(rest, " \t\n"));
            uint32_t v = (uint32_t)pnum(strtok(NULL, " \t\n"));
            bool ok = !strcmp(op, "STOREHW") ? cpu_store_hw(&cpu, a, v)
                                             : cpu_store_fw(&cpu, a, v);
            printf("E %s %u %u -> %d\n", op, a, v, (int)ok);
            tline(op);
        } else if (!strcmp(op, "SHADOW")) {
            uint32_t a = (uint32_t)pnum(strtok(rest, " \t\n"));
            cpu_shadow_iu_store(&cpu, a);
            tline("SHADOW");
        } else if (!strcmp(op, "RESET"))   { cpu_reset(&cpu);   tline("RESET");
        } else if (!strcmp(op, "POWERON")) { cpu_power_on(&cpu); tline("POWERON");
        } else if (!strcmp(op, "SYSRESET")) { cpu_system_reset(&cpu); tline("SYSRESET");
        } else if (!strcmp(op, "WAKE")) {
            printf("T WAKE r=%d\n", (int)cpu_can_wake(&cpu));
        } else if (!strcmp(op, "NEXTTIMER")) {
            printf("T NEXTTIMER nsb=%llx\n", (unsigned long long)f2bits(cpu_next_timer_ns(&cpu)));
        } else if (!strcmp(op, "SETSPROTOVR")) {
            cpu.storeProtectOverride = pnum(strtok(rest, " \t\n")) != 0;
        } else if (!strcmp(op, "SETDIUDET")) {
            cpu.diagIuStoreDetect = pnum(strtok(rest, " \t\n")) != 0;
        } else if (!strcmp(op, "SETTIMEP2")) {
            cpu.timingPass2 = pnum(strtok(rest, " \t\n")) != 0;
        } else if (!strcmp(op, "SETFCOS")) {
            cpu.fcosMode = pnum(strtok(rest, " \t\n")) != 0;
        } else if (!strcmp(op, "HARVEST")) {
            /* harvest SEC base skip take: write hw1/hw2 of
             * EXEC_FIXTURES_<SEC>[i*skip] for `take` fixtures into main
             * store at `base`, and echo the MEM pairs (the Rust loader
             * consumes the echoed MEM line; the T line is the machine's
             * answer for that write). */
            char *secTok = strtok(rest, " \t\n");
            uint32_t base = (uint32_t)pnum(strtok(NULL, " \t\n"));
            int skip = (int)pnum(strtok(NULL, " \t\n"));
            int take = (int)pnum(strtok(NULL, " \t\n"));
            int n = 0;
            printf("E HARVEST %s\n", secTok);
#define HV(SEC) if (!strcmp(secTok, #SEC)) { \
    for (int k = 0; k < take; k++) { \
        unsigned idx = (unsigned)(k * skip); \
        if (idx >= sizeof EXEC_FIXTURES_##SEC / sizeof EXEC_FIXTURES_##SEC[0]) break; \
        uint32_t a = base + (uint32_t)k * 2u; \
        membus_set16(&bus, a, EXEC_FIXTURES_##SEC[idx].hw1, false); \
        membus_set16(&bus, a + 1, EXEC_FIXTURES_##SEC[idx].hw2, false); \
        printf("MEM %u %u %u %u\n", a, EXEC_FIXTURES_##SEC[idx].hw1, \
               a + 1, EXEC_FIXTURES_##SEC[idx].hw2); \
        n++; } }
            FIXLIST
#undef HV
            printf("T HARVEST n=%d\n", n);
        } else if (!strcmp(op, "NIA")) {
            psw_set_nia(&cpu.psw, (uint32_t)pnum(strtok(rest, " \t\n")));
            tline("NIA");
        } else if (!strcmp(op, "PSW1F") || !strcmp(op, "PSW2F")) {
            /* set one PSW descriptor field via the stock accessors */
            char *fld = strtok(rest, " \t\n");
            uint32_t v = (uint32_t)pnum(strtok(NULL, " \t\n"));
            char ch = fld[0];
            if (!strcmp(op, "PSW1F")) {
                switch (ch) {
                    case 'c': psw_set_cc(&cpu.psw, v); break;
                    case 'r': psw_set_carry(&cpu.psw, v); break;
                    case 'v': psw_set_overflow(&cpu.psw, v); break;
                    case 'f': psw_set_fixed_pt_overflow(&cpu.psw, v); break;
                    case 'u': psw_set_exponent_underflow(&cpu.psw, v); break;
                    case 's': psw_set_significance_mask(&cpu.psw, v); break;
                    case 'b': psw_set_bsr(&cpu.psw, v); break;
                    case 'd': psw_set_dsr(&cpu.psw, v); break;
                    case 'e': psw_set_ea_high(&cpu.psw, v); break;
                    default: fprintf(stderr, "probe: bad PSW1F %s\n", fld); return 2;
                }
            } else {
                switch (ch) {
                    case 'm': psw_set_int_mask(&cpu.psw, v); break;
                    case 'w': psw_set_wait_state(&cpu.psw, (int)v); break;
                    case 'p': psw_set_problem_state(&cpu.psw, (int)v); break;
                    case 'i': psw_set_int_code(&cpu.psw, v); break;
                    case 'r': psw_set_reg_set(&cpu.psw, v); break;
                    case 'c': psw_set_mach_check_mask(&cpu.psw, v); break;
                    default: fprintf(stderr, "probe: bad PSW2F %s\n", fld); return 2;
                }
            }
            tline(op);
        } else if (!strcmp(op, "EMON")) {
            cpu_store_hw(&cpu, (uint32_t)pnum(strtok(rest, " \t\n")), 12345u);
            tline("EMON");
        } else {
            fprintf(stderr, "probe: unknown directive '%s'\n", op);
            return 2;
        }
        /* Non-STEP directives re-pin the delta baseline (their state
         * changes are not step payloads); STEP consumed its diffs above. */
        if (strcmp(op, "STEP")) snap_take();
    }
    fclose(f);
    return 0;
}