/* argv-driven driver over the STOCK yaHALMAT2 H1 loader/format sources —
 * calls the stock functions verbatim and prints one deterministic block
 * per invocation; oracle/run_goldens.sh turns those into the
 * tests/golden blobs the Rust port byte-compares against.
 *
 * usage:
 *   probe qual
 *   probe opcodes
 *   probe loadhex <hexbytes>                (halmat_load_from_buffer)
 *   probe disasm <halmat.bin>
 *   probe litload <litfile> [memory-image]  (COMMONx.out.bin.gz ok)
 *   probe litbuf <litfile> <blobfile> [bloblen]
 *   probe symtab <COMMON*.out> [findname] [findidx]
 *   probe srcmap <pass1.rpt> [stmt]
 *   probe cwrite <out.yhla> <label> <halmat.bin> [litfile memimg symtabtxt]
 *   probe cread <file.yhla>                 (sniff + read + full dump)
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "stock/halmat.h"
#include "stock/ebcdic.h"
#include "stock/opcode_table.h"
#include "stock/disasm.h"
#include "stock/literal.h"
#include "stock/symtab.h"
#include "stock/srcmap.h"
#include "stock/container.h"

#define ERRBUF 4096

static void dump_hex(const char *label, const unsigned char *p, size_t n) {
    printf("%s%zu ", label, n);
    for (size_t i = 0; i < n; i++) printf("%02x", p[i]);
    printf("\n");
}

static void dump_qual(void) {
    for (int q = 0; q <= 11; q++) printf("qual %d %s\n", q, halmat_qual_name((uint8_t)q));
    printf("qual 255 %s\n", halmat_qual_name(255));
}

static void dump_opcodes(void) {
    for (size_t i = 0; i < g_opcode_table_count; i++) {
        const opcode_desc_t *d = &g_opcode_table[i];
        printf("op 0x%03X %u %s %s\n", d->opcode, d->hal_class, d->mnemonic, d->gloss);
    }
    static const unsigned probes[] = { 0x000, 0x002, 0x006, 0x009, 0x04A, 0x121, 0x362,
                                       0x5AB, 0x7E2, 0x8E3, 0x0FF, 0x100, 0x1FF, 0x8E4, 0xFFF };
    for (size_t i = 0; i < sizeof(probes) / sizeof(probes[0]); i++) {
        const opcode_desc_t *d = opcode_lookup((uint16_t)probes[i]);
        printf("lookup 0x%03X %s\n", probes[i], d ? d->mnemonic : "(none)");
    }
}

static void dump_program(const halmat_program_t *prog) {
    printf("count=%zu\n", prog->count);
    halmat_disasm_program(prog, stdout);
}

static void do_loadhex(const char *hex) {
    size_t n = strlen(hex) / 2;
    uint8_t *buf = malloc(n ? n : 1);
    for (size_t i = 0; i < n; i++) {
        unsigned v;
        sscanf(hex + 2 * i, "%2x", &v);
        buf[i] = (uint8_t)v;
    }
    halmat_program_t prog;
    char err[ERRBUF];
    if (!halmat_load_from_buffer(buf, n, &prog, err, sizeof(err))) {
        printf("ERR: %s\n", err);
    } else {
        dump_program(&prog);
        halmat_program_free(&prog);
    }
    free(buf);
}

static void do_disasm(const char *path) {
    halmat_program_t prog;
    char err[ERRBUF];
    if (!halmat_load(path, &prog, err, sizeof(err))) {
        printf("ERR: %s\n", err);
        return;
    }
    dump_program(&prog);
    halmat_program_free(&prog);
}

static void dump_literals(const halmat_literal_table_t *t) {
    printf("lits=%zu\n", t->count);
    for (size_t i = 0; i < t->count; i++) {
        const halmat_literal_t *e = &t->entries[i];
        switch (e->type) {
            case LIT_STRING: {
                char lab[32];
                snprintf(lab, sizeof(lab), "lit %zu S ", i);
                dump_hex(lab, (const unsigned char *)e->string, strlen(e->string));
                break;
            }
            case LIT_FIXED:
            case LIT_DOUBLE: {
                unsigned long long bits;
                memcpy(&bits, &e->numeric, 8);
                printf("lit %zu %c N %08X %08X %016llx\n", i,
                       e->type == LIT_FIXED ? 'F' : 'D', e->msw, e->lsw, bits);
                break;
            }
            case LIT_BIT:
                printf("lit %zu B %08X %d\n", i, e->bits, e->bit_width);
                break;
            default:
                printf("lit %zu O\n", i);
                break;
        }
    }
}

static void do_litload(int argc, char **argv) {
    halmat_literal_table_t t;
    char err[ERRBUF];
    const char *mem = argc > 3 ? argv[3] : NULL;
    if (!halmat_literal_load(argv[2], mem, &t, err, sizeof(err))) {
        printf("ERR: %s\n", err);
        return;
    }
    dump_literals(&t);
    halmat_literal_free(&t);
}

static void do_litbuf(int argc, char **argv) {
    FILE *f;
    uint8_t *lit = NULL, *blob = NULL;
    size_t lit_n = 0, blob_n = 0;
    f = fopen(argv[2], "rb");
    if (!f) { printf("ERR: no litfile\n"); return; }
    fseek(f, 0, SEEK_END); lit_n = ftell(f); fseek(f, 0, SEEK_SET);
    lit = malloc(lit_n ? lit_n : 1);
    if (fread(lit, 1, lit_n, f) != lit_n) { printf("ERR: short litfile\n"); return; }
    fclose(f);
    f = fopen(argv[3], "rb");
    if (!f) { printf("ERR: no blobfile\n"); return; }
    fseek(f, 0, SEEK_END); blob_n = ftell(f); fseek(f, 0, SEEK_SET);
    blob = malloc(blob_n ? blob_n : 1);
    if (fread(blob, 1, blob_n, f) != blob_n) { printf("ERR: short blobfile\n"); return; }
    fclose(f);
    if (argc > 4) blob_n = (size_t)strtoul(argv[4], NULL, 10); /* corruption knob */
    halmat_literal_table_t t;
    char err[ERRBUF];
    if (!halmat_literal_load_from_buffer(lit, lit_n, blob, blob_n, &t, err, sizeof(err))) {
        printf("ERR: %s\n", err);
        return;
    }
    dump_literals(&t);
    halmat_literal_free(&t);
}

static void dump_symtab(const halmat_symtab_t *t) {
    printf("syms=%zu\n", t->count);
    for (size_t i = 0; i < t->count; i++) {
        const halmat_symtab_entry_t *e = &t->entries[i];
        printf("sym %zu idx=%zu flags=%08X class=%02X shape=%d rows=%d cols=%d "
               "ndims=%d dims=%d,%d,%d,%d bitw=%d copies=%d tpl=%d first=%d next=%d ptr=%d ",
               i, e->index, e->flags, e->hal_class, (int)e->shape, e->rows, e->cols,
               e->array_dim_count, e->array_dims[0], e->array_dims[1], e->array_dims[2],
               e->array_dims[3], e->bit_width, e->struct_copies, e->struct_template_syt,
               e->struct_first_field, e->struct_next_field, e->sym_ptr);
        dump_hex("name=", (const unsigned char *)e->name, strlen(e->name));
    }
}

static void do_symtab(int argc, char **argv) {
    halmat_symtab_t t;
    char err[ERRBUF];
    if (!halmat_symtab_load(argv[2], &t, err, sizeof(err))) {
        printf("ERR: %s\n", err);
        return;
    }
    dump_symtab(&t);
    if (argc > 3) {
        const halmat_symtab_entry_t *e = halmat_symtab_find(&t, argv[3]);
        printf("find %s -> %s\n", argv[3], e ? "hit" : "NULL");
        if (e) printf("find.idx=%zu\n", e->index);
    }
    if (argc > 4) {
        size_t idx = strtoul(argv[4], NULL, 10);
        const halmat_symtab_entry_t *e = halmat_symtab_find_by_index(&t, idx);
        printf("findidx %zu -> %s\n", idx, e ? "hit" : "NULL");
        if (e) dump_hex("findidx.name=", (const unsigned char *)e->name, strlen(e->name));
    }
    halmat_symtab_free(&t);
}

static void dump_srcmap(const halmat_srcmap_t *m) {
    printf("srcmap n=%zu\n", m->count);
    for (size_t i = 0; i < m->count; i++) {
        printf("stmt=%ld\n", m->lines[i].stmt);
        fwrite(m->lines[i].text, 1, strlen(m->lines[i].text), stdout);
        printf("\n");
    }
}

static void do_srcmap(int argc, char **argv) {
    halmat_srcmap_t m;
    char err[ERRBUF];
    if (!halmat_srcmap_load(argv[2], &m, err, sizeof(err))) {
        printf("ERR: %s\n", err);
        return;
    }
    dump_srcmap(&m);
    if (argc > 3) {
        long stmt = strtol(argv[3], NULL, 10);
        size_t n = 0;
        const halmat_srcmap_line_t *l = halmat_srcmap_find(&m, stmt, &n);
        printf("srcfind %ld -> %zu\n", stmt, l ? n : 0);
        if (l) {
            for (size_t i = 0; i < n; i++) {
                fwrite(l[i].text, 1, strlen(l[i].text), stdout);
                printf("\n");
            }
        }
    }
    halmat_srcmap_free(&m);
}

static uint8_t *read_all(const char *path, size_t *n) {
    FILE *f = fopen(path, "rb");
    if (!f) return NULL;
    fseek(f, 0, SEEK_END); *n = ftell(f); fseek(f, 0, SEEK_SET);
    uint8_t *b = malloc(*n ? *n : 1);
    if (fread(b, 1, *n, f) != *n) { fclose(f); free(b); return NULL; }
    fclose(f);
    return b;
}

static void do_cwrite(int argc, char **argv) {
    /* cwrite <out> <label> <halmat.bin> [litfile memimg symtabtxt] */
    const char *out = argv[2], *label = argv[3], *hpath = argv[4];
    halmat_container_unit_t u;
    memset(&u, 0, sizeof(u));
    u.label = label;
    size_t hn;
    u.halmat_bytes = read_all(hpath, &hn);
    if (!u.halmat_bytes) { printf("ERR: cannot read %s\n", hpath); return; }
    u.halmat_len = hn;

    halmat_literal_table_t lit;
    memset(&lit, 0, sizeof(lit));
    size_t ln = 0, sn = 0;
    uint8_t *sb = NULL;
    if (argc > 7) {
        u.have_lit = 1;
        u.litfile_bytes = read_all(argv[5], &ln);
        u.litfile_len = ln;
        char err[ERRBUF];
        if (!halmat_literal_load(argv[5], argv[6], &lit, err, sizeof(err))) {
            printf("ERR: litload %s\n", err);
            return;
        }
        u.literals = &lit;
        sb = read_all(argv[7], &sn);
        u.have_sym = 1;
        u.symtab_bytes = sb;
        u.symtab_len = sn;
    }
    char err[ERRBUF];
    if (!halmat_container_write(out, &u, 1, 0, err, sizeof(err))) {
        printf("ERR: %s\n", err);
        return;
    }
    printf("wrote=%s sniff=%d\n", out, halmat_container_sniff(out));
    halmat_literal_free(&lit);
}

static void do_cread(const char *path) {
    printf("sniff=%d\n", halmat_container_sniff(path));
    halmat_container_t c;
    char err[ERRBUF];
    if (!halmat_container_read(path, &c, err, sizeof(err))) {
        printf("ERR: %s\n", err);
        return;
    }
    printf("units=%d primary=%d\n", c.num_units, c.primary_idx);
    for (int i = 0; i < c.num_units; i++) {
        halmat_container_unit_view_t *u = &c.units[i];
        printf("unit %d label=%s halmat_len=%zu\n", i, u->label, u->halmat_len);
        halmat_program_t prog;
        if (!halmat_load_from_buffer(u->halmat_bytes, u->halmat_len, &prog, err, sizeof(err))) {
            printf("halmat ERR: %s\n", err);
        } else {
            dump_program(&prog);
            halmat_program_free(&prog);
        }
        if (u->have_lit) {
            printf("litfile_len=%zu blob_len=%zu\n", u->litfile_len, u->string_blob_len);
            halmat_literal_table_t t;
            if (!halmat_literal_load_from_buffer(u->litfile_bytes, u->litfile_len,
                                                 u->string_blob, u->string_blob_len,
                                                 &t, err, sizeof(err))) {
                printf("lit ERR: %s\n", err);
            } else {
                dump_literals(&t);
                halmat_literal_free(&t);
            }
        }
        if (u->have_sym) {
            printf("symtab_len=%zu\n", u->symtab_len);
            halmat_symtab_t st;
            if (!halmat_symtab_load_from_buffer(u->symtab_bytes, u->symtab_len, &st, err, sizeof(err))) {
                printf("sym ERR: %s\n", err);
            } else {
                dump_symtab(&st);
                halmat_symtab_free(&st);
            }
        }
    }
    halmat_container_free(&c);
}

int main(int argc, char **argv) {
    if (argc < 2) { fprintf(stderr, "usage: probe <cmd> ...\n"); return 2; }
    const char *cmd = argv[1];
    if (!strcmp(cmd, "qual")) dump_qual();
    else if (!strcmp(cmd, "opcodes")) dump_opcodes();
    else if (!strcmp(cmd, "loadhex") && argc > 2) do_loadhex(argv[2]);
    else if (!strcmp(cmd, "disasm") && argc > 2) do_disasm(argv[2]);
    else if (!strcmp(cmd, "litload") && argc > 2) do_litload(argc, argv);
    else if (!strcmp(cmd, "litbuf") && argc > 3) do_litbuf(argc, argv);
    else if (!strcmp(cmd, "symtab") && argc > 2) do_symtab(argc, argv);
    else if (!strcmp(cmd, "srcmap") && argc > 2) do_srcmap(argc, argv);
    else if (!strcmp(cmd, "cwrite") && argc > 4) do_cwrite(argc, argv);
    else if (!strcmp(cmd, "cread") && argc > 2) do_cread(argv[2]);
    else { fprintf(stderr, "bad cmd/args: %s\n", cmd); return 2; }
    return 0;
}
