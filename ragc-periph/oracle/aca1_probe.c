/* aca1_probe.c — stock-oracle differential probe for the yaACA (Allegro)
 * channel emitter core (sw-140, tracker #48 row 1 'yaACA').
 *
 * Links the PINNED stock yaACA.c VERBATIM (main/nanosleep/send/recv/
 * CallSocket renamed to in-memory shims via -D; fake allegro.h — Allegro
 * dev headers absent on this machine, same precedent as fake SDL.h).
 * No joystick, no sockets, no wall clock: joy[].pos readings are scripted
 * per main-loop tick; send() decodes each 4-byte IO packet with the stock
 * ParseIoPacket (yaAGC/agc_utilities.c) and prints an `O <ch> <val>`
 * line; nanosleep advances the tick script and longjmps out of the stock
 * while(1) main when the script is exhausted.
 *
 * Script grammar (stdin):
 *   CFG <line>      one literal yaACA-0.cfg line (written before the run;
 *                   if absent, no cfg file exists and stock writes one)
 *   .               end of cfg section
 *   <r> <p> <y>     raw stick readings applied at the next tick
 *                   r -> joy[0].stick[0].axis[0].pos (default roll)
 *                   p -> joy[0].stick[0].axis[1].pos (default pitch)
 *                   y -> joy[0].stick[1].axis[0].pos (default yaw)
 * Goldens start after the deterministic marker line
 *   'Left roll, downward pitch, and counter-clockwise yaw are negative'
 * (banner carries __DATE__).
 *
 * Build: see build.sh (STOCK = pinned agc-tools-virtualagc).
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <setjmp.h>
#include <errno.h>
#include <time.h>
#include <unistd.h>
#include "allegro.h"

/* Definitions for the extern decls in the fake allegro.h. */
int num_joysticks = 0;
JOYSTICK_INFO joy[2];

int ParseIoPacket(unsigned char *Packet, int *Channel, int *Value, int *uBit);
int stock_main(int argc, char **argv);

/* --- scripted joystick ------------------------------------------------ */
static int g_script[256][3];
static int g_nticks = 0, g_tick = 0;

static void install_fake_joy(void)
{
    num_joysticks = 1;
    joy[0].flags = JOYFLAG_ANALOGUE;
    joy[0].num_sticks = 2;
    joy[0].stick[0].flags = JOYFLAG_ANALOGUE | JOYFLAG_SIGNED;
    joy[0].stick[0].name = "Stick0";
    joy[0].stick[0].num_axis = 2;
    joy[0].stick[0].axis[0].name = "X";
    joy[0].stick[0].axis[1].name = "Y";
    joy[0].stick[1].flags = JOYFLAG_ANALOGUE;
    joy[0].stick[1].name = "Stick1";
    joy[0].stick[1].num_axis = 1;
    joy[0].stick[1].axis[0].name = "R";
    joy[0].num_buttons = 1;
    joy[0].button[0].name = "B0";
}

int allegro_init(void) { return 0; }
void allegro_exit(void) {}
int install_joystick(int type) { (void)type; return 0; }
void poll_joystick(void) {}
char *calibrate_joystick_name(int which) { (void)which; return NULL; }
int calibrate_joystick(int which) { (void)which; return 0; }

static void apply_tick(int t)
{
    joy[0].stick[0].axis[0].pos = g_script[t][0];
    joy[0].stick[0].axis[1].pos = g_script[t][1];
    joy[0].stick[1].axis[0].pos = g_script[t][2];
}

/* --- scripted clock / sockets ----------------------------------------- */
static jmp_buf g_exit;
struct timespec;
int shim_nanosleep(const struct timespec *req, struct timespec *rem);
int shim_nanosleep(const struct timespec *req, struct timespec *rem)
{
    (void)req; (void)rem;
    if (g_tick >= g_nticks)
        longjmp(g_exit, 1);
    apply_tick(g_tick);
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
    FILE *cfg = NULL;
    int in_cfg = 0;
    (void)argc; (void)argv;
    unlink("yaACA-0.cfg");
    install_fake_joy();
    while (fgets(line, sizeof(line), stdin))
    {
        if (0 == strncmp(line, "CFG ", 4))
        {
            if (!cfg)
                cfg = fopen("yaACA-0.cfg", "w");
            fputs(line + 4, cfg);
            in_cfg = 1;
            continue;
        }
        if (in_cfg && line[0] == '.')
        {
            fclose(cfg);
            cfg = NULL;
            in_cfg = 0;
            continue;
        }
        if (line[0] == '#' || line[0] == '\n')
            continue;
        {
            int r, p, y;
            if (3 == sscanf(line, "%d %d %d", &r, &p, &y) && g_nticks < 256)
            {
                g_script[g_nticks][0] = r;
                g_script[g_nticks][1] = p;
                g_script[g_nticks][2] = y;
                g_nticks++;
            }
        }
    }
    if (cfg)
        fclose(cfg);
    if (setjmp(g_exit) == 0)
        stock_main(1, argv);
    printf("DONE ticks=%d\n", g_tick);
    return 0;
}
