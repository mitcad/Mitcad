// SPDX-License-Identifier: MIT
#pragma once

// What a tutorial page may make MitCad do (mitcad#2615, docs/tutorials.md
// "What a page cannot do"): every tutorial page is treated as written by
// someone else, so the bridge's calls are limited in number and size, the
// page's texts are cut and escaped before they reach the log (which goes
// with Help › Send Feedback), and a click MitCad makes in a page (the UI
// tests' clickLink) is honoured only in a test run and only for the one
// link MitCad asked about. Plain Qt Core, compiled into the web browser
// component's module, the application and test_app
// (app/tests/tutorial_page_rules.cpp).
//
// The module and the application share no new interface for this
// (ComponentBrowserHost.hpp stays as it is, so that a component with these
// rules reaches the MitCads already installed): the module asks the
// application to open a web link by setting the tutorial page widget's
// dynamic property kWebLinkProperty, says which rules it keeps by its
// entry point kTutorialPageGuardsSymbol, and whether its browser runs pages
// in the sandbox by kTutorialPageIsolationSymbol (mitcad#2679).

#include <cstdint>
#include <deque>
#include <map>

#include <QPoint>
#include <QSize>
#include <QString>
#include <QUrl>

namespace mitcad::tutorialrules {

// The tutorial page widget's property the module sets (a QUrl, then cleared)
// when the user clicked a link to the web: the application asks the user
// and opens it in the system's browser.
inline constexpr char kWebLinkProperty[] = "mitcadTutorialWebLink";
// The module's entry point (C linkage) that returns the rules it keeps;
// a module without it, or with fewer, shows no tutorials.
inline constexpr char kTutorialPageGuardsSymbol[] = "mitcad_tutorial_page_guards";
using TutorialPageGuardsFunction = int (*)();
// The rules of mitcad#2615: navigation kept in the tutorial's folder, web
// links in the system's browser, no file, script or permission dialogs, no
// WebGL, a request context of its own, the bridge's limits, scripted clicks
// for tests only.
inline constexpr int kTutorialPageGuards = 1;

// The bridge's limits: calls a second, calls of one kind waiting for their
// answers (a page's Promise.all of two queries is fine; a flood is not), the
// largest request, the longest call name and page text logged.
inline constexpr int kBridgeCallsPerSecond = 20;
inline constexpr int kBridgeCallsWaiting = 4;
inline constexpr int kBridgeRequestBytes = 4 * 1024 * 1024;
inline constexpr int kLoggedCallName = 64;
inline constexpr int kLoggedPageText = 300;

// `text` for one line of the log: at most `maximum` characters (then
// "… (n characters)"), line breaks, tabs and other control characters and
// the characters that turn text around (bidirectional controls) written as
// escapes (\n, \t, \u{202e}), so that a page cannot make a line look like
// MitCad's own.
QString logSafeText(const QString& text, int maximum);

// The bridge's calls of one page counted (BridgeHandler): at most
// kBridgeCallsPerSecond a second, and kBridgeCallsWaiting of each call in
// flight (their answers not yet given). A call refused says why in
// `reason`.
class BridgeLimiter {
public:
  // Whether the call `name` of `bytes` bytes may run at `nowMs` (a
  // monotonic clock); counted when it may.
  bool admit(const QString& name, qint64 bytes, qint64 nowMs, QString* reason);
  // The call's answer was given.
  void finished(const QString& name);

private:
  std::deque<qint64> m_recent;     // the times of the calls admitted in the last second
  std::map<QString, int> m_flying; // the calls in flight by name
};

// Clicks MitCad makes in a page as real input (clickAt) for the UI tests'
// clickLink: only in a test run (MITCAD_TEST_INPUT set).
bool scriptedClicksAllowed();
// A new one-off key for a clickLink (random, 32 hex digits).
QString newClickKey();
// The script that finds the page's first link (or, with `buttons`, link or
// button, mitcad#2610) whose text or address contains `text` and logs
// where it is (the middle of its first line box) and the size the page
// is laid out for (its viewport, in CSS pixels):
// "mitcad:linkat:<key>:<x>,<y>,<width>,<height>,<href or the button's
// text>", or "mitcad:nolink:<text>".
QString linkAtScript(const QString& text, const QString& key, bool buttons = false);
// A "mitcad:linkat:" line of the key asked for: true with the point, the
// page's size and the address; any other key, or a malformed line, is
// false.
bool parseLinkAt(const QString& message, const QString& key, int* x, int* y, QSize* page, QString* href);

// A clickLink under way (mitcad#3423). The page measures the link in its
// own layout and MitCad clicks there as real input; a page not yet laid
// out for the view's present size (the view's last resize still on its way
// to the browser's renderer, as right after the tutorial pane's animated
// move, more so on a busy computer) would get the click beside the link.
// So the page says the size it is laid out for with the link's place, and
// the click waits until that is the view's size: the page is asked again
// every kLinkAgainMs, for at most kLinkWaitMs.
inline constexpr int kLinkAgainMs = 100;
inline constexpr qint64 kLinkWaitMs = 20000;
// The page's size and the view's agree within this many pixels (the zoom's
// rounding at a fractional display scale).
inline constexpr int kLinkSizeSlack = 2;
// Whether a page laid out for `page` (CSS pixels) fills a view of `view`
// (its widget's size, which the page's zoom makes the same pixels).
bool pageFillsView(const QSize& page, const QSize& view);
// Milliseconds of a monotonic clock, for LinkClick.
qint64 monotonicMs();

class LinkClick {
public:
  enum class Step {
    Ignored, // not this click's line, or no click under way
    Click,   // click at `at`; `detail` is the link's address or the button's text
    Wait,    // the page is not laid out for the view's size yet: ask again (`detail` says both sizes; once a click)
    Again,   // still not: ask again
    Late,    // not within kLinkWaitMs: no click (`detail` says both sizes)
    NoLink,  // the page has no such link (`detail` is the text asked for)
  };
  // A new click of the link (or, with `buttons`, the link or button) whose
  // text or address contains `text`, at `nowMs` (a monotonic clock): the
  // script to run in the page. One click under way at a time; a new one
  // replaces it.
  QString start(const QString& text, bool buttons, qint64 nowMs);
  // The script that asks the page again, with the same key; empty when no
  // click is under way.
  QString script() const;
  // The key of the click under way; empty when none.
  const QString& key() const { return m_key; }
  // The page's console line `message` read at `nowMs` while the view is
  // `view` big: what to do. The click ends with Click, Late and NoLink.
  Step take(const QString& message, const QSize& view, qint64 nowMs, QPoint* at, QString* detail);

private:
  QString m_key;
  QString m_text;
  bool m_buttons = false;
  qint64 m_startMs = 0;
  bool m_waited = false;
};

// An address a tutorial page may send to the system's browser: http or
// https with a host.
bool webLinkAddress(const QUrl& url);

// How the module's browser keeps a page from the rest of the computer
// (mitcad#2679, docs/tutorials.md "What a page cannot do"), asked before a
// tutorial opens: the module's entry point kTutorialPageIsolationSymbol
// (C linkage, outside the interface as kTutorialPageGuardsSymbol is)
// returns the sandbox's state, plus kSoftwareWebglFlag when CEF already
// runs in this process with WebGL in software allowed (started for
// Component from Web: `enable-unsafe-swiftshader`, which a CEF started for
// a tutorial never has).
inline constexpr char kTutorialPageIsolationSymbol[] = "mitcad_tutorial_page_isolation";
using TutorialPageIsolationFunction = int (*)();
enum class BrowserSandbox : int {
  Unknown = -1,     // a module without the entry point (from before mitcad#2679)
  Unsupported = 0,  // not built for this platform yet: the helpers run without it
  On = 1,           // the helpers run sandboxed
  Unavailable = 2,  // the system allows none of its ways (Linux: no user namespaces, no setuid helper)
};
inline constexpr int kSoftwareWebglFlag = 0x100;
struct BrowserIsolation {
  BrowserSandbox sandbox = BrowserSandbox::Unknown;
  bool softwareWebgl = false;
};
int isolationToInt(const BrowserIsolation& isolation);
// The entry point's answer read; anything else than its values is Unknown.
BrowserIsolation isolationFromInt(int value);

// Whose a tutorial is, as far as its opening goes (mitcad#2679,
// docs/tutorials.md "Trusted sources"): MitCad's public repository; a
// source the user chose to trust after the warning (a source added through
// Add Source, or confirmed once when one of its tutorials first opened; a
// course from MitCad Cloud confirmed in its link's dialog); any other.
// Apart from the outward commands (guideCommandOutward), which only the
// public repository's tutorials show.
enum class TutorialTrust {
  PublicRepository,
  TrustedByUser,
  NotTrusted,
};
// Whether a tutorial opens (mitcad#2679): one from MitCad's public
// repository always (its pages are MitCad's own); one from another source
// only with a module that tells its sandbox and without WebGL in software
// in this run, and then in a browser that runs its pages sandboxed, or
// without the sandbox when the user trusts its source, or in a test run
// that allows it (MITCAD_TEST_UNSANDBOXED_TUTORIALS with MITCAD_TEST_INPUT;
// logged). A source not trusted is refused without the sandbox: the window
// asks the user to trust it where it can (a listed source, an installed
// course), else says why in words.
enum class TutorialOpening {
  Allowed,
  AllowedTrusted,     // a trusted source without the sandbox
  AllowedForTest,     // another source without the sandbox, in a test run that allows it
  RefusedOldModule,   // the module cannot say whether it has the sandbox
  RefusedNotTrusted,  // no sandbox, and the user does not trust the source (yet)
  RefusedSoftwareWebgl, // CEF runs with WebGL in software (Component from Web started it)
};
TutorialOpening tutorialOpening(TutorialTrust trust, const BrowserIsolation& isolation, bool testAllowsUnsandboxed);
// Whether this run is a test run that allows tutorials of other sources
// without the sandbox.
bool unsandboxedTutorialsAllowedForTest();
// The log's words of an opening ("allowed", "refused: no sandbox", ...).
QString tutorialOpeningWords(TutorialOpening opening);

} // namespace mitcad::tutorialrules
