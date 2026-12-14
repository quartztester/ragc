/* yashuttle-halucp oracle probe — scripted UCP command stream driver.
 *
 * Drives the STOCK halucp.c (oracle/stock/halucp.c, compiled VERBATIM)
 * through a line-oriented command script: every line is one deterministic
 * UCP action (memory pokes, OUTRAP/CNTRAP/INTRAP trap triggers, SVC
 * dispatch, input feed/EOF, channel-mode/validation queries). All
 * HalUCP callbacks print tagged lines on stdout so the Rust port can be
 * diffed byte-for-byte.
 *
 * Link set: stock halucp.c + stock mcm.c + regmem.c + util.c +
 * floatIBM.c + ebcdic.c + schedule.c (all VERBATIM from the yaGPC2 tree);
 * only cpu.c's tier symbols (cpu_r/cpu_f/cpu_dump_nia_ring) and
 * symboltable.c's symtable_get_symtype are stubbed in stubs.c — the
 * probe wires the real registerfiles into the CPU struct, so cpu_r/cpu_f
 * are stock bodies; the NIA ring is never populated so the stock
 * cpu_dump_nia_ring early-returns (stub prints nothing = byte-identical);
 * symtable_get_symtype is only referenced by halucp_init_from_symbols,
 * which this probe never calls (trap addresses are poked directly with
 * the exact values init_from_symbols computes: OUTRAP=IOINIT+0x11,
 * CNTRAP=IOINIT+0x40). gpcops.c is compiled verbatim by build.sh as a
 * build check but NOT linked: all six of its engine functions are
 * `static` and wrap the AGEHarness/ap101/debugger tier this headless
 * probe cannot instantiate; its deterministic core (engine status
 * priority, channel-6/5 default IO, shim forwarding) is mirrored in
 * Rust (src/gpcops.rs) and pinned by its own goldens through the same
 * trap/SVC stream + status checks (see NOTES.md).
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "halucp.h"
#include "mcm.h"

Register *cpu_r(CPU *cpu, int x); /* stubs.c: stock cpu.c body */
Register *cpu_f(CPU *cpu, int x);

#define MEM_WORDS 4096

static CPU cpu;
static HalUCP h;

static void out_cb(void *ctx, const char *text, int channel) {
    (void)ctx;
    if (strcmp(text, "\n") == 0) printf("EOL %d\n", channel);
    else if (strcmp(text, "\f") == 0) printf("PG %d\n", channel);
    else printf("OUT %d %s\n", channel, text);
}

static void in_cb(void *ctx, int channel, int iocode) {
    (void)ctx;
    printf("INREQ %d %d\n", channel, iocode);
}

static void err_cb(void *ctx, const char *msg) {
    (void)ctx;
    printf("ERR %s\n", msg);
}

static const char *rest(char *p, size_t n) {
    /* remainder of line after the first n chars, trimmed of trailing NL */
    char *r = p + n;
    size_t l = strlen(r);
    while (l > 0 && (r[l - 1] == '\n' || r[l - 1] == '\r')) r[--l] = '\0';
    while (*r == ' ') r++;
    return r;
}

/* Driver-side mirror of gpcops.c yagpc2_engine()'s post-execution
 * status priority (the static function itself is uncallable from here;
 * see probe.c header). Byte-pinned against Rust src/gpcops.rs. */
static int engine_status_mirror(HalUCP *h) {
    if (h->sendErrorPending) {
        h->sendErrorPending = false;
        return 1000 + h->lastErrNum; /* GPC_ENGINE_WARNING_HAL_S_ERROR_BASE + errNum */
    }
    if (psw_get_wait_state(&cpu.psw))
        return h->haltedOnUnhandledEof ? -2 : -1; /* HALTED_UNHANDLED_EOF / NORMAL */
    if (h->svcTrapped) return -5; /* ERROR_UNHANDLED_TRAP */
    return 0; /* RUNNING */
}

int main(int argc, char **argv) {
    if (argc < 2) { fprintf(stderr, "usage: probe <script>\n"); return 2; }
    FILE *f = fopen(argv[1], "r");
    if (!f) { perror("open"); return 2; }

    memset(&cpu, 0, sizeof cpu);
    psw_init(&cpu.psw); /* real pack1/pack2 field descs (regmem.c) */
    cpu.mainStorage = mcm_create(MEM_WORDS);
    for (int i = 0; i < 3; i++) cpu.regFiles[i] = registerfile_create(i == 2 ? 15 : 7);
    halucp_init(&h, &cpu);
    h.outputCallback = out_cb;
    h.inputCallback = in_cb;
    h.errorCallback = err_cb;
    /* active=true: halucp_init_from_symbols sets this together with the
     * trap addresses; the probe pokes both directly (see header). */
    h.active = true;

    char line[2048];
    while (fgets(line, sizeof line, f)) {
        char *p = line;
        while (*p == ' ') p++;
        if (*p == '#' || *p == '\n' || *p == '\0') continue;
        unsigned a, v;
        int i1, i2;
        if (sscanf(p, "SET lw %d", &i1) == 1) { h.lineWidth = i1; }
        else if (sscanf(p, "SET lpp %d", &i1) == 1) { h.linesPerPage = i1; }
        else if (sscanf(p, "SET fmtblanks %d", &i1) == 1) { h.formatNumBlanks = i1; }
        else if (sscanf(p, "SET chan %d", &i1) == 1) { h.channel = i1; }
        else if (sscanf(p, "SET ascii %d", &i1) == 1) { h.iobufAscii = i1 != 0; }
        else if (sscanf(p, "SET verbose %d", &i1) == 1) { h.verbose = i1 != 0; }
        else if (sscanf(p, "SET svc_enabled %d", &i1) == 1) { h.svcEnabled = i1 != 0; }
        else if (sscanf(p, "SET trap_svc_error %d", &i1) == 1) { h.trapSvcError = i1 != 0; }
        else if (sscanf(p, "SET elapsed %lf", &cpu.elapsedTimeUs) == 1) { }
        else if (sscanf(p, "SET anchor %lf", &cpu.dateTimeAnchorEpochSec) == 1) { }
        else if (sscanf(p, "SET trap_outrap %x", &v) == 1) { h.outrap = v; h.hasTrapAddrs = true; }
        else if (sscanf(p, "SET trap_intrap %x", &v) == 1) { h.intrap = v; h.hasTrapAddrs = true; }
        else if (sscanf(p, "SET trap_cntrap %x", &v) == 1) { h.cntrap = v; h.hasTrapAddrs = true; }
        else if (sscanf(p, "SET iocode_addr %x", &v) == 1) { h.iocodeAddr = v; }
        else if (sscanf(p, "SET iobuf_addr %x", &v) == 1) { h.iobufAddr = v; }
        else if (strncmp(p, "MODE ", 5) == 0) {
            char *sp = p + 5;
            int ch = atoi(sp);
            char *m = strchr(sp, ' ');
            if (m) {
                *m++ = '\0';
                size_t ml = strlen(m);
                while (ml > 0 && (m[ml - 1] == '\n' || m[ml - 1] == '\r')) m[--ml] = '\0';
                halucp_set_channel_mode(&h, ch, m);
            }
        }
        else if (sscanf(p, "MEM %x %x", &a, &v) == 2) {
            mcm_set16(&cpu.mainStorage, a, v, false);
        }
        else if (strncmp(p, "OUT", 3) == 0) {
            int used = halucp_is_trap_addr(&h, h.outrap) && halucp_check_trap(&h, h.outrap);
            printf("TRAP OUT used=%d\n", used);
        }
        else if (strncmp(p, "CTRL", 4) == 0) {
            int used = halucp_is_trap_addr(&h, h.cntrap) && halucp_check_trap(&h, h.cntrap);
            printf("TRAP CTRL used=%d\n", used);
        }
        else if (strncmp(p, "INPUT_EOF", 9) == 0) { halucp_provide_eof(&h); }
        else if (strncmp(p, "INPUT ", 6) == 0) { halucp_provide_input(&h, rest(p, 6)); }
        else if (strncmp(p, "INPUT", 5) == 0) { halucp_provide_input(&h, ""); }
        else if (strncmp(p, "IN", 2) == 0) {
            if (halucp_is_trap_addr(&h, h.intrap)) {
                bool cont = halucp_check_trap(&h, h.intrap);
                printf("TRAP IN used=1 check=%s\n", cont ? "continue" : "block");
            } else {
                printf("TRAP IN used=0\n");
            }
        }
        else if (sscanf(p, "SVC %x", &a) == 1) {
            bool handled = halucp_handle_svc(&h, a, 0);
            printf("SVC %x=%s\n", a, handled ? "handled" : "passed");
        }
        else if (sscanf(p, "FLUSH %d", &i1) == 1) { halucp_flush_channel(&h, i1); }
        else if (strncmp(p, "FLUSHALL", 8) == 0) { halucp_flush_all_pending(&h); }
        else if (sscanf(p, "NOTIFY %d", &i1) == 1) { halucp_notify_interactive_input(&h, i1); }
        else if (sscanf(p, "IOTYPE %d", &i1) == 1) { printf("IOTYPE %d %s\n", i1, halucp_iocode_type_name(i1)); }
        else if (strncmp(p, "VALIDATE ", 9) == 0) {
            char *sp = strchr(p + 9, ' ');
            const char *r = "";
            if (sp) { *sp = '\0'; r = sp + 1; }
            int code = atoi(p + 9);
            size_t rl = strlen(r);
            while (rl > 0 && (r[rl - 1] == '\n' || r[rl - 1] == '\r')) ((char *)r)[--rl] = '\0';
            const char *bad = halucp_validate_input(r, code);
            printf("VALIDATE %d %s -> %s\n", code, r, bad ? bad : "OK");
        }
        else if (sscanf(p, "SETREG %d %x", &i1, &v) == 2) { register_set32(cpu_r(&cpu, i1), v); }
        else if (sscanf(p, "SETFREG %d %x %x", &i1, &a, &v) == 3) {
            register_set32(cpu_f(&cpu, i1 * 2), a);
            register_set32(cpu_f(&cpu, i1 * 2 + 1), v);
        }
        else if (sscanf(p, "REG %d", &i1) == 1) { printf("R%d=%08x\n", i1, register_get32(cpu_r(&cpu, i1))); }
        else if (sscanf(p, "FREG %d", &i1) == 1) {
            printf("F%d=%08x,%08x\n", i1, register_get32(cpu_f(&cpu, i1 * 2)), register_get32(cpu_f(&cpu, i1 * 2 + 1)));
        }
        else if (strncmp(p, "PSW", 3) == 0) {
            printf("PSW1=%08x PSW2=%08x NIA=%x WAIT=%d\n", register_get32(&cpu.psw.psw1),
                   register_get32(&cpu.psw.psw2), psw_get_nia(&cpu.psw), psw_get_wait_state(&cpu.psw));
        }
        else if (sscanf(p, "CHMODE %d", &i1) == 1) { printf("CHMODE %d %s\n", i1, halucp_get_channel_mode(&h, i1)); }
        else if (sscanf(p, "CHSTAT %d", &i1) == 1) {
            printf("CHSTAT %d line=%d col=%d\n", i1, h.lineNumber[i1], h.column[i1]);
        }
        else if (sscanf(p, "DUMP %x %d", &a, &i2) == 2) {
            printf("MEM %x", a);
            for (int i = 0; i < i2; i++) printf(" %04x", mcm_get16(&cpu.mainStorage, a + (uint32_t)i));
            printf("\n");
        }
        else if (strncmp(p, "STATUS", 6) == 0) { printf("STATUS %d\n", engine_status_mirror(&h)); }
        else if (strncmp(p, "STATE", 5) == 0) {
            printf("STATE active=%d waiting=%d svcTrapped=%d haltedEof=%d err=%d:%d sendErrPend=%d "
                   "pendingIO=%d readTerm=%d\n",
                   h.active, h.waitingForInput, h.svcTrapped, h.haltedOnUnhandledEof, h.lastErrGroup,
                   h.lastErrNum, h.sendErrorPending, h.pendingIocode, h.readTerminated);
        }
        else {
            printf("UNKNOWN CMD: %s", p);
        }
    }
    fclose(f);
    return 0;
}
