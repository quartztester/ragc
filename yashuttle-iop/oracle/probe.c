/* oracle/probe.c — ours (NOT stock). argv-driven headless driver that runs
 * the STOCK IOP tier (iop.c, iop_bce_instr.c, iop_msc_instr.c, iohost.c —
 * compiled verbatim) and prints a canonical instruction/slice trace on
 * stdout+stderr (line-buffered, interleaved capture). The Rust crate runs
 * its own port with the same scenario tables and dump format; the goldens
 * diff the two byte-for-byte.
 *
 * usage: probe <scenario> [arg]
 *   msc1 bce1 mscbce cpulink dmaprot iohost <file>
 *
 * Clock: every slice advances cpu.elapsedTimeUs by 16.5 us (one MTO tick)
 * and calls iop_exec() — the stock channel-control/DMA/processors/RM step.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "cpu.h"
#include "iop.h"
#include "mcm.h"
#include "regmem.h"
#include "iohost.h"

#define TICK_US 16.5

static CPU cpu;
static IOP iop;

static void setup(void) {
    memset(&cpu, 0, sizeof cpu);
    cpu.mainStorage = mcm_create(0x40000);   /* the real 512K-halfword space */
    cpu.gpcId = 1;
    psw_init(&cpu.psw);
    iop_init(&iop, &cpu);
}
static void teardown(void) {
    iop_free(&iop);
    mcm_free(&cpu.mainStorage);
}

static void ld(uint32_t addr, uint32_t hw) { mcm_set16(&cpu.mainStorage, addr, hw, false); }
static void ldw(uint32_t addr, uint32_t fw) { ld(addr, fw >> 16); ld(addr + 1, fw & 0xffff); }

/* CPU-side local-store command: output=1, subsystem 8, dataSelect names
 * (region,bank,word); the flight software also names the BCE in cmd bits
 * 4-8 (the two fields sum), left 0 here. */
static void ls_write(int region, int bank, int word, uint32_t data) {
    uint32_t dsel = ((uint32_t)region << 5) | ((uint32_t)bank << 3) | (uint32_t)word;
    iop_recv_from_cpu(&iop, 0x80000000u | (8u << 26) | (dsel << 15), data);
}
static void ls_read(int region, int bank, int word) {
    uint32_t dsel = ((uint32_t)region << 5) | ((uint32_t)bank << 3) | (uint32_t)word;
    iop_recv_from_cpu(&iop, (8u << 26) | (dsel << 15), 0);
}
static void cmd(uint32_t c, uint32_t d) { iop_recv_from_cpu(&iop, c, d); }

static void slice(void) {
    cpu.elapsedTimeUs += TICK_US;
    iop_exec(&iop);
}

static uint32_t rg(int region, int bank, int word) {
    Register *r = iopls_at(&iop.ls, region, bank, word);
    return r ? register_get32(r) : 0;
}
static uint32_t acc_of(int page) {
    return (register_get16(iopls_at(&iop.ls, page, 1, 3)) << 16) |
           register_get16(iopls_at(&iop.ls, page, 2, 3));
}
static uint32_t bst_of(int page) { return rg(page, 2, 6) << 16 | (rg(page, 2, 7) & 0xffff); }

static void dump_state(int n) {
    int page = iop.ls.curPage;
    printf("S%04d t=%.1f pg=%-2d pc=%05x I=%04x %04x acc=%08x x=%05x bst=%08x "
           "halt=%08x busy=%08x ind=%08x pex=%08x dma=%d\n",
           n, cpu.elapsedTimeUs, page,
           rg(page, 0, 2) & 0x3ffff,
           rg(page, 1, 2) & 0xffff, rg(page, 2, 2) & 0xffff,
           acc_of(page), rg(page, 0, 3) & 0x3ffff, bst_of(page),
           register_get32(&iop.regHalt), register_get32(&iop.regBusyWait),
           register_get32(&iop.regIndicator), register_get32(&iop.regProgExcept),
           iop.dmaQueue.count);
}

static void cmd_dump(int n, uint32_t c, uint32_t d) {
    cmd(c, d);
    printf("C%02d cmd=%08x data=%08x cc=%08x halt=%08x busy=%08x ind=%08x pex=%08x "
           "iA=%08x iB=%08x rm=%08x\n",
           n, c, d, iop_get_cc_data(&iop),
           register_get32(&iop.regHalt), register_get32(&iop.regBusyWait),
           register_get32(&iop.regIndicator), register_get32(&iop.regProgExcept),
           register_get32(registerfile_r(&iop.regInterrupts, 0)),
           register_get32(registerfile_r(&iop.regInterrupts, 1)),
           iop_rm_status(&iop));
}

static void dump_final(int n, const char *scn) {
    printf("E n=%d scn=%s t=%.1f\n", n, scn, cpu.elapsedTimeUs);
    printf("INT p=%d%d%d%d%d code=%04x ext1=%04x psw1=%08x psw2=%08x cc=%08x\n",
           (int)iop.cpu->intPending.iopGrp1, (int)iop.cpu->intPending.iopGrp2,
           (int)iop.cpu->intPending.iopProg, (int)iop.cpu->intPending.ext3,
           (int)iop.cpu->intPending.ext4, (unsigned)iop.cpu->intCode,
           (unsigned)iop.cpu->ext1Code,
           register_get32(&iop.cpu->psw.psw1), register_get32(&iop.cpu->psw.psw2),
           iop_get_cc_data(&iop));
    printf("MIA xmit=%08x recv=%08x par=%d fH=%d fQ=%d fD=%d fM=%d\n",
           register_get32(&iop.regXmitEna), register_get32(&iop.regRecvEna),
           (int)iop.parityEnabled, (int)iop.forceHBusParity, (int)iop.forceQueueParity,
           (int)iop.forceDMAParity, (int)iop.forceMIAParity);
    static const uint32_t wins[][2] = {
        {0x0100, 0x0130}, {0x02C0, 0x02D0}, {0x0340, 0x0370},
        {0x0400, 0x0410}, {0x04B0, 0x04D2},
    };
    for (size_t i = 0; i < sizeof wins / sizeof wins[0]; i++)
        for (uint32_t a = wins[i][0]; a < wins[i][1]; a++)
            printf("H %05x %04x\n", a, mcm_get16(&cpu.mainStorage, a));
    for (int pg = 0; pg <= 25; pg++) {
        printf("P%02d", pg);
        for (int k = 0; k < 17; k++) {
            Register *r = iopls_at(&iop.ls, pg, k / 4, k % 4);
            printf(" %08x", r ? register_get32(r) : 0);
        }
        printf("\n");
    }
    for (int p = 1; p <= 24; p++) {
        BCE *b = &iop.bce[p - 1];
        printf("B%02d dly=%d rpc=%05x rcv=%d addr=%05x left=%u cnt=%u since=%.1f "
               "got=%d aw=%d lat=%06x lv=%d wh=%.1f\n",
               p, (int)b->delayActive, b->delayPC, (int)b->recvActive,
               b->recvAddr, (unsigned)b->recvLeft, (unsigned)b->recvCount,
               b->recvSinceUs, (int)b->recvGotAny, b->armingWords,
               b->mia.latch, (int)b->mia.latchValid, b->wireHoldUntilUs);
    }
}

/* ------------------------------------------------------------------ */
/* scenarios                                                          */
/* ------------------------------------------------------------------ */

static void sc_msc1(void) {
    setup();
    /* data */
    ldw(0x0100, 0x0000CAFE);
    ldw(0x0102, 0xFFFFFFFB);          /* -5, @LH sign-extend target */
    ldw(0x0104, 0x0000F0F0);
    ldw(0x0106, 0x00000000);
    ldw(0x0108, 0x00000F0F);
    ldw(0x010A, 0x00005A5A);          /* @STP READ  */
    ldw(0x010C, 0x00000000);          /* @STP WRITE */
    ldw(0x0290, 0x00000084);          /* @BU@ entry -> 0x0084 */
    ldw(0x00F0, 0x00000007);          /* @C operand */
    ldw(0x00F4, 0x0000FF00);          /* @TM operand */
    ldw(0x0212, 0xFFFFFFFF);          /* acc=-1 */
    for (uint32_t a = 0x00C0; a < 0x00D0; a++) ld(a, 0);

    /* SEC/ECR through the CPU local-store path; enable + load MSC. */
    ls_write(0, 2, 6, 0x00C0);                    /* ECR = 0x00C0 */
    cmd(0x87200000, 0x80000000);                  /* enable MSC */
    ls_write(0, 0, 2, 0x0010);                    /* MSC PC */
    cmd(0x92040000, 0);                           /* LOAD MSC BUSY */

    ld(0x0010, 0xF100); ld(0x0011, 0x0120);       /* @CALL t=2 a=0x0120 */
    ld(0x0012, 0xEF05);                           /* @LI 5 */
    ld(0x0013, 0xEB02);                           /* @LXI 2 */
    ld(0x0014, 0x0800);                           /* filler */
    ld(0x0015, 0x0801);                           /* filler */
    ld(0x0016, 0x0802); ld(0x0017, 0x0803);       /* filler */
    ld(0x0018, 0x0804); ld(0x0019, 0x0805);
    ld(0x001A, 0x0806); ld(0x001B, 0x0807);
    ld(0x001C, 0x0808); ld(0x001D, 0x0809);
    ld(0x001E, 0x080A); ld(0x001F, 0x080B);
    ld(0x0020, 0x080C); ld(0x0021, 0x080D);
    ld(0x0022, 0x080E); ld(0x0023, 0x080F);
    ld(0x0024, 0x0810); ld(0x0025, 0x0811);
    ld(0x0026, 0x0812); ld(0x0027, 0x0813);
    ld(0x0028, 0x0814); ld(0x0029, 0x0815);
    ld(0x002A, 0x0816); ld(0x002B, 0x0817);
    ld(0x002C, 0x0818); ld(0x002D, 0x0819);
    ld(0x002E, 0x081A); ld(0x002F, 0x081B);
    /* sub entry (CALL jumps to a+2): */
    ld(0x0122, 0xEF2A);                           /* @LI 0x2A */
    ld(0x0123, 0xE600);                           /* @SEC: save at 0xC2.., land 0xC8 */
    ld(0x0124, 0xF000); ld(0x0125, 0x0040);       /* @BU resume (reached by @REC) */
    ld(0x0126, 0xEF77);                           /* @LI 0x77 */
    ld(0x0127, 0xA798);                           /* @REC ea=0x00C0 (after @BU+2 lands 0x128) */
    /* SEC lands on 0x00C8 — the stored ST fullword overwrote the code there:
       crawl 0xC8(0001) 0xC9(0000) 0xCA(ret-lo...) 0xCB 0xCC 0xCD then: */
    ld(0x00CE, 0xF000); ld(0x00CF, 0x0126);       /* @BU -> 0x0126 */
    /* main continuation from 0x0040: */
    ld(0x0040, 0xEF05);                           /* @LI 5 */
    ld(0x0041, 0xEB02);                           /* @LXI 2 */
    ld(0x0042, 0xF400); ld(0x0043, 0x0100);       /* @LF 0x0100 */
    ld(0x0044, 0xED03);                           /* @TI 3 */
    ld(0x0045, 0x80FB);                           /* @ST d=0xFB: ea=(0x0046+0xFB)=0x0141 */
    ld(0x0046, 0xF402); ld(0x0047, 0x0102);       /* @LH 0x0102 (-5) */
    ld(0x0048, 0xF502); ld(0x0049, 0x0112);       /* @STH 0x0112 */
    ld(0x004A, 0x48B3);                           /* @L i=1: ea=(0x4B+0xB3)+X=0x100 */
    ld(0x004B, 0x50B7);                           /* @A ea=0x104 */
    ld(0x004C, 0x60B5);                           /* @N ea=0x104 (0x4D+0xB5) */
    ld(0x004D, 0x70B8);                           /* @X ea=0x108 (0x4E+0xB8) */
    ld(0x004E, 0x2403);                           /* @BC z +3: acc!=0 -> fall */
    ld(0x004F, 0xEF00);                           /* @LI 0 */
    ld(0x0050, 0x2403);                           /* @BC z +3: taken -> 0x0054 */
    ld(0x0051, 0xEF09); ld(0x0052, 0xEF0A); ld(0x0053, 0xEF0B);
    ld(0x0054, 0xEF07);                           /* @LI 7 */
    ld(0x0055, 0xF600); ld(0x0056, 0x0007);       /* @CI 7: equal -> +4 -> 0x005B */
    ld(0x0057, 0xEF11); ld(0x0058, 0xEF12);
    ld(0x0059, 0xEF13); ld(0x005A, 0xEF14);
    ld(0x005B, 0xEF05);                           /* @LI 5 */
    ld(0x005C, 0xE901);                           /* @TAX 1 */
    ld(0x005D, 0xEB80);                           /* @LXI -128 */
    ld(0x005E, 0xE500);                           /* @XAX */
    ld(0x005F, 0xEA02);                           /* @TXI 2: result -126 <= 0 -> +2 */
    ld(0x0060, 0xEF64);                           /* skipped by TXI */
    ld(0x0061, 0xEE05);                           /* @SAI 5 */
    ld(0x0062, 0xEC02);                           /* @TXA 2 */
    ld(0x0063, 0xE805);                           /* @NIX 5 */
    ld(0x0064, 0x90AD);                           /* @TSZ ea=0x0111 (0x65+0xAD) */
    ld(0x0065, 0x1000);                           /* @STP opx=0 */
    ld(0x0066, 0xE000); ld(0x0067, 0xE001);       /* @LAR STAT1, IND */
    ld(0x0068, 0xE002); ld(0x0069, 0xE003);       /* @LAR FAILDISC, STAT4 */
    ld(0x006A, 0xE100);                           /* @SFD */
    ld(0x006B, 0xE200);                           /* @RFD */
    ld(0x006C, 0xE300);                           /* @LMS */
    ld(0x006D, 0xE400);                           /* @SIO (acc=MST) */
    ld(0x006E, 0x3012);                           /* @INT 012 */
    ld(0x006F, 0x38F0);                           /* @INT I=1 l=0F0|X */
    ld(0x0070, 0xF400); ld(0x0071, 0x0212);       /* @LF -1 */
    ld(0x0072, 0xD002);                           /* @RAW d=2: m=PROC_ALL, busy!=all -> timeout +1 */
    ld(0x0073, 0xEF77);                           /* skipped */
    ld(0x0074, 0xC800);                           /* @RNW d=0 */
    ld(0x0075, 0xD400);                           /* @RAI d=0 */
    ld(0x0076, 0xEF99);
    ld(0x0077, 0xF604); ld(0x0078, 0x00F0);       /* @C M[0x00F0]=7 */
    ld(0x0079, 0xEF9A); ld(0x007A, 0xEF9B);
    ld(0x007B, 0xEF9C);
    ld(0x007C, 0xF704); ld(0x007D, 0x00F4);       /* @TM M[0x00F4]=FF00: match -> +3 */
    ld(0x007E, 0xEF9D); ld(0x007F, 0xEF9E);
    ld(0x0080, 0xEF9F);
    ld(0x0081, 0xF004); ld(0x0082, 0x0290);       /* @BU@ 0x0290 -> 0x0084 */
    ld(0x0083, 0xEFA0);
    ld(0x0084, 0xEFAB);                           /* @BU@ landing */
    ld(0x0085, 0x0800);                           /* @WAT */
    for (int i = 0; i < 220; i++) { slice(); dump_state(i); }
    dump_final(220, "msc1");
    teardown();
}

static void sc_bce1(void) {
    setup();
    iop_set_recv_timeout_floor_us(&iop, 0.0);      /* in-process: the MTO governs */
    ldw(0x0100, 0x10000000);                       /* SIO mask: BCE3 (IBM bit 3) */
    ldw(0x0120, 0x00000000);
    ldw(0x0290, 0x00000000);
    ld(0x02CE, 0x0000); ld(0x02CF, 0x03A0);        /* #BU@ entry (odd addr fullword) */
    ld(0x02C6, 0x0000); ld(0x02C7, 0x0500);        /* #LBR@ entry */
    ldw(0x0354, 0x00000360);                       /* WIX table+index target */
    for (int a = 0x0400; a < 0x0410; a++) ld(a, 0xA000 | (uint32_t)a);

    /* MSC dispatch micro: @LF SIO mask, @SIO, @WAT */
    ld(0x0010, 0xF400); ld(0x0011, 0x0100);
    ld(0x0012, 0xE400);
    ld(0x0013, 0x0800);
    cmd(0x87200000, 0x80000000u | 0x10000000u);    /* enable MSC + BCE3 */
    ls_write(0, 0, 2, 0x0010);
    ls_write(3, 0, 2, 0x0300);                     /* BCE3 PC */
    ls_write(3, 2, 3, 0x0400);                     /* BCE3 BASE (also #LBR) */
    ls_write(3, 1, 3, 10);                         /* BCE3 MTO = 10 ticks */
    cmd(0x85041000, 0x10000000);                   /* XMIT ENA bce3 */
    cmd(0x85081000, 0x10000000);                   /* RECV ENA bce3 */
    iop_proc_set(&iop.regBusyWait, 3, 1);               /* arm BCE3 (no CPU SIO in this fixture) */

    /* BCE3 program 1: transmit side + delay + listen */
    ld(0x0300, 0xF200); ld(0x0301, 0x0400);        /* #LBR 0x0400 */
    ld(0x0302, 0xF640); ld(0x0303, 0x082A);        /* #CMDI u=8 i=082A */
    ld(0x0304, 0x8200);                            /* #TDS c=2 d=0 */
    ld(0x0305, 0xF508); ld(0x0306, 0x0003);        /* #MOUT d=8 c=3 */
    ld(0x0307, 0x000C); ld(0x0308, 0x0123);        /*   companion command word */
    ld(0x0309, 0xC003);                            /* #DLYI 3 */
    ld(0x030A, 0x032A & 0xffff);                   /* (pad; #WIX's table=0x30B+0x20=0x32B -> +1 odd handled) */
    ld(0x030A, 0x0000);
    ld(0x030A, 0x2020);                            /* #WIX d=0x20: table=(pc+1)+d=0x32B -> odd -> +1=0x32C */
    ld(0x030B, 0x6000);                            /* never reached in phase A */
    ld(0x032C, 0x0000); ld(0x032D, 0x0000);
    ld(0x0354, 0x0000); ld(0x0355, 0x0360);        /* WIX fetch (table+0x2A=0x354+? see trace) */
    /* listen-side program (reached by WIX when the probe injects a command): */
    ld(0x0360, 0xF300); ld(0x0361, 0x0001);        /* #RDLI 1 -> starved receive, MTO=10 */
    ld(0x0362, 0xE800);                            /* #SIB (not reached while receive waits) */
    ld(0x0363, 0x0800);                            /* #WAT */

    /* BCE3 program 2 (status/branch end, PC set by probe after phase A/B) */
    ld(0x0380, 0xE800);                            /* #SIB */
    ld(0x0381, 0x5137);                            /* #SST d=0x137 -> ea 0x04B8 */
    ld(0x0382, 0x1000);                            /* #STP */
    ld(0x0383, 0xB005);                            /* #LTOI 5 */
    ld(0x0384, 0xE000);                            /* #RIB */
    ld(0x0385, 0xF800); ld(0x0386, 0x02C8);        /* #BU@ 0x02C8 (+2*3=0x02CE -> 0x03A0) */
    ld(0x03A0, 0xFA00); ld(0x03A1, 0x02C0);        /* #LBR@ 0x02C0 (+6=0x02C6 -> base 0x0500) */
    ld(0x03A2, 0x412D);                            /* #SSC d=0x12D: ea=(0x3A3+0x12D)&~1=0x04D0 */
    ld(0x03A3, 0x0800);                            /* #WAT */
    /* unknown-opcode stopper */
    ld(0x03C0, 0x0000);

    /* phase A: transmit program with the MSC kicking it off */
    printf("PHASE A\n");
    for (int i = 0; i < 350; i++) { slice(); dump_state(i); }

    /* phase B: CPU disables BCE3 xmit, injects a listen command, restarts it */
    cmd_dump(0, 0x85041000, 0x10000000);           /* XMIT DISABLE bce3 */
    ls_write(3, 0, 2, 0x030A);                     /* restart at the #WIX */
    iop_proc_set(&iop.regBusyWait, 3, 1);
    cmd_dump(1, 0x92040000, 0);                    /* keep MSC busy off? LOAD MSC BUSY */
    iop_proc_set(&iop.regBusyWait, 0, 0);          /* park MSC again */
    mia_xmit_cmd(&iop, &iop.bce[2].mia, 0x40082A); /* injected listen command (iua 8) */
    printf("PHASE B\n");
    for (int i = 350; i < 500; i++) { slice(); dump_state(i); }   /* RDLI 1 starves: MTO 10 -> ~10 slices */

    /* phase C: status/end program */
    cmd_dump(2, 0x85041000, 0x10000000);           /* XMIT ENABLE bce3 */
    ls_write(3, 0, 2, 0x0380);
    iop_proc_set(&iop.regBusyWait, 3, 1);
    printf("PHASE C\n");
    for (int i = 500; i < 850; i++) { slice(); dump_state(i); }

    /* phase D: unknown opcode stops the BCE */
    ls_write(3, 0, 2, 0x03C0);
    iop_proc_set(&iop.regBusyWait, 3, 1);
    printf("PHASE D\n");
    for (int i = 850; i < 1000; i++) { slice(); dump_state(i); }
    dump_final(1000, "bce1");
    teardown();
}

static void sc_mscbce(void) {
    setup();
    iop_set_recv_timeout_floor_us(&iop, 0.0);
    ldw(0x0100, 0x00000000);
    ldw(0x0210, 0x00002000);                       /* SIO mask: BCE18 */
    for (int a = 0x0400; a < 0x0410; a++) ld(a, 0xB000 | (uint32_t)a);

    /* MSC program: aim BCE18, SIO, @RAI on its indicator, @RBI, @INT, @WAT */
    ld(0x0200, 0xF300); ld(0x0201, (uint32_t)((18u << 19) | 0x0320) & 0xffff);
    /* note @LBP hi word F300|(18<<3): 18<<19 straddles halfwords — encode: */
    { uint32_t v = 0xF3000000u | (18u << 19) | 0x0320u;
      ld(0x0200, v >> 16); ld(0x0201, v & 0xffff); }
    { uint32_t v = 0xF2000000u | (18u << 19) | 0x0400u;   /* @LBB bce18 base=0x0400 */
      ld(0x0202, v >> 16); ld(0x0203, v & 0xffff); }
    ld(0x0204, 0xF400); ld(0x0205, 0x0210);        /* @LF SIO mask */
    ld(0x0206, 0xE400);                            /* @SIO */
    ld(0x0207, 0xD464);                            /* @RAI d=100 (3300us) vs MTO=3 */
    ld(0x0208, 0xEF01);                            /* skip-on-met filler */
    ld(0x0209, 0xE790);                            /* @RBI b=18 + acc low5 */
    ld(0x020A, 0x3012);                            /* @INT */
    ld(0x020B, 0x0800);                            /* @WAT */

    /* BCE18 program: #LBR, #RDLI 3 (starved), #WAT */
    ld(0x0320, 0xF200); ld(0x0321, 0x0400);
    ld(0x0322, 0xF300); ld(0x0323, 0x0003);
    ld(0x0324, 0xE800); ld(0x0325, 0x0800);

    cmd(0x87200000, 0x80000000u | 0x00002000u);    /* enable MSC + BCE18 */
    ls_write(0, 0, 2, 0x0200);
    ls_write(18, 1, 3, 3);                         /* BCE18 MTO = 3 ticks */
    cmd(0x85041000, 0x00002000);                   /* xmit enable bce18 (command mode) */
    cmd(0x92040000, 0);                            /* LOAD MSC BUSY */

    printf("PHASE A\n");
    for (int i = 0; i < 220; i++) { slice(); dump_state(i); }

    /* phase B: SIO conflict — BCE18 busy again while MSC aims a second SIO */
    ld(0x0030, 0xF400); ld(0x0031, 0x0210);
    ld(0x0032, 0xE400);                            /* @SIO while BCE18 busy -> conflict */
    ld(0x0033, 0xE300);                            /* @LMS */
    ld(0x0034, 0x0800);                            /* @WAT */
    ls_write(18, 0, 2, 0x0320);
    iop_proc_set(&iop.regBusyWait, 18, 1);
    cmd_dump(0, 0x86200000, 0x00002000u);          /* CONFIGURE HALT BCE18 clear? */
    iop_proc_set(&iop.regHalt, 18, 1);             /* keep it enabled: conflict test needs halt set? POO: conflict=acc&busy */
    cmd_dump(1, 0x92040000, 0);                    /* LOAD MSC BUSY */
    iop_proc_set(&iop.regProgExcept, 0, 1);        /* MSC GO before conflict run */
    printf("PHASE B\n");
    for (int i = 220; i < 400; i++) { slice(); dump_state(i); }
    dump_final(400, "mscbce");
    teardown();
}

/* Poison-matrix data injection: latch a non-command-sync MIA word so
 * bce_take_words stores it (not command echo-skip, not await-cmd). */
static void mia_data_word(int bce_idx, uint32_t w) {
    mia_xmit_cmd(&iop, &iop.bce[bce_idx].mia, w);
    iop.bce[bce_idx].mia.latchCmdSync = false;
}

static void sc_mscbce2(void) {
    setup();
    iop_set_recv_timeout_floor_us(&iop, 0.0);

    ld(0x0102, 0xFFFB);                            /* phase D: negative halfword */
    ld(0x0320, 0xF300); ld(0x0321, 0x0001);        /* A: #RDLI 1 starve -> MTO ITO  */
    ld(0x0330, 0xF300); ld(0x0331, 0x0001);        /* B: #RDLI 1 completes          */
    ld(0x0332, 0xE800); ld(0x0333, 0x0800);        /*    #SIB, #WAT                 */
    { uint32_t v = 0xF6500123u;                    /* C: #CMDI u=10 i=0x123         */
      ld(0x0340, v >> 16); ld(0x0341, v & 0xffff); }
    ld(0x0342, 0xE800); ld(0x0343, 0x0800);
    { uint32_t v = 0xF4080102u; ld(0x0010, v >> 16); ld(0x0011, v & 0xffff); } /* D @LH (bits26-18=100000010) */
    { uint32_t v = 0xF5000120u; ld(0x0012, v >> 16); ld(0x0013, v & 0xffff); } /* D @STF */
    ld(0x0014, 0x0800);                            /* D: @WAT */

    cmd(0x87200000, 0x80000000u | 0x00002000u);    /* enable MSC + BCE18 */
    ls_write(18, 2, 3, 0x0400);                    /* BASE (recv lands in H window) */
    ls_write(18, 1, 3, 21);                        /* MTO=21: 346.5us stock vs 693us
                                                    * mutant — straddles the 33-slice
                                                    * (544.5us) revisit period, so the
                                                    * ITO lands on a different visit */
    ls_write(18, 0, 2, 0x0320);                    /* bce1-style dispatch */
    iop_proc_set(&iop.regBusyWait, 18, 1);

    printf("PHASE A\n");                           /* P05: MTO-timed ITO */
    for (int i = 0; i < 60; i++) { slice(); dump_state(i); }

    printf("PHASE B\n");                           /* P04: #RDLI completes -> incr 2 */
    ls_write(18, 1, 3, 1000);                      /* MTO = 1000: no timeout */
    ls_write(18, 0, 2, 0x0330);
    iop_proc_set(&iop.regBusyWait, 18, 1);
    for (int i = 60; i < 135; i++) {
        slice();
        if (i == 70) mia_data_word(17, 0x1234);
        if (i == 95) mia_data_word(17, 0x5678);
        dump_state(i);
    }

    printf("PHASE C\n");                           /* P08: #CMDI, xmit DISABLED */
    cmd_dump(0, 0x84040000, 0x00002000u);          /* XMIT DISABLE bce18 */
    ls_write(18, 0, 2, 0x0340);
    iop_proc_set(&iop.regBusyWait, 18, 1);
    for (int i = 135; i < 175; i++) { slice(); dump_state(i); }

    printf("PHASE D\n");                           /* P13: @LH negative -> sign-ext */
    ls_write(0, 0, 2, 0x0010);
    cmd_dump(1, 0x92040000, 0);                    /* LOAD MSC BUSY */
    for (int i = 175; i < 215; i++) { slice(); dump_state(i); }
    dump_final(215, "mscbce2");
    teardown();
}

static void sc_cpulink(void) {
    setup();
    int n = 0;
    cmd_dump(n++, 0x87200000, 0x80000000u | 0x10000000u | 0x00002000u); /* enable MSC,BCE3,BCE18 */
    cmd_dump(n++, 0x92040000, 0);                                       /* LOAD MSC BUSY */
    for (int i = 0; i < 3; i++) { slice(); dump_state(i); }             /* MSC pc=0: unknown +1 */
    ls_write(3, 0, 2, 0x0300);
    ls_write(18, 0, 2, 0x0320);
    ls_write(0, 2, 6, 0x0116);                                          /* ECR */
    ls_read(3, 0, 2);
    printf("LS3PC cc=%08x\n", iop_get_cc_data(&iop));
    cmd_dump(n++, 0x85041000, 0x10000000u);                              /* XMIT ENA bce3 */
    cmd_dump(n++, 0x04000000, 0);                                        /* READ MIA XMIT STATUS */
    cmd_dump(n++, 0x84080000, 0x10000000u);                              /* RECV DIS bce3 */
    cmd_dump(n++, 0x04040000, 0);                                        /* READ MIA RECV STATUS */
    cmd_dump(n++, 0x85100000, 0x0F000000u);                              /* DISCRETE OUT SET */
    cmd_dump(n++, 0x84100000, 0x10000000u);                              /* DISCRETE OUT RESET */
    cmd_dump(n++, 0x04080000, 0);                                        /* READ DISCRETE OUT */
    cmd_dump(n++, 0x08180000, 0);                                        /* READ DISCRETE A */
    iop_proc_set(&iop.regBusyWait, 18, 1);
    cmd_dump(n++, 0x08180000, 0);                                        /* READ DISC A: MM2? MM1 still idle-ready, MM2 not stored */
    iop_proc_set(&iop.regBusyWait, 3, 1);                                /* BCE3 busy -> bit6(MM1) drops */
    cmd_dump(n++, 0x08180000, 0);
    iop_proc_set(&iop.regBusyWait, 3, 0);
    cmd_dump(n++, 0x081c0000, 0);                                        /* READ DISCRETE B */
    cmd_dump(n++, 0x10000000, 0);                                        /* READ STATUS1 */
    cmd_dump(n++, 0x10040000, 0);                                        /* READ STATUS4 */
    cmd_dump(n++, 0x86200000, 0x10000000u);                              /* CONFIGURE HALT bce3 */
    cmd_dump(n++, 0x88040000, 0x00000FFFu);                              /* LOAD GO/NO-GO */
    cpu.elapsedTimeUs += 1000.0;
    cmd_dump(n++, 0x08140000, 0);                                        /* READ RM STATUS */
    for (int i = 0; i < 3; i++) { cpu.elapsedTimeUs += 1500.0; iop_exec_rm(&iop); }
    cmd_dump(n++, 0x08140000, 0);
    cmd_dump(n++, 0x88100000, 0x00000012u);                              /* LOAD TEST REG (2 votes -> fail) */
    cmd_dump(n++, 0x08140000, 0);
    cmd_dump(n++, 0x88080000, 0x00000003u);                              /* CONFIG TERM LATCHES */
    cmd_dump(n++, 0x08140000, 0);
    cmd_dump(n++, 0x88180000, 0);                                        /* TEST INTERRUPTS */
    cmd_dump(n++, 0x08000000, 0);                                        /* READ INT A (forced: non-destructive) */
    cmd_dump(n++, 0x08000000, 0);
    cmd_dump(n++, 0x88140000, 0);                                        /* ENABLE INTERRUPTS */
    cmd_dump(n++, 0x08000000, 0);                                        /* READ INT A (destructive now) */
    cmd_dump(n++, 0x08040000, 0);                                        /* READ INT B */
    cmd_dump(n++, 0x08080000, 0);                                        /* READ INT C */
    cmd_dump(n++, 0x080c0000, 0);                                        /* READ INT D */
    cmd_dump(n++, 0x08100000, 0);                                        /* READ INT E */
    cmd_dump(n++, 0x84400000, 0);                                        /* MASTER RESET */
    cmd_dump(n++, 0xC0030000, 0);                                        /* DMA BURST INHIBIT */
    cmd_dump(n++, 0xC1040000, 0);                                        /* DMA BURST ENABLE */
    cmd_dump(n++, 0xC1010000, 0);                                        /* ENABLE FLOW PARITY */
    cmd_dump(n++, 0xC1020000, 0);                                        /* FORCE H-BUS PARITY */
    cmd_dump(n++, 0x80000000u | (8u << 26) | ((uint32_t)((5 << 5) | (1 << 3) | 1) << 15), 0x1234u); /* LS W r5b1w1: poisoned */
    cmd_dump(n++, 0xC1010000, 0);
    cmd_dump(n++, 0xC1080000, 0);                                        /* FORCE QUEUE PARITY */
    cmd_dump(n++, 0x00000000u | (8u << 26) | ((uint32_t)((3 << 5) | (0 << 3) | 2) << 15), 0); /* LS R r3b0w2: queue error */
    cmd_dump(n++, 0xC1010000, 0);
    cmd_dump(n++, 0xC1400000, 0);                                        /* FORCE DMA PARITY */
    cmd(0x87200000, 0x80000000u);                                        /* re-enable MSC */
    ls_write(0, 0, 2, 0x0010);
    cmd(0x92040000, 0);                                                  /* LOAD MSC BUSY */
    ld(0x0010, 0x3012); ld(0x0011, 0x0800);                              /* @INT, @WAT */
    for (int i = 0; i < 5; i++) { slice(); dump_state(i); }              /* fetch hits DMA parity checker */
    cmd_dump(n++, 0x08040000, 0);                                        /* READ INT B (DMA code?) */
    iop_system_reset(&iop);
    printf("RST halt=%08x busy=%08x ind=%08x pex=%08x\n",
           register_get32(&iop.regHalt), register_get32(&iop.regBusyWait),
           register_get32(&iop.regIndicator), register_get32(&iop.regProgExcept));
    ls_read(25, 0, 0);
    printf("LS25 cc=%08x\n", iop_get_cc_data(&iop));
    dump_final(n, "cpulink");
    teardown();
}

static void sc_dmaprot(void) {
    setup();
    mcm_set_store_protect(&cpu.mainStorage, 0x0116, true);
    mcm_set_store_protect(&cpu.mainStorage, 0x0117, true);
    ldw(0x0116, 0x11111111);
    ldw(0x011A, 0x22222222);
    ld(0x0010, 0xEF55);                        /* @LI 0x55 */
    ld(0x0011, 0xF500); ld(0x0012, 0x0116);    /* @STF 0x0116 -> protect violation */
    ld(0x0013, 0xF500); ld(0x0014, 0x011A);    /* @STF 0x011A -> ok */
    ld(0x0015, 0x0800);                        /* @WAT */
    cmd(0x87200000, 0x80000000);
    ls_write(0, 0, 2, 0x0010);
    cmd(0x92040000, 0);
    for (int i = 0; i < 20; i++) { slice(); dump_state(i); }
    dump_final(20, "dmaprot");
    teardown();
}

static void sc_iohost(const char *path) {
    HalUCP h; memset(&h, 0, sizeof h);
    IOHost io; memset(&io, 0, sizeof io);
    io.halUCP = &h;
    io.ebcdic = false;
    io.verbose = true;
    io.inFiles[0] = path;
    iohost_init(&io, NULL);
    const char *line;
    int ln = 0;
    while ((line = iohost_read_input_line(&io, 0)) != NULL)
        printf("LINE %d [%s]\n", ln++, line);
    (void)iohost_read_input_line(&io, 0);      /* exhausted message (stderr) */
    printf("IOH lines=%d ascii=%d has=%d\n", ln, (int)h.iobufAscii,
           (int)iohost_has_file_input(&io, 0));
    iohost_handle_output(&io, "OUT-OK\n", 3);
    iohost_free(&io);
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IOLBF, 0);
    const char *scn = (argc > 1) ? argv[1] : "msc1";
    printf("PROBE %s\n", scn);
    if      (!strcmp(scn, "msc1"))    sc_msc1();
    else if (!strcmp(scn, "bce1"))    sc_bce1();
    else if (!strcmp(scn, "mscbce"))  sc_mscbce();
    else if (!strcmp(scn, "mscbce2")) sc_mscbce2();
    else if (!strcmp(scn, "cpulink")) sc_cpulink();
    else if (!strcmp(scn, "dmaprot")) sc_dmaprot();
    else if (!strcmp(scn, "iohost"))  sc_iohost(argc > 2 ? argv[2] : "/dev/null");
    else { fprintf(stderr, "unknown scenario %s\n", scn); return 2; }
    return 0;
}
