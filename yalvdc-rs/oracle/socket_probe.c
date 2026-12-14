/* socket_probe.c — oracle for the yaLVDC virtual-wire co-sim codec tier
 * (increment 5, yaags-rs SocketAPI_AGS pattern).
 *
 * Links the PINNED stock yaLVDC/virtualWire.c verbatim (recv/send/accept
 * renamed to in-memory shims via -D flags) plus runOneInstruction.c +
 * processInterruptsAndIO.c + readAssemblies.c for the real fetch/store +
 * globals.  No sockets, no clock: listener "wires" are byte queues we
 * script from stdin; accept is a scripted constant; sleepMilliseconds is
 * a no-op that PRINTS a marker (wall-clock coupling carries no bytes).
 * The captured send() stream, virtualWire.c's own printfs, and the
 * state/scalar dump after each pass form the golden stream.
 *
 * Script grammar (octal values unless marked hex; '#' = comment):
 *   O <chan> <val>        state.pio[chan] = val (no change flag)
 *   Q <chan> <val>        state.cio[chan] = val (no change flag)
 *   X <chan> <val>        pioChange=pioChangeFull=chan, pio[chan]=val
 *   Y <full> <chan> <val> pioChange=chan, pioChangeFull=full, pio=val
 *   I <chan> <val>        cioChange=chan, cio[chan]=val
 *   R <chan> <val>        prsChange=chan, prs[chan]=val
 *   W <lis> <hexbytes..>  append raw bytes to listener rx queue
 *   E <lis>               enable listener slot (probe-local setup)
 *   A                     connectCheck() (accept shim returns N-value)
 *   N <val>               accept shim return value
 *   Z <lis> <m>           fail next op: 1=recv -1/ENOTCONN, 2=send -1/EPIPE
 *   V <name> <val>        poke whitelisted scalar
 *   M <m> <sec> <syl> <loc> <val>   poke state.core cell
 *   S                     pendingVirtualWireActivity() + STATE dump
 *
 * Usage: socket_probe   (script on stdin; run from a dir with no .tsv —
 * no assemblies are loaded)
 */
#include "yaLVDC.h"
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* --- globals stock defines in TUs we deliberately do NOT link --------- */
int ptc = 0;
int runStepN = 0;
unsigned long cycleCount = 0;
FILE *pioLogFile = NULL;
int pioLogFlags = 0;
/* instructionFromDataMemory & friends are DEFINED in the linked
   runOneInstruction.c / processInterruptsAndIO.c — do not duplicate. */
int panelPause = 0;
int panelPatternDataAddress = -1;
int panelPatternDM, panelPatternDS, panelPatternDLOC;
int panelPatternInstructionAddress = -1;
int panelPatternDataValue = -1;
#define DEFAULT_PANEL_SETTINGS 064
int panelDisplayModePlus = DEFAULT_PANEL_SETTINGS;
int panelDisplaySelect = (DEFAULT_PANEL_SETTINGS >> 4) & 3;
int panelAddressCompare = (DEFAULT_PANEL_SETTINGS >> 3) & 1;
int panelModeControl = DEFAULT_PANEL_SETTINGS & 7;

/* virtualWire.c globals with no header extern (Listener_t is a private
   typedef there; identical layout declared locally). */
struct LProbe
{
  int Listener;
  int disabled;
};
extern struct LProbe Listeners[MAX_LISTENERS];
extern int inPacketSizes[MAX_LISTENERS];
extern int NumListeners;

/* --- deterministic socket shims (via -Daccept=probe_accept etc) ------- */
#define MAXQ 8192
#define MAXH 64 /* handles are scripted; rows are 8 KB, keep real headroom */
static unsigned char Queues[MAXH][MAXQ];
static int QHead[MAXH], QTail[MAXH];
static int AcceptValue = -1;
static int FailRecv[MAXH], FailSend[MAXH];

ssize_t
probe_recv(int sock, void *buf, size_t len, int flags)
{
    int n;
    (void)flags;
    if (sock < 0 || sock >= MAXH)
        return -1;
    if (FailRecv[sock])
    {
        FailRecv[sock] = 0;
        errno = ENOTCONN;
        return -1;
    }
    if (QHead[sock] == QTail[sock])
    {
        errno = EAGAIN; /* nonblocking peer with nothing to say */
        return -1;
    }
    n = QTail[sock] - QHead[sock];
    if (n > (int)len)
        n = (int)len;
    memcpy(buf, &Queues[sock][QHead[sock]], n);
    QHead[sock] += n;
    return n;
}

ssize_t
probe_send(int sock, const void *buf, size_t len, int flags)
{
    size_t i;
    (void)flags;
    if (sock < 0 || sock >= MAXH)
        return -1;
    if (FailSend[sock])
    {
        FailSend[sock] = 0;
        errno = EPIPE;
        return -1;
    }
    printf("SEND %d %d", sock, (int)len);
    for (i = 0; i < len; i++)
        printf(" %02x", ((const unsigned char *)buf)[i]);
    printf("\n");
    return (ssize_t)len;
}

int
probe_accept(int sock, void *a, void *b)
{
    (void)sock; (void)a; (void)b;
    if (AcceptValue == -2) /* scripted accept hard error */
    {
        errno = ECONNREFUSED;
        return -1;
    }
    if (AcceptValue <= 0)
    {
        errno = EAGAIN;
        return -1;
    }
    return AcceptValue;
}

/* virtualWire.c time coupling: no-op, but MARKED (no bytes ride it). */
void
sleepMilliseconds(unsigned Milliseconds)
{
    printf("SLEEP %u\n", Milliseconds);
}

static unsigned long
foldCore(void)
{
    unsigned long s = 0;
    int m, sec, syl, loc;
    for (m = 0; m < 8; m++)
        for (sec = 0; sec < 16; sec++)
            for (syl = 0; syl < 3; syl++)
                for (loc = 0; loc < 256; loc++)
                    s += (unsigned long)(unsigned int)state.core[m][sec][syl][loc];
    return s & 0777777777u;
}

int
main(void)
{
    char line[512];
    int pass = 0;

    state.prsParityDelayCount = 100; /* stock main() pre-load value */

    while (fgets(line, sizeof(line), stdin))
    {
        if (line[0] == '#' || line[0] == '\n')
            continue;
        switch (line[0])
        {
        case 'O': {
            int c, v; sscanf(line + 1, "%o %o", &c, &v);
            state.pio[c & 0777] = v;
            break; }
        case 'Q': {
            int c, v; sscanf(line + 1, "%o %o", &c, &v);
            state.cio[c & 0777] = v;
            break; }
        case 'X': {
            int c, v; sscanf(line + 1, "%o %o", &c, &v);
            state.pioChange = c; state.pioChangeFull = c;
            state.pio[c & 0777] = v;
            break; }
        case 'Y': {
            int f, c, v; sscanf(line + 1, "%o %o %o", &f, &c, &v);
            state.pioChange = c; state.pioChangeFull = f;
            state.pio[c & 0777] = v;
            break; }
        case 'I': {
            int c, v; sscanf(line + 1, "%o %o", &c, &v);
            state.cioChange = c; state.cio[c & 0777] = v;
            break; }
        case 'R': {
            int c, v; sscanf(line + 1, "%o %o", &c, &v);
            state.prsChange = c; state.prs[c & 0777] = v;
            break; }
        case 'W': {
            int lis; char *sv, *tk;
            if (sscanf(line + 1, "%d", &lis) != 1)
                break;
            /* tokenize independently of sscanf pointer side effects */
            sv = strdup(line + 1);
            strtok(sv, " \t\n"); /* listener index */
            while ((tk = strtok(NULL, " \t\n")) != NULL)
                Queues[lis][QTail[lis]++] =
                    (unsigned char)strtoul(tk, NULL, 16);
            free(sv);
            break; }
        case 'C': {
            int h, k; sscanf(line + 1, "%d", &h);
            QHead[h] = QTail[h] = 0;
            for (k = 0; k < MAX_LISTENERS; k++)
                if (Listeners[k].Listener == h)
                    inPacketSizes[k] = 0;
            break; }
        case 'E': {
            int lis, h; sscanf(line + 1, "%d %d", &lis, &h);
            Listeners[lis].Listener = h;
            Listeners[lis].disabled = 0;
            inPacketSizes[lis] = 0;
            if (lis >= NumListeners)
                NumListeners = lis + 1;
            break; }
        case 'A':
            ServerBaseSocket = 0;
            connectCheck();
            break;
        case 'N':
            sscanf(line + 1, "%d", &AcceptValue);
            break;
        case 'Z': {
            int lis, m; sscanf(line + 1, "%d %d", &lis, &m);
            if (m == 1) FailRecv[lis] = 1;
            if (m == 2) FailSend[lis] = 1;
            break; }
        case 'V': {
            char nm[64]; int v; sscanf(line + 1, "%63s %o", nm, &v);
            if (!strcmp(nm, "ptc")) ptc = v;
            else if (!strcmp(nm, "panelPause")) panelPause = v;
            else if (!strcmp(nm, "hop")) state.hop = v;
            else if (!strcmp(nm, "acc")) state.acc = v;
            else if (!strcmp(nm, "inhibit250")) state.inhibit250 = v;
            else if (!strcmp(nm, "ppda")) panelPatternDataAddress = v;
            else if (!strcmp(nm, "ppia")) panelPatternInstructionAddress = v;
            else if (!strcmp(nm, "pdmp")) panelDisplayModePlus = v;
            else if (!strcmp(nm, "pmc")) panelModeControl = v;
            else if (!strcmp(nm, "tcl")) typewriterCharsInLine = v;
            else if (!strcmp(nm, "tm")) typewriterMargin = v;
            else if (!strcmp(nm, "tt")) typewriterTabStop = v;
            else { printf("BADV %s\n", nm); return 2; }
            break; }
        case 'M': {
            int m, sec, syl, loc, v;
            sscanf(line + 1, "%o %o %o %o %o", &m, &sec, &syl, &loc, &v);
            state.core[m][sec][syl][loc] = v;
            break; }
        case 'S': {
            int i;
            pendingVirtualWireActivity();
            printf(
              "PASS %d: ptc=%d pp=%d hop=%09o acc=%09o ch=%d/%d/%d full=%d "
              "oct=%d mctl=%d acomp=%d dsel=%d dmp=%09o pda=%09o pia=%09o "
              "pdm=%d pds=%02o pdloc=%03o pdv=%09o tm=%d tt=%d tcl=%d "
              "bb=%d%d%d bcp=%d bcr=%d bcw=%d lwp=%d c264=%09o "
              "dp=%09o %09o %09o pdc=%d i250=%d "
              "pio=%09o %09o %09o %09o cio=%09o %09o %09o %09o CK=%09lo\n",
              pass++, ptc, panelPause, (unsigned)state.hop,
              (unsigned)state.acc, state.pioChange, state.cioChange,
              state.prsChange, state.pioChangeFull, printerOctalMode,
              panelModeControl, panelAddressCompare, panelDisplaySelect,
              (unsigned)panelDisplayModePlus,
              (unsigned)panelPatternDataAddress,
              (unsigned)panelPatternInstructionAddress,
              panelPatternDM, panelPatternDS, panelPatternDLOC,
              (unsigned)panelPatternDataValue, typewriterMargin,
              typewriterTabStop, typewriterCharsInLine,
              state.bbPlotter, state.bbPrinter, state.bbTypewriter,
              state.busyCountPlotter, state.busyCountPrinter,
              state.busyCountTypewriter, state.lastWasPrinter,
              (unsigned)state.cio264Buffer,
              (unsigned)state.prsDelayedParity[1],
              (unsigned)state.prsDelayedParity[2],
              (unsigned)state.prsDelayedParity[3],
              state.prsParityDelayCount, state.inhibit250,
              (unsigned)state.pio[043], (unsigned)state.pio[057],
              (unsigned)state.pio[0137], (unsigned)state.pio[006],
              (unsigned)state.cio[0154], (unsigned)state.cio[0264],
              (unsigned)state.cio[0214], (unsigned)state.cio[0220],
              foldCore());
            break; }
        default:
            break;
        }
    }
    printf("DONE passes=%d nl=%d\n", pass, NumListeners);
    return 0;
}
