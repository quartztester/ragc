#define EVT_TIMER(...)
/* Fake wxWidgets shim — probe header so the PINNED stock yaACA2.cpp (and
 * friends) compile VERBATIM without wxWidgets dev packages (absent on this
 * box: `pkg-config --exists wxgtk-3.0` -> WX_NO; same typedef/shim
 * precedent as the fake SDL.h / ncurses.h / gtk/gtk.h / allegro.h).
 *
 * Only the wx surface the stock sources actually touch is declared.
 * Widget "behaviour" is: labels print an `L <text>` line to stdout when
 * the probe enables wxLabelCapture (so construction-time labels can be
 * excluded from the golden); sockets/clock/joystick come from probe shims.
 * Everything inert keeps its control flow; nothing here implements GUI. */
#ifndef FAKE_WX_SHIM_H
#define FAKE_WX_SHIM_H

#include <stdio.h>
#include <stdlib.h>
#include <stdarg.h>
#include <string.h>
#include <errno.h>
#include <sys/types.h>
#include <sys/socket.h>
#include <unistd.h>

/* ---- probe-controlled scripting globals (defined by a2_probe.cpp) ---- */
struct WxJoyScript {
    int ok;
    int xmin, xmax, ymin, ymax;
    int hasz, zmin, zmax;
    int hasu, umin, umax;
    int hasv, vmin, vmax;
    int hasr, rmin, rmax;
    int haspov;
};
extern struct WxJoyScript wxJoyScript;
extern int wxJoyRaw[6];      /* x y z u v rudder readings */
extern int wxLabelCapture;   /* 1 => SetLabel prints `L <text>` */

/* sw-145 yaPanel probe hooks (additive; defaults reproduce old behavior) */
extern int wxShimDCW, wxShimDCH;        /* scripted wxDC::GetSize */
extern class wxWindow *wxShimLastPanel; /* last-constructed wxPanel */

/* ---- tiny string class ----------------------------------------------- */
typedef char wxChar;
#define wxT(x) x
#define _(x) x

class wxString {
    char buf[256];
public:
    wxString() { buf[0] = 0; }
    wxString(const char *s) { snprintf(buf, sizeof(buf), "%s", s ? s : ""); }
    wxString(const wxString &o) { strcpy(buf, o.buf); }
    wxString(const char *s, const char *) { snprintf(buf, sizeof(buf), "%s", s ? s : ""); }
    wxString &operator=(const wxString &o) { strcpy(buf, o.buf); return *this; }
    wxString &operator=(const char *s) { snprintf(buf, sizeof(buf), "%s", s ? s : ""); return *this; }
    static wxString Format(const char *fmt, ...) {
        wxString r;
        va_list ap;
        va_start(ap, fmt);
        vsnprintf(r.buf, sizeof(r.buf), fmt, ap);
        va_end(ap);
        return r;
    }
    static wxString FromAscii(const char *s) { return wxString(s); }
    int Length() const { return (int)strlen(buf); }
    bool IsSameAs(const wxString &o) const { return strcmp(buf, o.buf) == 0; }
    bool IsSameAs(const wxChar *o) const { return strcmp(buf, o) == 0; }
    wxString BeforeFirst(char c) const { const char *p = strchr(buf, c); wxString r; if (p) { size_t n = p - buf < 255 ? p - buf : 255; memcpy(r.buf, buf, n); r.buf[n] = 0; } else return *this; return r; }
    wxString AfterFirst(char c) const { const char *p = strchr(buf, c); wxString r; if (p) snprintf(r.buf, sizeof(r.buf), "%s", p + 1); return r; }
    wxString BeforeLast(char c) const { const char *p = strrchr(buf, c); wxString r; if (p) { size_t n = p - buf < 255 ? p - buf : 255; memcpy(r.buf, buf, n); r.buf[n] = 0; } else return *this; return r; }
    wxString AfterLast(char c) const { const char *p = strrchr(buf, c); wxString r; if (p) snprintf(r.buf, sizeof(r.buf), "%s", p + 1); return r; }
    bool ToLong(long *v) const { char *e; long r = strtol(buf, &e, 10); if (e == buf) return false; if (v) *v = r; return true; }
    bool ToDouble(double *v) const { char *e; double r = strtod(buf, &e); if (e == buf) return false; if (v) *v = r; return true; }
    const char *char_str() const { return buf; }
    const char *mb_str() const { return buf; }
    wxString operator+(const wxString &o) const { wxString r; snprintf(r.buf, sizeof(r.buf), "%s%s", buf, o.buf); return r; }
    wxString operator+(const char *o) const { return *this + wxString(o); }
    wxString operator+(char c) const { wxString r; snprintf(r.buf, sizeof(r.buf), "%s%c", buf, c); return r; }
    wxString &operator+=(const wxString &o) { snprintf(buf, sizeof(buf), "%s%s", buf, o.buf); return *this; }
    friend wxString operator+(const char *a, const wxString &b) { return wxString(a) + b; }
    bool operator==(const wxString &o) const { return IsSameAs(o); }
};

extern const wxString wxEmptyString;

/* ---- geometry / misc -------------------------------------------------- */
struct wxPoint { int x, y; wxPoint(int X = 0, int Y = 0) : x(X), y(Y) {} };
struct wxSize { int x, y; wxSize(int X = 0, int Y = 0) : x(X), y(Y) {} };
extern const wxPoint wxDefaultPosition;
extern const wxSize wxDefaultSize;

struct wxColour { wxColour(int = 0, int = 0, int = 0) {} };
class wxIcon { public: void CopyFromBitmap(const class wxBitmap &) {} };
class wxImage {
public:
    int w, h;
    wxImage() : w(1), h(1) {}
    wxImage(int W, int H, int = 1) : w(W), h(H) {}
    wxImage(const wxString &, int) : w(1), h(1) {}
    void Rescale(int W, int H) { w = W; h = H; }
    wxImage Scale(int W, int H, int = 0) const { wxImage r(*this); r.w = W; r.h = H; return r; }
    wxImage Rotate(double, const wxPoint & = wxPoint()) const { return *this; }
    bool LoadFile(const wxString &, int = 0) { return true; }
    unsigned char *GetData() const { return 0; }
    void SetData(unsigned char *) {}
    int GetWidth() const { return w; }
    int GetHeight() const { return h; }
};
class wxBitmap {
public:
    wxBitmap() {}
    wxBitmap(int, int, int = 1) {}
    wxBitmap(const wxString &, int = 0) {}
    wxBitmap(const wxImage &) {}
    void LoadFile(const wxString &, int = 0) {}
    int GetWidth() const { return 1; }
    int GetHeight() const { return 1; }
};
enum wxBitmapType { wxBITMAP_TYPE_ANY = 0, wxBITMAP_TYPE_XPM = 1, wxBITMAP_TYPE_PNG = 5 };
enum { wxID_ANY = -1 };
enum { wxHORIZONTAL = 0, wxVERTICAL = 1 };
enum { wxSUNKEN_BORDER = 1, wxTAB_TRAVERSAL = 2, wxSP_ARROW_KEYS = 4,
       wxRA_SPECIFY_ROWS = 8, wxDEFAULT_FRAME_STYLE = 16, wxCLOSE_BOX = 32,
       wxMINIMIZE_BOX = 64, wxSYSTEM_MENU = 128, wxCAPTION = 256,
       wxRESIZE_BORDER = 512, wxICON_ERROR = 1024 };
enum { wxEXPAND = 1, wxALIGN_RIGHT = 2, wxALIGN_CENTER_HORIZONTAL = 4,
       wxALIGN_CENTER_VERTICAL = 8, wxADJUST_MINSIZE = 16 };

class wxSizer {
public:
    template <typename A, typename B, typename C, typename D>
    void Add(A, B, C, D) {}
    template <typename A, typename B, typename C, typename D, typename E>
    void Add(A, B, C, D, E) {}
    void Fit(class wxWindow *) {}
    void Add(class wxWindow *, int = 0, int = 0, int = 0) {}
    void Add(int, int = 0, int = 0) {}
};
class wxStaticBox;
class wxBoxSizer : public wxSizer { public: wxBoxSizer(int) {} };
class wxFlexGridSizer : public wxSizer { public: wxFlexGridSizer(int, int, int, int) {} };
class wxGridSizer : public wxSizer { public: wxGridSizer(int, int, int, int) {} };
class wxStaticBoxSizer : public wxSizer { public: wxStaticBoxSizer(wxStaticBox *, int) {} };

class wxCommandEvent {};
class wxCloseEvent { public: void Skip() {} };

class wxWindow {
public:
    wxWindow() {}
    virtual ~wxWindow() {}
    void SetSizer(wxSizer *) {}
    void Layout() {}
    void Fit() {}
    void FitInside() {}
    void InvalidateBestSize() {}
    void Show(bool = true) {}
    void Hide() {}
    void Refresh() {}
    void Update() {}
    void SetToolTip(const wxString &) {}
    void SetMinSize(const wxSize &) {}
    void SetPosition(const wxPoint &) {}
    bool CaptureMouse() { return true; }
    void ReleaseMouse() {}
    void SetClientSize(const wxSize &) {}
    void SetBackgroundColour(const wxColour &) {}
    void SetForegroundColour(const wxColour &) {}
    void SetFocus() {}
    wxSize GetSize() { return wxSize(); }
};

class wxFrame : public wxWindow {
public:
    wxFrame(wxWindow *parent = NULL, int = wxID_ANY, const wxString & = wxEmptyString,
            const wxPoint & = wxDefaultPosition, const wxSize & = wxDefaultSize,
            long = wxDEFAULT_FRAME_STYLE) { (void)parent; }
    void SetTitle(const wxString &) {}
    void SetIcon(const wxIcon &) {}
    virtual void Close(bool = true) {}
};

class wxPanel : public wxWindow {
public:
    wxPanel(wxWindow * = NULL, int = wxID_ANY, const wxPoint & = wxDefaultPosition,
            const wxSize & = wxDefaultSize, long = 0) { wxShimLastPanel = this; }
};

class wxStaticText : public wxWindow {
public:
    wxStaticText(wxWindow * = NULL, int = wxID_ANY, const wxString & = wxEmptyString,
                 const wxPoint & = wxDefaultPosition, const wxSize & = wxDefaultSize,
                 long = 0) {}
    void SetLabel(const wxString &s) { if (wxLabelCapture) printf("L %s\n", s.mb_str()); }
};

class wxStaticBox : public wxWindow {
public:
    wxStaticBox(wxWindow * = NULL, int = -1, const wxString & = wxEmptyString) {}
};

class wxCheckBox : public wxWindow {
public:
    wxCheckBox(wxWindow * = NULL, int = wxID_ANY, const wxString & = wxEmptyString) {}
    void SetValue(bool) {}
    void Enable(bool) {}
};

class wxSpinCtrl : public wxWindow {
public:
    wxSpinCtrl(wxWindow * = NULL, int = wxID_ANY, const wxString & = wxEmptyString,
               const wxPoint & = wxDefaultPosition, const wxSize & = wxDefaultSize,
               int = 0, int = 0, int = 100) {}
    void SetValue(int) {}
    int GetValue() { return 0; }
};

class wxRadioBox : public wxWindow {
public:
    wxRadioBox(wxWindow * = NULL, int = wxID_ANY, const wxString & = wxEmptyString,
               const wxPoint & = wxDefaultPosition, const wxSize & = wxDefaultSize,
               int = 0, const wxString * = NULL, int = 0, long = 0) {}
    void SetSelection(int) {}
    int GetSelection() { return 0; }
};

class wxButton : public wxWindow {
public:
    wxButton(wxWindow * = NULL, int = wxID_ANY, const wxString & = wxEmptyString) {}
};

class wxTimer {
public:
    wxTimer(wxWindow * = 0, int = -1) {}
    virtual ~wxTimer() {}
    bool Start(int = 1000, bool = false) { return true; }
    void Stop() {}
    void Fire() { Notify(); }
protected:
    virtual void Notify() {}
};

/* ---- app framework ----------------------------------------------------- */
class wxApp {
public:
    int argc;
    char **argv;
    wxApp() : argc(0), argv(NULL) {}
    virtual bool OnInit() { return true; }
    void SetTopWindow(wxFrame *f) { top = f; }
    wxFrame *GetTopWindow() { return top; }
    void ExitMainLoop() {}
    wxFrame *top;
};
extern wxApp *wxTheApp;
/* Stock IMPLEMENT_APP would install a main(); we only need the instance. */
#define IMPLEMENT_APP(app) \
    wxApp *wxTheApp = (wxApp *)new app();

#define DECLARE_EVENT_TABLE()
#define BEGIN_EVENT_TABLE(...)
#define END_EVENT_TABLE()
#define EVT_BUTTON(...)
#define EVT_CLOSE(...)
#define EVT_TEXT_MAXLEN(...)
#define EVT_TEXT_ENTER(...)
#define EVT_RADIOBOX(...)

/* ---- free functions / files / paths ----------------------------------- */
inline bool wxFileExists(const wxString &s)
{
    FILE *f = fopen(s.char_str(), "r");
    if (f) { fclose(f); return true; }
    return false;
}
inline bool wxGetEnv(const wxString &, wxString *) { return false; }
inline void wxInitAllImageHandlers() {}
inline void wxMessageBox(const wxString &m, const wxString & = wxEmptyString, int = 0)
{
    if (wxLabelCapture) printf("MSGBOX %s\n", m.char_str());
}

class wxFile {
    FILE *f;
public:
    wxFile() : f(NULL) {}
    bool Create(const wxString &name, bool overwrite = false)
    {
        (void)overwrite;
        f = fopen(name.char_str(), "w");
        return f != NULL;
    }
    bool Write(const wxString &s) { return f && fputs(s.char_str(), f) >= 0; }
    void Close() { if (f) { fclose(f); f = NULL; } }
};

class wxTextFile {
    char lines[64][256];
    int count;
public:
    wxTextFile() : count(0) {}
    bool Open(const wxString &name)
    {
        FILE *f = fopen(name.char_str(), "r");
        count = 0;
        if (!f)
            return false;
        while (count < 64 && fgets(lines[count], 256, f))
            count++;
        fclose(f);
        return true;
    }
    int GetLineCount() { return count; }
    wxString GetLine(int i) { return wxString(i >= 0 && i < count ? lines[i] : ""); }
    void Close() {}
};

class wxFileName {
    char path[256];
public:
    wxFileName(const wxString &p = wxEmptyString) { snprintf(path, sizeof(path), "%s", p.char_str()); }
    wxString GetPath() const { return wxString(path); }
    static wxChar GetPathSeparator() { return '/'; }
};

class wxStandardPaths {
public:
    static wxStandardPaths &Get() { static wxStandardPaths s; return s; }
    wxString GetExecutablePath() const { return wxString("/probe/yaACA2"); }
    wxString GetResourcesDir() const { return wxString("/probe"); }
};

/* ---- joystick (probe-scripted) ----------------------------------------- */
enum { wxJOYSTICK1 = 0, wxJOYSTICK2 = 1 };
class wxJoystick {
public:
    bool ok;
    wxJoystick(int = wxJOYSTICK1) { ok = wxJoyScript.ok != 0; }
    bool IsOk() const { return ok; }
    wxString GetProductName() const { return wxString("ProbeJoy"); }
    int GetXMin() const { return wxJoyScript.xmin; }
    int GetXMax() const { return wxJoyScript.xmax; }
    int GetYMin() const { return wxJoyScript.ymin; }
    int GetYMax() const { return wxJoyScript.ymax; }
    int GetZMin() const { return wxJoyScript.zmin; }
    int GetZMax() const { return wxJoyScript.zmax; }
    int GetUMin() const { return wxJoyScript.umin; }
    int GetUMax() const { return wxJoyScript.umax; }
    int GetVMin() const { return wxJoyScript.vmin; }
    int GetVMax() const { return wxJoyScript.vmax; }
    int GetRudderMin() const { return wxJoyScript.rmin; }
    int GetRudderMax() const { return wxJoyScript.rmax; }
    bool HasZ() const { return wxJoyScript.hasz; }
    bool HasU() const { return wxJoyScript.hasu; }
    bool HasV() const { return wxJoyScript.hasv; }
    bool HasRudder() const { return wxJoyScript.hasr; }
    bool HasPOVCTS() const { return wxJoyScript.haspov; }
    wxPoint GetPosition() { return wxPoint(wxJoyRaw[0], wxJoyRaw[1]); }
    int GetZPosition() { return wxJoyRaw[2]; }
    int GetUPosition() { return wxJoyRaw[3]; }
    int GetVPosition() { return wxJoyRaw[4]; }
    int GetRudderPosition() { return wxJoyRaw[5]; }
};


/* ---- yaPanel probe additions (sw-144; additive) ------------------------ */
#define wxOK 4
#define wxICON_ERROR 16
#define wxIMAGE_QUALITY_HIGH 2
static const char *const wxConvUTF8 = 0;

class wxDC {
public:
    wxSize GetSize() const { return wxSize(wxShimDCW, wxShimDCH); }
    void GetSize(int *w, int *h) const { if (w) *w = wxShimDCW; if (h) *h = wxShimDCH; }
    void SetPen(const wxString &) {}
    void SetBrush(const wxString &) {}
    void DrawBitmap(const wxBitmap &, int = 0, int = 0, bool = false) {}
    void DrawText(const wxString &, int = 0, int = 0) {}
    void SetBackground(const wxString &) {}
    void SetTextForeground(const wxString &) {}
    void SetBackgroundMode(int) {}
    void SetLogicalOrigin(int, int) {}
};
class wxPaintDC : public wxDC { public: wxPaintDC(wxWindow * = 0) {} };
class wxClientDC : public wxDC { public: wxClientDC(wxWindow * = 0) {} };
class wxMemoryDC : public wxDC {
public:
    wxMemoryDC() {}
    wxMemoryDC(const wxBitmap &) {}
    void SelectObject(const wxBitmap &) {}
    wxSize GetSize() const { return wxSize(1, 1); }
};

class wxEvent { public: int eventType; int GetEventType() const { return eventType; } };
class wxPaintEvent : public wxEvent {};
class wxTimerEvent : public wxEvent {};
class wxSizeEvent : public wxEvent { public: wxSize GetSize() const { return wxSize(0, 0); } void Skip() {} };
class wxMouseEvent : public wxEvent {
public:
    int mx, my; /* sw-145 probe hook: scripted coords (default 0) */
    wxMouseEvent() : mx(0), my(0) {}
    int GetX() const { return mx; }
    int GetY() const { return my; }
    bool LeftDown() const { return false; }
    bool LeftUp() const { return false; }
    bool LeftDClick() const { return false; }
    bool Dragging() const { return false; }
    bool Button(int) const { return false; }
    bool Moving() const { return false; }
};

class wxEvtHandler {
public:
    void Connect(int, int, void *, void * = 0) {}
};
class wxLongLong {
public:
    long long v;
    wxLongLong() : v(0) {}
    wxLongLong &operator+=(int d) { v += d; return *this; }
    operator long long() const { return v; }
};
inline wxLongLong wxGetLocalTimeMillis() { wxLongLong r; return r; }
#define EVT_PAINT(...)
#define EVT_SIZE(...)
#define EVT_LEFT_DOWN(...)
#define EVT_LEFT_UP(...)
#define EVT_RIGHT_DOWN(...)
#define EVT_MOTION(...)
#define EVT_COMMAND_SCROLL(...)
#define EVT_COMMAND(f, t, h)
#define EVT_CHECKBOX(f, t, h)
#define EVT_MENU(f, t, h)
#endif /* FAKE_WX_SHIM_H */
