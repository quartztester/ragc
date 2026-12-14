/* oracle/probe.c — OURS (not stock). Argv-driven driver for the STOCK
 * ageharness.c tier (compiled verbatim from oracle/stock/), linked against
 * the stock libyaGPC2.a support tiers. Byte-for-byte twin of
 * src/bin/probe.rs: same scenarios, same poked values, same stdout.
 *
 *   probe dump-fresh   <out.json>
 *   probe dump-rich    <out.json>
 *   probe load-apply   <state.json> <fcm> <out.json>
 *   probe diff-snap                     (stdout)
 */
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#include "ageharness.h" /* oracle/stock copy; closure via -I$STOCK */
#include "opts.h"

static AGEHarness age; /* zero-init, like ageharness_init's own memset */

/* mirror of src/scenario.rs::rich(), value for value */
static void poke_rich(void) {
    CPU *c = &age.gpc.cpu;
    IOP *io = &age.gpc.iop;
    register_set32(&c->psw.psw1, 0x8DCA4031u);
    register_set32(&c->psw.psw2, 0x000C0014u); /* bit 19 set => reg set 1 */
    for (int i = 0; i < 8; i++) {
        register_set32(registerfile_r(&c->regFiles[0], i), (uint32_t)(0xA0 + i));
        register_set32(registerfile_r(&c->regFiles[1], i), (uint32_t)(0xB0 + i));
        register_set32(registerfile_r(&c->regFiles[2], i), (uint32_t)(0xC0 + 2 * i));
    }
    c->regFiles[0].dse[0] = 3;
    c->regFiles[0].dse[7] = 15;
    c->regFiles[1].dse[2] = 9;
    for (int i = 0; i < 8; i++) c->regFiles[2].dse[i] = (uint8_t)(i & 0xf);
    c->counter1 = 0xF00D4242u;
    c->counter2 = 0x2710u;
    c->counter1Enabled = true;
    c->counter2Enabled = true;
    c->counter1Deferred = true;
    c->timerAccumUs = 0.125;
    c->elapsedTimeUs = 1000.0;
    c->intCode = 0x05030000u;
    c->intPending.machineCheck = true;
    c->intPending.programCheck = true;
    c->intPending.clk1 = true;
    c->intPending.iopProg = true;
    c->intPending.age = true;

    register_set32(&io->regHalt, 0x03FFFFFFu);
    register_set32(&io->regXmitEna, 0x80000100u);
    register_set32(&io->regRecvEna, 0x00000008u);
    register_set32(&io->regBusyWait, 0x40000000u);
    register_set32(&io->regProgExcept, 0x00800000u);
    register_set32(&io->regIndicator, 0x12340000u);
    register_set32(&io->regDiscreteOut, 0x0000FFFFu);
    register_set32(&io->regDiscreteInA, 0x0A0000FFu);
    register_set32(&io->regDiscreteInB, 0x21000042u);
    register_set32(&io->regRMStatus, 0x00060000u);
    register_set32(&io->msc.regFailDisc, 0x0000001Fu);
    register_set32(&io->msc.regIntProg, 0x00000ABCu);
    io->msc.failDiscSeen = 0x80000000u;
    register_set32(&io->regCCData, 0xDEADBEEFu);
    uint32_t ir[5] = {0x80000000u, 0x00000004u, 0u, 0x20000000u, 0u};
    for (int i = 0; i < 5; i++)
        register_set32(registerfile_r(&io->regInterrupts, i), ir[i]);
    io->curPE = 5;
    io->ls.slice = 11;
    io->ls.curBCE = 3;
    io->ls.curPage = 4;
    register_set32(registerfile_r(&io->ls.storePage[0], 2), 0x00030001u);
    register_set32(registerfile_r(&io->ls.storePage[1], 15), 0xCAFEBABEu);
    register_set32(registerfile_r(&io->ls.storePage[25], 0), 0x12345678u);
    register_set32(registerfile_r(&io->ls.storePage[25], 7), 0x00FF00FFu);

    io->wdCount = 4095;
    io->wdRunning = true;
    io->wdTimeout = true;
    io->wdAccumUs = 2.5;
    io->wdLastUs = 900.0;
    io->rmVoterInhibit = true;
    io->rmTestInputs = 0xAu;
    io->rmVoterFail = true;
    io->intForceTest = true;
    io->parityEnabled = true;
    io->forceHBusParity = true;
    io->forceMIAParity = true;
    io->lsBadParity[0] = 0xDEADu;
    io->lsBadParity[25] = 0xBEEFu;
    io->busFreeUs[7] = 1234.5;
    io->mscRepeatActive = true;
    io->mscRepeatPC = 0x001A2B3Cu;
    io->mscRepeatUntilUs = 1010.5;
    io->xmitWords[3] = 77;
    io->dmaQueuedRead[3] = 12;
    io->clearWatch[9] = 1;

    BCE *b = &io->bce[0];
    b->delayActive = true;
    b->delayPC = 0x4400;
    b->delayUntilUs = 1500.0;
    b->recvActive = true;
    b->recvPC = 0x4410;
    b->recvAddr = 0x2100;
    b->recvLeft = 6;
    b->recvSinceUs = 950.0;
    b->recvGotAny = true;
    b->mia.latch = 0x2468ACE0u;
    b->mia.latchValid = true;
    b->recvAwaitCmd = true;
    b->recvErrored = true;
    b->recvCount = 819;
    b->wireHoldUntilUs = 1250.25;
    b->mia.rxNextUs = 1033.0;
    b->mia.latchCmdSync = true;
    b->mia.lastCmdSync = true;
    b = &io->bce[1];
    b->delayPC = 0x11;
    b->recvLeft = 1;
    b->recvCount = 1;

    iop_dma_queue_restore(io, 0x1000, 0, 1);
    iop_dma_queue_restore(io, 0x1004, 1, -1);
    iop_dma_queue_restore(io, 0x1008, 0, 24);
    iop_dma_queue_restore(io, 0x100C, 0, 25); /* clamps to none */

    for (uint32_t a = 0x00000; a < 0x00010; a++)
        membus_set_store_protect(&age.gpc.ram, a, true);
    uint32_t marks[] = {0x2000u, 0x2001u, 0x40000u, 0x40007u, 0x40008u, 0x7FFFEu, 0x7FFFFu};
    for (size_t i = 0; i < sizeof marks / sizeof marks[0]; i++)
        membus_set_store_protect(&age.gpc.ram, marks[i], true);
}

int main(int argc, char **argv) {
    if (argc < 2) {
        fprintf(stderr, "usage: probe <dump-fresh|dump-rich|load-apply|diff-snap> [...]\n");
        return 2;
    }
    const char *mode = argv[1];

    ageharness_init(&age);

    if (strcmp(mode, "dump-fresh") == 0) {
        ageharness_dump_state(&age, argv[2]);
    } else if (strcmp(mode, "dump-rich") == 0) {
        poke_rich();
        ageharness_dump_state(&age, argv[2]);
    } else if (strcmp(mode, "load-apply") == 0) {
        /* <state.json> <fcm> <out.json>: replay exactly what `gpc run
         * --state S FCM` does to a fresh machine (opts defaults + that
         * state), then dump. */
        Options opts;
        char *cargv[4];
        cargv[0] = argv[0];
        cargv[1] = "--state";
        cargv[2] = argv[2];
        cargv[3] = argv[3];
        opts_parse(4, cargv, &opts);
        ageharness_configure_from_opts(&age, argv[3], &opts, NULL);
        ageharness_dump_state(&age, argv[4]);
    } else if (strcmp(mode, "diff-snap") == 0) {
        CPU *c = &age.gpc.cpu;
        register_set32(registerfile_r(&c->regFiles[1], 0), 0x00000042u);
        register_set32(registerfile_r(&c->regFiles[1], 3), 0xCAFED00Du);
        register_set32(registerfile_r(&c->regFiles[2], 3), 0x3F800000u);
        register_set32(&c->psw.psw2, 0x00080000u); /* reg set 1 only */
        RegSnapshot a, b;
        ageharness_snapshot_regs(&age, &a);
        ageharness_set_entry_point(&age, 0x12345);
        register_set32(registerfile_r(&c->regFiles[1], 1), 0x00000001u);
        register_set32(&c->psw.psw1, 0x9AAAB111u);
        register_set32(registerfile_r(&c->regFiles[2], 3), 0x40000000u);
        ageharness_snapshot_regs(&age, &b);
        RegChange ch[REG_SNAPSHOT_MAX_CHANGES];
        int n = ageharness_diff_regs(&a, &b, ch);
        printf("%d\n", n);
        for (int i = 0; i < n; i++)
            printf("%s %08x %08x\n", ch[i].name, ch[i].oldVal, ch[i].newVal);
    } else {
        fprintf(stderr, "unknown scenario %s\n", mode);
        return 2;
    }
    ageharness_free(&age);
    return 0;
}
