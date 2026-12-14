/* rtpacer oracle probe: drives the VERBATIM stock rtpacer.c by argv script.
 *
 *   ./probe <script.in>
 *
 * The script is line-oriented (one op per line, '#' starts a comment).
 * All doubles enter as 16-hex-digit raw IEEE-754 bit patterns so no float
 * lexical parsing rides inside the driver under test.  stdout carries the
 * transcript (op echoes, dumps, stub echoes); rtpacer's own stderr lines
 * (YAGPC_PACETRACE report, rate-change notices) interleave in line order —
 * run_goldens.sh merges with 2>&1 and stdout is unbuffered here.
 *
 * Ops:
 *   T <bits>             set fake monotonic clock
 *   SIM <bits>           set theCpu.elapsedTimeUs
 *   WAIT <0|1>           scripted psw_get_wait_state answer
 *   CANWAKE <0|1>        scripted cpu_can_wake answer
 *   WAKEONADV <0|1>      an advance_idle_ns call clears the wait state
 *   INIT <facbits> <tobits> <gpcid>   rtpacer_init (clock must be T-set first)
 *   GPCID <n>            p->gpcId = n (run.c writes this field directly)
 *   AHEAD                print rtpacer_ahead_ms() bits
 *   PACE                 rtpacer_pace()
 *   WALLMS               print rtpacer_wall_ms() bits
 *   PAUSED               print rtpacer_paused() 0/1
 *   PAUSEPOLL            rtpacer_pause_poll()
 *   REBASE <0..3>        rtpacer_rebase(why)
 *   RESYNC               rtpacer_resync()
 *   ENTERIDLE            rtpacer_enter_idle()
 *   ADVANCE              rtpacer_advance_idle(); print enum + result name
 *   RESNAME <int>        rtpacer_result_name((RTPaceResult)n)
 *   SETCAP <bits>        rtpacer_set_idle_cap_ns()
 *   NOTELOOP <w> <s>     rtpacer_note_idle_loop()
 *   NOTEPEER <w> <0|1>   rtpacer_note_peer_hold()
 *   NOTEBUS <w>          rtpacer_note_bus_service()
 *   NOTEEXEC <w>         rtpacer_note_exec()
 *   RATEFILE <text...>   write text verbatim to $YAGPC_RATE_FILE (no newline)
 *   GPRINT <bits>        printf %g of the value (pins cfmt against glibc)
 *   DUMP                 full pacer + stub state, bit-exact
 */
#include "../oracle/stock/rtpacer.h"
#include "stock/cpu.h"
#include <errno.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern double g_fake_now;
extern int g_wait;
extern int g_canwake;
extern int g_wake_on_adv;

static RTPacer p;
static CPU theCpu;

static double bits2d(const char *tok) {
    uint64_t b = strtoull(tok, NULL, 16);
    double v;
    memcpy(&v, &b, sizeof v);
    return v;
}

static void d2hex(const char *tag, double v) {
    uint64_t b;
    memcpy(&b, &v, sizeof b);
    printf("%s %016llx\n", tag, (unsigned long long)b);
}

#define DBLFIELD(name) d2hex("  " #name, p.name)
#define LDFIELD(name) printf("  " #name " %lld\n", (long long)p.name)

static void dump(void) {
    printf("DUMP\n");
    DBLFIELD(factor);
    printf("  rateCheckSeconds %016llx\n", ({ uint64_t b; memcpy(&b, &p.rateCheckSeconds, 8); b; }));
    printf("  paused %d\n", p.paused ? 1 : 0);
    DBLFIELD(idleTimeoutMs);
    DBLFIELD(minSleepMs);
    DBLFIELD(idlePollSeconds);
    DBLFIELD(wallStartSeconds);
    DBLFIELD(simStartUs);
    DBLFIELD(wallBirthSeconds);
    DBLFIELD(idleStartWallSeconds);
    DBLFIELD(idleStartSimUs);
    DBLFIELD(statLastReportSeconds);
    DBLFIELD(statIdleWallSeconds);
    DBLFIELD(statSleepSeconds);
    LDFIELD(statIdleCalls);
    LDFIELD(statCappedCalls);
    DBLFIELD(statCappedLostMs);
    LDFIELD(statRebaseCalls);
    DBLFIELD(statRebaseLostMs);
    for (int i = 0; i < 4; i++) {
        printf("  whyCalls%d %lld\n", i, (long long)p.statRebaseWhyCalls[i]);
        printf("  whyMs%d %016llx\n", i, ({ uint64_t b; memcpy(&b, &p.statRebaseWhyMs[i], 8); b; }));
    }
    DBLFIELD(statIdleLoopWallS);
    DBLFIELD(statIdleLoopSimS);
    DBLFIELD(statFlushWallS);
    LDFIELD(statFlushCalls);
    DBLFIELD(statExecWallS);
    LDFIELD(statExecCalls);
    DBLFIELD(statHoldWallS);
    LDFIELD(statHoldCalls);
    LDFIELD(statHoldGot);
    printf("  gpcId %d\n", p.gpcId);
    printf("  clock %016llx\n", ({ uint64_t b; memcpy(&b, &g_fake_now, 8); b; }));
    printf("  cpu sim=%016llx wait=%d\n",
           ({ uint64_t b; memcpy(&b, &theCpu.elapsedTimeUs, 8); b; }), g_wait);
}

int main(int argc, char **argv) {
    if (argc < 2) { fprintf(stderr, "usage: probe script.in\n"); return 2; }
    setvbuf(stdout, NULL, _IONBF, 0);
    /* stock stderr uses fprintf(stderr,...) which is unbuffered by default;
     * no setvbuf needed. */
    FILE *f = fopen(argv[1], "r");
    if (!f) { fprintf(stderr, "probe: cannot open %s: %s\n", argv[1], strerror(errno)); return 2; }
    memset(&theCpu, 0, sizeof theCpu);

    char line[4096];
    while (fgets(line, sizeof line, f)) {
        char *nl = strchr(line, '\n');
        if (nl) *nl = '\0';
        if (line[0] == '#' || line[0] == '\0') continue;
        char op[64];
        char a1[128], a2[128];
        int n = sscanf(line, "%63s %127s %127s", op, a1, a2);
        if (strcmp(op, "T") == 0) { g_fake_now = bits2d(a1); printf("T\n"); }
        else if (strcmp(op, "SIM") == 0) { theCpu.elapsedTimeUs = bits2d(a1); printf("SIM\n"); }
        else if (strcmp(op, "WAIT") == 0) { g_wait = atoi(a1); printf("WAIT %d\n", g_wait); }
        else if (strcmp(op, "CANWAKE") == 0) { g_canwake = atoi(a1); printf("CANWAKE %d\n", g_canwake); }
        else if (strcmp(op, "WAKEONADV") == 0) { g_wake_on_adv = atoi(a1); printf("WAKEONADV %d\n", g_wake_on_adv); }
        else if (strcmp(op, "INIT") == 0) {
            rtpacer_init(&p, &theCpu, bits2d(a1), bits2d(a2));
            printf("INIT\n");
        }
        else if (strcmp(op, "GPCID") == 0) { p.gpcId = atoi(a1); printf("GPCID %d\n", p.gpcId); }
        else if (strcmp(op, "AHEAD") == 0) { printf("AHEAD\n"); d2hex("AHEADMS", rtpacer_ahead_ms(&p)); }
        else if (strcmp(op, "PACE") == 0) { printf("PACE-OP\n"); rtpacer_pace(&p); }
        else if (strcmp(op, "WALLMS") == 0) { printf("WALLMS\n"); d2hex("WALLMSV", rtpacer_wall_ms(&p)); }
        else if (strcmp(op, "PAUSED") == 0) { printf("PAUSED %d\n", rtpacer_paused(&p) ? 1 : 0); }
        else if (strcmp(op, "PAUSEPOLL") == 0) { printf("PAUSEPOLL\n"); rtpacer_pause_poll(&p); }
        else if (strcmp(op, "REBASE") == 0) { printf("REBASE\n"); rtpacer_rebase(&p, (RTPaceRebaseWhy)atoi(a1)); }
        else if (strcmp(op, "RESYNC") == 0) { printf("RESYNC\n"); rtpacer_resync(&p); }
        else if (strcmp(op, "ENTERIDLE") == 0) { printf("ENTERIDLE\n"); rtpacer_enter_idle(&p); }
        else if (strcmp(op, "ADVANCE") == 0) {
            printf("ADVANCE\n");
            RTPaceResult r = rtpacer_advance_idle(&p);
            printf("RES %d %s\n", (int)r, rtpacer_result_name(r));
        }
        else if (strcmp(op, "RESNAME") == 0) {
            printf("RESNAME %s\n", rtpacer_result_name((RTPaceResult)atoi(a1)));
        }
        else if (strcmp(op, "SETCAP") == 0) { printf("SETCAP\n"); rtpacer_set_idle_cap_ns(bits2d(a1)); }
        else if (strcmp(op, "NOTELOOP") == 0) { printf("NOTELOOP\n"); rtpacer_note_idle_loop(&p, bits2d(a1), bits2d(a2)); }
        else if (strcmp(op, "NOTEPEER") == 0) { printf("NOTEPEER\n"); rtpacer_note_peer_hold(&p, bits2d(a1), atoi(a2)); }
        else if (strcmp(op, "NOTEBUS") == 0) { printf("NOTEBUS\n"); rtpacer_note_bus_service(&p, bits2d(a1)); }
        else if (strcmp(op, "NOTEEXEC") == 0) { printf("NOTEEXEC\n"); rtpacer_note_exec(&p, bits2d(a1)); }
        else if (strcmp(op, "RATEFILE") == 0) {
            const char *path = getenv("YAGPC_RATE_FILE");
            printf("RATEFILE\n"); /* path NOT echoed: mktemp paths are not reproducible */
            if (path) {
                const char *content = (strcmp(line, "RATEFILE") == 0) ? "" : line + 9;
                FILE *w = fopen(path, "w");
                if (!w) perror("probe: ratefile");
                else { fputs(content, w); fclose(w); }
            }
        }
        else if (strcmp(op, "GPRINT") == 0) { printf("GPRINT %g\n", bits2d(a1)); }
        else if (strcmp(op, "DUMP") == 0) { dump(); }
        else { printf("UNKNOWN-OP %s\n", op); return 3; }
    }
    fclose(f);
    printf("END\n");
    return 0;
}
