// SPDX-License-Identifier: MIT
#pragma once

// The text of feedback and error reports (mitcad#61, mitcad#62), shared by
// Help > Send Feedback and the reports offered after a crash or an internal
// error: masking of personal data, crash report files, the duplicate key
// of a stack trace, the report's Markdown and the prefilled issue form's
// address. Qt Core only, no windows (app.unit tests it).

#include <QDateTime>
#include <QJsonObject>
#include <QList>
#include <QRegularExpression>
#include <QString>
#include <QStringList>
#include <QUrl>

#include <vector>

namespace mitcad::mcp {
struct LogLine;
}

namespace mitcad::report {

// ---------------------------------------------------------------------------
// Masking

// What masking hides: the home folder, the user's and the computer's
// names.
struct MaskContext {
  QString home; // the home folder, as the system writes it
  QString user; // the login name
  QString host; // the computer's name
};

// This process's user, home folder and computer.
MaskContext currentMaskContext();

// The text with personal data masked:
// - the home folder becomes `<home>` wherever it occurs (also with spaces
//   in it, or the other kind of slash);
// - then every absolute path (`/a/b`, `C:\a`, `\\server\share`, `~/a`,
//   `<home>/a`) becomes `<path>`, followed by the file's name when it is a
//   program, library or source file (`<path>/libTKernel.so.8`,
//   `<path>/guard.cpp`; a stack frame stays readable) and otherwise by its
//   extension only (`<path>/<file>.f3d`): a design's name is the user's;
// - the user's and the computer's names, as whole words, become `<user>`
//   and `<host>` (not when they are "mitcad" or "localhost", or shorter
//   than three characters, where they would mask ordinary words; paths
//   with them are masked anyway).
QString mask(const QString& text, const MaskContext& context);

// The names of the user's things the application knows, for a report's log.
struct KnownNames {
  QStringList files;      // files' names or paths, designs' among them
  QStringList designs;    // designs as their tabs name them
  QStringList projects;   // projects, MitCad Cloud's spaces and folders
  QStringList components; // the designs' components
};

// The names read or marked in this run (mcp/LogNames.hpp).
KnownNames rememberedNames();

// Masks the names of designs, projects, components and files in a report's
// log lines (mitcad#6885): `<file>` (a file's extension stays), `<project>`,
// `<component>`.
//
// - A name marked where it is logged (mcp/LogNames.hpp, LogLine::names) is
//   masked whole, whatever the line's words and the name's characters are:
//   there is no list of the lines' labels to keep in step.
// - From the first path without a mark to the line's end the text is left
//   out: nothing says where a path with spaces ends.
// - The known names are masked as whole words wherever a line has them
//   without a mark (a message of the model, a browser row's path). One that
//   is also an ordinary word of the log ("Open", "Body 2") only in quotes,
//   so that the log stays readable; a project's also after the line's label.
class LogMasker {
public:
  LogMasker(KnownNames known, const std::vector<mcp::LogLine>& lines);
  QString maskLine(const mcp::LogLine& line) const;

private:
  QRegularExpression m_files;
  QRegularExpression m_designs;
  QRegularExpression m_quotedDesigns;
  QRegularExpression m_components;
  QRegularExpression m_quotedComponents;
  QRegularExpression m_projects;
  QRegularExpression m_projectsAfterLabel;
};

// The log's lines as a report has them: masked by LogMasker, formatted
// (mcp::formatLogLine), then `mask` over the whole.
QString maskedLog(const std::vector<mcp::LogLine>& lines, const KnownNames& known, const MaskContext& context);

// ---------------------------------------------------------------------------
// Crash reports (written by CrashHandler.cpp)

struct CrashReport {
  bool valid = false;
  QString file;     // where it was read from
  QString process;  // "app", "import-worker", "render-worker"
  QString version;
  QString platform;
  qint64 pid = 0;
  qint64 parent = 0; // the application whose worker it was; 0: none
  qint64 time = 0;   // seconds since 1970
  QString signal;    // "SIGSEGV", "EXCEPTION_ACCESS_VIOLATION", ...
  QString address;
  bool sentFromOutside = false; // another process sent the signal (mitcad#6836)
  QString message;   // a panic's or an uncaught exception's
  QString display;   // the run's display platform (crash::setDisplay); empty: not written
  QString browser;   // the web browser component's state (crash::setBrowser); empty: not written
  QStringList stack; // as written: a frame per line
  QStringList actions;
};

CrashReport parseCrashReport(const QByteArray& text);

// The report's What happened, a line each: what ended the process
// (`process`: its name for people), when, its message, and how many
// `earlier` crashes are not reported. A process another program ended
// (sentFromOutside) did not crash: it says so.
QStringList crashWhatHappened(const CrashReport& crash, const QString& process, int earlier);

// One frame of a stack as the handlers write it: glibc's backtrace_symbols
// (`/p/libX.so(symbol+0x1a) [0x7f..]`, `/p/mitcad(+0x1234) [0x55..]`),
// macOS's (`3   mitcad   0x0000000100003f40 symbol + 52`) or Windows'
// (`C:\p\mitcad.exe+0x1234`).
struct Frame {
  QString module; // the file's name, without its folder
  QString symbol; // demangled where the platform can; empty: unknown
  QString offset; // the offset in the symbol or, without one, the module
};

Frame parseFrame(const QString& line);

// A frame for people: "mitcad: mitcad::MainWindow::save() + 0x1a".
QString describeFrame(const Frame& frame);

// The frames that identify a crash: the handlers' own frames, the signal's
// delivery and abort() at the top left out, at most `count` after them,
// each as "module!symbol" (or "module!+offset" without a symbol), so that
// addresses that change from run to run do not matter.
QStringList normalizedFrames(const QStringList& stack, int count = 8);

// The stack without the crash's machinery at its top (as normalizedFrames
// leaves it out): what a report shows.
QStringList trimmedStack(const QStringList& stack);

// The duplicate key of a crash: 12 hex digits of the SHA-256 of the
// signal and the normalised frames.
QString crashKey(const QString& signal, const QStringList& stack);

// The duplicate key of an internal error without a stack: of its context
// (the operation) and its message with numbers, addresses and paths
// replaced, so that the same error in another design or place matches.
QString errorKey(const QString& context, const QString& message);

// Whether an error message is a crash inside the geometry kernel that
// OCCT's handlers turned into an error ("fillet: SIGSEGV 'segmentation
// violation' detected", on Windows "ACCESS VIOLATION at address ..."): an
// internal error, as the operation failed for no fault of the input.
bool isKernelCrashMessage(const QString& message);

// ---------------------------------------------------------------------------
// The report and its delivery

struct Section {
  QString id;      // "description", "diagnostics", "stack", ...
  QString title;   // its heading in the report
  QString text;
  bool included = true;
  bool code = false;   // shown as a code block (logs, stacks)
  bool masked = true;  // masked before the preview (not the contact address)
};

struct Report {
  QString title;
  QList<Section> sections;
  QString key;       // the duplicate key, empty for feedback
  QString designZip; // the design's zip's file name (mitcad#1795), empty for none
  // "bug", "tweak", "feature" (mitcad#2563), "question" (mitcad#2725),
  // "wish" and "other" (MitCad Cloud's kinds, mitcad#1961); "" by the key:
  // a bug with one
  QString kind;
};

// The report as Markdown: each included section with text under its
// heading, code sections fenced, a line naming the design's zip, the
// duplicate key last.
QString reportBody(const Report& report, const QString& version);

// ---------------------------------------------------------------------------
// The design's zip (Include the design, mitcad#1795)

// The largest file an issue takes as an attachment (GitHub's 25 MB): a
// larger zip is e-mailed.
constexpr qint64 kAttachmentLimit = 25LL * 1000 * 1000;
// kAttachmentLimit, or MITCAD_TEST_ATTACHMENT_LIMIT (bytes, UI tests).
qint64 attachmentLimit();

// The address a design too large to attach, or one not to be shown in a
// public issue, is e-mailed to.
inline constexpr char kTestFileAddress[] = "testfile@mitcad.org";

// The zip's file name: the report's title with its letters and digits,
// other characters as dashes (at most 60), and the time:
// "Bug-Fillet-fails-20261113-142501.zip"; "feedback-…" for a title
// without letters or digits.
QString designZipName(const QString& title, const QDateTime& time);

// A zip's size for people: "12.3 MB", "850 kB" (decimal units, as the
// attachment limit).
QString designZipSizeText(qint64 bytes);

// The design's zip of a report as the preview shows it (mitcad#1795): its
// file, its size, or why it could not be made.
struct DesignZip {
  QString path;    // the zip; "" none
  qint64 size = 0; // bytes
  QString error;   // why it could not be made; "" when it was
};

// The longest prefilled address sent to a browser: issue trackers refuse
// longer ones (414), and so do some browsers.
constexpr int kMaxUrlLength = 8000;

// The prefilled issue form for `tracker`: an issue list's address
// (`https://host/owner/repo/issues`, `.../issues/new`: the form gets
// `title` and `body` as query parameters, as GitHub, Forgejo and Gitea
// read them) or a template with `{title}` and `{body}` where they go.
// A body too long for kMaxUrlLength is cut at a line, with a note at the
// top that the whole report is on the clipboard (`clipboard`, empty when
// it all fit).
struct IssueLink {
  QUrl url;
  bool shortened = false;
  QString clipboard;
};

IssueLink issueLink(const QString& tracker, const QString& title, const QString& body,
                    int maxLength = kMaxUrlLength);

// ---------------------------------------------------------------------------
// MitCad Cloud (mitcad#1961): a signed-in user's reports go to the service,
// each part with its own visibility (public, or private: the reporter,
// MitCad's developers and an organisation's admins and support contacts).

// The visibility group of a report's section: "text" (the description,
// what happened, the stack, the recent actions: the report's own
// visibility), "diagnostics", "logs" (the recent log) or "contact" (only
// MitCad's team sees it: no choice).
QString visibilityGroup(const QString& sectionId);

// The report's kind as MitCad Cloud takes it: its own (cloudKind: a tweak
// or a feature a wish), else a bug when it has a duplicate key (a crash, an
// internal error), else "other".
QString reportKind(const Report& report);

// A report's parts as MitCad Cloud takes them, from its included sections:
// the text sections as Markdown (headings and fences as reportBody, no
// footer: the duplicate key and the version are fields of their own), the
// diagnostics, the recent log and the contact.
struct CloudParts {
  QString text;
  QString diagnostics;
  QString log;
  QString contact;
};
CloudParts cloudParts(const Report& report);

// This system as the service names platforms: "linux", "windows", "macos"
// (else the system's own product type).
QString cloudPlatform();

// An issue's status in words for My Reports: "New", "Needs info", "Fixed in
// 0.64", "Won't do", "Answered" (a question, mitcad#2725), ...; an unknown
// status as the service wrote it.
QString cloudStatusText(const QString& status, const QString& fixedIn);

// Who sees a report: "Public", "Private", "Private to <organisation>".
QString cloudVisibilityText(const QString& visibility, const QString& organisation);

// A notice of the account's reports (mitcad-cloud#36, the service's
// /notifications) in words: "MitCad's team replied to “<title>”: <the
// reply's start>", "“<title>” is now Needs info.", "“<title>” was joined to
// another issue."; another kind: its title.
QString cloudNoticeText(const QString& kind, const QString& title, const QString& detail);

// The issue title of Help › Send Feedback (mitcad#2563): the report kind's
// prefix, in English as the issue tracker sorts by it ("Bug: ", "Tweak: ",
// "Feature: ", and MitCad Cloud's "Question: ", mitcad#2725), then the
// summary; the summary alone for another kind.
QString feedbackTitle(const QString& kind, const QString& summary);

// A form kind as MitCad Cloud takes it: Tweak and Feature (mitcad#2563)
// are the service's "wish"; another kind as it is.
QString cloudKind(const QString& kind);
// The diagnostics' Window line (mitcad#2923): the layout ("floating",
// "docked"), the window's size in logical pixels and the device pixel
// ratio the window itself draws at, fractional as it is ("1.35" at a
// system scale of 135 %, "2" at 200 %; at most three decimals). The
// window's ratio, not its screen's: with fractional scaling a screen can
// report the next whole number while the window draws at the fraction.
QString windowDiagnosticsLine(const QString& layout, int width, int height, double devicePixelRatio);
// The diagnostics' Display platform line (mitcad#4344): which platform Qt
// ran on and why (native Wayland, X11 through XWayland and its OpenGL
// integration). A crash report's (`crash`) is the line the crashed run
// wrote in its report (`recorded`, CrashReport::display); without one,
// this run's (`current`, displayPlatformLine()) said to be this run's.
// Empty where neither is known (Windows, macOS).
QString displayPlatformDiagnosticsLine(const QString& current, bool crash, const QString& recorded);

// ---------------------------------------------------------------------------
// The imported file (mitcad#4670)

// The file the open design was imported from, for Send Feedback's
// "The imported file": its path ("" for a design not made by an import)
// and whether that import had errors (importHadErrors), which turns the
// design and the imported file on when the form opens.
//
// An assembly's import read other files too (mitcad#7096): `files`, each
// with its path as the assembly names it, and how many it did not find.
struct ImportedPart {
  QString path;
  QString saved;
};
struct ImportedFile {
  QString path;
  bool errors = false;
  QList<ImportedPart> files{};
  int missing = 0;
};

// The other files an import read, from its answer: its report's `files`
// with their `path` (an .iam, .sldasm or .asm assembly's), and those
// without one, which it did not find. Nothing for an import of one file.
void setImportedFiles(ImportedFile& imported, const QJsonObject& result);

// The files of an imported assembly on the disk now, the assembly itself
// among them, each once: how many, their size together, and how many are
// left out (missing at the import or gone since).
struct ImportedFilesNow {
  int files = 0;
  qint64 bytes = 0;
  int leftOut = 0;
};
ImportedFilesNow importedFilesNow(const ImportedFile& imported);
// "667 files, 233 MB", with ", 2 missing" when some are left out.
QString importedFilesText(const ImportedFilesNow& now);

// Whether an import's answer (import_file, or the import process's result
// of an .f3d, .ipt, FreeCAD or other design) says it went wrong in part:
// it stopped early (its design's `stopped`, the rest as the file's
// bodies), the verdict of the result or of a design is `error` (a row of
// its Import Report is an error), or a notice is at the level `error`.
// Warnings alone are no errors.
bool importHadErrors(const QJsonObject& result);

// The name of the imported file in the design's zip: under
// `mitcad-report/imported/`, its own file name.
QString importedFileZipName(const QString& path);

// ---------------------------------------------------------------------------
// A crash inside the web browser component's runtime (mitcad#5139)

// Whether a crash's stack has a frame of CEF's library (libcef.dll on
// Windows, libcef.so on Linux, "Chromium Embedded Framework" on macOS):
// a check of Chromium's ends the process there, and CEF's log has its
// message.
bool crashInBrowserRuntime(const QStringList& stack);

// The lines of CEF's log a crash report carries, from the log's last whole
// lines (`tail`, the caller reads them): the last `count` lines with text, each on
// one line, without Chromium's prefix and cut to 200 characters; the newest
// fatal line before them ("FATAL", a failed check) goes first.
QStringList browserLogTail(const QByteArray& tail, int count = 8);

// The diagnostics' lines of the browser of a crashed run: its state as the
// run recorded it (CrashReport::browser, the parts of
// browserdiag::diagnosticsLines joined by " | "), and for a crash in CEF's
// library the end of CEF's log (`logTail`, the file's last whole lines;
// `logChanged` the seconds since 1970 of its last change, 0 when there is
// no log), unless the log changed more than a minute after the crash (a
// later run's). Empty when the crash recorded no browser and was not in
// CEF's library.
QStringList crashBrowserDiagnostics(const CrashReport& crash, const QByteArray& logTail, qint64 logChanged);

} // namespace mitcad::report
