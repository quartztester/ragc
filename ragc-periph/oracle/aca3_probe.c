/* aca3_probe.c — stock-oracle differential probe for the yaACA3 channel
 * emitter core (sw-139, tracker #47 row 'yaACA3').
 *
 * Links the PINNED stock yaACA3.c VERBATIM (renamed main, SDL/socket/
 * nanosleep renamed to in-memory shims via -D flags).  No joystick, no
 * sockets, no wall clock: SDL_JoystickGetAxis returns per-tick scripted
 * raw readings; send() decodes each 4-byte IO packet with the stock
 * ParseIoPacket (linked from yaAGC/agc_utilities.c) and prints an
 * `O <ch> <val>` line; nanosleep advances the tick script and longjmps
 * out of the stock while(1) main when the script is exhausted.
 *
 * Script grammar (stdin, one line per main-loop tick):
 *   <raw-roll> <raw-pitch> <raw-yaw>     decimal raw axis readings
 * The stock main() prints its version banner with __DATE__/__TIME__ —
 * goldens start after the line matching '^Refer to' (strip rule in
 * build.sh notes), everything else is deterministic.
 *
 * Build: see build.sh (STOCK = pinned agc-tools-virtualagc).
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <setjmp.h>
#include <errno.h>
#include <time.h>
#include "SDL.h"

int ParseIoPacket(unsigned char *Packet, int *Channel, int *Value, int *uBit);
int stock_main(int argc, char **argv);

int Portnum = 19803;

/* --- scripted joystick ------------------------------------------- */
#define MAX_TICKS 256
static short g_raw[3];          /* readings for axes 0,1,2 (roll,pitch,yaw) */
static short g_script[MAX_TICKS][3];
static int g_nticks = 0, g_tick = 0;
static int g_njoy = 1, g_naxes = 3;
static char g_store[16];
static SDL_Joystick *g_joy = (SDL_Joystick *)g_store;

int SDL_Init(unsigned int f) { (void)f; printf("SDL library initialized.\n"); return 0; }
void SDL_Quit(void) {}
int SDL_NumJoysticks(void) { return g_njoy; }
SDL_Joystick *SDL_JoystickOpen(int i) { (void)i; printf("Checking if can talk to joystick.\n"); return g_joy; }
void SDL_JoystickClose(SDL_Joystick *j) { (void)j; }
const char *SDL_JoystickNameForIndex(int i) { (void)i; return "ProbeJoy"; }
int SDL_JoystickNumAxes(SDL_Joystick *j) { (void)j; return g_naxes; }
void SDL_JoystickUpdate(void) {}
short SDL_JoystickGetAxis(SDL_Joystick *j, int axis) { (void)j; return (axis >= 0 && axis < 3) ? g_raw[axis] : 0; }

/* --- scripted clock / sockets ------------------------------------ */
static jmp_buf g_exit;
struct timespec; /* forward for signature */
int shim_nanosleep(const struct timespec *req, struct timespec *rem);
int shim_nanosleep(const struct timespec *req, struct timespec *rem)
{
    (void)req; (void)rem;
    if (g_tick >= g_nticks)
        longjmp(g_exit, 1);
    g_raw[0] = g_script[g_tick][0];
    g_raw[1] = g_script[g_tick][1];
    g_raw[2] = g_script[g_tick][2];
    g_tick++;
    return 0;
}
int shim_CallSocket(char *h, unsigned short p) { (void)h; printf("CONNECT %d\n", (int)p); return 42; }
ssize_t shim_recv(int fd, void *b, size_t n, int f) { (void)fd; (void)b; (void)n; (void)f; errno = 0; return -1; }
ssize_t shim_send(int fd, const void *buf, size_t len, int fl)
{
    const unsigned char *b = (const unsigned char *)buf;
    size_t i;
    (void)fd; (void)fl;
    for (i = 0; i + 4 <= len; i += 4)
    {
        int ch, val, ub;
        if (0 == ParseIoPacket((unsigned char *)&b[i], &ch, &val, &ub))
            printf("O %04o %06o\n", ch, val);
        else
            printf("O BAD %02x%02x%02x%02x\n", b[i], b[i+1], b[i+2], b[i+3]);
    }
    return (int)len;
}

int main(int argc, char **argv)
{
    char line[128];
    (void)argc; (void)argv;
    while (g_nticks < MAX_TICKS && fgets(line, sizeof(line), stdin))
    {
        int r, p, y;
        if (line[0] == '#' || line[0] == '\n')
            continue;
        if (3 == sscanf(line, "%d %d %d", &r, &p, &y))
        {
            g_script[g_nticks][0] = (short)r;
            g_script[g_nticks][1] = (short)p;
            g_script[g_nticks][2] = (short)y;
            g_nticks++;
        }
    }
    if (setjmp(g_exit) == 0)
        stock_main(1, argv);
    printf("DONE ticks=%d\n", g_tick);
    return 0;
}
