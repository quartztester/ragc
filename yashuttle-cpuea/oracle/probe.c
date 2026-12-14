/* yashuttle-cpuea stock oracle probe (ragc #48 row 13, batch sw-149).
 *
 * Links the VERBATIM stock yaGPC2 EA path (cpu.c cpu_g_ea / cpu_g_ea_16 /
 * cpu_g_expand / cpu_g_expand_dse / cpu_g_shift_cnt / computeCC*, plus
 * regmem/mcm/membus/util) and drives it from the committed stock fixture
 * table test/cpu_ea_fixtures.h (copied verbatim into oracle/stock/).
 *
 * Modes (argv-driven):
 *   probe emit <outdir>       dump fixture INPUTS as .in files (the Rust
 *                             side consumes these instead of parsing C)
 *   probe trace <section>     run one fixture section on a fresh baseline
 *                             and print the trace (this IS the golden)
 *   sections: ea ea16 expand expanddse shift ccarith cclogical
 *
 * Driver logic (load_baseline / make_v / section order) mirrors the stock
 * harness test/test_cpu_ea.c exactly.  The fixture expectations in the
 * header are gpc-derived and partly superseded (AP-101S bit-15 rule,
 * sector-0 expansion defect — see cpu.c); we deliberately do NOT compare
 * against them — the golden is what the stock C actually prints.
 *
 * Only the link-stub block below is ours; every traced value comes from
 * the unmodified stock sources.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "cpu.h"
#include "stock/cpu_ea_fixtures.h"

/* ---- link stubs (Phase 5 decode table / Phase 6 IOP are other tiers) ---- */
const InstrDesc *instr_decode(uint32_t hw1, uint32_t hw2, DInstr *v) {
    (void)hw1; (void)hw2; (void)v;
    return NULL;
}
double instr_time_us(CPU *cpu, const InstrDesc *d, const DInstr *v,
                     uint32_t preN, bool branchTaken) {
    (void)cpu; (void)d; (void)v; (void)preN; (void)branchTaken; return 0.0;
}
uint32_t instr_time_pre_n(CPU *cpu, const InstrDesc *d, const DInstr *v, uint32_t hw1) {
    (void)cpu; (void)d; (void)v; (void)hw1; return 0;
}
bool iop_any_processor_running(const struct IOP *iop) { (void)iop; return false; }
void iop_exec_idle(struct IOP *iop) { (void)iop; }
void iop_recv_from_cpu(struct IOP *iop, uint32_t cmd, uint32_t data) {
    (void)iop; (void)cmd; (void)data;
}
uint32_t iop_get_cc_data(struct IOP *iop) { (void)iop; return 0; }
void iop_tick_watchdog(struct IOP *iop) { (void)iop; }

/* ------------------------------ baseline ------------------------------ */
static CPU cpu;
static MemoryBus bus;
static uint32_t baseRegs[3][9];
static uint16_t baseMem[4096];

static void load_baseline(void) {
    for (int bank = 0; bank < 3; bank++) {
        for (int i = 0; i <= 8; i++)
            register_set32(registerfile_r(&cpu.regFiles[bank], i), CPU_BASELINE.regs[bank][i]);
        for (int i = 0; i < 4; i++)
            registerfile_set_dse(&cpu.regFiles[bank], i, CPU_BASELINE.dse[bank][i]);
        for (int i = 0; i <= 8; i++) baseRegs[bank][i] = CPU_BASELINE.regs[bank][i];
    }
    for (uint32_t a = 0; a < 4096; a++) {
        mcm_set16(&cpu.mainStorage, a, CPU_BASELINE.mem[a], false);
        baseMem[a] = CPU_BASELINE.mem[a];
    }
    register_set32(&cpu.psw.psw1, CPU_BASELINE.psw1);
    register_set32(&cpu.psw.psw2, CPU_BASELINE.psw2);
}

static DInstr make_v(const VOpts *o) {
    DInstr v;
    memset(&v, 0, sizeof(v));
    v.niaIncr = o->niaIncr;
    v.opType = o->opType;
    v.addrWidth = o->addrWidth;
    v.indexWidth = o->indexWidth;
    if (o->hasI) df_set(&v, 'I', o->I);
    if (o->hasD) df_set(&v, 'd', o->d);
    if (o->hasB) df_set(&v, 'b', o->b);
    if (o->hasIdx) {
        df_set(&v, 'i', o->idx);
        v.hasIa = true; v.ia = o->ia;
        v.hasIi = true; v.ii = o->ii;
    }
    return v;
}

/* State diff vs. baseline, printed on one trace line. */
static void print_diffs(FILE *f) {
    fprintf(f, " R");
    for (int bank = 0; bank < 3; bank++)
        for (int i = 0; i <= 8; i++) {
            uint32_t got = register_get32(registerfile_r(&cpu.regFiles[bank], i));
            if (got != baseRegs[bank][i]) fprintf(f, " %d:%d:%u", bank, i, got);
        }
    fprintf(f, " M");
    uint32_t limit = (uint32_t)cpu.mainStorage.wordCount * 2;
    for (uint32_t a = 0; a < limit; a++) {
        uint32_t got = mcm_get16(&cpu.mainStorage, a);
        uint32_t was = (a < 4096) ? baseMem[a] : 0;
        if (got != was) fprintf(f, " %u:%u", a, got);
    }
}

/* ------------------------------- emit -------------------------------- */
static void emit_inputs(const char *outdir) {
    char path[512];
    FILE *f;

    snprintf(path, sizeof path, "%s/baseline.txt", outdir);
    f = fopen(path, "w");
    for (int bank = 0; bank < 3; bank++)
        for (int i = 0; i <= 8; i++) fprintf(f, "%u\n", CPU_BASELINE.regs[bank][i]);
    for (int bank = 0; bank < 3; bank++)
        for (int i = 0; i < 4; i++) fprintf(f, "%u\n", CPU_BASELINE.dse[bank][i]);
    for (uint32_t a = 0; a < 4096; a++) fprintf(f, "%u\n", CPU_BASELINE.mem[a]);
    fprintf(f, "%u\n%u\n", CPU_BASELINE.psw1, CPU_BASELINE.psw2);
    fclose(f);

    snprintf(path, sizeof path, "%s/ea.in", outdir);
    f = fopen(path, "w");
    for (unsigned i = 0; i < sizeof(EA_FIXTURES)/sizeof(EA_FIXTURES[0]); i++) {
        const VOpts *o = &EA_FIXTURES[i].opts;
        fprintf(f, "%d %d %d %d %u %u %u %u %u %u %u %u %u %u\n",
                o->niaIncr, o->opType, o->addrWidth, o->indexWidth,
                o->hasI, o->I, o->hasD, o->d, o->hasB, o->b,
                o->hasIdx, o->idx, o->ia, o->ii);
    }
    fclose(f);

    snprintf(path, sizeof path, "%s/ea16.in", outdir);
    f = fopen(path, "w");
    for (unsigned i = 0; i < sizeof(EA16_FIXTURES)/sizeof(EA16_FIXTURES[0]); i++) {
        const VOpts *o = &EA16_FIXTURES[i].opts;
        fprintf(f, "%d %d %d %d %u %u %u %u %u %u %u %u %u %u\n",
                o->niaIncr, o->opType, o->addrWidth, o->indexWidth,
                o->hasI, o->I, o->hasD, o->d, o->hasB, o->b,
                o->hasIdx, o->idx, o->ia, o->ii);
    }
    fclose(f);

    snprintf(path, sizeof path, "%s/expand.in", outdir);
    f = fopen(path, "w");
    for (unsigned i = 0; i < sizeof(EXPAND_FIXTURES)/sizeof(EXPAND_FIXTURES[0]); i++)
        fprintf(f, "%u %d\n", EXPAND_FIXTURES[i].ea, EXPAND_FIXTURES[i].bsrdsr);
    fclose(f);

    snprintf(path, sizeof path, "%s/expanddse.in", outdir);
    f = fopen(path, "w");
    for (unsigned i = 0; i < sizeof(EXPAND_DSE_FIXTURES)/sizeof(EXPAND_DSE_FIXTURES[0]); i++)
        fprintf(f, "%u %d %u\n", EXPAND_DSE_FIXTURES[i].ea,
                EXPAND_DSE_FIXTURES[i].bsrdsr, EXPAND_DSE_FIXTURES[i].dseVal);
    fclose(f);

    snprintf(path, sizeof path, "%s/shift.in", outdir);
    f = fopen(path, "w");
    for (unsigned i = 0; i < sizeof(SHIFTCNT_FIXTURES)/sizeof(SHIFTCNT_FIXTURES[0]); i++)
        fprintf(f, "%u\n", SHIFTCNT_FIXTURES[i].hw1);
    fclose(f);

    snprintf(path, sizeof path, "%s/ccarith.in", outdir);
    f = fopen(path, "w");
    for (unsigned i = 0; i < sizeof(CCARITH_FIXTURES)/sizeof(CCARITH_FIXTURES[0]); i++)
        fprintf(f, "%u %u\n", CCARITH_FIXTURES[i].v1, CCARITH_FIXTURES[i].v2);
    fclose(f);

    snprintf(path, sizeof path, "%s/cclogical.in", outdir);
    f = fopen(path, "w");
    for (unsigned i = 0; i < sizeof(CCLOGICAL_FIXTURES)/sizeof(CCLOGICAL_FIXTURES[0]); i++)
        fprintf(f, "%u\n", CCLOGICAL_FIXTURES[i].result);
    fclose(f);
}

/* ------------------------------- trace ------------------------------- */
int main(int argc, char **argv) {
    cpu_init(&cpu);
    bus = membus_create(&cpu.mainStorage);
    cpu.ram = &bus;

    if (argc >= 3 && strcmp(argv[1], "emit") == 0) {
        emit_inputs(argv[2]);
        return 0;
    }
    if (argc != 3 || strcmp(argv[1], "trace") != 0) {
        fprintf(stderr, "usage: probe emit <outdir> | probe trace <section>\n");
        return 2;
    }
    const char *sec = argv[2];

    if (strcmp(sec, "ea") == 0) {
        for (unsigned i = 0; i < sizeof(EA_FIXTURES)/sizeof(EA_FIXTURES[0]); i++) {
            load_baseline();
            DInstr v = make_v(&EA_FIXTURES[i].opts);
            uint32_t ea = cpu_g_ea(&cpu, &v);
            printf("EA %u %u", i, ea);
            print_diffs(stdout);
            printf(" P %u %u\n", register_get32(&cpu.psw.psw1),
                   register_get32(&cpu.psw.psw2));
        }
    } else if (strcmp(sec, "ea16") == 0) {
        for (unsigned i = 0; i < sizeof(EA16_FIXTURES)/sizeof(EA16_FIXTURES[0]); i++) {
            load_baseline();
            DInstr v = make_v(&EA16_FIXTURES[i].opts);
            uint32_t ea = cpu_g_ea_16(&cpu, &v);
            printf("EA16 %u %u", i, ea);
            print_diffs(stdout);
            printf("\n");
        }
    } else if (strcmp(sec, "expand") == 0) {
        load_baseline();
        for (unsigned i = 0; i < sizeof(EXPAND_FIXTURES)/sizeof(EXPAND_FIXTURES[0]); i++)
            printf("EXPAND %u %u\n", i, cpu_g_expand(&cpu, EXPAND_FIXTURES[i].ea,
                                                     EXPAND_FIXTURES[i].bsrdsr));
    } else if (strcmp(sec, "expanddse") == 0) {
        load_baseline();
        for (unsigned i = 0; i < sizeof(EXPAND_DSE_FIXTURES)/sizeof(EXPAND_DSE_FIXTURES[0]); i++)
            printf("EXPANDDSE %u %u\n", i,
                   cpu_g_expand_dse(&cpu, EXPAND_DSE_FIXTURES[i].ea,
                                    EXPAND_DSE_FIXTURES[i].bsrdsr,
                                    EXPAND_DSE_FIXTURES[i].dseVal));
    } else if (strcmp(sec, "shift") == 0) {
        load_baseline();
        for (unsigned i = 0; i < sizeof(SHIFTCNT_FIXTURES)/sizeof(SHIFTCNT_FIXTURES[0]); i++)
            printf("SHIFT %u %u\n", i, cpu_g_shift_cnt(&cpu, SHIFTCNT_FIXTURES[i].hw1));
    } else if (strcmp(sec, "ccarith") == 0) {
        load_baseline();
        for (unsigned i = 0; i < sizeof(CCARITH_FIXTURES)/sizeof(CCARITH_FIXTURES[0]); i++) {
            cpu_compute_cc_arith(&cpu, CCARITH_FIXTURES[i].v1, CCARITH_FIXTURES[i].v2);
            printf("CCARITH %u %u\n", i, psw_get_cc(&cpu.psw));
        }
    } else if (strcmp(sec, "cclogical") == 0) {
        load_baseline();
        for (unsigned i = 0; i < sizeof(CCLOGICAL_FIXTURES)/sizeof(CCLOGICAL_FIXTURES[0]); i++) {
            cpu_compute_cc_logical(&cpu, CCLOGICAL_FIXTURES[i].result);
            printf("CCLOGICAL %u %u\n", i, psw_get_cc(&cpu.psw));
        }
    } else {
        fprintf(stderr, "unknown section %s\n", sec);
        return 2;
    }
    return 0;
}
