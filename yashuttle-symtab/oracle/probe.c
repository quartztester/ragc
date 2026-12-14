/* probe.c — argv-driven driver for the stock symtab tier oracle.
 * Subcommands:
 *   probe symtab <path> <verbose:0|1> <casesFile|->
 *   probe srcmap <path> <casesFile|->
 *   probe trace  <lnk101Path|none> <casesFile>
 *   probe dbg    <lnk101Path> <casesFile>
 * Deterministic byte output on stdout; stock diagnostics on stderr
 * (run_goldens.sh merges 2>&1). Numbers in case files are decimal.
 *
 * Case grammars (fields space-separated, @EMPTY@ = empty string):
 *  symtab: L|S|M <addr>   C|O <addr>   R <addr> <len>   P <name>
 *          Z <symName> <displayType|-> <displaySize>
 *  srcmap: K <module> <addr>
 *  trace:  V <name> <val>
 *          W <lineWidth> <prefix> <changes>
 *          L <step> <nia> <hw1> <hw2> <instrLen> <color:0|1> <stepW>
 *            <niaW> <elapsedUs|-> <sym:0|1> <changes> ||| <disasm...>
 *          D <step> <nia> <hw1> <hw2> <instrLen> <sym:0|1> <elapsedUs|->
 *            <lineWidth> <changes> ||| <disasm...>
 *          G <psw1> <psw2> <r0..r7> <fp0..fp7>   (18 decimal values)
 *  dbg:    A <addr>   A0 <addr>   E <token>   K <raw line...>
 *  changes: '-' for none, else NAME:OLD:NEW[;NAME:OLD:NEW...]
 */
#include <ctype.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "symboltable.h"
#include "sourcemap.h"
#include "trace.h"
#include "regmem.h"

#define TRACE_OUT 4096

/* debugger.c pure statics (verbatim copy, see dbg_extract.c) */
void format_addr_plain(uint32_t addr, char *out, size_t outSize);
void format_addr(const SymbolTable *sym, uint32_t addr, char *out, size_t outSize);
bool resolve_addr(const SymbolTable *sym, const char *s, uint32_t *out);
int tokenize(char *line, char *tokens[8]);
int split_digit_suffix(char *tokens[8], int argc);

static uint32_t u(const char *s) { return (uint32_t)strtoul(s, NULL, 10); }
static int in(const char *s) { return (int)strtol(s, NULL, 10); }

static void deplaceholder(char *s) { /* @EMPTY@ -> "" (whitespace-read limitation) */
    if (strcmp(s, "@EMPTY@") == 0) s[0] = '\0';
}

/* Parse "NAME:OLD:NEW;..." into RegChange[]. Returns count. '-' -> 0. */
static int parse_changes(char *spec, RegChange *out, int max) {
    if (!strcmp(spec, "-")) return 0;
    int n = 0;
    char *save = NULL;
    for (char *tok = strtok_r(spec, ";", &save); tok && n < max; tok = strtok_r(NULL, ";", &save)) {
        char *c1 = strchr(tok, ':');
        if (!c1) continue;
        *c1++ = '\0';
        char *c2 = strchr(c1, ':');
        if (!c2) continue;
        *c2++ = '\0';
        snprintf(out[n].name, sizeof out[n].name, "%s", tok);
        out[n].oldVal = u(c1);
        out[n].newVal = u(c2);
        n++;
    }
    return n;
}

/* Split "| | |" (written '|||') off a line: returns disasm after it. */
static char *split_arbitrary(char *line) {
    char *m = strstr(line, " ||| ");
    if (!m) return "";
    *m = '\0';
    return m + 5;
}

/* ---------------- symtab ---------------- */

static void print_symtab_dump(const SymbolTable *st) {
    for (int i = 0; i < st->sectionCount; i++)
        printf("S %u %s %u %s\n", st->sections[i].address, st->sections[i].name,
               st->sections[i].size, st->sections[i].module);
    for (int i = 0; i < st->symbolCount; i++)
        printf("Y %u %s\n", st->symbols[i].address, st->symbols[i].name);
    for (int i = 0; i < st->relocCount; i++)
        printf("R %u %s\n", st->relocs[i].address, st->relocs[i].symbol);
    for (int i = 0; i < st->symTypeCount; i++)
        printf("T %s %s %d\n", st->symTypes[i].name,
               st->symTypes[i].st.type ? st->symTypes[i].st.type : "(null)",
               st->symTypes[i].st.size);
}

static void cmd_symtab(int argc, char **argv) {
    if (argc < 4) { fprintf(stderr, "usage: symtab path verbose cases\n"); exit(2); }
    SymbolTable st;
    symtable_init(&st);
    uint32_t ep = 0;
    bool has = symtable_load(&st, argv[2], in(argv[3]) != 0, &ep);
    printf("ep has=%d val=%u\n", has ? 1 : 0, has ? ep : 0u);
    print_symtab_dump(&st);
    FILE *f = strcmp(argv[4], "-") == 0 ? NULL : fopen(argv[4], "rb");
    if (!f) { symtable_free(&st); return; }
    char line[4096];
    while (fgets(line, sizeof line, f)) {
        line[strcspn(line, "\n")] = '\0';
        char *sp = strchr(line, ' ');
        if (!sp) continue;
        *sp++ = '\0';
        char *rest = sp;
        char *sp2 = strchr(rest, ' ');
        if (sp2) *sp2++ = '\0';
        char out[64];
        if (!strcmp(line, "L")) {
            const Symbol *s = symtable_get_label_at(&st, u(rest));
            printf("L %s\n", s ? s->name : "(null)");
        } else if (!strcmp(line, "S")) {
            const char *s = symtable_get_section_at(&st, u(rest));
            printf("S? %s\n", s ? s : "(null)");
        } else if (!strcmp(line, "M")) {
            const char *s = symtable_get_module_at(&st, u(rest));
            printf("M %s\n", s ? s : "(null)");
        } else if (!strcmp(line, "C")) {
            symtable_format_csect(&st, u(rest), out, sizeof out);
            printf("C [%s]\n", out);
        } else if (!strcmp(line, "O")) {
            symtable_format_section_offset(&st, u(rest), out, sizeof out);
            printf("O [%s]\n", out);
        } else if (!strcmp(line, "R") && sp2) {
            const char *s = symtable_get_reloc_at(&st, u(rest), in(sp2));
            printf("R? %s\n", s ? s : "(null)");
        } else if (!strcmp(line, "P")) {
            const SymType *t = symtable_get_symtype(&st, rest);
            printf("P %s %d\n", t ? (t->type ? t->type : "(null)") : "(none)", t ? t->size : 0);
        } else if (!strcmp(line, "Z") && sp2) {
            /* Z symName displayType|'-' displaySize — first symbol named symName */
            char *sp3 = strchr(sp2, ' ');
            if (!sp3) continue;
            *sp3++ = '\0';
            deplaceholder(rest);
            const Symbol *sym = NULL;
            for (int i = 0; i < st.symbolCount; i++)
                if (!strcmp(st.symbols[i].name, rest)) { sym = &st.symbols[i]; break; }
            if (!sym) { printf("Z nosym\n"); continue; }
            int sz = symtable_get_symbol_size(&st, sym,
                                              strcmp(sp2, "-") == 0 ? NULL : sp2, atoi(sp3));
            printf("Z %d\n", sz);
        }
    }
    fclose(f);
    symtable_free(&st);
}

/* ---------------- srcmap ---------------- */

static void cmd_srcmap(int argc, char **argv) {
    if (argc < 4) { fprintf(stderr, "usage: srcmap path cases\n"); exit(2); }
    SourceMap *sm = sourcemap_load(argv[2]);
    if (!sm) { printf("load=NULL\n"); }
    else {
        printf("load=ok\n"); /* SourceMap is opaque; shape pinned via lookups */
    }
    FILE *f = strcmp(argv[3], "-") == 0 ? NULL : fopen(argv[3], "rb");
    if (!f) { sourcemap_free(sm); return; }
    char line[4096];
    while (fgets(line, sizeof line, f)) {
        line[strcspn(line, "\n")] = '\0';
        char *sp = strchr(line, ' ');
        if (!sp) continue;
        *sp++ = '\0';
        if (strcmp(line, "K") != 0) continue;
        char *sp2 = strchr(sp, ' ');
        if (!sp2) continue;
        *sp2++ = '\0';
        deplaceholder(sp);
        const char *const *lines = NULL;
        const uint32_t *halmat = NULL;
        int halmatCount = 0, stmt = 0;
        int rc = sourcemap_lookup(sm, sp, u(sp2), &stmt, &lines, &halmat, &halmatCount);
        printf("K rc=%d stmt=%d hc=%d", rc, stmt, halmatCount);
        for (int i = 0; i < halmatCount; i++) printf(" %u", halmat[i]);
        printf("\n");
        for (int i = 0; i < rc && i < 64; i++) printf("  > %s\n", lines[i]);
    }
    fclose(f);
    sourcemap_free(sm);
}

/* ---------------- trace ---------------- */

static void print_multi(const char *tag, const char *s) {
    const char *p = s;
    for (;;) {
        const char *nl = strchr(p, '\n');
        printf("%s|%.*s\n", tag, (int)(nl ? nl - p : strlen(p)), p);
        if (!nl) break;
        p = nl + 1;
    }
}

static void cmd_trace(int argc, char **argv) {
    if (argc < 4) { fprintf(stderr, "usage: trace lnk101|none cases\n"); exit(2); }
    SymbolTable st;
    symtable_init(&st);
    int have_sym = strcmp(argv[2], "none") != 0;
    if (have_sym) {
        uint32_t ep;
        symtable_load(&st, argv[2], false, &ep);
    }
    CPU cpu;
    memset(&cpu, 0, sizeof cpu);
    for (int i = 0; i < 3; i++) cpu.regFiles[i] = registerfile_create(7);
    psw_init(&cpu.psw);
    FILE *f = fopen(argv[3], "rb");
    if (!f) { fprintf(stderr, "cases open fail\n"); exit(2); }
    char line[8192];
    while (fgets(line, sizeof line, f)) {
        line[strcspn(line, "\n")] = '\0';
        char *disasm = split_arbitrary(line);
        deplaceholder(disasm);
        char out[TRACE_OUT];
        RegChange ch[512];
        char *t = strtok(line, " ");
        if (!t) continue;
        if (!strcmp(t, "V")) {
            char *name = strtok(NULL, " "), *val = strtok(NULL, " ");
            deplaceholder(name);
            trace_format_reg_val(out, sizeof out, name, u(val));
            printf("V %s [%s]\n", name, out);
        } else if (!strcmp(t, "W")) {
            int lw = in(strtok(NULL, " "));
            char *prefix = strtok(NULL, " ");
            deplaceholder(prefix);
            char *cspec = strtok(NULL, " ");
            int n = parse_changes(cspec, ch, 512);
            out[0] = '\0';
            trace_format_changes_wrapped(lw, prefix, ch, n, out, sizeof out);
            print_multi("W", out);
        } else if (!strcmp(t, "L")) {
            int step = in(strtok(NULL, " ")), nia = in(strtok(NULL, " "));
            int hw1 = in(strtok(NULL, " ")), hw2 = in(strtok(NULL, " "));
            int len = in(strtok(NULL, " ")), color = in(strtok(NULL, " "));
            int sw = in(strtok(NULL, " ")), nw = in(strtok(NULL, " "));
            char *ets = strtok(NULL, " ");
            int usesym = in(strtok(NULL, " "));
            char *cspec = strtok(NULL, " ");
            int n = parse_changes(cspec, ch, 512);
            double el = strtod(ets, NULL);
            TraceLineOpts o = {
                .color = color ? &TRACE_COLOR_ANSI : NULL,
                .sym = (usesym && have_sym) ? &st : NULL,
                .stepWidth = sw, .niaWidth = nw,
                .elapsedTimeUs = strcmp(ets, "-") == 0 ? NULL : &el,
            };
            trace_format_line(out, sizeof out, step, (uint32_t)nia, (uint32_t)hw1,
                              (uint32_t)hw2, disasm, len, ch, n, &o);
            print_multi("L", out);
        } else if (!strcmp(t, "D")) {
            long long step = strtoll(strtok(NULL, " "), NULL, 10);
            uint32_t nia = u(strtok(NULL, " "));
            uint32_t hw1 = u(strtok(NULL, " ")), hw2 = u(strtok(NULL, " "));
            int len = in(strtok(NULL, " "));
            int usesym = in(strtok(NULL, " "));
            char *ets = strtok(NULL, " ");
            int lw = in(strtok(NULL, " "));
            char *cspec = strtok(NULL, " ");
            int n = parse_changes(cspec, ch, 512);
            double el = strtod(ets, NULL);
            trace_format_debug_line(out, sizeof out, step, nia, hw1, hw2, disasm, len,
                                    ch, n, (usesym && have_sym) ? &st : NULL,
                                    strcmp(ets, "-") == 0 ? NULL : &el, lw);
            print_multi("D", out);
        } else if (!strcmp(t, "G")) {
            uint32_t psw1 = u(strtok(NULL, " ")), psw2 = u(strtok(NULL, " "));
            uint32_t r[8], fp[8];
            for (int i = 0; i < 8; i++) r[i] = u(strtok(NULL, " "));
            for (int i = 0; i < 8; i++) fp[i] = u(strtok(NULL, " "));
            psw_load(&cpu.psw, psw1, psw2);
            for (int i = 0; i < 8; i++) {
                register_set32(registerfile_r(&cpu.regFiles[0], i), r[i]);
                register_set32(registerfile_r(&cpu.regFiles[1], i), r[i]);
                register_set32(registerfile_r(&cpu.regFiles[2], i), fp[i]);
            }
            char lines[TRACE_REGDUMP_LINES][200];
            trace_format_reg_dump(&cpu, 12345, &TRACE_COLOR_PLAIN, lines, 200);
            printf("# G %u %u %u %u %u %u %u", psw_get_reg_set(&cpu.psw), psw_get_nia(&cpu.psw),
                   psw_get_cc(&cpu.psw), psw_get_bsr(&cpu.psw), psw_get_dsr(&cpu.psw), psw1, psw2);
            for (int i = 0; i < 8; i++) printf(" %u", register_get32(registerfile_r(&cpu.regFiles[psw_get_reg_set(&cpu.psw)], i)));
            for (int i = 0; i < 8; i++) printf(" %u", register_get32(registerfile_r(&cpu.regFiles[2], i)));
            printf("\n");
            for (int i = 0; i < TRACE_REGDUMP_LINES; i++) printf("G|%s\n", lines[i]);
        }
    }
    fclose(f);
}

/* ---------------- dbg ---------------- */

static void cmd_dbg(int argc, char **argv) {
    if (argc < 4) { fprintf(stderr, "usage: dbg lnk101 cases\n"); exit(2); }
    SymbolTable st;
    symtable_init(&st);
    uint32_t ep;
    symtable_load(&st, argv[2], false, &ep);
    FILE *f = fopen(argv[3], "rb");
    if (!f) { fprintf(stderr, "cases open fail\n"); exit(2); }
    char line[4096];
    while (fgets(line, sizeof line, f)) {
        line[strcspn(line, "\n")] = '\0';
        char out[128];
        if (!strncmp(line, "A0 ", 3)) {
            format_addr_plain(u(line + 3), out, sizeof out);
            printf("A0 %s\n", out);
        } else if (line[0] == 'A' && line[1] == ' ') {
            format_addr(&st, u(line + 2), out, sizeof out);
            printf("A %s\n", out);
        } else if (line[0] == 'E' && line[1] == ' ') {
            char tok[256];
            snprintf(tok, sizeof tok, "%s", line + 2);
            deplaceholder(tok);
            uint32_t v = 0;
            bool ok = resolve_addr(&st, tok, &v);
            printf("E ok=%d val=%u\n", ok ? 1 : 0, v);
        } else if (line[0] == 'K' && line[1] == ' ') {
            char copy[4096];
            snprintf(copy, sizeof copy, "%s", line + 2);
            deplaceholder(copy);
            char *tokens[8];
            int argc2 = tokenize(copy, tokens);
            int argc3 = split_digit_suffix(tokens, argc2);
            printf("K t=%d s=%d", argc2, argc3);
            for (int i = 0; i < argc3; i++) printf(" [%s]", tokens[i]);
            printf("\n");
        }
    }
    fclose(f);
    symtable_free(&st);
}

int main(int argc, char **argv) {
    if (argc < 2) { fprintf(stderr, "usage: probe symtab|srcmap|trace|dbg ...\n"); return 2; }
    if (!strcmp(argv[1], "symtab")) cmd_symtab(argc, argv);
    else if (!strcmp(argv[1], "srcmap")) cmd_srcmap(argc, argv);
    else if (!strcmp(argv[1], "trace")) cmd_trace(argc, argv);
    else if (!strcmp(argv[1], "dbg")) cmd_dbg(argc, argv);
    else { fprintf(stderr, "bad subcommand\n"); return 2; }
    return 0;
}
