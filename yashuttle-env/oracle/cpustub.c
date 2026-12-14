/* Scripted CPU stubs for the rtpacer oracle probe.
 *
 * rtpacer.o references exactly three CPU-side symbols:
 * psw_get_wait_state (regmem.h), cpu_can_wake, cpu_advance_idle_ns
 * (cpu.h).  cpu.h is included for the `struct CPU` layout only; cpu.c is
 * NOT linked (it belongs to the cpuea tier).  Each stub call is echoed
 * with bit-exact arguments so the golden pins the CALL SEQUENCE, not just
 * the pacer's own state.
 */
#include "cpu.h"
#include <stdio.h>
#include <string.h>

int g_wait = 0;      /* scripted psw_get_wait_state answer */
int g_canwake = 1;   /* scripted cpu_can_wake answer   */
int g_wake_on_adv = 0; /* 1: an advance_idle_ns call clears g_wait */

int psw_get_wait_state(const ProgramStatusWord *p) { (void)p; return g_wait != 0; }

bool cpu_can_wake(const CPU *cpu) {
    (void)cpu;
    (void)!printf(">CANWAKE %d\n", g_canwake);
    return g_canwake != 0;
}

double cpu_advance_idle_ns(CPU *cpu, double ns) {
    long long bits;
    __builtin_memcpy(&bits, &ns, sizeof bits);
    (void)!printf(">ADV %016llx\n", (unsigned long long)bits);
    cpu->elapsedTimeUs += ns / 1000.0;
    if (g_wake_on_adv) g_wait = 0;
    return ns / 1000.0;
}
