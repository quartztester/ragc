/* oracle/shim.c — ours (NOT stock). Minimal, out-of-tier link closure for
 * the stock IOP tier so the probe can drive it headless:
 *
 *   * discretes_* / vehicle_*  — the discrete-bus channel and the shared
 *     vehicle clock are process-integration peripherals; every call site
 *     in the tier is inert when the channel is absent (discretes==NULL,
 *     vehicle==NULL, which is what the probe sets). These stubs keep it
 *     exactly that way: enabled()=false, overlay passes the local value
 *     through, multi()=false, shared clock falls back to the machine clock.
 *   * cpu_signal_dma_protect_violation — verbatim body from cpu.c:546
 *     (the tier calls it on a masked DMA store-protect; cpu.c itself is
 *     another tier's file, so the five-line leaf is mirrored here and in
 *     Rust, and exercised by the store-protect scenario).
 *   * halucp_init_from_symbols — iohost.c calls it only when a symbol
 *     table is passed; the probe passes NULL, so a no-op suffices to link.
 */
#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>

#include "discretes.h"
#include "vehicle.h"
#include "cpu.h"
#include "halucp.h"
#include "symboltable.h"

bool discretes_enabled(const Discretes *d) { (void)d; return false; }
void discretes_poll(Discretes *d) { (void)d; }
unsigned discretes_generation(const Discretes *d) { (void)d; return 0; }
uint32_t discretes_driven_mask(const Discretes *d, int reg) { (void)d; (void)reg; return 0; }
uint32_t discretes_value(const Discretes *d, int reg) { (void)d; (void)reg; return 0; }
void discretes_set_canonical(Discretes *d, int reg, uint32_t value) { (void)d; (void)reg; (void)value; }
void discretes_note_io_done(Discretes *d, int bce, bool error) { (void)d; (void)bce; (void)error; }
void discretes_note_read(Discretes *d, uint32_t value) { (void)d; (void)value; }
void discretes_publish_out(Discretes *d, uint32_t before, uint32_t after) { (void)d; (void)before; (void)after; }
int discretes_gpc_id(const Discretes *d) { (void)d; return 1; }

bool vehicle_multi(const Vehicle *v) { (void)v; return false; }
double vehicle_shared_us(const Vehicle *v, int gpcId) { (void)v; (void)gpcId; return 0.0; }
void vehicle_sync_read_gate(Vehicle *v, int gpcId) { (void)v; (void)gpcId; }

/* Verbatim from cpu.c (see file comment). */
void cpu_signal_dma_protect_violation(CPU *cpu) {
    cpu->ext1Code = 0x0004;
    cpu->intPending.iopGrp2 = true;
    if (!(psw_get_int_mask(&cpu->psw) & 0x08)) {   /* masked */
        psw_set_cc(&cpu->psw, 2);
        psw_set_carry(&cpu->psw, 0);
        psw_set_overflow(&cpu->psw, 0);
        if (cpu->intPending.programCheck &&
            (cpu->intCode == 0x0004 ||    /* fixed point overflow */
             cpu->intCode == 0x0009 ||    /* floating point underflow */
             cpu->intCode == 0x000B)) {   /* floating point overflow */
            cpu->intPending.programCheck = false;
        }
    }
}

void halucp_init_from_symbols(HalUCP *h, const SymbolTable *st) { (void)h; (void)st; }
