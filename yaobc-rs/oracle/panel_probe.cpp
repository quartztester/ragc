/* panel_probe.cpp — stock-oracle differential probe for the yaPanel
 * ENet decoder core (sw-145, tracker #49).
 *
 * Links the PINNED stock yaPanel.cpp VERBATIM against the fake
 * wxWidgets shim (oracle/include/wx/, sw-144 groundwork + sw-145
 * scripted hooks) plus the REAL vendored libenet
 * (agc-tools-virtualagc/enet).  The probe plays yaOBC's server side on
 * loopback: OnInit() constructs the stock frame/panel and the stock
 * enet client, the probe's server broadcasts the scripted host strings
 * (the exact grammar yaOBC's HalSock functions emit), and the probe
 * drives the stock wxImagePanel::TimerEvent / leftDown / leftUp
 * exactly like the stock 25 ms timer + mouse would.  Panel->host
 * packets (SendD/SendP) are captured at the server as `OUT` lines;
 * state is dumped as `ST`/`F` lines.  Verbosity stderr is re-injected
 * as `V` lines after transport-address noise is filtered
 * (addresses/ports are OS-assigned and not reproducible; the retained
 * deterministic decoder lines are goldened).
 *
 * wxImagePanel / MyApp are re-declared here with IDENTICAL data
 * layout to call their (non-virtual) event methods on the stock
 * instances; the members/methods below mirror yaPanel.cpp:557-605 and
 * 1480-1482 exactly.
 *
 * Script grammar (stdin):
 *   INIT <port>          stock MyApp::OnInit(--port --verbose) + server
 *   DC <w> <h>           scripted wxDC::GetSize (canvas size)
 *   TICK                 one TimerEvent (+ server drain)
 *   BC <string>          broadcast host string, 3 stock TimerEvent
 *                        rounds, then server drain
 *   CLICK <x> <y>        leftDown at mouse (x,y) + server drain
 *   UP                   leftUp + server drain
 *   DUMP                 state lines
 *   LINK                 wait (bounded) for the client connection
 *   EXIT                 flush stderr -> `V` lines, END
 *
 * Run with CWD = fixtures dir (stock OnInit fopen()s
 * yaPanel.coordinates relative to CWD).  Build: oracle/build.sh.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "wx/wx.h"
#include <enet/enet.h>

/* ---- stock file-scope state (yaPanel.cpp) ---- */
#define MAX_NAME_SIZE 41
typedef struct {
  char Name[MAX_NAME_SIZE];
  int Type; // FT_NONE/FT_IN/FT_OUT
  int x, y;
  int State;
  int Left, Right, Top, Bottom;
} Field_t;
extern Field_t Fields[];
extern int NumFields;
extern int BackgroundWidth, BackgroundHeight;
extern int Verbosity;
extern unsigned long InstructionCount;
extern int MdrPower;
extern int MdkKeyBuffer;
extern int MdrDisplayDrive;
extern int MdrSelect1, MdrSelect2, MdrSelect4;
extern int MdrMagnitude1, MdrMagnitude2, MdrMagnitude4, MdrMagnitude8;

/* ---- layout-identical class re-declarations ---- */
class wxImagePanel : public wxPanel {
  wxImage image;
  wxBitmap resized, widget;
  int w, h;
  int xLeftDown, yLeftDown, WidgetIndex;
  wxTimer *Timer;
public:
  void TimerEvent(wxTimerEvent &event);
  void leftDown(wxMouseEvent &event);
  void leftUp(wxMouseEvent &event);
  /* methods don't affect layout; expose the mirrored members */
  int probe_w() { return w; }
  int probe_h() { return h; }
  int probe_widget_index() { return WidgetIndex; }
};

class MyApp : public wxApp {
  wxFrame *frame;
  wxImagePanel *drawPane;
public:
  bool OnInit();
};

/* ---- shim hook definitions ---- */
int wxShimDCW = 1, wxShimDCH = 1;
wxWindow *wxShimLastPanel = NULL;
/* shim externs normally defined by a2_probe.cpp; this probe owns them: */
struct WxJoyScript wxJoyScript;
int wxJoyRaw[6];
int wxLabelCapture;
const wxPoint wxDefaultPosition;
const wxSize wxDefaultSize;

/* ---- server side ---- */
static ENetHost *server = NULL;

static int is_noise(const char *s)
{
  /* Transport-address noise: RECEIVE dump, connect/disconnect lines. */
  if (strstr(s, "0x")) return 1;
  if (strstr(s, "onnection")) return 1;
  if (strstr(s, "isconnected")) return 1;
  return 0;
}

static void drain_server(void)
{
  ENetEvent e;
  while (enet_host_service(server, &e, 0) > 0) {
    if (e.type == ENET_EVENT_TYPE_CONNECT) {
      printf("LINKED\n");
      if (e.peer)
        e.peer->data = 0;
    } else if (e.type == ENET_EVENT_TYPE_RECEIVE) {
      printf("OUT %s\n", (char *)e.packet->data);
      enet_packet_destroy(e.packet);
    } else if (e.type == ENET_EVENT_TYPE_DISCONNECT) {
      printf("DISCONNECTED\n");
    }
  }
}

static wxImagePanel *panel(void)
{
  return (wxImagePanel *)wxShimLastPanel;
}

static void tick(void)
{
  wxTimerEvent tev;
  panel()->TimerEvent(tev);
  drain_server();
}

static void dump(void)
{
  int i;
  printf("ST ic=%lu mdrpower=%d key=%d drive=%o sel=%d%d%d mag=%d%d%d%d "
      "w=%d h=%d bw=%d bh=%d\n",
      InstructionCount, MdrPower, MdkKeyBuffer, MdrDisplayDrive,
      MdrSelect1, MdrSelect2, MdrSelect4, MdrMagnitude1, MdrMagnitude2,
      MdrMagnitude4, MdrMagnitude8,
      panel()->probe_w(), panel()->probe_h(), BackgroundWidth,
      BackgroundHeight);
  for (i = 0; i < NumFields; i++)
    printf("F %d %s t=%d st=%d x=%d y=%d L=%d T=%d R=%d B=%d\n", i,
        Fields[i].Name, Fields[i].Type, Fields[i].State, Fields[i].x,
        Fields[i].y, Fields[i].Left, Fields[i].Top, Fields[i].Right,
        Fields[i].Bottom);
}

int main(int argc, char **argv)
{
  char line[512];
  FILE *errlog = fopen("panel_probe_stderr.log", "w");
  (void)argc;
  (void)argv;
  fflush(stderr);
  stderr = errlog; /* stock Verbosity stderr lands here */

  while (fgets(line, sizeof(line), stdin)) {
    char cmd[64];
    if (1 != sscanf(line, "%63s", cmd)) continue;
    if (!strcmp(cmd, "INIT")) {
      static char portbuf[32];
      int port = 19653;
      sscanf(line, "%*s %d", &port);
      sprintf(portbuf, "--port=%d", port);
      static char *av[4];
      av[0] = (char *)"yaPanel";
      av[1] = portbuf;
      av[2] = (char *)"--verbose";
      av[3] = NULL;
      MyApp *app = (MyApp *)wxTheApp;
      app->argc = 3;
      app->argv = av;
      fflush(stdout);
      fprintf(stderr, "PROBE-MARK init-begin\n");
      bool ok = app->OnInit();
      fprintf(stderr, "PROBE-MARK init-end\n");
      fflush(stderr);
      printf("INIT ok=%d\n", ok ? 1 : 0);
      /* server */
      if (enet_initialize() != 0) {
        printf("ENET-INIT-FAIL\n");
        return 1;
      }
      ENetAddress ad;
      ad.host = ENET_HOST_ANY;
      ad.port = (enet_uint16)port;
      server = enet_host_create(&ad, 32, 1, 0, 0);
      printf("SERVER %s\n", server ? "ok" : "fail");
    } else if (!strcmp(cmd, "DC")) {
      sscanf(line, "%*s %d %d", &wxShimDCW, &wxShimDCH);
    } else if (!strcmp(cmd, "MARK")) {
      char *s = strchr(line, ' ');
      if (s) {
        s[strcspn(s, "\n")] = 0;
        printf("%s\n", s + 1);
      }
    } else if (!strcmp(cmd, "TICK")) {
      tick();
    } else if (!strcmp(cmd, "LINK")) {
      int i;
      for (i = 0; i < 200; i++) {
        enet_host_service(server, NULL, 5);
        drain_server();
      }
    } else if (!strcmp(cmd, "BC")) {
      char *s = strchr(line, ' ');
      if (!s) continue;
      s++;
      s[strcspn(s, "\n")] = 0;
      ENetPacket *p = enet_packet_create(s, strlen(s) + 1,
          ENET_PACKET_FLAG_RELIABLE);
      enet_host_broadcast(server, 0, p);
      enet_host_flush(server);
      int i;
      for (i = 0; i < 3; i++) {
        enet_host_service(server, NULL, 5);
        tick();
      }
    } else if (!strcmp(cmd, "CLICK")) {
      int x, y;
      sscanf(line, "%*s %d %d", &x, &y);
      wxMouseEvent me;
      me.mx = x;
      me.my = y;
      panel()->leftDown(me);
      drain_server();
      printf("CLICK %d %d\n", x, y);
    } else if (!strcmp(cmd, "UP")) {
      wxMouseEvent me;
      panel()->leftUp(me);
      drain_server();
    } else if (!strcmp(cmd, "DUMP")) {
      dump();
    } else if (!strcmp(cmd, "EXIT")) {
      break;
    } else {
      fprintf(stderr, "PROBE-UNKNOWN %s\n", cmd);
      printf("PROBE-UNKNOWN %s\n", cmd);
      break;
    }
    fflush(stdout);
  }
  fflush(stderr);
  fclose(errlog);
  { /* re-inject deterministic stderr as V lines */
    char buf[512];
    FILE *f = fopen("panel_probe_stderr.log", "r");
    while (f && fgets(buf, sizeof(buf), f)) {
      buf[strcspn(buf, "\n")] = 0;
      if (strstr(buf, "PROBE-MARK")) continue;
      if (is_noise(buf)) continue;
      printf("V %s\n", buf);
    }
    if (f)
      fclose(f);
  }
  remove("panel_probe_stderr.log");
  printf("END\n");
  fflush(stdout);
  return 0;
}
