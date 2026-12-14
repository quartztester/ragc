/* a2_probe.cpp — stock-oracle differential probe for the yaACA2 (wxWidgets)
 * core (sw-140, tracker #48 row 1 'yaACA2').
 *
 * Links the PINNED stock yaACA2.cpp VERBATIM against the fake wxWidgets
 * shim (oracle/include/wx/_shim.h — wx dev packages absent on this box;
 * send/CallSocket renamed via -D, IMPLEMENT_APP redefined to merely
 * instantiate the app object).  The probe drives the stock wiring exactly
 * like the real event loop would:  OnInit() constructs the frame (which
 * runs the stock GetParameters cfg read), then each scripted tick calls
 * TimerClass::Notify() through the fake wxTimer::Fire virtual-dispatch
 * hook.  send() decodes packets with the stock ParseIoPacket; SetLabel on
 * captured widgets prints `L <text>` (capture enabled after construction
 * so widget-ctor noise stays out of the golden); no sockets, no clock.
 *
 * Script grammar (stdin):
 *   CFG <line>             literal yaACA2-0.cfg line (staged before run)
 *   .                      end of cfg section
 *   JOY <18 ints>          ok xmin xmax ymin ymax hasz zmin zmax hasu
 *                          umin umax hasv vmin vmax hasr rmin rmax haspov
 *   <x> <y> <z> <u> <v> <r>            tick: raw readings
 *   N <x> <y> <z> <u> <v> <r>          tick with joystick-attach failure
 *
 * Goldens start after the deterministic marker 'Refer to' (banner carries
 * __DATE__/__TIME__).  Build: see build.sh.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include "yaACA2.h"

extern "C" {
int FormIoPacket(int Channel, int Value, unsigned char *Packet);
int ParseIoPacket(unsigned char *Packet, int *Channel, int *Value, int *uBit);

int shim_CallSocket(char *h, unsigned short p) { (void)h; printf("CONNECT %d\n", (int)p); return 42; }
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
    return (ssize_t)len;
}
}

/* C++-linkage definitions for the fake-wx shim globals. */
int Portnum = 19803;
struct WxJoyScript wxJoyScript;
int wxJoyRaw[6];
int wxLabelCapture = 0;
const wxString wxEmptyString;
const wxPoint wxDefaultPosition;
const wxSize wxDefaultSize;

int main(int argc, char **argv)
{
    char line[256];
    FILE *cfg = NULL;
    int in_cfg = 0;
    struct Tick { int nojoy; int raw[6]; } ticks[256];
    int nticks = 0;
    int i;
    extern wxApp *wxTheApp;

    unlink("yaACA2-0.cfg");
    /* default joystick spec (overridable by a JOY line) */
    wxJoyScript.ok = 1;
    wxJoyScript.xmin = -1000; wxJoyScript.xmax = 1000;
    wxJoyScript.ymin = -1000; wxJoyScript.ymax = 1000;
    wxJoyScript.hasz = 1; wxJoyScript.zmin = -1000; wxJoyScript.zmax = 1000;
    wxJoyScript.hasu = 0; wxJoyScript.hasv = 0; wxJoyScript.hasr = 0;
    wxJoyScript.haspov = 0;

    while (fgets(line, sizeof(line), stdin))
    {
        if (0 == strncmp(line, "CFG ", 4))
        {
            if (!cfg)
                cfg = fopen("yaACA2-0.cfg", "w");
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
        if (0 == strncmp(line, "JOY ", 4))
        {
            int *f = (int *)&wxJoyScript;
            sscanf(line + 4, "%d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d",
                   f, f + 1, f + 2, f + 3, f + 4, f + 5, f + 6, f + 7, f + 8,
                   f + 9, f + 10, f + 11, f + 12, f + 13, f + 14, f + 15,
                   f + 16, f + 17);
            continue;
        }
        if (line[0] == '#' || line[0] == '\n')
            continue;
        {
            int nojoy = 0, off = 0;
            if (line[0] == 'N')
            {
                nojoy = 1;
                off = 1;
            }
            if (6 == sscanf(line + off, "%d %d %d %d %d %d",
                            &ticks[nticks].raw[0], &ticks[nticks].raw[1],
                            &ticks[nticks].raw[2], &ticks[nticks].raw[3],
                            &ticks[nticks].raw[4], &ticks[nticks].raw[5]))
            {
                ticks[nticks].nojoy = nojoy;
                nticks++;
                if (nticks >= 256)
                    break;
            }
        }
    }
    if (cfg)
        fclose(cfg);

    (void)argc;
    static char *myargv[] = { (char *)"yaACA2", NULL };
    (void)argv;
    wxTheApp->argc = 1;
    wxTheApp->argv = myargv;
    wxTheApp->OnInit();

    yaAcaFrameClass *frame = (yaAcaFrameClass *)wxTheApp->GetTopWindow();
    wxLabelCapture = 1;
    for (i = 0; i < nticks; i++)
    {
        int save_ok = wxJoyScript.ok;
        memcpy(wxJoyRaw, ticks[i].raw, sizeof(wxJoyRaw));
        if (ticks[i].nojoy)
            wxJoyScript.ok = 0;
        static_cast<wxTimer *>(frame->Timer)->Fire();
        wxJoyScript.ok = save_ok;
    }
    printf("DONE ticks=%d\n", nticks);
    return 0;
}
