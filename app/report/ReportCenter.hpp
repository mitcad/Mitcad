// SPDX-License-Identifier: MIT
#pragma once

// Feedback and error reports (mitcad#61, mitcad#62): Help > Send Feedback,
// and reports offered after a crash (on the next start; a worker's at once)
// or an internal error (at once). Every report goes through the same
// preview (ReportDialogs.hpp) with personal data masked
// (report::mask), and the same delivery: the issue tracker's form, filled
// in through its address and opened in the browser, so that Mitcad holds
// no token and sends nothing itself. The user submits the form there.
//
// - The tracker: Mitcad's issue list, MITCAD_ISSUE_URL at build time (CMake
//   cache variable; default the project's issue page from README.md), the
//   setting reports/issueUrl overriding it (a list's address or a template
//   with {title} and {body}, report::issueLink).
// - Crashes: CrashHandler.hpp writes `*.crash` files into crashDirectory();
//   the application offers them on its next start, and a worker's of its
//   own (MITCAD_CRASH_PARENT) as soon as it appears (the folder is
//   watched). An offered report becomes `*.crash.offered`; the newest 20
//   are kept.
// - Internal errors: a crash inside the geometry kernel that OCCT turned
//   into an error (report::isKernelCrashMessage) and an unexpected
//   exception out of a model command; offered once per duplicate key and
//   run. The setting reports/offerErrors (Don't Offer Again) turns the
//   offers off; Help > Send Feedback stays.
// - Offers wait until no dialog is open and the model computes nothing.
// - The log (mitcad#269): every preview offers the log ring's newest lines
//   (mcp/LogRing.hpp) and the debug log's latest file
//   (framework/DebugLog.hpp), both left out unless the user checks them.
// - Include the design (mitcad#1795): Send Feedback's form can ask for a
//   zip of the open design, the files it refers to, the report's Markdown,
//   the screenshot and the log of this run, written into `reports` by the
//   model's design_package query at Preview (for its size) and again at
//   Send; Send then opens the zip's folder and says how to attach it or
//   e-mail it, and the issue's body names it.
// - The imported file (mitcad#4670): while the open design was made by an
//   import (Host::importedFile), the form offers the file it came from
//   beside the design, both on when that import had errors
//   (report::importHadErrors), else both off; a file no longer there is
//   offered disabled. To MitCad Cloud it is a private attachment of the
//   design's part; to the issue list it goes into the design's zip under
//   `mitcad-report/imported/`, or without the zip is copied into a folder
//   of `reports` that Send opens. The log names it by its kind and size.
//   An assembly goes to MitCad Cloud with the other files its import read
//   (mitcad#7096): one zip the core packs in the background when the
//   report is sent (feedback_send's `imported_files`), the window free
//   meanwhile. Over the limit once packed, the report can go without them.
// - Include the logs (mitcad#1896): Send Feedback's form can ask for this
//   session's and the previous session's log files
//   (framework/SessionLog.hpp): in the design's zip when there is one,
//   else copied into a folder of `reports` that Send opens.
// - The diagnostics (mitcad#1906): with Component from Web's browser when
//   its window was used (webbrowser/BrowserDiagnostics.hpp: how it draws
//   WebGL, the GPU process's failures, the pages' last errors), which its
//   module leaves on the application object.
// - The last session ended unexpectedly (its lock left behind, no crash
//   report of it: a hang the user ended, a kill): a notice says so once,
//   with Open Log Folder; every error report offers that button too.
//
// - MitCad Cloud (mitcad#1961, ReportCloud.cpp): signed in, every report
//   (Send Feedback, the crash and internal-error offers) goes to MitCad
//   Cloud from the same preview, masked as before, with Who Sees It for
//   each part preselected by the organisation's policy (text and
//   diagnostics public, screenshot, logs, design and added files private;
//   an organisation's member private, perhaps forced). Send uploads the
//   report and its files resumably with progress, the duplicate key
//   grouping crashes; the issue's page is offered after. A report that
//   cannot go now waits in `reports/outbox` and is sent later. Help › My
//   Reports lists the user's reports with their status and replies, and
//   takes files for a report already sent (mitcad#7096). Not
//   signed in, the tracker's path is as it was, with Sign In… beside it.
// - Without an account (mitcad-cloud#36): Send Feedback's Send Without an
//   Account takes the form to MitCad Cloud without contacting it; at the
//   first Send one sentence says what is sent, then this computer's key is
//   made and registered (CloudController::registerInstallation) and the
//   report goes as that identity. Its replies and status changes are
//   notices without e-mail: read when the identity (or a sign-in) starts,
//   said in the status bar, and shown in My Reports, which marks them read.
//   The identity's Report Sent and My Reports open the report in MitCad
//   Cloud signed in (the one-time web link).
//
// For tests: MITCAD_TEST_LOG_URLS=1 logs the address instead of opening a
// browser (tools/ui-test-lib.sh sets it); MITCAD_TEST_CRASH=app or
// model-worker crashes the application once it shows (on the UI thread or
// on the model's worker thread), import-worker or render-worker that
// worker when it starts (main.cpp, RenderWorker.cpp); app-exception
// throws an exception nothing catches out of a slot (mitcad#773); on
// Windows app-, import-worker- and render-worker- with an end after it
// (app-fast-fail; crash::testEndRequested) end that process so.

#include <functional>
#include <optional>

#include <QByteArray>
#include <QImage>
#include <QJsonObject>
#include <QList>
#include <QObject>
#include <QPixmap>
#include <QPointer>
#include <QRect>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QUrl>

#include "report/RegionPicker.hpp"
#include "report/ReportDialogs.hpp"
#include "report/ReportText.hpp"

class QEventLoop;
class QFileSystemWatcher;
class QMainWindow;
class QTimer;

namespace mitcad::report {
struct CloudPreview;
class FeedbackDialog;
class ReportPreviewDialog;
} // namespace mitcad::report

namespace mitcad {

class CommandRegistry;
class RemoteTask;

class ReportCenter : public QObject {
  Q_OBJECT

public:
  struct Host {
    // True while an offer must wait (a job or an import runs).
    std::function<bool()> busy;
    // Runs `call` as a job on the model's worker thread (the test crash).
    std::function<void(std::function<void()> call)> onModelWorker;
    // A short message in the status bar.
    std::function<void(const QString&)> showHint;
    // Whether a design is open (not the empty Untitled one a window starts
    // with), and its file ("" for a design never saved), for Include the
    // design (mitcad#1795).
    std::function<bool()> designOpen;
    std::function<QString()> designFile;
    // A query of the model (an error or a busy model throws).
    std::function<QJsonObject(const QJsonObject&)> query;
    // Help › Open Log Folder (mitcad#1896): the session logs and crash
    // dumps, from the error reports and the unexpected end's notice.
    std::function<void()> openLogFolder;
    // The timeline marker the design's zip keeps (mitcad#2853): the one an
    // open edit restores (as the autosave writes it), -1 for the open one.
    std::function<int()> designMarker;
    // The window's own picture with the 3D view's frame in it and the
    // widgets over the view (mitcad#3961): Send Feedback on a Region's
    // picture when the screen's grab is blank or cannot be read; unset, the
    // window's grab.
    std::function<QPixmap()> windowPicture;
    // The file the open design was imported from and whether that import
    // had errors (mitcad#4670); an empty path for a design not made by an
    // import. Unset: none.
    std::function<report::ImportedFile()> importedFile;
  };

  ReportCenter(QMainWindow& window, Host host, QObject* parent = nullptr);

  // MitCad Cloud (mitcad#1961), set once the window's cloud controller
  // exists.
  struct CloudHooks {
    // The signed-in account's name; "" not signed in.
    std::function<QString()> account;
    // The service's address.
    std::function<QString()> service;
    // A core command on a thread of its own with the sign-in kept
    // (CloudController::runTask).
    std::function<RemoteTask*(const QJsonObject& command, std::function<void(const QJsonObject& answer)> done)> run;
    // File › MitCad Cloud › Sign In….
    std::function<void()> signIn;
    // The account is the app's own identity (a key sign-in).
    std::function<bool()> installation;
    // The account's kind ("installation", "ordinary").
    std::function<QString()> kind;
    // Makes and registers this computer's identity
    // (CloudController::registerInstallation).
    std::function<RemoteTask*(std::function<void(const QJsonObject& answer)> done)> registerInstallation;
    // Opens `next` (a path on the site) in MitCad Cloud signed in
    // (CloudController::openInCloud).
    std::function<void(const QString& next, std::function<void(bool opened, const QString& error)> done)>
        openInCloud;
  };
  void setCloud(CloudHooks hooks);
  // The account changed (a sign-in, the app's identity): its notices are
  // read and told in the status bar (mitcad-cloud#36), and an open Send
  // Feedback form follows it with its draft kept (mitcad#3295).
  void cloudAccountChanged();
  // The account's unread notices (replies to its reports) as last read;
  // 0 once My Reports has shown them (the Start page's cloud card).
  int unreadNotices() const { return m_unread; }

  // Help > Send Feedback (help.send_feedback).
  void registerCommands(CommandRegistry& registry);
  // Once the window shows: watches the crash folder and offers the reports
  // of crashes before this run.
  void startUp();
  // Whether startUp offers earlier crashes (not for --screenshot, which
  // asks nothing); before the window is made.
  static void setOfferEarlierCrashes(bool offer);

  // A recent action for reports (a command's id, a model command's name,
  // a save's failure, mitcad#4218; no design content): kept in memory and
  // by the crash handler.
  void noteAction(const QString& action);
  // The 3D view's OpenGL renderer and version, for the diagnostics.
  void setGraphics(const QString& renderer, const QString& version);

  // An error the window shows: an internal error when it looks like one
  // (report::isKernelCrashMessage), offered then.
  void errorShown(const QString& message);
  // An internal error: offered once per duplicate key and run.
  void internalError(const QString& context, const QString& message);

  // Help > Send Feedback. The form does not block the window (mitcad#2626:
  // the chat beside it takes input while Refine with AI runs); one form at
  // a time, a second Send Feedback brings it to the front ("Send Feedback:
  // the form is open already"). When the account changed since the form
  // opened (mitcad#3295), the form follows it in place with its draft kept
  // ("Send Feedback: the form keeps its draft for the account signed in
  // now"); only Cancel or closing the form discards a draft.
  void sendFeedback();
  // Help > Send Feedback on a Region (help.send_feedback_region, F9;
  // mitcad#2616): the overlay to drag the region on (RegionPicker.hpp),
  // then the picture of that region from the screens (FeedbackRegion.hpp;
  // on macOS without the Screen Recording permission, where the screen
  // cannot be read, or where it gives a blank picture (mitcad#3961: a
  // compositor, the 3D view drawn by the graphics card), the window's own
  // picture with the 3D view's frame, cropped to it) and the form for a
  // region (FeedbackStart::Region). A picture that is blank even then is
  // not attached: the form says the screenshot came out empty and offers
  // Try Again. Nothing while a modal dialog is open or a drag is under
  // way. Logs "Feedback region: picking", "Feedback region: WxH at the
  // window's (x, y)", "Feedback region image: WxH from <source>",
  // "Feedback region: the picture came out empty" and "Feedback region:
  // canceled (<why>)".
  void sendFeedbackOnRegion();

  // Refine with AI in Send Feedback (mitcad#2626), set once the window's
  // chat exists (agent/MainWindowChat.cpp).
  struct AiHooks {
    // The chat's agent takes a message now (ChatController::ready).
    std::function<bool()> ready;
    // The agent looked for once when the form's kind is first Wish, as the chat panel
    // does when it first opens.
    std::function<void()> lookFor;
    // The chat shown with the message, the agent's context and the form's
    // screenshot as a PNG ("" none).
    std::function<void(const QString& text, const QString& context, const QByteArray& screenshot)> ask;
    // The form is done (sent, canceled or closed): the chat goes again when
    // `ask` showed it.
    std::function<void()> done;
    // Where the chat is on the screen (null while hidden): the form moves
    // off it when Refine with AI shows it.
    std::function<QRect()> chatArea;
    // The open design's name ("" none), for the agent.
    std::function<QString()> design;
  };
  void setAi(AiHooks hooks);
  // The chat's agent changed (set up, signed in, busy): the open form's
  // Refine with AI follows it.
  void aiStateChanged();
  // live MCP's feedback_refine (MainWindow::mcpFeedbackRefine): whether
  // this window's Send Feedback form is open, and its fill; `error` in
  // words when refused, which fills nothing.
  bool feedbackFormOpen() const;
  QJsonObject refineFeedback(const QJsonObject& arguments, QString* error);
  // Help › My Reports (mitcad#1961).
  void showMyReports();
  // Sends the reports waiting in the outbox (signed in); `quiet`: no
  // message unless one was sent.
  void sendWaiting(bool quiet);
  // The reports waiting in the outbox.
  int waitingReports() const;
  // The window has closed and is about to be destroyed (mitcad#6498). While
  // this waits for MitCad Cloud in an event loop of its own (a report being
  // sent, the identity registered, the policy or a known issue read), the
  // wait ends now and `destroy` is called once it has returned: the dialogs
  // on its stack are the window's children. The report goes on without the
  // window (CloudController's destructor). False when nothing waits:
  // `destroy` is not called.
  bool leaveWaiting(std::function<void()> destroy);

  // Where crash reports go: MITCAD_CRASH_DIR, else "crashes" in the
  // user's local application data.
  static QString crashDirectory();
  // Before the window: the crash handler's folder, the environment that
  // tells the workers where it is and whose they are, and the Rust panic
  // hook's sink.
  static void prepareCrashReports();
  // The Rust panic hook's sink: a panic's message goes into the crash
  // report of the abort that follows it (also in the import worker).
  static void notePanics();
  // The issue tracker the reports go to (see above).
  static QString issueTracker();

signals:
  // The MitCad Cloud feedback policy's answer arrived (or failed).
  void cloudPolicyReady();
  // unreadNotices() changed.
  void noticesChanged();

private:
  struct Offer {
    QString kind;    // "crash", "worker-crash", "error", "ended" (the notice of mitcad#1896)
    QString message; // what the offer says happened
    report::Report report;
    QStringList files; // crash files the offer answers
  };

  // Send Feedback's form with `screenshot`, as `start` says;
  // `screenshotEmpty`: a region's picture that shows nothing (mitcad#3961),
  // not attached, with Try Again.
  void showFeedbackForm(const QImage& screenshot, report::FeedbackStart start, bool screenshotEmpty = false);
  // Where Send Feedback's form sends now and what MitCad Cloud offers it.
  report::FeedbackCloud feedbackCloud();
  // The open form follows the route as it is now when the account changed
  // since it opened or last followed (mitcad#3295: a sign-in or a
  // sign-out), its draft kept; nothing while its preview is open (the
  // preview reads the route itself), done when that is cancelled.
  void refreshFeedbackForm();
  // A region picked (global logical coordinates): its picture, then the form.
  void regionPicked(const QRect& region);
  // The form's Try Again on an empty region picture (mitcad#3961): the form
  // hidden with its draft while a region is picked again, then shown with
  // the new picture; shown again as it was when the pick is cancelled or
  // refused (restoreRegionForm).
  void pickRegionAgain(report::FeedbackDialog* form);
  void restoreRegionForm();
  void scanCrashes(bool atStart);
  // The last session ended unexpectedly (SessionLog::endedUnexpectedly, no
  // crash report of it): the notice, once per run (mitcad#1896).
  void offerEndedSession();
  void queue(const Offer& offer);
  void offerNext();
  bool showOffer(const Offer& offer);
  void showEndedNotice(const Offer& offer);
  report::Report crashReport(const report::CrashReport& crash, int earlier) const;
  // `crash`: a crash report's, whose Display platform line is the crashed
  // run's (mitcad#4344); null: this run's.
  QString diagnostics(const report::CrashReport* crash = nullptr) const;
  QString recentActions() const;
  // The preview, then the delivery; true when sent. `includeDesign`: with
  // the design's zip (mitcad#1795); `includeLogs`: with this session's and
  // the previous session's logs (mitcad#1896); `screenshotPrivate`: the
  // screenshot starts private in MitCad Cloud's Who Sees It (a region's,
  // mitcad#2616).
  // `imported`: the file the open design was imported from (mitcad#4670)
  // with the other files its import read, no path when the form did not
  // ask for it.
  bool previewAndSend(const report::Report& report, const QImage& screenshot, QWidget* parent,
                      bool includeDesign = false, bool includeLogs = false, const QStringList& files = QStringList(),
                      bool screenshotPrivate = false, const report::ImportedFile& imported = report::ImportedFile());
  // `designZip`: where the design's zip goes, "" for none; `sessionLogs`:
  // the session logs to attach (in the zip when there is one);
  // `importedFile`: the imported file (mitcad#4670), in the zip when there
  // is one, else copied into a folder of `reports` that Send opens.
  void deliver(const report::Report& report, const QImage& screenshot, QWidget* parent,
               const QString& logFile = QString(), const QString& designZip = QString(),
               const QStringList& sessionLogs = QStringList(), const QString& importedFile = QString());
  // Writes the design's zip at `path` with the report's Markdown, the
  // screenshot's file (when there is one), the log of this run, the
  // session logs given and the imported file (mitcad#4670, at
  // report::importedFileZipName).
  // `withRunLog`: the log of this run in it (not for MitCad Cloud, where
  // the logs have their own visibility).
  report::DesignZip writeDesignZip(const QString& path, const QString& markdown, const QString& screenshotFile,
                                   const QStringList& sessionLogs = QStringList(), bool withRunLog = true,
                                   const QString& importedFile = QString()) const;
  // MitCad Cloud (ReportCloud.cpp).
  bool cloudOn() const;
  QString cloudAccount() const;
  // The report goes to MitCad Cloud: an account, or Send Without an
  // Account chosen in the form.
  bool cloudRoute() const;
  bool cloudInstallation() const;
  // Send Without an Account at the first send: the sentence of what is
  // sent, then the identity registered with progress; true when it is.
  bool registerForReport(QWidget* parent);
  // The account's unread notices, said in the status bar (once per
  // account and run; My Reports shows them all).
  void checkNotices();
  // A report's page (its absolute address on the service) as a path for
  // the web link.
  QString servicePath(const QString& url) const;
  void resetCloudPolicy();
  // Asks the service for the feedback policy to use in the preview.
  void loadCloudPolicy(bool withoutAccount = false);
  // The policy, waited for a few seconds while it is asked; empty when the
  // service did not answer (Community's preselection then).
  QJsonObject cloudPolicy(bool withoutAccount = false);
  report::CloudPreview cloudPreview(const QStringList& files);
  // Runs `loop` until it quits; false when the window closed meanwhile,
  // after which nothing more is shown or asked.
  bool waitForCloud(QEventLoop& loop);
  // `imported` (mitcad#4670): an attachment of the design's part, private
  // always, sent as it is; an assembly with the other files of its import
  // (mitcad#7096) as one zip. False when the user went back to the form:
  // the files did not fit, or their packing was cancelled.
  bool deliverToCloud(const report::Report& report, const QImage& screenshot, QWidget* parent, const QString& logFile,
                      const QString& designZip, const QStringList& sessionLogs, const QStringList& files,
                      const report::ReportPreviewDialog& choices, const report::ImportedFile& imported);
  // Sends `command` with its progress and Cancel; the answer, none when the
  // window closed meanwhile (the report goes on without it). `windowFree`:
  // the window takes input meanwhile (an assembly's files take a while).
  std::optional<QJsonObject> sendToCloud(const QJsonObject& command, QWidget* owner, bool windowFree);
  void showCloudSent(const QJsonObject& sent, QWidget* parent);
  // The issue a duplicate key belongs to, when the user may see it
  // (feedback_known, waited for a few seconds); empty when none or offline.
  QJsonObject knownIssue(const QString& key);
  // A known issue in words for the offer ("This error is known: reported 19
  // times, being fixed.").
  static QString knownIssueText(const QJsonObject& known);
  static QString outboxFolder();
  // Where files added to a sent report keep how far their upload got
  // (mitcad#7096): `reports/added`.
  static QString additionsFolder();
  // The folder of the screenshots and design zips: `reports` in the local
  // application data.
  static QString reportsFolder();
  void markOffered(const QStringList& files);
  bool offersOn() const;

  QMainWindow& m_window;
  Host m_host;
  QStringList m_actions;
  QString m_renderer;
  QString m_glVersion;
  QFileSystemWatcher* m_watcher = nullptr;
  QSet<QString> m_seenFiles; // crash files already queued or ignored
  QSet<QString> m_seenKeys;  // internal errors offered this run
  QList<Offer> m_offers;
  QTimer* m_offerTimer = nullptr;
  bool m_offering = false;
  bool m_crashOfferedAtStart = false; // a crash of an earlier run is offered
  CloudHooks m_cloud;
  QJsonObject m_cloudPolicy;
  bool m_cloudPolicyAsked = false;
  bool m_cloudPolicyWaiting = false;
  bool m_cloudPolicyWithoutAccount = false;
  quint64 m_cloudPolicyRequest = 0;
  QTimer* m_waitingTimer = nullptr;
  bool m_sendingWaiting = false;
  // The loop waitForCloud runs now, what destroys the window after it, and
  // whether the window has closed (leaveWaiting).
  QEventLoop* m_cloudWait = nullptr;
  std::function<void()> m_destroyWindow;
  bool m_windowClosed = false;
  // Send Without an Account chosen in the open form (mitcad-cloud#36).
  bool m_withoutAccount = false;
  bool m_checkingNotices = false;
  QString m_noticesAccount; // the account whose notices were told
  int m_unread = 0;
  // The open Send Feedback form, and Refine with AI's hooks (mitcad#2626).
  QPointer<report::FeedbackDialog> m_feedbackForm;
  QString m_feedbackAccount; // the account the open form sends as ("" none)
  bool m_feedbackPreviewing = false; // the open form's preview is shown
  // The form closed while its preview was under way (mitcad#7095): nothing
  // more is shown or sent for it.
  bool m_feedbackClosed = false;
  // A report goes with an assembly's files (mitcad#7096): its form is
  // hidden, the window takes input, and no other form opens until it ends.
  bool m_sendingFiles = false;
  AiHooks m_ai;
  CommandRegistry* m_registry = nullptr; // the command's key (registerCommands)
  QPointer<report::RegionPicker> m_regionPicker; // while a region is picked
  // The form hidden while its region is picked again (mitcad#3961).
  QPointer<report::FeedbackDialog> m_regionRetry;
};

// Opens `url` in the browser; with MITCAD_TEST_LOG_URLS=1 (UI tests) only
// logs "Open URL (test, not opened): <url>".
void openExternalUrl(const QUrl& url);

} // namespace mitcad
