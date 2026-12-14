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
#include <limits.h>
#include <string>
#include <vector>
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
    char tag[256]; /* dskyb1 shim ext: bitmap identity = source filename */
    wxImage() : w(1), h(1) { tag[0] = 0; }
    wxImage(const wxString &s, int = 0) : w(1), h(1) { snprintf(tag, sizeof(tag), "%s", s.char_str()); }
    void Rescale(int W, int H) { w = W; h = H; }
    int GetWidth() const { return w; }
    int GetHeight() const { return h; }
};
class wxBitmap {
public:
    int w, h;
    char tag[256];
    wxBitmap() : w(1), h(1) { tag[0] = 0; }
    wxBitmap(const wxString &s, int = 0) : w(1), h(1) { snprintf(tag, sizeof(tag), "%s", s.char_str()); }
    wxBitmap(const wxImage &i) : w(i.w), h(i.h) { snprintf(tag, sizeof(tag), "%s", i.tag); }
    void LoadFile(const wxString &s, int = 0) { snprintf(tag, sizeof(tag), "%s", s.char_str()); }
    int GetWidth() const { return w; }
    int GetHeight() const { return h; }
    wxImage ConvertToImage() const { wxImage i; i.w = w; i.h = h; snprintf(i.tag, sizeof(i.tag), "%s", tag); return i; }
};
enum wxBitmapType { wxBITMAP_TYPE_ANY = 0, wxBITMAP_TYPE_XPM = 1,
                    wxBITMAP_TYPE_PNG = 2, wxBITMAP_TYPE_JPEG = 3,
                    wxBITMAP_TYPE_GIF = 4 };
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
    void SetItemMinSize(size_t, int, int) {}
    void SetSizeHints(class wxWindow *) {}
    void Layout() {}
    void SetHGap(int) {}
    void SetVGap(int) {}
};
class wxStaticBox;
class wxBoxSizer : public wxSizer { public: wxBoxSizer(int) {} };
class wxFlexGridSizer : public wxSizer { public: wxFlexGridSizer(int, int, int, int) {} };
class wxGridSizer : public wxSizer { public: wxGridSizer(int, int, int, int) {} };
class wxStaticBoxSizer : public wxSizer { public: wxStaticBoxSizer(wxStaticBox *, int) {} };

class wxCommandEvent {
public:
    void Skip(bool = false) {}
    void ResumePropagation(int = 0) {}
    void StopPropagation() {}
};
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
    template <typename A, typename B, typename C, typename D>
    void Connect(A, B, C, D) {}
    void Hide() {}
    void Refresh() {}
    void Update() {}
    void SetToolTip(const wxString &) {}
    void SetMinSize(const wxSize &) {}
    void SetPosition(const wxPoint &) {}
    void SetClientSize(const wxSize &) {}
    void SetClientSize(int, int) {}
    void SetSize(const wxSize &) {}
    void SetSize(int, int, int = -1, int = -1) {}
    void SetBackgroundColour(const wxColour &) {}
    void SetForegroundColour(const wxColour &) {}
    void SetFocus() {}
    void Enable(bool = true) {}
    void Disable() {}
    void SetFont(const void *) {}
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
            const wxSize & = wxDefaultSize, long = 0) {}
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
    void SetBitmapLabel(const wxBitmap &b) { if (b.tag[0]) snprintf(label_, sizeof(label_), "%s", b.tag); }
    wxBitmap GetBitmapLabel() const { wxBitmap b; snprintf(b.tag, sizeof(b.tag), "%s", label_); return b; }
    const char *GetLabelTag() const { return label_; }
private:
    char label_[256] = {0};
};

/* --- dskyb1 shim exts (sw-143) ----------------------------------------- */
class wxBitmapButton : public wxButton {
public:
    wxBitmapButton(wxWindow * = NULL, int = wxID_ANY, const wxBitmap & = wxBitmap(),
                   const wxPoint & = wxDefaultPosition, const wxSize & = wxDefaultSize,
                   long = 0) {}
};

class wxStaticBitmap : public wxWindow {
public:
    wxStaticBitmap(wxWindow * = NULL, int = wxID_ANY, const wxBitmap &b = wxBitmap(),
                   const wxPoint & = wxDefaultPosition, const wxSize & = wxDefaultSize,
                   long = 0) { snprintf(cur_, sizeof(cur_), "%s", b.tag); }
    void SetBitmap(const wxBitmap &b) { snprintf(cur_, sizeof(cur_), "%s", b.tag); }
    wxBitmap GetBitmap() const { wxBitmap b; snprintf(b.tag, sizeof(b.tag), "%s", cur_); return b; }
    const char *GetTag() const { return cur_; }
private:
    char cur_[256] = {0};
};

/* --- dsky2 shim exts (sw-143, yaDSKY2 oracle) -------------------------- */
class wxStopWatch {
public:
    wxStopWatch() {}
    void Start(int = 0) {}
    long Time(int = 0) { return 0; }   /* frozen clock: deterministic */
    void Pause() {}
    void Resume() {}
};

class wxTextFile {
public:
    wxTextFile() {}
    bool Open(const wxString & = wxEmptyString) { opened_ = 1; return true; }
    bool IsOpened() const { return opened_; }
    bool Close() { opened_ = 0; return true; }
    size_t GetLineCount() { return lines_.size(); }
    wxString GetLine(int i, const wxString & = wxEmptyString) {
        return (i >= 0 && (size_t)i < lines_.size())
                   ? wxString(lines_[i].c_str()) : wxEmptyString;
    }
    bool AddLine(const wxString &s) { lines_.push_back(std::string(s.char_str())); return true; }
    bool Create(const wxString & = wxEmptyString) { opened_ = 1; return true; }
    bool Write() { return true; }
private:
    int opened_ = 0;
    std::vector<std::string> lines_;
};

class wxFileDialog {
public:
    wxFileDialog(wxWindow * = NULL, const wxString & = wxEmptyString,
                 const wxString & = wxEmptyString, const wxString & = wxEmptyString,
                 const wxString & = wxEmptyString, long = 0,
                 const wxPoint & = wxDefaultPosition,
                 const wxSize & = wxDefaultSize, const wxString & = wxEmptyString) {}
    int ShowModal() { return 0; }      /* 0 == wxID_CANCEL: never opens */
    wxString GetPath() const { return wxEmptyString; }
    void Destroy() {}
};

enum { wxFD_OPEN = 1, wxFD_SAVE = 2, wxID_OK = 5100, wxID_CANCEL = 5101 };

enum { wxEXEC_ASYNC = 0, wxEXEC_SYNC = 1 };
inline int wxExecute(const wxString &, int = wxEXEC_ASYNC, void * = NULL) { return 0; }

class wxMouseEvent {
public:
    int GetX() const { return 0; }
    int GetY() const { return 0; }
    bool Dragging() const { return false; }
    bool Leaving() const { return false; }
    bool Entering() const { return false; }
    bool ButtonDown() const { return true; }
    bool ButtonUp() const { return false; }
    void Skip(bool = false) {}
    void ResumePropagation(int = 0) {}
    void StopPropagation() {}
};

class wxKeyEvent : public wxCommandEvent {
public:
    int GetKeyCode() const { return 0; }
    int GetUnicodeKey() const { return 0; }
    bool ControlDown() const { return false; }
    bool ShiftDown() const { return false; }
    bool AltDown() const { return false; }
};

#define wxMouseEventHandler(x) 0

#define EVT_CHAR(...)
#define EVT_CHAR_HOOK(...)
#define EVT_LEFT_DOWN(...)
#define EVT_LEFT_UP(...)
#define EVT_MOTION(...)

class wxPaintEvent {};
class wxDC {
public:
    void DrawBitmap(const wxBitmap &, int, int, bool) {}
    void DrawText(const wxString &, int, int) {}
    void SetFont(const wxString &) {}
};
class wxPaintDC : public wxDC { public: wxPaintDC(wxWindow * = NULL) {} };
class wxClientDC : public wxDC { public: wxClientDC(wxWindow * = NULL) {} };
enum { wxEVT_PAINT = 1, wxEVT_LEFT_DOWN = 2, wxEVT_LEFT_UP = 3,
       wxEVT_MOTION = 4 };
enum { wxNO_BORDER = 1, wxBU_EXACTFIT = 2, wxBU_AUTODRAW = 4 };

class wxLocale {
public:
    bool Init(int = 0, const wxString & = wxEmptyString) { return true; }
    bool AddCatalog(const wxString &) { return true; }
    bool AddCatalogLookupPathPrefix(const wxString &) { return true; }
};

class wxTimer {
public:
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
#define BEGIN_EVENT_TABLE(a, b)
#define END_EVENT_TABLE()
#define EVT_BUTTON(...)
#define EVT_PAINT(...)
#define EVT_CLOSE(...)
#define EVT_TEXT_MAXLEN(...)
#define EVT_TEXT_ENTER(...)
#define EVT_RADIOBOX(...)

/* ---- free functions / files / paths ----------------------------------- */
inline int wxSscanf(const wxString &s, const wxChar *fmt, ...)
{
    int r;
    va_list ap;
    va_start(ap, fmt);
    r = vsscanf(s.char_str(), fmt, ap);
    va_end(ap);
    return r;
}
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
    wxString GetDocumentsDir() const { return wxString("."); }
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

#endif /* FAKE_WX_SHIM_H */
