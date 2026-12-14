/* b1dsky_probe.cpp — script-driven differential probe for the STOCK
 * yaDSKYb1 (Block I DSKY) deterministic core (batch sw-143, #48 row 4).
 *
 * Links stock yaDSKYb1.cpp + yaDSKYb1-widgetized.cpp + SocketAPI.cpp +
 * agc_utilities.cpp VERBATIM (fake wx shim, see include/wx/_shim.h).
 * The stock MyApp runs once at static init (IMPLEMENT_APP shim); we then
 * re-run OnInit() with --images= so bitmap identity tags are bare
 * filenames.  wxStaticBitmap/wxBitmapButton tags make the display state
 * observable.  Sockets are probe shims: shim_recv feeds scripted bytes
 * into the stock TimerClass::Notify() byte-assembly loop (driven by
 * wxTimer::Fire), shim_send prints every wire packet the stock
 * OutputKeycode() sends.
 *
 * Script (stdin, one op per line), each op followed by a SNAP line:
 *   t                  Fire() the stock timer (flash tick + recv drain)
 *   i HHHHHHHH         queue hex bytes for shim_recv
 *   k NAME             stock MyFrame::on_<NAME>Button_pressed handler
 *   q                  quit
 * Determinism: no wall clock (wxTimer not auto-firing), no real sockets.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#include <deque>

#include "yaDSKYb1.h"

/* ---- shim globals ---- */
const wxPoint wxDefaultPosition(0, 0);
const wxSize wxDefaultSize(0, 0);
int wxLabelCapture = 0;
struct WxJoyScript wxJoyScript;
int wxJoyRaw[6];

/* ---- socket shims (bound via -D in build.sh, yaDSKYb1.cpp TU) ---- */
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
/* C++ linkage: stock decl is the plain extern in yaDSKYb1.cpp. */
int shim_CallSocket(char *, unsigned short) { return 1000; }

const wxString wxEmptyString;

/* ---- snapshot ---- */
static const char *sb(wxStaticBitmap *b) { return b->GetTag (); }
static const char *bb(wxBitmapButton *b) { return b->GetLabelTag (); }

static void
snap (void)
{
  printf ("SNAP %s %s %s %s %s %s %s %s %s %s %s %s %s %s %s %s %s %s %s %s %s "
          "| %s %s %s | %s %s %s %s %s | %s %s | %s %s %s %s "
          "| fl=%d lit=%d fc=%d err=%d\n",
          sb (frame->Digit1Reg1), sb (frame->Digit2Reg1),
          sb (frame->Digit3Reg1), sb (frame->Digit4Reg1),
          sb (frame->Digit5Reg1), sb (frame->Digit1Reg2),
          sb (frame->Digit2Reg2), sb (frame->Digit3Reg2),
          sb (frame->Digit4Reg2), sb (frame->Digit5Reg2),
          sb (frame->Digit1Reg3), sb (frame->Digit2Reg3),
          sb (frame->Digit3Reg3), sb (frame->Digit4Reg3),
          sb (frame->Digit5Reg3), sb (frame->digitProgramLeft),
          sb (frame->digitProgramRight), sb (frame->digitNounLeft),
          sb (frame->digitNounRight), sb (frame->digitVerbLeft),
          sb (frame->digitVerbRight),
          sb (frame->PlusMinusReg1), sb (frame->PlusMinusReg2),
          sb (frame->PlusMinusReg3),
          sb (frame->indicatorProgAlm), sb (frame->indicatorComp),
          sb (frame->indicatorKeyRlse), sb (frame->indicatorTmFail),
          sb (frame->indicatorCheckFail),
          sb (frame->indicatorUpTl), bb (frame->SwitchUpTel),
          frame->officialVerbLeft.tag, frame->officialVerbRight.tag,
          frame->officialNounLeft.tag, frame->officialNounRight.tag,
          frame->flashing ? 1 : 0, frame->flashStateLit ? 1 : 0,
          frame->flashCounter, frame->Timer->IoErrorCount);
}

static void
press (const char *name)
{
  wxCommandEvent ev;
  if (!strcmp (name, "verb")) frame->on_VerbButton_pressed (ev);
  else if (!strcmp (name, "noun")) frame->on_NounButton_pressed (ev);
  else if (!strcmp (name, "plus")) frame->on_PlusButton_pressed (ev);
  else if (!strcmp (name, "minus")) frame->on_MinusButton_pressed (ev);
  else if (!strcmp (name, "zero")) frame->on_ZeroButton_pressed (ev);
  else if (!strcmp (name, "one")) frame->on_OneButton_pressed (ev);
  else if (!strcmp (name, "two")) frame->on_TwoButton_pressed (ev);
  else if (!strcmp (name, "three")) frame->on_ThreeButton_pressed (ev);
  else if (!strcmp (name, "four")) frame->on_FourButton_pressed (ev);
  else if (!strcmp (name, "five")) frame->on_FiveButton_pressed (ev);
  else if (!strcmp (name, "six")) frame->on_SixButton_pressed (ev);
  else if (!strcmp (name, "seven")) frame->on_SevenButton_pressed (ev);
  else if (!strcmp (name, "eight")) frame->on_EightButton_pressed (ev);
  else if (!strcmp (name, "nine")) frame->on_NineButton_pressed (ev);
  else if (!strcmp (name, "keyrlse")) frame->on_KeyRlseButton_pressed (ev);
  else if (!strcmp (name, "enter")) frame->on_EnterButton_pressed (ev);
  else if (!strcmp (name, "errreset")) frame->on_ErrorResetButton_pressed (ev);
  else if (!strcmp (name, "clear")) frame->on_ClearButton_pressed (ev);
  else if (!strcmp (name, "uptel")) frame->on_UpTelButton_pressed (ev);
  else fprintf (stderr, "unknown key %s\n", name);
}

int
main (void)
{
  char line[512];
  char *args[] = { (char *) "yaDSKYb1", (char *) "--images=" };
  /* Re-run stock OnInit with deterministic argv (empty image dir ->
   * bare filename tags).  First static-init run used argv=NULL. */
  wxTheApp->argc = 2;
  wxTheApp->argv = args;
  wxTheApp->OnInit ();
  snap ();
  while (fgets (line, sizeof (line), stdin))
    {
      char op[8], arg[256];
      op[0] = 0; arg[0] = 0;
      sscanf (line, "%7s %255s", op, arg);
      if (!strcmp (op, "k"))
        {
          printf ("K %s\n", arg);
          press (arg);
        }
      else if (!strcmp (op, "i"))
        {
          char hex[8];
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
          frame->Timer->Fire ();
        }
      else if (!strcmp (op, "q"))
        break;
      else
        {
          fprintf (stderr, "bad op line: %s", line);
          return 2;
        }
      snap ();
    }
  return 0;
}
