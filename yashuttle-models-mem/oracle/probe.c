/* LINE-ORIENTED COMMAND DRIVER for the stock MMU/MTU memory-unit models.
 *
 *     probe mmu <wsdir>   |   probe mtu <wsdir>
 *
 * Reads a command stream on stdin, drives the stock model, prints a byte-
 * exact transcript on stdout.  src/driver.rs is the Rust twin of this
 * driver over the Rust port, so a golden is a pure stdout byte-diff.
 *
 * Time and doubles cross the stream as IEEE-754 bit patterns (16 hex
 * digits); "0" means "no value" (NULL pointer / unset).  Decimal round-
 * trips would put float formatting in the pin.  Everything the model
 * itself prints (reports) goes to stderr in stock; REPORT captures stderr
 * verbatim (minus lines belonging to delegated device models — mdmdev/
 * valve/eiu/mec/lps/startrk/kuradar/vehdyn, see NOTES) into the transcript.
 *
 * Link set: the VERBATIM tier copy (oracle/stock/<model>.c) plus stock
 * support TUs from the reference tree (see build.sh).  Device models
 * (mdmdev/valve/eiu/mec/lps) link in but are exercised by no fixture:
 * the stream never issues a command their models answer (see NOTES).
 */
#define _POSIX_C_SOURCE 200809L
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "mmumodel.h"
#include "mtumodel.h"

static char wsdir[1024];
static int isMmu;

static int is_filter_prefix(const char *s) {
    static const char *const P[] = { "valve:", "eiu:", "mec:", "lps:",
        "mdmdev:", "startrk:", "kuradar:", "vehdyn:", NULL };
    for (int i = 0; P[i]; i++)
        if (strncmp(s, P[i], strlen(P[i])) == 0) return 1;
    return 0;
}

/* Run fn with stderr redirected to a buffer; print captured, filtered.
 * From main() onward stderr permanently rides a tmpfile; REPORT flushes
 * whatever the model has written since the last REPORT (live diagnostics:
 * MTUTRACE/DECLINED/UNANSWERED lines) and then fn()'s own report.  The
 * Rust driver mirrors this with a pending-lines vector. */
typedef void (*ReportFn)(void);
static FILE *logFile;
static long logPos;
static int is_filter_prefix(const char *s);
static void capture_report(ReportFn fn) {
    fflush(stderr);
    fn();
    fflush(stderr);
    printf("REPORT-BEGIN\n");
    fseek(logFile, logPos, SEEK_SET);
    char line[131072];
    while (fgets(line, sizeof line, logFile)) {
        size_t n = strlen(line);
        if (n && line[n - 1] == '\n') line[--n] = '\0';
        if (n && is_filter_prefix(line)) continue;
        printf("%s\n", line);
    }
    logPos = ftell(logFile);
    printf("REPORT-END\n");
}

static double unbits(const char *s) {
    unsigned long long b = strtoull(s, NULL, 16);
    double d;
    memcpy(&d, &b, sizeof d);
    return d;
}
static void printbits(const char *tag, double v) {
    unsigned long long b;
    memcpy(&b, &v, sizeof b);
    printf("%s %016llx\n", tag, b);
}

/* per-stream doubles whose ADDRESSES the model holds */
static double clkV, offV, epochV;
static int haveClk, haveOff, haveEpoch;

static MmuModel *mm;
static struct MtuModel *mt;
static void report_mmu(void);
static void report_mtu(void);

static void mtu_set_times(struct MtuModel *m) {
    mtumodel_set_clock(m, haveClk ? &clkV : NULL);
    mtumodel_set_clock_offset(m, haveOff ? &offV : NULL);
    mtumodel_set_epoch(m, haveEpoch ? &epochV : NULL);
}

int main(int argc, char **argv) {
    if (argc < 3) { fprintf(stderr, "usage: probe mmu|mtu <wsdir>\n"); return 2; }
    isMmu = strcmp(argv[1], "mmu") == 0;
    snprintf(wsdir, sizeof wsdir, "%s", argv[2]);
    logFile = tmpfile();
    if (!logFile) return 2;
    dup2(fileno(logFile), fileno(stderr));
    char line[131072];
    char op[64], a[512], b[512], c[512], d[512], e[512];
    while (fgets(line, sizeof line, stdin)) {
        char *nl = strchr(line, '\n');
        if (nl) *nl = '\0';
        a[0] = b[0] = c[0] = d[0] = e[0] = '\0';
        int nf = sscanf(line, "%63s %511s %511s %511s %511s %511s",
                        op, a, b, c, d, e);
        if (nf < 1 || op[0] == '#') continue;

        if (!strcmp(op, "ENV")) {
            if (!strcmp(b, "-")) unsetenv(a); else setenv(a, b, 1);
        } else if (!strcmp(op, "ECHO")) {
            printf("ECHO %s\n", a);
        } else if (!strcmp(op, "FILE")) {
            char path[1200];
            snprintf(path, sizeof path, "%s/%s", wsdir, a);
            FILE *f = fopen(path, "wb");
            /* hex payload = rest of the line after the name; it can be
             * longer than sscanf's %511s field, so parse it by hand. */
            char *p = line + strspn(line, " \t");
            p += strcspn(p, " \t");
            p += strspn(p, " \t");
            p += strcspn(p, " \t");
            p += strspn(p, " \t");
            char *hex = p;
            size_t n = strlen(hex) / 2;
            for (size_t i = 0; i < n && f; i++) {
                char hh[3] = { hex[2 * i], hex[2 * i + 1], 0 };
                fputc((int)strtol(hh, NULL, 16), f);
            }
            printf("FILE %s %d\n", a, f ? (int)n : -1);
            if (f) fclose(f);
        } else if (!strcmp(op, "REPORT")) {
            capture_report(isMmu ? report_mmu : report_mtu);
        } else if (!strcmp(op, "CLEAR")) {
            size_t n = isMmu ? mmumodel_clear_input(mm, atoi(a))
                             : mtumodel_clear_input(mt, atoi(a));
            printf("CLEAR %zu\n", n);
        } else if (isMmu && !strcmp(op, "OPEN")) {
            /* OPEN <unit> [volname] */
            char path[1200];
            const char *vol = NULL;
            if (a[0] && b[0] && strcmp(b, "-")) {
                snprintf(path, sizeof path, "%s/%s", wsdir, b);
                vol = path;
            }
            mm = mmumodel_create(atoi(a), vol);
            printf("OPEN %s\n", mm ? "OK" : "NULL");
        } else if (isMmu && !strcmp(op, "CLK")) {
            static double cv;
            cv = unbits(a);
            mmumodel_set_clock(mm, strcmp(a, "0") ? &cv : NULL);
        } else if (isMmu && !strcmp(op, "BUS")) {
            printf("BUS %d\n", mmumodel_bus(mm));
        } else if (isMmu && !strcmp(op, "XFER")) {
            printf("XFER %d\n", mmumodel_in_transfer(mm) ? 1 : 0);
        } else if (isMmu && !strcmp(op, "CMD")) {
            /* CMD <gpc> <bus> <wordHex> <sharedBits|-> */
            GpcServiceInput in; GpcServiceOutput out;
            memset(&in, 0, sizeof in); memset(&out, 0, sizeof out);
            in.busID = atoi(b); in.in.word = (uint32_t)strtoul(c, NULL, 16);
            mmumodel_service_as(mm, atoi(a),
                                strcmp(d, "-") ? unbits(d) : -1.0,
                                GPC_SVC_XMIT_CMD, &in, &out);
            printf("CMD %d\n", out.out.xmit.ok ? 1 : 0);
        } else if (isMmu && !strcmp(op, "WORD")) {
            GpcServiceInput in; GpcServiceOutput out;
            memset(&in, 0, sizeof in); memset(&out, 0, sizeof out);
            in.busID = atoi(b); in.in.word = (uint32_t)strtoul(c, NULL, 16);
            mmumodel_service_as(mm, atoi(a),
                                strcmp(d, "-") ? unbits(d) : -1.0,
                                GPC_SVC_XMIT_WORD, &in, &out);
            printf("WRD %d\n", out.out.xmit.ok ? 1 : 0);
        } else if (isMmu && !strcmp(op, "POLL")) {
            /* POLL <gpc> <bus> <sharedBits|-> */
            GpcServiceInput in; GpcServiceOutput out;
            memset(&in, 0, sizeof in); memset(&out, 0, sizeof out);
            in.busID = atoi(b);
            mmumodel_service_as(mm, atoi(a),
                                strcmp(c, "-") ? unbits(c) : -1.0,
                                GPC_SVC_RECV_POLL, &in, &out);
            printf("POLL %d\n", out.out.poll.available ? 1 : 0);
        } else if (isMmu && !strcmp(op, "RECV")) {
            GpcServiceInput in; GpcServiceOutput out;
            memset(&in, 0, sizeof in); memset(&out, 0, sizeof out);
            in.busID = atoi(b);
            mmumodel_service_as(mm, atoi(a),
                                strcmp(c, "-") ? unbits(c) : -1.0,
                                GPC_SVC_RECV_WORD, &in, &out);
            printf("RECV %d %08x\n", out.out.recv.available ? 1 : 0, out.out.recv.word);
        } else if (isMmu && !strcmp(op, "DRAIN")) {
            /* DRAIN <gpc> <sharedBits|-> <bus> */
            int n = 0, syncs = 0;
            for (;;) {
                GpcServiceInput in; GpcServiceOutput out;
                memset(&in, 0, sizeof in); memset(&out, 0, sizeof out);
                in.busID = atoi(c);
                mmumodel_service_as(mm, atoi(a),
                                    strcmp(b, "-") ? unbits(b) : -1.0,
                                    GPC_SVC_RECV_WORD, &in, &out);
                if (!out.out.recv.available) break;
                if (n >= 40000) { printf("DRAIN-CAP\n"); break; }
                if (out.out.recv.word & 0x80000000u) syncs++;
                printf("W %08x\n", out.out.recv.word);
                n++;
            }
            printf("DRAIN n=%d syncs=%d\n", n, syncs);
        } else if (isMmu && !strcmp(op, "DUMP")) {
            printf("DUMP %d\n", mmumodel_dump(mm, wsdir, unbits(a)) ? 1 : 0);
        } else if (isMmu && !strcmp(op, "LOAD")) {
            printf("LOAD %d\n", mmumodel_load(mm, wsdir, unbits(a)) ? 1 : 0);
        } else if (isMmu && !strcmp(op, "CAT")) {
            char path[1200];
            snprintf(path, sizeof path, "%s/%s", wsdir, a);
            FILE *f = fopen(path, "rb");
            printf("CAT %s %d\n", a, f ? 1 : 0);
            if (f) {
                int ch; long n = 0;
                while ((ch = fgetc(f)) != EOF) {
                    printf("%02x", ch);
                    if (++n % 32 == 0) printf("\n");
                }
                if (n % 32) printf("\n");
                printf("CAT-LEN %ld\n", n);
                fclose(f);
            }
        } else if (!isMmu && !strcmp(op, "CREATE")) {
            mt = mtumodel_create();
            printf("CREATE %s\n", mt ? "OK" : "NULL");
        } else if (!isMmu && !strcmp(op, "CLK")) {
            clkV = unbits(a); haveClk = 1; mtu_set_times(mt);
        } else if (!isMmu && !strcmp(op, "OFF")) {
            offV = unbits(a); haveOff = 1; mtu_set_times(mt);
        } else if (!isMmu && !strcmp(op, "EPOCH")) {
            epochV = unbits(a); haveEpoch = 1; mtu_set_times(mt);
        } else if (!isMmu && !strcmp(op, "SHARED")) {
            double sv = unbits(a);
            mtumodel_set_shared_us(mt, sv);      /* SHARED 0 means unset */
        } else if (!isMmu && !strcmp(op, "ARM")) {
            mtumodel_set_armed_words(mt, atoi(a));
        } else if (!isMmu && !strcmp(op, "CMD")) {
            /* CMD <gpc> <bus> <wordHex> */
            GpcServiceInput in; GpcServiceOutput out;
            memset(&in, 0, sizeof in); memset(&out, 0, sizeof out);
            in.busID = atoi(b); in.in.word = (uint32_t)strtoul(c, NULL, 16);
            mtumodel_service_as(mt, atoi(a), GPC_SVC_XMIT_CMD, &in, &out);
            printf("CMD %d\n", out.out.xmit.ok ? 1 : 0);
        } else if (!isMmu && !strcmp(op, "WORD")) {
            GpcServiceInput in; GpcServiceOutput out;
            memset(&in, 0, sizeof in); memset(&out, 0, sizeof out);
            in.busID = atoi(b); in.in.word = (uint32_t)strtoul(c, NULL, 16);
            mtumodel_service_as(mt, atoi(a), GPC_SVC_XMIT_WORD, &in, &out);
            printf("WRD %d\n", out.out.xmit.ok ? 1 : 0);
        } else if (!isMmu && !strcmp(op, "POLL")) {
            GpcServiceInput in; GpcServiceOutput out;
            memset(&in, 0, sizeof in); memset(&out, 0, sizeof out);
            in.busID = atoi(b);
            mtumodel_service_as(mt, atoi(a), GPC_SVC_RECV_POLL, &in, &out);
            printf("POLL %d\n", out.out.poll.available ? 1 : 0);
        } else if (!isMmu && !strcmp(op, "RECV")) {
            GpcServiceInput in; GpcServiceOutput out;
            memset(&in, 0, sizeof in); memset(&out, 0, sizeof out);
            in.busID = atoi(b);
            mtumodel_service_as(mt, atoi(a), GPC_SVC_RECV_WORD, &in, &out);
            printf("RECV %d %08x\n", out.out.recv.available ? 1 : 0, out.out.recv.word);
        } else if (!isMmu && !strcmp(op, "DRAIN")) {
            /* DRAIN <gpc> <bus> — poll/recv pairs until the bus is quiet */
            int n = 0, syncs = 0;
            uint32_t first = 0xffffffffu;
            for (;;) {
                GpcServiceInput in; GpcServiceOutput out;
                memset(&in, 0, sizeof in); memset(&out, 0, sizeof out);
                in.busID = atoi(b);
                mtumodel_service_as(mt, atoi(a), GPC_SVC_RECV_POLL, &in, &out);
                if (!out.out.poll.available) break;
                memset(&out, 0, sizeof out);
                mtumodel_service_as(mt, atoi(a), GPC_SVC_RECV_WORD, &in, &out);
                if (!out.out.recv.available) break;
                if (n >= 40000) { printf("DRAIN-CAP\n"); break; }
                if (out.out.recv.word & 0x80000000u) syncs++;
                else if (first == 0xffffffffu) first = out.out.recv.word;
                printf("W %08x\n", out.out.recv.word);
                n++;
            }
            printf("DRAIN n=%d syncs=%d first=%08x\n", n, syncs, first);
        } else if (!isMmu && !strcmp(op, "ARMNOTE")) {
            mtumodel_note_arm(atoi(a), atoi(b), atoi(c) != 0, unbits(d));
            printf("ARMNOTE ok\n");
        } else if (!isMmu && !strcmp(op, "MASK")) {
            printf("MASK %08x\n", mtumodel_bus_mask());
        } else if (!isMmu && !strcmp(op, "OWN")) {
            printf("OWN %d\n", mtumodel_owns_bus(atoi(a)) ? 1 : 0);
        } else if (!isMmu && !strcmp(op, "LOCKED")) {
            printf("LOCKED %d\n", mtumodel_locked_mode() ? 1 : 0);
        } else if (!isMmu && !strcmp(op, "NOW")) {
            printbits("NOW", mtumodel_unix_now(mt));
        } else if (!isMmu && !strcmp(op, "NOWAT")) {
            printbits("NOWAT", mtumodel_unix_at(mt, unbits(a)));
        } else if (!isMmu && !strcmp(op, "SVCL")) {
            /* SVCL <gpc> <bus> <wordHex> <sharedBits> <armed> */
            GpcServiceInput in; GpcServiceOutput out;
            memset(&in, 0, sizeof in); memset(&out, 0, sizeof out);
            in.busID = atoi(b); in.in.word = (uint32_t)strtoul(c, NULL, 16);
            mtumodel_service_locked(mt, atoi(a), unbits(d), atoi(e),
                                    GPC_SVC_XMIT_CMD, &in, &out);
            printf("SVCL %d\n", out.out.xmit.ok ? 1 : 0);
        } else if (!isMmu && !strcmp(op, "DUMP")) {
            char path[1200];
            snprintf(path, sizeof path, "%s/mtu.json", wsdir);
            printf("DUMP %d\n", mtumodel_dump(mt, path) ? 1 : 0);
        } else if (!isMmu && !strcmp(op, "LOAD")) {
            char path[1200];
            snprintf(path, sizeof path, "%s/mtu.json", wsdir);
            printf("LOAD %d\n", mtumodel_load(mt, path) ? 1 : 0);
        } else {
            printf("OPS %s\n", op);   /* unknown op is a fixture bug, loud */
        }
    }
    fflush(stdout);
    return 0;
}

static void report_mmu(void) { mmumodel_report(mm); }
static void report_mtu(void) { mtumodel_report(mt); }
