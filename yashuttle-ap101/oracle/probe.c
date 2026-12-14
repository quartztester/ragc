/* yashuttle-ap101 oracle probe.
 *
 * Links VERBATIM stock ap101.c + the stock data layer (regmem/mcm/membus/
 * util/envcache) and drives it with a scripted scenario file, printing a
 * canonical transcript (stdout state + stock's stderr diagnostics, both
 * line-flushed so the order is deterministic).
 *
 * The cpu / iop entry points ap101.c calls are scripted STUBS here (the
 * CPU/IOP bodies belong to other tiers); the seam they form is exactly
 * what the Rust Machine trait mirrors in src/.
 *
 * Usage: probe <scenario.in>       (run from an empty scratch CWD;
 * scenario `write`/snapshot/trace files land in CWD)
 *
 * Scenario lines (tokens split on whitespace, '#' starts a comment):
 *   env NAME=VALUE      setenv BEFORE any ap101 call (stock caches env
 *                       on first use; all env lines must precede ops)
 *   write PATH b0 b1..  write raw hex bytes to PATH (YAGPC_LOADBIN input)
 *   set_t US            cpu.elapsedTimeUs = US (double)
 *   setmem A V          mcm_set16(&cpu.mainStorage, A, V, false)
 *   prot A 0|1          membus_set_store_protect(ram, A, v)
 *   setreg BANK I V     register_set32(registerfile_r(regFiles[BANK],I),V)
 *   setdse BANK I V     registerfile_set_dse(regFiles[BANK], I, V)
 *   setnia V            psw_set_nia;  setbsr/setdsr likewise
 *   exec1 DELTA         ap101_exec1 (stub cpu_exec1 advances elapsed by DELTA)
 *   tick DELTA          ap101_tick   (stub cpu_tick advances elapsed by DELTA)
 *   resync              ap101_iop_resync
 *   reset               ap101_reset
 *   sysreset            ap101_system_reset
 *   dump LO HI          print halfwords LO..HI: "hw %05x %04x %d" (val,prot)
 *   dumpregs            print all reg banks, dse, psw raw + decoded fields
 *   file PATH           print "file PATH len=N sum=SUM head=HEX" (u32 sum)
 *
 * ap101_pccount_report() fires via stock's own atexit -- i.e. after the
 * "=== end" marker below, exactly as it does at probe exit.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <ctype.h>

#include "ap101.h"

/* ------------------------------------------------------------------ */
/* scripted cpu / iop stubs (the seam the Rust Machine trait mirrors) */
static double stubStep = 0.0;   /* elapsed advance for the next exec1/tick */
static int cCe = 0, cIe = 0, cCt = 0, cSrC = 0, cSrI = 0, cDp = 0;
static AP101 g;

void cpu_init(CPU *cpu) {
    /* Mirrors stock cpu_init for the fields ap101.c touches: full
     * 0x40000-word mainStorage, 3x registerfile_create(8), psw_init,
     * elapsed clock at 0. */
    cpu->mainStorage = mcm_create(0x40000);
    cpu->ram = NULL;
    cpu->regFiles[0] = registerfile_create(8);
    cpu->regFiles[1] = registerfile_create(8);
    cpu->regFiles[2] = registerfile_create(8);
    psw_init(&cpu->psw);
    memset(&cpu->intPending, 0, sizeof(cpu->intPending));
    cpu->intCode = 0;
    cpu->iop = NULL;
    cpu->elapsedTimeUs = 0.0;
}
void cpu_free(CPU *cpu) {
    mcm_free(&cpu->mainStorage);
    for (int i = 0; i < 3; i++) registerfile_free(&cpu->regFiles[i]);
}
void cpu_exec1(CPU *cpu) { cCe++; cpu->elapsedTimeUs += stubStep; }
void cpu_tick(CPU *cpu)  { cCt++; cpu->elapsedTimeUs += stubStep; }
void cpu_system_reset(CPU *cpu) { (void)cpu; cSrC++; }
Register *cpu_r(CPU *cpu, int x) {
    return registerfile_r(&cpu->regFiles[psw_get_reg_set(&cpu->psw)], x);
}

void iop_init(IOP *iop, CPU *cpu) { memset(iop, 0, sizeof(*iop)); iop->cpu = cpu; }
void iop_free(IOP *iop) { (void)iop; }
void iop_exec(IOP *iop) { (void)iop; cIe++; }
void iop_set_servicer(IOP *iop, GpcServicerFn fn, void *ctx) {
    iop->servicer = fn; iop->servicerCtx = ctx;
}
void iop_system_reset(IOP *iop) { (void)iop; cSrI++; }
void iop_dump_procs(IOP *iop) { (void)iop; cDp++; printf("stub dump_procs\n"); }

/* ap101_pccount_report is stock's; declared here only for clarity. */
void ap101_pccount_report(void);

/* ------------------------------------------------------------------ */
static void state(const char *raw) {
    printf("# %s\n", raw);
    printf("state t=%.6f next=%.6f ce=%d ie=%d ct=%d src=%d sri=%d dp=%d\n",
           g.cpu.elapsedTimeUs, g.iopNextPassUs, cCe, cIe, cCt, cSrC, cSrI, cDp);
    fflush(stdout);
}

static char *trim(char *s) {
    while (*s && isspace((unsigned char)*s)) s++;
    char *e = s + strlen(s);
    while (e > s && isspace((unsigned char)e[-1])) *--e = '\0';
    return s;
}

static long hexv(const char *s) { return (long)strtol(s, NULL, 16); }

int main(int argc, char **argv) {
    if (argc != 2) { fprintf(stderr, "usage: probe <scenario.in>\n"); return 2; }
    setvbuf(stdout, NULL, _IOLBF, 0);   /* deterministic stderr/stdout order */

    FILE *f = fopen(argv[1], "r");
    if (!f) { fprintf(stderr, "probe: cannot open %s\n", argv[1]); return 2; }

    ap101_init(&g);   /* stub cpu_init/iop_init + membus_create wiring */

    char line[1024];
    while (fgets(line, sizeof(line), f)) {
        char *h = strchr(line, '#'); if (h) *h = '\0';
        char *raw = trim(line);
        if (!*raw) continue;

        if (!strncmp(raw, "env ", 4)) {
            char *eq = strchr(raw + 4, '=');
            if (!eq) { printf("BAD %s\n", raw); continue; }
            *eq = '\0';
            setenv(trim(raw + 4), trim(eq + 1), 1);
        } else if (!strncmp(raw, "write ", 6)) {
            char *save = NULL;
            char *tok = strtok_r(raw + 6, " \t", &save);
            if (!tok) continue;
            FILE *w = fopen(tok, "wb");
            if (!w) { printf("BAD write %s\n", tok); continue; }
            while ((tok = strtok_r(NULL, " \t", &save)) != NULL) {
                unsigned v = (unsigned)strtoul(tok, NULL, 16);
                fputc((int)(v & 0xff), w);
            }
            fclose(w);
        } else if (!strncmp(raw, "set_t ", 6)) {
            g.cpu.elapsedTimeUs = strtod(raw + 6, NULL);
        } else if (!strncmp(raw, "setmem ", 7)) {
            char a[32], v[32];
            if (sscanf(raw + 7, "%31s %31s", a, v) == 2)
                mcm_set16(&g.cpu.mainStorage, (uint32_t)hexv(a),
                          (uint32_t)hexv(v), false);
        } else if (!strncmp(raw, "prot ", 5)) {
            char a[32]; int v = 0;
            if (sscanf(raw + 5, "%31s %d", a, &v) == 2)
                membus_set_store_protect(&g.ram, (uint32_t)hexv(a), v != 0);
        } else if (!strncmp(raw, "setreg ", 7)) {
            int b = 0, i = 0; char v[32];
            if (sscanf(raw + 7, "%d %d %31s", &b, &i, v) == 3)
                register_set32(registerfile_r(&g.cpu.regFiles[b], i),
                               (uint32_t)hexv(v));
        } else if (!strncmp(raw, "setdse ", 7)) {
            int b = 0, i = 0; char v[32];
            if (sscanf(raw + 7, "%d %d %31s", &b, &i, v) == 3)
                registerfile_set_dse(&g.cpu.regFiles[b], i, (uint32_t)hexv(v));
        } else if (!strncmp(raw, "setnia ", 7)) {
            psw_set_nia(&g.cpu.psw, (uint32_t)hexv(raw + 7));
        } else if (!strncmp(raw, "setbsr ", 7)) {
            psw_set_bsr(&g.cpu.psw, (uint32_t)hexv(raw + 7));
        } else if (!strncmp(raw, "setdsr ", 7)) {
            psw_set_dsr(&g.cpu.psw, (uint32_t)hexv(raw + 7));
        } else if (!strncmp(raw, "exec1 ", 6)) {
            stubStep = strtod(raw + 6, NULL);
            ap101_exec1(&g);
            state(raw);
        } else if (!strncmp(raw, "tick ", 5)) {
            stubStep = strtod(raw + 5, NULL);
            ap101_tick(&g);
            state(raw);
        } else if (!strcmp(raw, "resync")) {
            ap101_iop_resync(&g); state(raw);
        } else if (!strcmp(raw, "reset")) {
            ap101_reset(&g); state(raw);
        } else if (!strcmp(raw, "sysreset")) {
            ap101_system_reset(&g); state(raw);
        } else if (!strncmp(raw, "dump ", 5)) {
            char a[32], b[32];
            if (sscanf(raw + 5, "%31s %31s", a, b) == 2)
                for (long k = hexv(a); k <= hexv(b); k++)
                    printf("hw %05lx %04x %d\n", k,
                           mcm_get16(&g.cpu.mainStorage, (uint32_t)k),
                           mcm_get_store_protect(&g.cpu.mainStorage,
                                                 (uint32_t)k) ? 1 : 0);
        } else if (!strcmp(raw, "dumpregs")) {
            for (int b = 0; b <= 2; b++)
                for (int i = 0; i <= 7; i++)
                    printf("r%d_%d %08x\n", b, i,
                           register_get32(registerfile_r(&g.cpu.regFiles[b], i)));
            for (int b = 0; b <= 1; b++)
                for (int i = 0; i <= 7; i++)
                    printf("dse%d_%d %x\n", b, i,
                           registerfile_get_dse(&g.cpu.regFiles[b], i));
            printf("psw1 %08x psw2 %08x nia %05x bsr %x dsr %x\n",
                   register_get32(&g.cpu.psw.psw1), register_get32(&g.cpu.psw.psw2),
                   (unsigned)psw_get_nia(&g.cpu.psw),
                   (unsigned)psw_get_bsr(&g.cpu.psw),
                   (unsigned)psw_get_dsr(&g.cpu.psw));
        } else if (!strncmp(raw, "file ", 5)) {
            char path[512];
            if (sscanf(raw + 5, "%511s", path) == 1) {
                FILE *r = fopen(path, "rb");
                if (r == NULL) { printf("file %s MISSING\n", path); }
                else {
                    long n = 0; unsigned sum = 0; char head[3 * 16 + 1];
                    int hp = 0, c;
                    while ((c = fgetc(r)) != EOF) {
                        sum += (unsigned)c;
                        if (n < 16) hp += snprintf(head + hp, sizeof(head) - (size_t)hp,
                                                   "%02x", c);
                        n++;
                    }
                    fclose(r);
                    head[hp] = '\0';
                    printf("file %s len=%ld sum=%u head=%s\n", path, n, sum, head);
                }
            }
        } else {
            printf("BAD %s\n", raw);
        }
    }
    fclose(f);
    printf("=== end\n");
    fflush(stdout);
    /* stock's ap101_pc_count registers ap101_pccount_report() via atexit;
     * it fires after main returns, i.e. after "=== end" above. */
    return 0;
}
