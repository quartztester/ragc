/* Scripted fake monotonic clock for the rtpacer oracle probe.
 *
 * rtpacer.o links yagpc_monotonic_seconds/yagpc_sleep_seconds by name, so
 * the probe supplies deterministic implementations instead of stock
 * compat.c (which reads CLOCK_MONOTONIC).  The clock NEVER advances on
 * its own: it moves only when the probe script sets it (T op) or when a
 * scripted sleep runs (which advances it by exactly the requested time).
 * Every clock read inside one op therefore sees the same instant, so the
 * transcript cannot depend on how many times the ported code calls the
 * clock -- only on the scripted timeline.
 */
#include "compat.h"

double g_fake_now = 0.0;
double g_sleep_total = 0.0;

double yagpc_monotonic_seconds(void) { return g_fake_now; }

void yagpc_sleep_seconds(double seconds) {
    /* Stub contract (differs from stock compat.c on non-finite input on
     * purpose): advance the fake clock by exactly `seconds` and echo the
     * call so the golden pins the sleep amount bit-exactly. */
    g_sleep_total += seconds;
    g_fake_now += seconds;
    long long bits;
    /* printf the raw bits so no float formatting enters the golden. */
    __builtin_memcpy(&bits, &seconds, sizeof bits);
    (void)!printf(">SLEEP %016llx\n", (unsigned long long)bits);
}
