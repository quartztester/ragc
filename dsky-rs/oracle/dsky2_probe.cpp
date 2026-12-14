/* dsky2_probe.cpp — script-driven differential probe for the STOCK
 * yaDSKY2 (Block II "second DSKY") deterministic core (sw-143, #48 row 4).
 *
 * Links stock yaDSKY2.cpp VERBATIM (fake wx shim in include/wx/) plus
 * stock ../yaAGC/agc_utilities.c + rfopen.c.  Sockets are probe shims
 * (-Dsend/-Drecv/-Dclose/-DCallSocket on the yaDSKY2 TU only).  The
 * stock yaDskyApp::OnInit() runs with scripted argv; MainFrame is
 * reached via wxTheApp->GetTopWindow().
 *
 * Script ops (one per stdin line; SNAP after each):
 *   t                Fire() stock TimerClass::Notify (connect + recv drain)
 *   i HHHHHHHH       queue hex bytes for shim_recv
 *   k NAME           stock on_<NAME>Button_pressed handler
 *   d                PRO press   (on_ProButton_pressed, wxMouseEvent)
 *   u                PRO release (on_ProButton_released)
 *   q                quit
 * argv[1] (probe's own argv[1], before "--") passes through to OnInit,
 * e.g. --test-uplink.  stdout unbuffered; cout stays synced (default).
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#include <deque>

#include "yaDSKY2.h"

const wxPoint wxDefaultPosition(0, 0);
const wxSize wxDefaultSize(0, 0);
int wxLabelCapture = 0;
struct WxJoyScript wxJoyScript;
int wxJoyRaw[6];
const wxString wxEmptyString;
/* Engine-side global normally defined by yaAGC's agc_engine.c; yaDSKY2 only
 * reads it (PRO label). Stubbed in the probe (not in stock TUs).  Portnum
 * and DebugMode likewise live in agc_engine.c upstream (stock CMake links
 * it); excluded here because that TU carries the engine's main().  The
 * probe drives them through the stock ParseCommandlines instead. */
int CmOrLm = 0;
int Portnum = 0;
int DebugMode = 0;

static std::deque<unsigned char> rxq;

extern "C" ssize_t shim_recv(int, void *buf, size_t n, int)
{
  if (n != 1) return -1;
  if (rxq.empty ()) { errno = EAGAIN; return -1; }
  *(unsigned char *) buf = rxq.front ();
  rxq.pop_front ();
  return 1;
}

extern "C" ssize_t shim_send(int, const void *b, size_t n, int)
{
  const unsigned char *p = (const unsigned char *) b;
  size_t i;
  printf ("SEND");
  for (i = 0; i < n; i++)
    printf (" %02x", p[i]);
  printf ("\n");
  return (ssize_t) n;
}

extern "C" int shim_close(int fd) { (void) fd; return 0; }
extern "C" int shim_CallSocket(const char *, unsigned short) { return 1000; }
int shim_CallSocket(char *, unsigned short) { return 1000; }

static const char *sb(wxStaticBitmap *b) { return b->GetTag (); }

static void
snap (MainFrame *m)
{
  printf ("SNAP %s %s %s %s %s %s %s %s %s %s %s %s %s %s | %s | "
          "%s %s %s %s %s %s %s %s %s %s %s %s %s %s %s %s %s %s %s %s %s | "
          "%s %s %s\n",
          sb (m->Annunciator11), sb (m->Annunciator12),
          sb (m->Annunciator13), sb (m->Annunciator14),
          sb (m->Annunciator15), sb (m->Annunciator16),
          sb (m->Annunciator17), sb (m->Annunciator21),
          sb (m->Annunciator22), sb (m->Annunciator23),
          sb (m->Annunciator24), sb (m->Annunciator25),
          sb (m->Annunciator26), sb (m->Annunciator27),
          sb (m->CompActyAnnunciator),
          sb (m->MD1Digit), sb (m->MD2Digit),
          sb (m->VD1Digit), sb (m->VD2Digit),
          sb (m->ND1Digit), sb (m->ND2Digit),
          sb (m->R1D1Digit), sb (m->R1D2Digit), sb (m->R1D3Digit),
          sb (m->R1D4Digit), sb (m->R1D5Digit),
          sb (m->R2D1Digit), sb (m->R2D2Digit), sb (m->R2D3Digit),
          sb (m->R2D4Digit), sb (m->R2D5Digit),
          sb (m->R3D1Digit), sb (m->R3D2Digit), sb (m->R3D3Digit),
          sb (m->R3D4Digit), sb (m->R3D5Digit),
          sb (m->R1PlusMinus), sb (m->R2PlusMinus), sb (m->R3PlusMinus));
}

static void
press (MainFrame *m, const char *name)
{
  wxCommandEvent ev;
  if (!strcmp (name, "verb")) m->on_VerbButton_pressed (ev);
  else if (!strcmp (name, "noun")) m->on_NounButton_pressed (ev);
  else if (!strcmp (name, "plus")) m->on_PlusButton_pressed (ev);
  else if (!strcmp (name, "minus")) m->on_MinusButton_pressed (ev);
  else if (!strcmp (name, "zero")) m->on_ZeroButton_pressed (ev);
  else if (!strcmp (name, "one")) m->on_OneButton_pressed (ev);
  else if (!strcmp (name, "two")) m->on_TwoButton_pressed (ev);
  else if (!strcmp (name, "three")) m->on_ThreeButton_pressed (ev);
  else if (!strcmp (name, "four")) m->on_FourButton_pressed (ev);
  else if (!strcmp (name, "five")) m->on_FiveButton_pressed (ev);
  else if (!strcmp (name, "six")) m->on_SixButton_pressed (ev);
  else if (!strcmp (name, "seven")) m->on_SevenButton_pressed (ev);
  else if (!strcmp (name, "eight")) m->on_EightButton_pressed (ev);
  else if (!strcmp (name, "nine")) m->on_NineButton_pressed (ev);
  else if (!strcmp (name, "clr")) m->on_ClrButton_pressed (ev);
  else if (!strcmp (name, "keyrel")) m->on_KeyRelButton_pressed (ev);
  else if (!strcmp (name, "entr")) m->on_EntrButton_pressed (ev);
  else if (!strcmp (name, "rset")) m->on_RsetButton_pressed (ev);
  else fprintf (stderr, "unknown key %s\n", name);
}

int
main (int argc, char **argv)
{
  setvbuf (stdout, NULL, _IONBF, 0);
  const char *extra = (argc > 1) ? argv[1] : NULL;
  char arg0[] = "yaDSKY2";
  char *args[2];
  args[0] = arg0;
  args[1] = (char *) (extra ? extra : "");
  wxTheApp->argc = extra ? 2 : 1;
  wxTheApp->argv = args;
  wxTheApp->OnInit ();
  MainFrame *m = (MainFrame *) wxTheApp->GetTopWindow ();
  snap (m);
  char line[512];
  while (fgets (line, sizeof (line), stdin))
    {
      char op[8], arg[256];
      op[0] = 0; arg[0] = 0;
      sscanf (line, "%7s %255s", op, arg);
      if (!strcmp (op, "k"))
        {
          printf ("K %s\n", arg);
          press (m, arg);
        }
      else if (!strcmp (op, "i"))
        {
          char hex[4];
          const char *p = arg;
          while (p[0] && p[1])
            {
              hex[0] = p[0]; hex[1] = p[1]; hex[2] = 0;
              rxq.push_back ((unsigned char) strtol (hex, NULL, 16));
              p += 2;
            }
        }
      else if (!strcmp (op, "t"))
        {
          printf ("T\n");
          m->Timer->Fire ();
        }
      else if (!strcmp (op, "d"))
        {
          wxMouseEvent ev;
          printf ("D\n");
          m->on_ProButton_pressed (ev);
        }
      else if (!strcmp (op, "u"))
        {
          wxCommandEvent ev;
          printf ("U\n");
          m->on_ProButton_released (ev);
        }
      else if (!strcmp (op, "q"))
        break;
      else
        {
          fprintf (stderr, "bad op line: %s", line);
          return 2;
        }
      snap (m);
    }
  return 0;
}
