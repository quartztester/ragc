/* Link stubs for the yashuttle-halucp oracle — ONLY symbols owned by
 * tiers outside this crate's scope (cpu.c, symboltable.c). halucp.c,
 * mcm.c, regmem.c, util.c, floatIBM.c, ebcdic.c, schedule.c are all
 * linked VERBATIM from the stock tree; nothing they define is stubbed.
 *
 * - cpu_r/cpu_f: stock cpu.c bodies, copied verbatim (2-liners). The
 *   probe wires real registerfiles into the CPU struct, so behavior is
 *   stock. (Linking cpu.c itself would drag the whole instruction-
 *   decode/servicer tier — out of scope for this headless UCP probe.)
 * - cpu_dump_nia_ring: stock body early-returns unless niaRingFilled>=2;
 *   the probe never executes instructions, so the ring stays empty and
 *   a no-op stub is byte-identical to stock.
 * - symtable_get_symtype: only referenced by halucp_init_from_symbols,
 *   which the probe never calls (trap addresses are poked directly). */
#include "cpu.h"
#include "symboltable.h"

Register *cpu_r(CPU *cpu, int x) {
    return registerfile_r(&cpu->regFiles[psw_get_reg_set(&cpu->psw)], x);
}

Register *cpu_f(CPU *cpu, int x) {
    return registerfile_r(&cpu->regFiles[2], x);
}

void cpu_dump_nia_ring(CPU *cpu, const char *why, uint32_t nia) {
    (void)cpu; (void)why; (void)nia; /* see header: byte-identical no-op */
}

/* stock cpu.c body, verbatim (needed by schedule.c's PDE far-pointer decode). */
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

const SymType *symtable_get_symtype(const SymbolTable *st, const char *name) {
    (void)st; (void)name;
    return NULL;
}
