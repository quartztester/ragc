/* probe.c — argv/script-driven driver for the stock yaGPC2 timing+schedule
 * tier (#48 row 13, batch sw-149). Calls the stock functions VERBATIM
 * (timing.c / schedule.c compiled unmodified from oracle/stock/).
 *
 * Seam: this driver supplies the three tiny cpu.c helpers the tier links
 * against (cpu_r, cpu_g_expand, cpu_g_shift_cnt — bodies copied verbatim
 * from src/cpu.c, documented in NOTES.md) and the injected virtual-time
 * counter: every `CPU elapsed=<dec>` line sets cpu.elapsedTimeUs before an
 * op, standing in for the wall-clock/execution-time accumulator the full
 * emulator feeds it. Nothing in timing.c/schedule.c reads wall-clock
 * itself, so traces are fully deterministic.
 *
 * Double values print as 16-hex-digit raw IEEE-754 bit patterns so the
 * byte-golden never depends on printf float formatting; both C and Rust
 * sides agree bit-for-bit on the underlying arithmetic.
 *
 * Script grammar (one directive per line, '#' comments, key=value tokens):
 *   CPU elapsed=<dec> xt=<n> pass2=<0|1> psw1=<hex> psw2=<hex>
 *   R <bank> <idx> <hex32>            DSE <bank> <idx> <n>
 *   MEM <hwaddr> <hex16>
 *   T <p|2> <nm> [op=] [x=] [y=] [i=] [ia=] [ii=] [hai=] [hii=] [ni=]
 *        [hw1=] [bt=] [xt=] [lxamid=]
 *   SCHED pde= pri= due= rep= ival= hut= ut= hev= uf= ev= dep=
 *   ON pde= pri= ev=            WAIT dt=        WUNTIL at=
 *   WFOR ev=                    WDEP            CLOSE
 *   TERMS                       TERM pde=<csv>  CANCELS
 *   CANCEL pde=<csv>            UPRI pde= pri=
 *   RESC id=  RELC id=          RESR mask=      RELR mask=
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "schedule.h"
#include "timing.h"

/* ---- seam: cpu.c helpers the tier links against, bodies verbatim ---- */
Register *cpu_r(CPU *cpu, int x) {
    return registerfile_r(&cpu->regFiles[psw_get_reg_set(&cpu->psw)], x);
}

uint32_t cpu_g_expand(CPU *cpu, uint32_t ea, int bsrdsr) {
    ea = ea & 0xffff;
    if (ea & 0x8000) {
        if (bsrdsr == OPTYPE_DATA || bsrdsr == OPTYPE_SHFT) {
            ea = (psw_get_dsr(&cpu->psw) << 15) + (ea & 0x7fff);
        } else {
            ea = (psw_get_bsr(&cpu->psw) << 15) + (ea & 0x7fff);
        }
    }
    return ea;
}

uint32_t cpu_g_shift_cnt(CPU *cpu, uint32_t hw1) {
    uint32_t insBits = (hw1 >> 2) & 0x3f;
    if (insBits > 55) {
        uint32_t srcReg = insBits - 56;
        return (register_get32(cpu_r(cpu, (int)srcReg)) >> 16) & 0x3f;
    }
    return insBits;
}
/* ---------------------- end of cpu.c seam ---------------------------- */

static CPU cpu;
static Scheduler sched;

/* ---- tracked MEM addresses (printed in first-seen order per snapshot) */
static uint32_t tracked[256];
static int trackedN = 0;

static void track(uint32_t a) {
    for (int i = 0; i < trackedN; i++) if (tracked[i] == a) return;
    if (trackedN < 256) tracked[trackedN++] = a;
}

static void print_bits(const char *k, double d) {
    uint64_t u;
    memcpy(&u, &d, 8);
    printf(" %s=%016llx", k, (unsigned long long)u);
}

/* Token-exact key=value lookup (substring strstr would alias: ut= in
 * hut=, i= in ni=, ii= in hii=). */
static const char *find_tok(const char *line, const char *key) {
    static char valbuf[64];
    char pat[32];
    snprintf(pat, sizeof pat, "%s=", key);
    size_t klen = strlen(pat);
    const char *p = line;
    while (*p) {
        while (*p == ' ' || *p == '\t') p++;
        const char *e = p;
        while (*e && *e != ' ' && *e != '\t') e++;
        if ((size_t)(e - p) > klen && !strncmp(p, pat, klen)) {
            size_t vl = (size_t)(e - p) - klen;
            if (vl >= sizeof valbuf) vl = sizeof valbuf - 1;
            memcpy(valbuf, p + klen, vl);
            valbuf[vl] = 0;
            return valbuf;
        }
        p = e;
    }
    return NULL;
}

static double getd(const char *line, const char *key, double dflt) {
    const char *v = find_tok(line, key);
    return v ? strtod(v, NULL) : dflt;
}

static long getl(const char *line, const char *key, long dflt) {
    const char *v = find_tok(line, key);
    return v ? strtol(v, NULL, 10) : dflt;
}

static uint32_t getx(const char *line, const char *key, uint32_t dflt) {
    const char *v = find_tok(line, key);
    return v ? (uint32_t)strtoul(v, NULL, 16) : dflt;
}

static void snapshot(const char *tag, int lineno, int rc) {
    printf("S %d %s rc=%d\n", lineno, tag, rc);
    printf(" EL run=%d", sched.runningIdx);
    print_bits("elapsed", cpu.elapsedTimeUs);
    printf("\n");
    printf(" EL psw=%08x %08x\n", register_get32(&cpu.psw.psw1),
           register_get32(&cpu.psw.psw2));
    printf(" EL nia=%u\n", psw_get_nia(&cpu.psw));
    uint32_t bank = psw_get_reg_set(&cpu.psw);
    printf(" EL r");
    for (int i = 0; i < 8; i++)
        printf("%s%08x", i ? "," : "=", register_get32(registerfile_r(&cpu.regFiles[bank], i)));
    printf("\n EL f");
    for (int i = 0; i < 8; i++)
        printf("%s%08x", i ? "," : "=", register_get32(registerfile_r(&cpu.regFiles[2], i)));
    printf("\n");
    for (int i = 0; i < SCHED_MAX_TASKS; i++) {
        ScheduledTask *t = &sched.tasks[i];
        if (t->state == TASK_SLOT_FREE) continue;
        printf(" EL t%d st=%d pri=%d pde=%u ep=%u hr=%d", i, (int)t->state,
               t->priority, t->pdeAddr, t->entryPoint, (int)t->hasRun);
        print_bits(" wake", t->wakeDeadlineUs);
        printf(" evd=%u rep=%d", t->eventDescAddr, (int)t->repeatMode);
        print_bits(" ival", t->repeatIntervalUs);
        printf(" hut=%d", (int)t->hasUntilTime);
        print_bits(" ut", t->untilTimeUs);
        printf(" hev=%d uf=%d uev=%u c1=%d par=%d pcd=%d canc=%d wcl=%u wdm=%x sdm=%x\n",
               (int)t->hasUntilEvent, (int)t->untilEventIsUntilForm,
               t->untilEventDescAddr, (int)t->completedFirstCycle, t->parentIdx,
               (int)t->pendingCloseAfterDependents, (int)t->cancelled,
               t->waitingOnCodeLockId, t->waitingOnDataLockMask,
               t->heldDataLockMask);
    }
    for (int i = 0; i < SCHED_MAX_CODE_LOCKS; i++)
        if (sched.codeLocks[i].lockId != 0)
            printf(" EL lock=%d id=%u holder=%d\n", i, sched.codeLocks[i].lockId,
                   sched.codeLocks[i].holderIdx);
    for (int i = 0; i < trackedN; i++)
        printf(" EL mem=%u:%04x\n", tracked[i], mcm_get16(&cpu.mainStorage, tracked[i]));
}

static int nm_bits(const char *nm) {
    int b = 0;
    if (!strcmp(nm, "MVH")) b |= NM_MVH;
    if (!strcmp(nm, "NCT")) b |= NM_NCT;
    if (!strcmp(nm, "SUM")) b |= NM_SUM;
    if (!strcmp(nm, "LXA")) b |= NM_LXA;
    if (!strcmp(nm, "LXAR")) b |= NM_LXAR;
    if (!strcmp(nm, "ICR")) b |= NM_ICR;
    if (!strcmp(nm, "IAL")) b |= NM_IAL;
    return b;
}

static void do_timing(int lineno, char *line) {
    /* T <p|2> <nm> [k=v...] */
    char mode[8], nm[16];
    if (sscanf(line, "T %7s %15s", mode, nm) != 2) { printf("E %d parse\n", lineno); return; }
    cpu.timingPass2 = (mode[0] == '2');
    if (getl(line, "xt", -99) != -99) cpu.xtCase = (int)getl(line, "xt", 0);

    /* Stock find_entry()/instr_timing_bind() memoise on nm's POINTER, a
     * contract satisfied in the emulator by one static literal per opcode.
     * Hand each distinct mnemonic its own stable buffer; sharing one scratch
     * buffer across lines silently poisons the pointer memo (pinned quirk). */
    static char pool[64][16];
    static int poolN = 0;
    char *nmbuf = NULL;
    for (int i = 0; i < poolN; i++)
        if (!strcmp(pool[i], nm)) { nmbuf = pool[i]; break; }
    if (!nmbuf && poolN < 64) {
        nmbuf = pool[poolN++];
        strncpy(nmbuf, nm, 15);
        nmbuf[15] = 0;
    }
    if (!nmbuf) nmbuf = nm; /* pool exhausted: fresh scan each line, still correct */
    InstrDesc d;
    memset(&d, 0, sizeof d);
    d.nm = nmbuf;
    d.nmBits = (uint32_t)nm_bits(nm);
    d.opType = (int)getl(line, "op", 1);
    instr_timing_bind(&d);

    DInstr v;
    memset(&v, 0, sizeof v);
    if (getl(line, "x", -1) >= 0) df_set(&v, 'x', (uint32_t)getl(line, "x", 0));
    if (getl(line, "y", -1) >= 0) df_set(&v, 'y', (uint32_t)getl(line, "y", 0));
    if (getl(line, "i", -1) >= 0) df_set(&v, 'i', (uint32_t)getl(line, "i", 0));
    v.hasIa = getl(line, "hai", 0) != 0;
    v.hasIi = getl(line, "hii", 0) != 0;
    v.ia = getx(line, "ia", 0);
    v.ii = getx(line, "ii", 0);
    v.niaIncr = (int)getl(line, "ni", 1);
    v.opType = d.opType;

    uint32_t preN = instr_time_pre_n(&cpu, &d, &v, getx(line, "hw1", 0));
    long mid = getl(line, "lxamid", -1);
    if (mid >= 0) /* emulate the executed LXA having stored a new DSE */
        registerfile_set_dse(&cpu.regFiles[psw_get_reg_set(&cpu.psw)],
                             (int)df_get(&v, 'x'), (uint32_t)mid);
    double t = instr_time_us(&cpu, &d, &v, preN, getl(line, "bt", 0) != 0);
    printf("T %d %s preN=%u", lineno, nm, preN);
    print_bits(" t", t);
    printf("\n");
}

static int parse_pde_csv(char *line, uint32_t *out, int max) {
    const char *v = find_tok(line, "pde");
    if (!v) return 0;
    int n = 0;
    char buf[128];
    strncpy(buf, v, sizeof buf - 1);
    buf[sizeof buf - 1] = 0;
    char *tok = strtok(buf, ",");
    while (tok && n < max) { out[n++] = (uint32_t)strtoul(tok, NULL, 10); tok = strtok(NULL, ","); }
    return n;
}

int main(int argc, char **argv) {
    if (argc < 2) { fprintf(stderr, "usage: probe <script>\n"); return 2; }
    memset(&cpu, 0, sizeof cpu);
    cpu.mainStorage = mcm_create(0x40000); /* stock cpu_init() size */
    for (int i = 0; i < 3; i++) cpu.regFiles[i] = registerfile_create(8);
    psw_init(&cpu.psw);
    sched_init(&sched);

    FILE *f = fopen(argv[1], "r");
    if (!f) { perror("open"); return 2; }
    char line[512];
    int lineno = 0;
    while (fgets(line, sizeof line, f)) {
        lineno++;
        char *h = strchr(line, '#');
        if (h) *h = 0;
        char *nl = strchr(line, '\n');
        if (nl) *nl = 0;
        char *s = line;
        while (*s == ' ' || *s == '\t') s++;
        if (!*s) continue;

        if (!strncmp(s, "CPU", 3)) {
            if (find_tok(s, "elapsed")) cpu.elapsedTimeUs = getd(s, "elapsed", 0);
            if (find_tok(s, "xt")) cpu.xtCase = (int)getl(s, "xt", 0);
            if (find_tok(s, "pass2")) cpu.timingPass2 = getl(s, "pass2", 0) != 0;
            if (find_tok(s, "psw1")) register_set32(&cpu.psw.psw1, getx(s, "psw1", 0));
            if (find_tok(s, "psw2")) register_set32(&cpu.psw.psw2, getx(s, "psw2", 0));
            continue; /* no snapshot: setup lines are not trace events */
        }
        if (!strncmp(s, "R ", 2)) {
            int bank, idx; char hx[16];
            if (sscanf(s, "R %d %d %15s", &bank, &idx, hx) == 3)
                register_set32(registerfile_r(&cpu.regFiles[bank], idx), (uint32_t)strtoul(hx, NULL, 16));
            continue;
        }
        if (!strncmp(s, "DSE ", 4)) {
            int bank, idx; long v;
            if (sscanf(s, "DSE %d %d %ld", &bank, &idx, &v) == 3)
                registerfile_set_dse(&cpu.regFiles[bank], idx, (uint32_t)v);
            continue;
        }
        if (!strncmp(s, "MEM ", 4)) {
            unsigned long a, v;
            if (sscanf(s, "MEM %lu %lx", &a, &v) == 2) {
                mcm_set16(&cpu.mainStorage, (uint32_t)a, (uint32_t)v, false);
                track((uint32_t)a);
            }
            continue;
        }
        if (!strncmp(s, "T ", 2)) { do_timing(lineno, s); continue; }

        int rc = -1;
        const char *tag = s; /* first token */
        if (!strncmp(s, "SCHED", 5)) {
            rc = sched_handle_schedule_svc(
                &sched, &cpu, (int)getl(s, "pri", 0), (uint32_t)getl(s, "pde", 0),
                getd(s, "due", cpu.elapsedTimeUs), (RepeatMode)getl(s, "rep", 0),
                getd(s, "ival", 0), getl(s, "hut", 0) != 0, getd(s, "ut", 0),
                getl(s, "hev", 0) != 0, getl(s, "uf", 0) != 0, (uint32_t)getl(s, "ev", 0),
                getl(s, "dep", 0) != 0);
        } else if (!strncmp(s, "ON", 2)) {
            rc = sched_handle_schedule_on_svc(&sched, &cpu, (int)getl(s, "pri", 0),
                                              (uint32_t)getl(s, "pde", 0), (uint32_t)getl(s, "ev", 0));
        } else if (!strncmp(s, "WAIT ", 5)) {
            rc = sched_handle_wait_svc(&sched, &cpu, getd(s, "dt", 0));
        } else if (!strncmp(s, "WUNTIL", 6)) {
            rc = sched_handle_wait_until_svc(&sched, &cpu, getd(s, "at", 0));
        } else if (!strncmp(s, "WFOR", 4)) {
            rc = sched_handle_wait_for_svc(&sched, &cpu, (uint32_t)getl(s, "ev", 0));
        } else if (!strncmp(s, "WDEP", 4)) {
            rc = sched_handle_wait_for_dependent_svc(&sched, &cpu);
        } else if (!strncmp(s, "CLOSE", 5)) {
            rc = sched_handle_task_close(&sched, &cpu);
        } else if (!strncmp(s, "TERMS", 5)) {
            rc = sched_handle_terminate_self_svc(&sched, &cpu);
        } else if (!strncmp(s, "TERM", 4)) {
            uint32_t pd[8];
            rc = sched_handle_terminate_named_svc(&sched, &cpu, pd, parse_pde_csv(s, pd, 8));
        } else if (!strncmp(s, "CANCELS", 7)) {
            rc = sched_handle_cancel_self_svc(&sched, &cpu);
        } else if (!strncmp(s, "CANCEL", 6)) {
            uint32_t pd[8];
            rc = sched_handle_cancel_named_svc(&sched, &cpu, pd, parse_pde_csv(s, pd, 8));
        } else if (!strncmp(s, "UPRI", 4)) {
            rc = sched_handle_update_priority_svc(&sched, &cpu, (int)getl(s, "pri", 0),
                                                  (uint32_t)getl(s, "pde", 0));
        } else if (!strncmp(s, "RESC", 4)) {
            rc = sched_handle_reserve_code_svc(&sched, &cpu, getx(s, "id", 0));
        } else if (!strncmp(s, "RELC", 4)) {
            rc = sched_handle_release_code_svc(&sched, &cpu, getx(s, "id", 0));
        } else if (!strncmp(s, "RESR", 4)) {
            rc = sched_handle_reserve_data_svc(&sched, &cpu, getx(s, "mask", 0));
        } else if (!strncmp(s, "RELR", 4)) {
            rc = sched_handle_release_data_svc(&sched, &cpu, getx(s, "mask", 0));
        } else {
            printf("E %d unknown\n", lineno);
            continue;
        }
        char tagbuf[16];
        size_t tl = strcspn(s, " \t");
        if (tl >= sizeof tagbuf) tl = sizeof tagbuf - 1;
        memcpy(tagbuf, s, tl);
        tagbuf[tl] = 0;
        (void)tag;
        snapshot(tagbuf, lineno, rc);
    }
    fclose(f);
    return 0;
}
