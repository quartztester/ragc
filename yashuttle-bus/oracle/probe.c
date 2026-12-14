/* yashuttle-bus stock oracle probe (ragc #48 row 13, batch sw-150).
 *
 * Links the VERBATIM stock yaGPC2 shared-memory backbone (mcm.c, membus.c,
 * regmem.c, util.c + envcache.c for yagpc_getenv) plus the three stock
 * fixture decks copied verbatim into oracle/stock/
 * (mcm_membus_fixtures.h, regmem_fixtures.h, packedbits_fixtures.h).
 *
 * Modes (argv-driven):
 *   probe emit <outdir>        dump fixture INPUTS (+ stock expectations)
 *                              as .in files; the Rust side replays these
 *                              instead of parsing C initializers.
 *   probe trace <section>      run one section on a fresh baseline and
 *                              print the trace; THIS OUTPUT IS THE GOLDEN.
 *   sections: mcm prot load bus busprot busload reg psw pb edge
 *
 * Driver logic mirrors the stock harnesses test/test_mcm_membus.c,
 * test/test_regmem.c, test/test_packedbits.c exactly (same baselines:
 * MCM wordCount 4096, bus MCM 0x40000 words, RegisterFile(8)).  The
 * "EXP p/t" tail line counts fixtures whose stock actuals match the
 * gpc-derived expectations inside the fixture .h — kept out of the
 * per-fixture lines but pinned in the golden.
 *
 * The "edge" section is OUR hand-written op list (inputs only, dumped by
 * `emit`); every traced value still comes from unmodified stock sources.
 * It pins behaviours the stock decks miss: get-masks/set-do-not-mask
 * asymmetry, silent-drop set16 returning true, non-power-of-2 bus
 * addrMask, the full PSA must-not-protect boundary sweep, setbit32 with
 * v>1, psw_set_nia(0x8000) exactly, ic16/ea_high, register_getbit16/
 * setbit16, uppercase-field descriptors, and js_parse_binary_prefix
 * truncation on a space.
 *
 * Run under `env -i`: membus_set_store_protect reads YAGPC_PROTSET (stderr
 * debug trace with pointer deltas — never enabled, kept off like the stock
 * golden loop does).  The trace goes to stdout only.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "mcm.h"
#include "membus.h"
#include "regmem.h"
#include "util.h"

#include "mcm_membus_fixtures.h"
#include "regmem_fixtures.h"
#include "packedbits_fixtures.h"

static const char *type_name(PBType t) {
    switch (t) {
        case PB_TYPE_RR: return "RR";
        case PB_TYPE_SRS: return "SRS";
        case PB_TYPE_RS: return "RS";
        case PB_TYPE_SI: return "SI";
        case PB_TYPE_RI: return "RI";
        default: return "NONE";
    }
}

/* ------------------------- emit: fixture inputs ------------------------- */

static FILE *ofp;
static void emit_open(const char *dir, const char *name) {
    char path[512];
    snprintf(path, sizeof(path), "%s/%s.in", dir, name);
    ofp = fopen(path, "w");
    if (!ofp) { fprintf(stderr, "open %s failed\n", path); exit(1); }
}

static void hexdesc(const char *d, char *out) {
    for (size_t i = 0; d[i]; i++) sprintf(out + i * 2, "%02x", (unsigned char)d[i]);
    out[strlen(d) * 2] = '\0';
}

static void emit_all(const char *dir) {
    char hx[256];
    emit_open(dir, "mcm");
    for (unsigned i = 0; i < sizeof MCM_FIXTURES / sizeof MCM_FIXTURES[0]; i++)
        fprintf(ofp, "%d %u %u %d %u\n", MCM_FIXTURES[i].isSet32, MCM_FIXTURES[i].addr,
                MCM_FIXTURES[i].v, MCM_FIXTURES[i].ok, MCM_FIXTURES[i].after);

    emit_open(dir, "prot");
    for (unsigned i = 0; i < sizeof PROTECT_FIXTURES / sizeof PROTECT_FIXTURES[0]; i++) {
        const ProtectFixture *fx = &PROTECT_FIXTURES[i];
        if (fx->hasProtWrite)
            fprintf(ofp, "w %u %d %u %d\n", fx->addr, fx->ok16, fx->after16, fx->prot);
        else if (fx->hasUnprotWrite)
            fprintf(ofp, "u %d %u\n", fx->ok16Unprotected, fx->after16b);
        else
            fprintf(ofp, "b %u %d %u\n", fx->addr32, fx->ok32BlockedBySecondHW, fx->val);
    }

    emit_open(dir, "load");
    fprintf(ofp, "b 50 %u", (unsigned)sizeof LOAD_BYTES);
    for (unsigned i = 0; i < sizeof LOAD_BYTES; i++) fprintf(ofp, " %u", LOAD_BYTES[i]);
    fprintf(ofp, "\nr 45 %u", (unsigned)(sizeof LOAD_RESULTS / sizeof LOAD_RESULTS[0]));
    for (unsigned i = 0; i < sizeof LOAD_RESULTS / sizeof LOAD_RESULTS[0]; i++)
        fprintf(ofp, " %u", LOAD_RESULTS[i]);
    fprintf(ofp, "\n");

    emit_open(dir, "bus");
    for (unsigned i = 0; i < sizeof BUS_FIXTURES / sizeof BUS_FIXTURES[0]; i++)
        fprintf(ofp, "%d %u %u %d %u\n", BUS_FIXTURES[i].isSet32, BUS_FIXTURES[i].addr,
                BUS_FIXTURES[i].v, BUS_FIXTURES[i].ok, BUS_FIXTURES[i].after);

    emit_open(dir, "busprot");
    for (unsigned i = 0; i < sizeof BUS_PROT_FIXTURES / sizeof BUS_PROT_FIXTURES[0]; i++)
        fprintf(ofp, "%u %d %d %u\n", BUS_PROT_FIXTURES[i].addr, BUS_PROT_FIXTURES[i].ok,
                BUS_PROT_FIXTURES[i].prot, BUS_PROT_FIXTURES[i].after);

    emit_open(dir, "busload");
    fprintf(ofp, "b %u %u", BUS_LOAD_BASE, (unsigned)sizeof BUS_LOAD_BYTES);
    for (unsigned i = 0; i < sizeof BUS_LOAD_BYTES; i++) fprintf(ofp, " %u", BUS_LOAD_BYTES[i]);
    fprintf(ofp, "\nr %u %u", BUS_LOAD_BASE - 2u,
            (unsigned)(sizeof BUS_LOAD_RESULTS / sizeof BUS_LOAD_RESULTS[0]));
    for (unsigned i = 0; i < sizeof BUS_LOAD_RESULTS / sizeof BUS_LOAD_RESULTS[0]; i++)
        fprintf(ofp, " %u", BUS_LOAD_RESULTS[i]);
    fprintf(ofp, "\n");

    emit_open(dir, "reg");
    for (unsigned i = 0; i < sizeof REGISTER_FIXTURES / sizeof REGISTER_FIXTURES[0]; i++)
        fprintf(ofp, "R %s %u %u %u\n", REGISTER_FIXTURES[i].op, REGISTER_FIXTURES[i].v,
                REGISTER_FIXTURES[i].get32, REGISTER_FIXTURES[i].get16);
    for (unsigned i = 0; i < sizeof BIT_FIXTURES / sizeof BIT_FIXTURES[0]; i++)
        fprintf(ofp, "B %u %d %d %u %d %u %d %u\n", BIT_FIXTURES[i].v, BIT_FIXTURES[i].b,
                BIT_FIXTURES[i].hasGet, BIT_FIXTURES[i].get, BIT_FIXTURES[i].hasSet1,
                BIT_FIXTURES[i].set1, BIT_FIXTURES[i].hasSet0, BIT_FIXTURES[i].set0);
    for (unsigned i = 0; i < sizeof DSE_FIXTURES / sizeof DSE_FIXTURES[0]; i++)
        fprintf(ofp, "D %d %u %u\n", DSE_FIXTURES[i].base, DSE_FIXTURES[i].val,
                DSE_FIXTURES[i].dse);

    emit_open(dir, "psw");
    for (unsigned i = 0; i < sizeof PSW_FIXTURES / sizeof PSW_FIXTURES[0]; i++) {
        fprintf(ofp, "P %u %u", PSW_FIXTURES[i].p1, PSW_FIXTURES[i].p2);
        for (int g = 0; g < 15; g++) fprintf(ofp, " %u", PSW_FIXTURES[i].getters[g]);
        fprintf(ofp, "\n");
    }
    for (unsigned i = 0; i < sizeof PSW_SETTER_FIXTURES / sizeof PSW_SETTER_FIXTURES[0]; i++)
        fprintf(ofp, "S %u %u %s %u %u %u\n", PSW_SETTER_FIXTURES[i].p1,
                PSW_SETTER_FIXTURES[i].p2, PSW_SETTER_FIXTURES[i].setter,
                PSW_SETTER_FIXTURES[i].val, PSW_SETTER_FIXTURES[i].psw1,
                PSW_SETTER_FIXTURES[i].psw2);

    emit_open(dir, "pb");
    for (unsigned i = 0; i < sizeof PB_FIXTURES / sizeof PB_FIXTURES[0]; i++) {
        const PBFixture *fx = &PB_FIXTURES[i];
        hexdesc(fx->d, hx);
        fprintf(ofp, "%s %d %s %u %u", hx, fx->len, fx->type, fx->mask, fx->maskedVal);
        for (int fi = 0; fi < fx->fieldCount; fi++)
            fprintf(ofp, " %c:%u:%d:%d", fx->fieldChars[fi], fx->fieldMask[fi],
                    fx->fieldShift[fi], fx->fieldBitlen[fi]);
        fprintf(ofp, "\n");
    }

    /* edge ops live in EDGE_PROG below; dump them verbatim */
    extern const char *EDGE_PROG[];
    extern const int EDGE_PROG_N;
    emit_open(dir, "edge");
    for (int i = 0; i < EDGE_PROG_N; i++) fprintf(ofp, "%s\n", EDGE_PROG[i]);
    fclose(ofp);
}

/* ------------------------------ trace: mcm ------------------------------ */

static void trace_mcm(void) {
    MCM mcm = mcm_create(MCM_TEST_WORDCOUNT);
    int pass = 0, n = 0;
    for (unsigned i = 0; i < sizeof MCM_FIXTURES / sizeof MCM_FIXTURES[0]; i++) {
        const McmFixture *fx = &MCM_FIXTURES[i];
        bool ok = fx->isSet32 ? mcm_set32(&mcm, fx->addr, fx->v, true)
                              : mcm_set16(&mcm, fx->addr, fx->v, true);
        uint32_t after = fx->isSet32 ? mcm_get32(&mcm, fx->addr) : mcm_get16(&mcm, fx->addr);
        printf("%s %u %u %d %u\n", fx->isSet32 ? "set32" : "set16", fx->addr, fx->v, ok, after);
        n++; pass += (ok == fx->ok && after == fx->after);
    }
    printf("EXP %d/%d\n", pass, n);
    mcm_free(&mcm);
}

static void trace_prot(void) {
    MCM mcm = mcm_create(MCM_TEST_WORDCOUNT);
    int pass = 0, n = 0;
    for (unsigned i = 0; i < sizeof PROTECT_FIXTURES / sizeof PROTECT_FIXTURES[0]; i++) {
        const ProtectFixture *fx = &PROTECT_FIXTURES[i];
        if (fx->hasProtWrite) {
            mcm_set_store_protect(&mcm, fx->addr, true);
            bool ok = mcm_set16(&mcm, fx->addr, 0xbeef, true);
            uint32_t after = mcm_get16(&mcm, fx->addr);
            bool prot = mcm_get_store_protect(&mcm, fx->addr);
            printf("w %u %d %u %d\n", fx->addr, ok, after, prot);
            n++; pass += (ok == fx->ok16 && after == fx->after16 && prot == fx->prot);
        } else if (fx->hasUnprotWrite) {
            mcm_set_store_protect(&mcm, fx->addr, false);
            bool ok = mcm_set16(&mcm, fx->addr, 0xcafe, true);
            uint32_t after = mcm_get16(&mcm, fx->addr);
            printf("u %d %u\n", ok, after);
            n++; pass += (ok == fx->ok16Unprotected && after == fx->after16b);
        } else {
            mcm_set_store_protect(&mcm, fx->addr32 + 1, true);
            bool ok = mcm_set32(&mcm, fx->addr32, 0x11223344, true);
            uint32_t after = mcm_get32(&mcm, fx->addr32);
            printf("b %u %d %u\n", fx->addr32, ok, after);
            n++; pass += (ok == fx->ok32BlockedBySecondHW && after == fx->val);
            mcm_set_store_protect(&mcm, fx->addr32 + 1, false);
        }
    }
    printf("EXP %d/%d\n", pass, n);
    mcm_free(&mcm);
}

static void trace_load(void) {
    MCM mcm = mcm_create(MCM_TEST_WORDCOUNT);
    mcm_load16(&mcm, 50, LOAD_BYTES, sizeof LOAD_BYTES);
    int pass = 0, n = 0;
    for (unsigned i = 0; i < sizeof LOAD_RESULTS / sizeof LOAD_RESULTS[0]; i++) {
        uint32_t got = mcm_get16(&mcm, 45 + i);
        printf("L %u %u\n", 45 + i, got);
        n++; pass += (got == LOAD_RESULTS[i]);
    }
    printf("EXP %d/%d\n", pass, n);
    mcm_free(&mcm);
}

static void trace_bus(void) {
    MCM mcm = mcm_create(0x40000);
    MemoryBus bus = membus_create(&mcm);
    int pass = 0, n = 0;
    for (unsigned i = 0; i < sizeof BUS_FIXTURES / sizeof BUS_FIXTURES[0]; i++) {
        const BusFixture *fx = &BUS_FIXTURES[i];
        bool ok = fx->isSet32 ? membus_set32(&bus, fx->addr, fx->v, true)
                              : membus_set16(&bus, fx->addr, fx->v, true);
        uint32_t after = fx->isSet32 ? membus_get32(&bus, fx->addr)
                                     : membus_get16(&bus, fx->addr);
        printf("%s %u %u %d %u\n", fx->isSet32 ? "set32" : "set16", fx->addr, fx->v, ok, after);
        n++; pass += (ok == fx->ok && after == fx->after);
    }
    printf("EXP %d/%d\n", pass, n);
    mcm_free(&mcm);
}

static void trace_busprot(void) {
    MCM mcm = mcm_create(0x40000);
    MemoryBus bus = membus_create(&mcm);
    int pass = 0, n = 0;
    for (unsigned i = 0; i < sizeof BUS_PROT_FIXTURES / sizeof BUS_PROT_FIXTURES[0]; i++) {
        const BusProtFixture *fx = &BUS_PROT_FIXTURES[i];
        membus_set_store_protect(&bus, fx->addr, true);
        bool ok = membus_set16(&bus, fx->addr, 0x4321, true);
        bool prot = membus_get_store_protect(&bus, fx->addr);
        uint32_t after = membus_get16(&bus, fx->addr);
        printf("bp %u %d %d %u\n", fx->addr, ok, prot, after);
        n++; pass += (ok == fx->ok && prot == fx->prot && after == fx->after);
        membus_set_store_protect(&bus, fx->addr, false);
    }
    printf("EXP %d/%d\n", pass, n);
    mcm_free(&mcm);
}

static void trace_busload(void) {
    MCM mcm = mcm_create(0x40000);
    MemoryBus bus = membus_create(&mcm);
    membus_load16(&bus, BUS_LOAD_BASE, BUS_LOAD_BYTES, sizeof BUS_LOAD_BYTES);
    int pass = 0, n = 0;
    for (unsigned i = 0; i < sizeof BUS_LOAD_RESULTS / sizeof BUS_LOAD_RESULTS[0]; i++) {
        uint32_t addr = BUS_LOAD_BASE - 2 + i;
        uint32_t got = membus_get16(&bus, addr);
        printf("L %u %u\n", addr, got);
        n++; pass += (got == BUS_LOAD_RESULTS[i]);
    }
    printf("EXP %d/%d\n", pass, n);
    mcm_free(&mcm);
}

/* -------------------------------- trace: reg ----------------------------- */

static void trace_reg(void) {
    int pass = 0, n = 0;
    for (unsigned i = 0; i < sizeof REGISTER_FIXTURES / sizeof REGISTER_FIXTURES[0]; i++) {
        const RegisterFixture *fx = &REGISTER_FIXTURES[i];
        Register r; register_init(&r);
        if (!strcmp(fx->op, "set32")) register_set32(&r, fx->v);
        else register_set16(&r, fx->v);
        uint32_t g32 = register_get32(&r), g16 = register_get16(&r);
        printf("R %s %u %u %u\n", fx->op, fx->v, g32, g16);
        n++; pass += (g32 == fx->get32 && g16 == fx->get16);
    }
    for (unsigned i = 0; i < sizeof BIT_FIXTURES / sizeof BIT_FIXTURES[0]; i++) {
        const BitFixture *fx = &BIT_FIXTURES[i];
        if (fx->hasGet) {
            Register r; register_init(&r); register_set32(&r, fx->v);
            uint32_t got = register_getbit32(&r, fx->b);
            printf("B %u %d g %u\n", fx->v, fx->b, got);
            n++; pass += (got == fx->get);
        }
        if (fx->hasSet1) {
            Register r; register_init(&r); register_set32(&r, fx->v);
            register_setbit32(&r, fx->b, 1);
            uint32_t got = register_get32(&r);
            printf("B %u %d s1 %u\n", fx->v, fx->b, got);
            n++; pass += (got == fx->set1);
        }
        if (fx->hasSet0) {
            Register r; register_init(&r); register_set32(&r, fx->v);
            register_setbit32(&r, fx->b, 0);
            uint32_t got = register_get32(&r);
            printf("B %u %d s0 %u\n", fx->v, fx->b, got);
            n++; pass += (got == fx->set0);
        }
    }
    RegisterFile rf = registerfile_create(8);
    for (unsigned i = 0; i < sizeof DSE_FIXTURES / sizeof DSE_FIXTURES[0]; i++) {
        const DseFixture *fx = &DSE_FIXTURES[i];
        registerfile_set_dse(&rf, fx->base, fx->val);
        uint32_t got = registerfile_get_dse(&rf, fx->base);
        printf("D %d %u %u\n", fx->base, fx->val, got);
        n++; pass += (got == fx->dse);
    }
    registerfile_free(&rf);
    printf("EXP %d/%d\n", pass, n);
}

/* -------------------------------- trace: psw ----------------------------- */

static const char *GETTER_NAMES[] = {
    "getNIA", "getCC", "getCarry", "getOverflow", "getFixedPtOverflow",
    "getExponentUnderflow", "getSignificanceMask", "getBSR", "getDSR",
    "getIntMask", "getRegSet", "getMachCheckMask", "getWaitState",
    "getProblemState", "getIntCode",
};

static uint32_t call_getter(const ProgramStatusWord *p, int idx) {
    switch (idx) {
        case 0: return psw_get_nia(p);
        case 1: return psw_get_cc(p);
        case 2: return psw_get_carry(p);
        case 3: return psw_get_overflow(p);
        case 4: return psw_get_fixed_pt_overflow(p);
        case 5: return psw_get_exponent_underflow(p);
        case 6: return psw_get_significance_mask(p);
        case 7: return psw_get_bsr(p);
        case 8: return psw_get_dsr(p);
        case 9: return psw_get_int_mask(p);
        case 10: return psw_get_reg_set(p);
        case 11: return psw_get_mach_check_mask(p);
        case 12: return (uint32_t)psw_get_wait_state(p);
        case 13: return (uint32_t)psw_get_problem_state(p);
        case 14: return psw_get_int_code(p);
    }
    return 0xdeadbeef;
}

static void call_setter(ProgramStatusWord *p, const char *name, uint32_t val) {
    if (!strcmp(name, "setNIA")) psw_set_nia(p, val);
    else if (!strcmp(name, "setCC")) psw_set_cc(p, val);
    else if (!strcmp(name, "setCarry")) psw_set_carry(p, val);
    else if (!strcmp(name, "setOverflow")) psw_set_overflow(p, val);
    else if (!strcmp(name, "setFixedPtOverflow")) psw_set_fixed_pt_overflow(p, val);
    else if (!strcmp(name, "setExponentUnderflow")) psw_set_exponent_underflow(p, val);
    else if (!strcmp(name, "setSignificanceMask")) psw_set_significance_mask(p, val);
    else if (!strcmp(name, "setBSR")) psw_set_bsr(p, val);
    else if (!strcmp(name, "setDSR")) psw_set_dsr(p, val);
    else if (!strcmp(name, "setEAHigh")) psw_set_ea_high(p, val);
    else if (!strcmp(name, "setIntMask")) psw_set_int_mask(p, val);
    else if (!strcmp(name, "setRegSet")) psw_set_reg_set(p, val);
    else if (!strcmp(name, "setMachCheckMask")) psw_set_mach_check_mask(p, val);
    else if (!strcmp(name, "setWaitState")) psw_set_wait_state(p, (int)val);
    else if (!strcmp(name, "setProblemState")) psw_set_problem_state(p, (int)val);
    else if (!strcmp(name, "setIntCode")) psw_set_int_code(p, val);
    else printf("unknown setter %s\n", name);
}

static void trace_psw(void) {
    int pass = 0, n = 0;
    for (unsigned i = 0; i < sizeof PSW_FIXTURES / sizeof PSW_FIXTURES[0]; i++) {
        const PswFixture *fx = &PSW_FIXTURES[i];
        ProgramStatusWord p;
        psw_init(&p);
        psw_load(&p, fx->p1, fx->p2);
        printf("P %u %u", fx->p1, fx->p2);
        int p15 = 1;
        for (int g = 0; g < 15; g++) {
            uint32_t got = call_getter(&p, g);
            printf(" %u", got);
            p15 &= (got == fx->getters[g]);
        }
        /* stock-harness-uncovered accessors, appended as extra actuals */
        printf(" %u %u\n", psw_get_ic16(&p), psw_get_ea_high(&p));
        n++; pass += p15;
    }
    for (unsigned i = 0; i < sizeof PSW_SETTER_FIXTURES / sizeof PSW_SETTER_FIXTURES[0]; i++) {
        const PswSetterFixture *fx = &PSW_SETTER_FIXTURES[i];
        ProgramStatusWord p;
        psw_init(&p);
        psw_load(&p, fx->p1, fx->p2);
        call_setter(&p, fx->setter, fx->val);
        uint32_t g1 = register_get32(&p.psw1), g2 = register_get32(&p.psw2);
        printf("S %u %u %s %u %u %u\n", fx->p1, fx->p2, fx->setter, fx->val, g1, g2);
        n++; pass += (g1 == fx->psw1 && g2 == fx->psw2);
    }
    printf("EXP %d/%d\n", pass, n);
    (void)GETTER_NAMES;
}

/* --------------------------------- trace: pb ----------------------------- */

static void print_pb(const char *d, int *pass, int *n) {
    PBDesc desc = pb_make_desc(d);
    printf("D|%s|%d|%s|%u|%u|%d", d, desc.len, type_name(desc.type),
           desc.mask, desc.maskedVal, desc.origLen);
    int ok = 1, found = 0;
    for (int c = 0; c < PB_FIELD_TABLE_SIZE; c++) {
        if (!desc.field[c].present) continue;
        printf("|%c:%u:%d:%d", c, desc.field[c].mask, desc.field[c].shift,
               desc.field[c].bitlen);
        found++;
    }
    printf("\n");
    /* cross-check against the fixture table if this descriptor is in it */
    for (unsigned i = 0; i < sizeof PB_FIXTURES / sizeof PB_FIXTURES[0]; i++) {
        const PBFixture *fx = &PB_FIXTURES[i];
        if (strcmp(fx->d, d) != 0) continue;
        ok = (desc.len == fx->len && desc.origLen == desc.len &&
              !strcmp(type_name(desc.type), fx->type) && desc.mask == fx->mask &&
              desc.maskedVal == fx->maskedVal);
        for (int fi = 0; fi < fx->fieldCount; fi++) {
            const PBField *f = &desc.field[(unsigned char)fx->fieldChars[fi]];
            ok &= f->present && f->mask == fx->fieldMask[fi] &&
                  f->shift == fx->fieldShift[fi] && f->bitlen == fx->fieldBitlen[fi];
        }
        int exp = fx->fieldCount;
        ok &= (found == exp);
        break;
    }
    (*n)++; *pass += ok;
}

static void trace_pb(void) {
    int pass = 0, n = 0;
    for (unsigned i = 0; i < sizeof PB_FIXTURES / sizeof PB_FIXTURES[0]; i++)
        print_pb(PB_FIXTURES[i].d, &pass, &n);
    printf("EXP %d/%d\n", pass, n);
}

/* -------------------------------- trace: edge ---------------------------- */

const char *EDGE_PROG[] = {
    /* tiny MCM, non-power-of-2 protection-array boundary */
    "mcm 3",
    "get16 0", "get16 5", "get16 6", "get16 100",
    "get32 5",                       /* odd addr -> masks to 4 (0x7fffe) */
    "set16 5 4660 0",                /* last halfword: both bytes in range */
    "set16 6 1 0",                   /* masked addr space: 6 < 0x80000 but past
                                        this MCM -> silent drop, returns TRUE */
    "set32 4 2863311530 0",          /* hw4,hw5 */
    "get16 4", "get16 5", "get16 6",
    "pset 6 1", "pget 6",             /* protect at array end: guarded no-op */
    "pset 5 1", "pget 5",
    "set16 5 2 1",                    /* protected -> false, value unchanged */
    "set16 5 2 0",                    /* checkProtect=false ignores protect -> true */
    "pset 5 0",
    "set32 3 2863311530 0",
    "pset 4 1",
    "set32 3 858993459 1",            /* second hw protected -> all-or-nothing */
    "get32 2",
    "load16 1 5 1 2 3 4 5",           /* odd byteLen -> floor(/2)=2 halfwords */
    "dump 0 6",
    /* zero-size MCM: everything silent-drops, set still reports success */
    "mcm 0", "get16 0", "get32 7", "set16 0 1 0", "set32 0 1 0",
    "pset 0 1", "pget 0", "dump 0 0",
    /* mcm addr asymmetry: get masks into 19-bit space, set does NOT mask */
    "mcm 4096",
    "set16 524288 48879 0",           /* 0x80000: out of mask space -> dropped, true */
    "get16 524288",                   /* masks to 0 -> reads hw0 */
    "set16 0 48879 0",
    "get16 524288",                   /* now masked read sees the hw0 write */
    "set32 524289 1 0",               /* odd, unmasked -> dropped, true */
    "get32 524289",                   /* masks to 524288 -> hw0,1 */
    "get32 8191",                     /* hw8191 + hw8192(masked 8192>in-range) */
    /* bus with non-power-of-2 size: addrMask = 2*3-1 = 5, addr & 5 is NOT wrap */
    "bus 3",
    "get16 2", "set16 2 4660 0", "get16 2", "dump 0 6",  /* 2 & 5 = 0! */
    "get32 3",                        /* 3 & 5 = 1 -> masked further to 0 */
    "set32 3 2863311530 0", "dump 0 6",
    /* bus store-protect PSA sweep (AP-101S PoO 2.5.2): bus 0x1000 words */
    "bus 4096",
    "bprot 0 1",  "bget 0",
    "bprot 7 1",  "bget 7",
    "bprot 8 1",  "bget 8",           /* first protectable address above PSA */
    "bprot 163 1", "bget 163",
    "bprot 164 1", "bget 164",
    "bprot 165 1", "bget 165",
    "bprot 166 1", "bget 166",
    "bprot 175 1", "bget 175",
    "bprot 176 1", "bget 176",
    "bprot 177 1", "bget 177",
    "bprot 178 1", "bget 178",
    "bprot 191 1", "bget 191",
    "bprot 192 1", "bget 192",
    "bprot 258 1", "bget 258",
    "bprot 259 1", "bget 259",
    "bprot 260 1", "bget 260",
    "bprot 261 1", "bget 261",
    "bprot 318 1", "bget 318",
    "bprot 319 1", "bget 319",
    "bprot 320 1", "bget 320",
    "bprot 321 1", "bget 321",
    /* old-PSW ranges: each 4-hw block starts exempt, +4 is not */
    "bprot 64 1",  "bget 64",   "bprot 67 1",  "bget 67",  "bprot 68 1",  "bget 68",
    "bprot 72 1",  "bget 72",   "bprot 75 1",  "bget 75",  "bprot 76 1",  "bget 76",
    "bprot 88 1",  "bget 88",   "bprot 91 1",  "bget 91",  "bprot 92 1",  "bget 92",
    "bprot 96 1",  "bget 96",   "bprot 99 1",  "bget 99",  "bprot 100 1", "bget 100",
    "bprot 104 1", "bget 104",  "bprot 107 1", "bget 107", "bprot 108 1", "bget 108",
    "bprot 112 1", "bget 112",  "bprot 115 1", "bget 115", "bprot 116 1", "bget 116",
    "bprot 120 1", "bget 120",  "bprot 123 1", "bget 123", "bprot 124 1", "bget 124",
    "bprot 128 1", "bget 128",  "bprot 131 1", "bget 131", "bprot 132 1", "bget 132",
    "bprot 136 1", "bget 136",  "bprot 139 1", "bget 139", "bprot 140 1", "bget 140",
    "bprot 144 1", "bget 144",  "bprot 147 1", "bget 147", "bprot 148 1", "bget 148",
    "bprot 152 1", "bget 152",  "bprot 155 1", "bget 155", "bprot 156 1", "bget 156",
    /* PSA addr with cp=true set16: allowed (protect refused above) */
    "set16 7 40960 1", "get16 7",
    /* a genuinely protected hw then unprotected: write flows again */
    "bprot 8 1", "bset16 8 3404 1", "set16 8 3405 1", "bprot 8 0", "set16 8 3405 1",
    /* bus mask wrap on protect: addr & addrMask before PSA test */
    "bus 3",
    "bprot 10 1", "bget 10",         /* 10 & 5 = 0 -> PSA hw 0 -> refused */
    "bprot 11 1", "bget 11",         /* 11 & 5 = 1 -> PSA -> refused */
    "bprot 12 1", "bget 12",         /* 12 & 5 = 4 -> PSA hw 0-7 -> refused too */
    /* Register bit ops incl. the unmasked-v quirk and 16-bit pair */
    "buse",
    "rinit", "rset32 5", "rgetbit32 0", "rsetbit32 0 2", "rget32",
    "rset16 65535", "rget16", "rgetbit16 15", "rsetbit16 15 0", "rget16",
    "rsetbit16 0 3", "rget32",
    "rinit", "rsetbit32 31 1", "rget32", "rgetbit16 15",
    /* RegisterFile inclusive-count quirk: num=8 -> slots 0..8 */
    "rf 8", "rfset 8 3735928559", "rfget 8", "rfget 0",
    "rfdse 8 26", "rfdseget 0",      /* 8 & 7 == 0 -> alias onto R0's dse */
    "rfdse 7 26", "rfdseget 7",
    /* PSW: exact 0x8000 sector boundary, full expansion, ic16/ea_high */
    "pswinit", "pnia 32768", "pgetall",
    "pswinit", "pnia 131071", "pgetall",   /* 0x1FFFF: sector 3, nia16 0xFFFF */
    "pswinit", "pload 1073741824 0", "pgetall",   /* IC bit14 set, bit15 clear: no expansion */
    "pswinit", "psetregset 1", "psetmachcheckmask 1", "psetwaitstate 1",
    "psetproblemstate 1", "pseteahigh 15", "pgetall",
    "pswinit", "pload 4294967295 4294967295", "pgetall", "pic16",
    "pswinit", "pload 1048576 131072", "pgetwait", "psetwaitstate 0", "pgetwait",
    /* PackedBits: runtime accessors + uppercase-field and truncation cases */
    "pbdesc 30303131496c6c6c6c6c6c6c6c6c6c6c6c",  /* 0011Illlllllllll */
    "pbdesc 30303031495f5f5f5f5f5f5f5f5f5f66",    /* 0001I__________f */
    "pbdesc 30642f49",                            /* 0d/I   -> SI  */
    "pbdesc 303064642f58",                        /* 00dd/X -> RS  */
    "pbdesc 30312031306464",                      /* "01 10dd" space: prefix parse truncates */
    "pbget 303030303078787831313130307979 63487 120",  /* x of 0x0000xxx11100yyy */
    "pbfld 303030303078787831313130307979 121 7",
    "pbset 303030303078787831313130307979 16 121 65535 5",
    "pbset 303030303078787831313130307979 32 121 4294967295 5",
};
const int EDGE_PROG_N = (int)(sizeof EDGE_PROG / sizeof EDGE_PROG[0]);

/* edge interpreter state */
static MCM em;
static MemoryBus eb;
static int have_bus;
static Register er;
static RegisterFile erf;
static ProgramStatusWord ep;

static void edge_run(void) {
    for (int li = 0; li < EDGE_PROG_N; li++) {
        char line[512];
        strcpy(line, EDGE_PROG[li]);
        char *save = NULL;
        char *op = strtok_r(line, " ", &save);
        if (!strcmp(op, "mcm")) {
            int wc = atoi(strtok_r(NULL, " ", &save));
            em = mcm_create(wc);
            have_bus = 0;
        } else if (!strcmp(op, "bus")) {
            int wc = atoi(strtok_r(NULL, " ", &save));
            em = mcm_create(wc);
            eb = membus_create(&em);
            have_bus = 1;
        } else if (!strcmp(op, "buse")) {
            have_bus = 0;
        } else if (!strcmp(op, "get16") || !strcmp(op, "get32")) {
            uint32_t a = (uint32_t)strtoul(strtok_r(NULL, " ", &save), NULL, 10);
            uint32_t v = have_bus ? (op[3] == '1' ? membus_get16(&eb, a) : membus_get32(&eb, a))
                                  : (op[3] == '1' ? mcm_get16(&em, a) : mcm_get32(&em, a));
            printf("%s %u -> %u\n", op, a, v);
        } else if (!strcmp(op, "set16") || !strcmp(op, "set32")) {
            uint32_t a = (uint32_t)strtoul(strtok_r(NULL, " ", &save), NULL, 10);
            uint32_t v = (uint32_t)strtoul(strtok_r(NULL, " ", &save), NULL, 10);
            int cp = atoi(strtok_r(NULL, " ", &save));
            bool r;
            if (have_bus)
                r = op[3] == '1' ? membus_set16(&eb, a, v, cp) : membus_set32(&eb, a, v, cp);
            else
                r = op[3] == '1' ? mcm_set16(&em, a, v, cp) : mcm_set32(&em, a, v, cp);
            printf("%s %u %u %d -> %d\n", op, a, v, cp, r);
        } else if (!strcmp(op, "bset16")) {
            uint32_t a = (uint32_t)strtoul(strtok_r(NULL, " ", &save), NULL, 10);
            uint32_t v = (uint32_t)strtoul(strtok_r(NULL, " ", &save), NULL, 10);
            int cp = atoi(strtok_r(NULL, " ", &save));
            printf("%s %u %u %d -> %d\n", op, a, v, cp, membus_set16(&eb, a, v, cp));
        } else if (!strcmp(op, "pset") || !strcmp(op, "bprot")) {
            uint32_t a = (uint32_t)strtoul(strtok_r(NULL, " ", &save), NULL, 10);
            int v = atoi(strtok_r(NULL, " ", &save));
            if (op[0] == 'b') membus_set_store_protect(&eb, a, v);
            else mcm_set_store_protect(&em, a, v);
        } else if (!strcmp(op, "pget") || !strcmp(op, "bget")) {
            uint32_t a = (uint32_t)strtoul(strtok_r(NULL, " ", &save), NULL, 10);
            bool p = op[0] == 'b' ? membus_get_store_protect(&eb, a)
                                  : mcm_get_store_protect(&em, a);
            printf("%s %u -> %d\n", op, a, p);
        } else if (!strcmp(op, "load16")) {
            uint32_t base = (uint32_t)strtoul(strtok_r(NULL, " ", &save), NULL, 10);
            int n = atoi(strtok_r(NULL, " ", &save));
            uint8_t bytes[64];
            for (int i = 0; i < n; i++) bytes[i] = (uint8_t)atoi(strtok_r(NULL, " ", &save));
            if (have_bus) membus_load16(&eb, base, bytes, n);
            else mcm_load16(&em, base, bytes, n);
            printf("load16 %u %d\n", base, n);
        } else if (!strcmp(op, "dump")) {
            uint32_t hw0 = (uint32_t)strtoul(strtok_r(NULL, " ", &save), NULL, 10);
            int cnt = atoi(strtok_r(NULL, " ", &save));
            printf("dump %u", hw0);
            for (int i = 0; i < cnt; i++) {
                uint32_t a = hw0 + i;
                uint32_t v = have_bus ? (uint32_t)((eb.mcm->data[(a & eb.addrMask) * 2] << 8) |
                                                    eb.mcm->data[(a & eb.addrMask) * 2 + 1])
                                      : (uint32_t)((em.data[a * 2] << 8) | em.data[a * 2 + 1]);
                printf(" %u", v);
            }
            printf("\n");
        } else if (!strcmp(op, "rinit")) {
            register_init(&er);
        } else if (!strcmp(op, "rset32") || !strcmp(op, "rset16")) {
            uint32_t v = (uint32_t)strtoul(strtok_r(NULL, " ", &save), NULL, 10);
            if (op[4] == '3') register_set32(&er, v); else register_set16(&er, v);
            printf("%s %u\n", op, v);
        } else if (!strcmp(op, "rget32")) {
            printf("rget32 -> %u\n", register_get32(&er));
        } else if (!strcmp(op, "rget16")) {
            printf("rget16 -> %u\n", register_get16(&er));
        } else if (!strcmp(op, "rgetbit32") || !strcmp(op, "rgetbit16")) {
            int b = atoi(strtok_r(NULL, " ", &save));
            uint32_t v = op[7] == '3' ? register_getbit32(&er, b) : register_getbit16(&er, b);
            printf("%s %d -> %u\n", op, b, v);
        } else if (!strcmp(op, "rsetbit32") || !strcmp(op, "rsetbit16")) {
            int b = atoi(strtok_r(NULL, " ", &save));
            uint32_t v = (uint32_t)strtoul(strtok_r(NULL, " ", &save), NULL, 10);
            if (op[7] == '3') register_setbit32(&er, b, v); else register_setbit16(&er, b, v);
            printf("%s %d %u\n", op, b, v);
        } else if (!strcmp(op, "rf")) {
            int num = atoi(strtok_r(NULL, " ", &save));
            erf = registerfile_create(num);
            printf("rf %d\n", num);
        } else if (!strcmp(op, "rfset")) {
            int x = atoi(strtok_r(NULL, " ", &save));
            uint32_t v = (uint32_t)strtoul(strtok_r(NULL, " ", &save), NULL, 10);
            register_set32(registerfile_r(&erf, x), v);
        } else if (!strcmp(op, "rfget")) {
            int x = atoi(strtok_r(NULL, " ", &save));
            printf("rfget %d -> %u\n", x, register_get32(registerfile_r(&erf, x)));
        } else if (!strcmp(op, "rfdse")) {
            int base = atoi(strtok_r(NULL, " ", &save));
            uint32_t v = (uint32_t)strtoul(strtok_r(NULL, " ", &save), NULL, 10);
            registerfile_set_dse(&erf, base, v);
        } else if (!strcmp(op, "rfdseget")) {
            int base = atoi(strtok_r(NULL, " ", &save));
            printf("rfdseget %d -> %u\n", base, registerfile_get_dse(&erf, base));
        } else if (!strcmp(op, "pswinit")) {
            psw_init(&ep);
        } else if (!strcmp(op, "pload")) {
            uint32_t p1 = (uint32_t)strtoul(strtok_r(NULL, " ", &save), NULL, 10);
            uint32_t p2 = (uint32_t)strtoul(strtok_r(NULL, " ", &save), NULL, 10);
            psw_load(&ep, p1, p2);
            printf("pload %u %u\n", p1, p2);
        } else if (!strcmp(op, "pnia")) {
            uint32_t v = (uint32_t)strtoul(strtok_r(NULL, " ", &save), NULL, 10);
            psw_set_nia(&ep, v);
            printf("pnia %u\n", v);
        } else if (!strcmp(op, "psetregset")) { psw_set_reg_set(&ep, 1);
        } else if (!strcmp(op, "psetmachcheckmask")) { psw_set_mach_check_mask(&ep, 1);
        } else if (!strcmp(op, "psetwaitstate")) { psw_set_wait_state(&ep, 1);
        } else if (!strcmp(op, "psetproblemstate")) { psw_set_problem_state(&ep, 1);
        } else if (!strcmp(op, "pseteahigh")) { psw_set_ea_high(&ep, 15);
        } else if (!strcmp(op, "pgetwait")) {
            printf("pgetwait -> %d\n", psw_get_wait_state(&ep));
        } else if (!strcmp(op, "pic16")) {
            printf("pic16 -> %u\n", psw_get_ic16(&ep));
        } else if (!strcmp(op, "pgetall")) {
            printf("pgetall");
            for (int g = 0; g < 15; g++) printf(" %u", call_getter(&ep, g));
            printf(" %u %u\n", psw_get_ic16(&ep), psw_get_ea_high(&ep));
        } else if (op[0] == 'p' && op[1] == 'b') {
            /* pbdesc <hex> / pbget <hex> <data> <c> / pbfld / pbset */
            char *hex = strtok_r(NULL, " ", &save);
            char d[128];
            size_t hl = strlen(hex);
            for (size_t i = 0; i < hl / 2; i++) {
                char b[3] = { hex[i * 2], hex[i * 2 + 1], 0 };
                d[i] = (char)strtol(b, NULL, 16);
            }
            d[hl / 2] = '\0';
            if (!strcmp(op, "pbdesc")) {
                int pass = 0, n = 0;
                print_pb(d, &pass, &n);
            } else if (!strcmp(op, "pbget")) {
                uint32_t data = (uint32_t)strtoul(strtok_r(NULL, " ", &save), NULL, 10);
                int c = atoi(strtok_r(NULL, " ", &save));
                PBDesc pd = pb_make_desc(d);
                printf("pbget %u %d -> %u\n", data, c,
                       pb_get_field(data, &pd.field[c]));
            } else if (!strcmp(op, "pbfld")) {
                int c = atoi(strtok_r(NULL, " ", &save));
                uint32_t v = (uint32_t)strtoul(strtok_r(NULL, " ", &save), NULL, 10);
                PBDesc pd = pb_make_desc(d);
                printf("pbfld %d %u -> %u\n", c, v, pb_fld(&pd.field[c], v));
            } else if (!strcmp(op, "pbset")) {
                int bitlen = atoi(strtok_r(NULL, " ", &save));
                int c = atoi(strtok_r(NULL, " ", &save));
                uint32_t t = (uint32_t)strtoul(strtok_r(NULL, " ", &save), NULL, 10);
                uint32_t v = (uint32_t)strtoul(strtok_r(NULL, " ", &save), NULL, 10);
                PBDesc pd = pb_make_desc(d);
                printf("pbset %d %d %u %u -> %u\n", bitlen, c, t, v,
                       pb_set_fld(t, bitlen, &pd.field[c], v));
            } else {
                printf("UNKNOWN %s\n", op);
            }
        } else {
            printf("UNKNOWN %s\n", op);
        }
    }
    if (have_bus) mcm_free(&em);
}

/* --------------------------------- main --------------------------------- */

int main(int argc, char **argv) {
    if (argc >= 3 && !strcmp(argv[1], "emit")) { emit_all(argv[2]); return 0; }
    if (argc == 3) {
        const char *s = argv[2];
        if (!strcmp(s, "mcm")) trace_mcm();
        else if (!strcmp(s, "prot")) trace_prot();
        else if (!strcmp(s, "load")) trace_load();
        else if (!strcmp(s, "bus")) trace_bus();
        else if (!strcmp(s, "busprot")) trace_busprot();
        else if (!strcmp(s, "busload")) trace_busload();
        else if (!strcmp(s, "reg")) trace_reg();
        else if (!strcmp(s, "psw")) trace_psw();
        else if (!strcmp(s, "pb")) trace_pb();
        else if (!strcmp(s, "edge")) edge_run();
        else { fprintf(stderr, "unknown section %s\n", s); return 2; }
        return 0;
    }
    fprintf(stderr, "usage: probe emit <outdir> | probe trace <section>\n");
    return 2;
}
