/* Link stubs for the yashuttle-cpucore oracle probe (ragc #48 row 13,
 * batch sw-150). The IOP (Phase 6) and halUCP (Phase 8) are separate
 * ledger tiers; the CPU loop scenarios here never drive an IOP, so the
 * only entry points the verbatim stock cpu.c / cpu_instr.c reference are
 * stubbed. Everything traced comes from the unmodified stock sources. */
#include <stdbool.h>
#include <stdint.h>

struct IOP;

void iop_channel_reset(struct IOP *iop) { (void)iop; }
bool iop_any_processor_running(const struct IOP *iop) { (void)iop; return false; }
void iop_exec_idle(struct IOP *iop) { (void)iop; }
void iop_recv_from_cpu(struct IOP *iop, uint32_t cmd, uint32_t data) {
    (void)iop; (void)cmd; (void)data;
}
uint32_t iop_get_cc_data(struct IOP *iop) { (void)iop; return 0; }
void iop_tick_watchdog(struct IOP *iop) { (void)iop; }
void iop_write_main16(struct IOP *iop, uint32_t addr, uint32_t value) {
    (void)iop; (void)addr; (void)value;
}
