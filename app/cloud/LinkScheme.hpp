// SPDX-License-Identifier: MIT
#pragma once

// Whether MitCad Cloud links reach this MitCad (mitcad#2450, a follow-up of
// mitcad#2403): the `mitcad://` scheme's handler checked and, on request,
// made this MitCad, for the user alone and without administrator rights.
//
// - Windows: HKEY_CURRENT_USER\Software\Classes\mitcad, then
//   HKEY_LOCAL_MACHINE\Software\Classes\mitcad (the installer's, 64-bit
//   view); the program of shell\open\command compared with this mitcad.exe.
//   Registering writes the installer's keys in the user's Classes (URL
//   Protocol, DefaultIcon, shell\open\command = "<mitcad.exe>" -- "%1"),
//   then tells the shell (SHChangeNotify).
// - Linux: `xdg-mime query default x-scheme-handler/mitcad` and that
//   desktop file's Exec (the user's mimeapps.list read directly where
//   xdg-mime is missing). Registering makes this MitCad's desktop file the
//   default (`xdg-mime default`, else the user's mimeapps.list), then
//   update-desktop-database. This MitCad's desktop file is mitcad.desktop
//   when the one the data folders give runs this program (the AppImage's
//   of framework/DesktopEntry.hpp, an installed package's), else one of its
//   own, mitcad-<key>.desktop in the user's applications folder, hidden
//   from the menus (a build run from its folder).
// - macOS: NSWorkspace's application for a mitcad:// URL compared with the
//   running bundle; registering is NSWorkspace's
//   setDefaultApplicationAtURL:toOpenURLsWithScheme: (macOS 12 and newer),
//   through platform/MacChrome.hpp.
//
// A test gives a location of its own (testSchemeLocation): a scratch key
// under HKEY_CURRENT_USER\Software\MitcadTest, scratch XDG folders, or (in
// place of macOS's system calls) a file holding the handler's bundle. The
// UI tests name it with MITCAD_TEST_LINK_SCHEME, read only in a run of a
// UI test script (MITCAD_TEST_INPUT): on Windows a key name under
// HKEY_CURRENT_USER\Software\MitcadTest, elsewhere a folder.
//
// Preference (QSettings): links/askScheme (bool, default true): the start's
// question "Let MitCad open MitCad Cloud links from web pages?"; its
// Don't ask again writes false, Restore Defaults true.
//
// Logs: "Links: scheme opens this MitCad|another MitCad|nothing",
// "Links: registered", "Links: registration failed: <why>", "Links: not
// asking (<why>)"; paths and keys only in the debug lines "Links: scheme
// handler <program>", "Links: registered in <where>".

#include <functional>

#include <QString>
#include <QStringList>

class QSettings;

namespace mitcad::links {

enum class SchemeState { ThisMitcad, OtherMitcad, None };

// Why registering failed; the log's words (failureLog, English) and a
// person's (failureText, translated) apart.
enum class SchemeFailure { Refused, NotTaken, DesktopFile, DefaultsList, TooOld, NoAnswer };

// Where the scheme is read and written.
struct SchemeLocation {
  // This MitCad: mitcad.exe (Windows), the AppImage or the program
  // (Linux), the application bundle (macOS).
  QString program;
  // Windows: the registry's Classes keys as QSettings names them
  // ("HKEY_CURRENT_USER\\Software\\Classes"); the machine's is only read
  // ("" none).
  QString userClasses;
  QString machineClasses;
  // Linux: the XDG folders ("" and empty lists: the process's own); an
  // isolated location gives xdg-mime only these (and no desktop's).
  QString dataHome;
  QString configHome;
  QStringList dataDirs;
  QStringList configDirs;
  bool isolated = false;
  // macOS, or a stand-in for its system calls: the bundle of the
  // application that opens mitcad:// links ("" none), and this bundle made
  // that application. Set, they decide on every platform.
  std::function<QString()> handler;
  std::function<bool(SchemeFailure* failure)> makeHandler;
  // Tell the system afterwards (SHChangeNotify, update-desktop-database);
  // a test's location does not.
  bool notify = true;
};

// This run's location: the system's, or a UI test's (MITCAD_TEST_LINK_SCHEME
// in a run of a UI test script). In cloud/LinkSchemeSystem.cpp (the
// application only: it reaches macOS's system calls).
SchemeLocation schemeLocation();
// A UI test named a location of its own.
bool testSchemeLocationSet();
// A test's location: on Windows the key
// HKEY_CURRENT_USER\Software\MitcadTest\<name>\Classes (a name of
// letters, digits, '-' and '_'), on
// Linux the folders <root>/data, <root>/config, <root>/data-dirs and
// <root>/config-dirs, on macOS the file <root>/handler in place of the
// system calls. `program` is this MitCad's.
SchemeLocation testSchemeLocation(const QString& root, const QString& program);
// The key name of a test's location is valid (Windows).
bool validTestKeyName(const QString& name);

// Where mitcad:// links open (logged "Links: scheme opens …").
SchemeState linkSchemeState(const SchemeLocation& location);
// The same in two steps (Preferences, mitcad#5518): the check, which may
// run a program (xdg-mime) or read the registry and touches no widget, on
// a pool thread; its log lines on the UI thread, where the answer is shown.
struct SchemeCheck {
  QString handler; // the program that opens the links ("" none)
  SchemeState state = SchemeState::None;
};
SchemeCheck checkLinkScheme(const SchemeLocation& location);
SchemeState logLinkScheme(const SchemeCheck& check);
// This MitCad made the handler (logged "Links: registered" or "Links:
// registration failed: <why>"); false with the reason in `failure`.
bool registerLinkScheme(const SchemeLocation& location, SchemeFailure* failure = nullptr);

// The log's word: "this MitCad", "another MitCad", "nothing".
QString schemeStateLog(SchemeState state);
QString failureLog(SchemeFailure failure);

// The parts, apart for the tests.
// The program a registry command runs (its first word, without quotes).
QString commandProgram(const QString& command);
// The registry command that opens a link with `program`.
QString commandFor(const QString& program);
// The same program: separators and dots normalised, the same file when
// both are there, case ignored on Windows.
bool sameProgram(const QString& one, const QString& other);
// A handler's program (a path; "" none) against this one: nothing when it
// is not there.
SchemeState stateForProgram(const QString& handler, const QString& program);
// A desktop file's Exec program: the value's escapes undone, the first
// argument's quoting read; "" when there is no Exec.
QString desktopExecProgram(const QString& desktopFile);
// mimeapps.list: the default handler of `mime` ([Default Applications],
// the first id of its list; "" none), and the content with `id` made it.
QString defaultHandlerIn(const QString& mimeapps, const QString& mime);
QString withDefaultHandler(const QString& mimeapps, const QString& mime, const QString& id);
// The desktop file of this MitCad's own (a build that has none):
// mitcad-<key>.desktop, the key a hash of the program.
QString ownDesktopId(const QString& program);
QString ownDesktopFile(const QString& program);

// The start's question (mitcad#2450): "" ask, else why not (logged "Links:
// not asking (<why>)"). First the run (a screenshot run, a headless run, a
// UI test's run without a scheme location of its own; a trial version never
// asks nor registers, mitcad#5973), then MitCad Cloud
// off and Don't ask again, then the links already opening this MitCad.
QString runBlocker(bool screenshot, bool headless, bool testRun, bool testLocation);
QString askBlocker(bool cloudOn, bool ask);
QString stateBlocker(SchemeState state);

// Preferences › Links: links/askScheme.
bool schemeAsk();
bool schemeAskIn(const QSettings& settings);
void setSchemeAsk(bool ask);
void setSchemeAskIn(QSettings& settings, bool ask);

// The words a person reads (no path, key or id).
// The question's title, "MitCad Cloud Links".
QString schemeTitle();
// The question: nothing holds the links, or another MitCad does.
QString schemeQuestion(SchemeState state);
QString schemeQuestionDetail();
// Preferences › Links' status line.
QString schemeStatusText(SchemeState state);
// Registered, and a failure for the status bar: "MitCad could not register
// its links: …".
QString registeredText();
QString failureText(SchemeFailure failure);
QString registerFailedText(SchemeFailure failure);

} // namespace mitcad::links
