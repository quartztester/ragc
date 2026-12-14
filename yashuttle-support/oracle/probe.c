/* argv-driven driver over the STOCK support-tier sources — calls the
 * stock functions verbatim and prints one deterministic block per input,
 * used by oracle/run_goldens.sh to produce the tests/golden blobs. The Rust
 * tests re-format the same blocks from the port and byte-compare.
 *
 * usage:
 *   probe ebcdic
 *   probe strfmt    <input-file>        (L|R|H <TAB> fields)
 *   probe pb        <input-file>        (one descriptor per line)
 *   probe strcasecmp <input-file>       (a<TAB>b per line)
 *   probe envcache  <input-file>        (G|S <TAB> name [<TAB> value])
 *   probe json      <file.json>...      (deterministic recursive dump)
 *   probe opts      <argv...>           (stock opts_parse; exit/dump)
 */
#define _DEFAULT_SOURCE /* setenv() under -std=c11 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "stock/ebcdic.h"
#include "stock/strfmt.h"
#include "stock/util.h"
#include "stock/json.h"
#include "stock/envcache.h"
#include "stock/compat.h"
#include "stock/opts.h"

/* ---------- json dump (deterministic, line-oriented, indented) ---------- */

static void dump_value(const JsonValue *v, int depth) {
    if (!v) return;
    for (int i = 0; i < depth; i++) fputs("  ", stdout);
    switch (v->type) {
        case JSON_NULL: fputs("null\n", stdout); break;
        case JSON_BOOL: fputs(v->boolVal ? "true\n" : "false\n", stdout); break;
        case JSON_NUMBER: {
            unsigned long long bits;
            memcpy(&bits, &v->numVal, 8);
            printf("N %016llx\n", bits);
            break;
        }
        case JSON_STRING: {
            size_t n = strlen(v->strVal);
            printf("S %zu ", n);
            for (size_t i = 0; i < n; i++) printf("%02x", (unsigned char)v->strVal[i]);
            fputc('\n', stdout);
            break;
        }
        case JSON_ARRAY:
            printf("A %d\n", v->arrCount);
            for (int i = 0; i < v->arrCount; i++) dump_value(v->arrItems[i], depth + 1);
            break;
        case JSON_OBJECT: {
            int n = 0;
            for (JsonMember *m = v->objMembers; m; m = m->next) n++;
            printf("O %d\n", n);
            for (JsonMember *m = v->objMembers; m; m = m->next) {
                    for (int i = 0; i < depth + 1; i++) fputs("  ", stdout);
                    size_t k = strlen(m->key);
                    printf("K %zu ", k);
                    for (size_t i = 0; i < k; i++) printf("%02x", (unsigned char)m->key[i]);
                    fputc('\n', stdout);
                    dump_value(m->value, depth + 2);
                }
            break;
        }
    }
}

/* ---------- opts dump (fixed field order, one line each) ---------- */

static void ps(const char *name, const char *v) {
    if (v) printf("%s %s\n", name, v);
    else printf("%s null\n", name);
}
static void pb_(const char *name, int v) { printf("%s %d\n", name, v); }

static void dump_opts(const Options *o) {
    ps("fcm", o->fcmPath);
    ps("start", o->start); ps("symbols", o->symbols); ps("state", o->state);
    ps("dumpState", o->dumpState); ps("snapshotDir", o->snapshotDir);
    ps("resumeDir", o->resumeDir);
    pb_("ebcdic", o->ebcdic); pb_("trapSvcError", o->trapSvcError);
    pb_("halucpSvc", o->halucpSvc); ps("halucpFormatNumBlanks", o->halucpFormatNumBlanks);
    ps("lineWidth", o->lineWidth); pb_("lineWidthSet", o->lineWidthSet);
    for (int ch = 0; ch < OPTS_NUM_CHANNELS; ch++) {
        char nm[24];
        snprintf(nm, sizeof nm, "infile%d", ch); ps(nm, o->infile[ch]);
    }
    for (int ch = 0; ch < OPTS_NUM_CHANNELS; ch++) {
        char nm[24];
        snprintf(nm, sizeof nm, "outfile%d", ch); ps(nm, o->outfile[ch]);
    }
    ps("maxSteps", o->maxSteps); ps("breakAddr", o->breakAddr);
    printf("watchCount %zu\n", o->watchCount);
    for (size_t i = 0; i < o->watchCount; i++)
        printf("watch %zu %ld %ld\n", i, o->watch[i].addr, o->watch[i].count);
    ps("outputPath", o->outputPath); ps("dumpInterval", o->dumpInterval);
    pb_("trace", o->trace); pb_("verbose", o->verbose);
    pb_("interactive", o->interactive); pb_("watchLog", o->watchLog);
    pb_("debug", o->debug); ps("sourceMap", o->sourceMap);
    pb_("fcos", o->fcos); pb_("ipl", o->ipl); pb_("powerOn", o->powerOn);
    ps("timeScale", o->timeScale); ps("pacing", o->pacing);
    ps("dateTimeEpoch", o->dateTimeEpoch);
    pb_("bceNetwork", o->bceNetwork); pb_("deuModel", o->deuModel);
    pb_("discretes", o->discretes);
    ps("discreteA", o->discreteA); ps("discreteB", o->discreteB);
    ps("mmuVolume0", o->mmuVolume[0]); ps("mmuVolume1", o->mmuVolume[1]);
    ps("mmuModelUnit", o->mmuModelUnit);
    ps("portBase", o->portBase); ps("gpcId", o->gpcId); ps("gpcs", o->gpcs);
    pb_("mtuModel", o->mtuModel); ps("deuBus", o->deuBus);
    pb_("realTime", o->realTime);
    ps("rtFactor", o->rtFactor); ps("rtIdleTimeout", o->rtIdleTimeout);
    ps("rtMinSleepMs", o->rtMinSleepMs); ps("rtIdlePollMs", o->rtIdlePollMs);
    ps("barrierUs", o->barrierUs); ps("barrierSpinUs", o->barrierSpinUs);
    ps("timing", o->timing);
}

/* ---------- small input helpers ---------- */

static char *xread(const char *path, size_t *len) {
    FILE *f = fopen(path, "rb");
    if (!f) { perror(path); exit(2); }
    fseek(f, 0, SEEK_END);
    long n = ftell(f);
    fseek(f, 0, SEEK_SET);
    char *buf = malloc((size_t)n + 1);
    if (fread(buf, 1, (size_t)n, f) != (size_t)n) { perror("read"); exit(2); }
    buf[n] = '\0';
    fclose(f);
    *len = (size_t)n;
    return buf;
}

/* split a TAB-delimited line in place into up to 4 fields */
static int tsplit(char *line, char *f[4]) {
    int n = 1;
    f[0] = line;
    for (char *p = line; *p && n < 4; p++) {
        if (*p == '\t') { *p = '\0'; f[n++] = p + 1; }
    }
    return n;
}

int main(int argc, char **argv) {
    if (argc < 2) { fprintf(stderr, "usage: probe <mode> ...\n"); return 2; }
    const char *mode = argv[1];

    if (!strcmp(mode, "ebcdic")) {
        for (int i = 0; i < 256; i++) printf("E %02X %d\n", i, EBCDIC_TO_ASCII[i]);
        for (int i = 0; i < 256; i++) printf("A %02X %d\n", i, ASCII_TO_EBCDIC[i]);
        return 0;
    }

    if (!strcmp(mode, "strfmt")) {
        char line[1024];
        FILE *in = fopen(argv[2], "r");
        if (!in) { perror("open"); return 2; }
        char out[256];
        while (fgets(line, sizeof line, in)) {
            line[strcspn(line, "\n")] = '\0';
            char *f[4];
            int n = tsplit(line, f);
            if (n != 4) { printf("BADLINE\n"); continue; }
            if (f[0][0] == 'L') str_lpad(out, sizeof out, f[1], f[2], atoi(f[3]));
            else if (f[0][0] == 'R') str_rpad(out, sizeof out, f[1], f[2], atoi(f[3]));
            else if (f[0][0] == 'H') as_hex(out, sizeof out, strtoll(f[1], NULL, 10), atoi(f[3]));
            else { printf("BADOP\n"); continue; }
            printf("%s\n", out);
        }
        fclose(in);
        return 0;
    }

    if (!strcmp(mode, "pb")) {
        char line[1024];
        FILE *in = fopen(argv[2], "r");
        if (!in) { perror("open"); return 2; }
        const uint32_t DATA = 0xDEADBEEFu;
        while (fgets(line, sizeof line, in)) {
            line[strcspn(line, "\n")] = '\0';
            PBDesc d = pb_make_desc(line);
            static const char *TN[] = {"NONE", "RR", "SRS", "RS", "SI", "RI"};
            printf("D %s | bitLen %d len %d type %s mask %u maskedVal %u\n",
                   line, d.bitLen, d.len, TN[d.type], d.mask, d.maskedVal);
            for (int c = 0; c < PB_FIELD_TABLE_SIZE; c++) {
                const PBField *f = &d.field[c];
                if (!f->present) continue;
                printf("F %d %u %d %d | get %u fld %u set %u\n",
                       c, f->mask, f->shift, f->bitlen,
                       pb_get_field(DATA, f), pb_fld(f, 0x5A5Au),
                       pb_set_fld(DATA, d.bitLen, f, 0x1234u));
            }
            /* absent-field early-return paths (never present: digits) */
            PBField absent = d.field[(int)'9'];
            printf("N %u %u\n", pb_get_field(DATA, &absent), pb_fld(&absent, 7u));
        }
        fclose(in);
        return 0;
    }

    if (!strcmp(mode, "strcasecmp")) {
        char line[1024];
        FILE *in = fopen(argv[2], "r");
        if (!in) { perror("open"); return 2; }
        while (fgets(line, sizeof line, in)) {
            line[strcspn(line, "\n")] = '\0';
            char *f[4];
            int n = tsplit(line, f);
            char a[512], b[512];
            snprintf(a, sizeof a, "%s", f[0]);
            snprintf(b, sizeof b, "%s", n > 1 ? f[1] : "");
            printf("%d\n", yagpc_strcasecmp(a, b));
        }
        fclose(in);
        return 0;
    }

    if (!strcmp(mode, "envcache")) {
        FILE *in = fopen(argv[2], "r");
        if (!in) { perror("open"); return 2; }
        char line[1024];
        /* The stock cache keys on the *address* of the name (literal call
         * sites — see envcache.h CAUTION). Names here come from one reused
         * line buffer, so intern each distinct name once (first strdup
         * pointer reused) to emulate distinct literals per call site. */
        static char *names[64]; static int nnames = 0;
        while (fgets(line, sizeof line, in)) {
            line[strcspn(line, "\n")] = '\0';
            char *f[4];
            int n = tsplit(line, f);
            if (f[0][0] == 'S' && n == 3) {
                setenv(f[1], f[2], 1);
            } else if (f[0][0] == 'G' && n >= 2) {
                char *key = NULL;
                for (int i = 0; i < nnames; i++)
                    if (!strcmp(names[i], f[1])) { key = names[i]; break; }
                if (!key && nnames < 64) { key = strdup(f[1]); names[nnames++] = key; }
                if (!key) { printf("NAMES-OVERFLOW\n"); continue; }
                const char *v = yagpc_getenv(key);
                printf("%s %s\n", key, v ? v : "(null)");
            }
        }
        fclose(in);
        return 0;
    }

    if (!strcmp(mode, "json")) {
        for (int i = 2; i < argc; i++) {
            const char *base = strrchr(argv[i], '/');
            base = base ? base + 1 : argv[i];
            printf("FILE %s\n", base);
            size_t len = 0;
            char *text = xread(argv[i], &len);
            JsonValue *v = json_parse(text);
            if (!v) printf("FAIL\n");
            else dump_value(v, 0);
            json_free(v);
            free(text);
        }
        return 0;
    }

    if (!strcmp(mode, "opts")) {
        /* shift so argv[1..] are the run args, as stock main hands them
         * to opts_parse (argv[0] = program name) */
        Options o;
        opts_parse(argc - 1, argv + 1, &o); /* may print + exit() like stock */
        dump_opts(&o);
        return 0;
    }

    fprintf(stderr, "unknown mode %s\n", mode);
    return 2;
}
