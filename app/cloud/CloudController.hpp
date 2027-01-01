// SPDX-License-Identifier: MIT
#pragma once

// MitCad Cloud projects in a document window (mitcad#1957): the sign-in,
// the current working copy's uploads, the open design's edit lock and the
// live events, after the MitCad Cloud design's app journey:
//
// - Sign-in (A1): File › MitCad Cloud › Sign In…; the refresh token is kept
//   in the system keychain (QtKeychain, service "MitCad Cloud", one entry
//   per service address) and resumed at the next start; every rotated
//   token the core hands back replaces it.
// - Saves (A4): a save in a MitCad Cloud project is written locally at
//   once and queued; the upload runs on a thread of its own, again after
//   each save, every minute while saves wait, and on Retry Uploads Now.
//   The project indicator says "Uploading…", "Saved to MitCad Cloud 14:02",
//   "Offline: 3 saves wait". Each save also writes the project's picture
//   `.mitcad/preview.png` when it changed (mitcad#2357, CloudPreview.hpp),
//   which goes with the same upload.
// - A save that lost its race, a file deleted or no longer editable (A5)
//   asks the whole file's choice; a full storage (A8) keeps the save local
//   and says so in the band, after why the design is read-only if it is.
// - Edit locks (A6): a design opened with the Editor right takes its lock
//   when nobody holds it and renews it while open; held by someone else,
//   or with the Reader right only, the window is read-only and the band
//   says why with Ask to Edit / Open a Copy; a request to the holder shows
//   Let … Edit / Not Now; a lock that frees is told live.
// - Linked files without access (A7): the band says that components come
//   from files the user cannot open (shown as saved, not updated).
// - Live events: the service's WebSocket (core/cloud), polled here; a new
//   version of an open design without local changes is taken at once.
//
// - The app as an identity (mitcad-cloud#36): "Send without an account"
//   registers a key made on this computer (registerInstallation); the key
//   is kept in the keychain under "<address> installation key" (one per
//   service address, MITCAD_TEST_KEYCHAIN=off: for the run only) and signs
//   in at the next start when no sign-in is kept. Such a session sends
//   reports and reads their replies, nothing else: signedIn() stays false
//   for projects, reportAccount() names it. A key the service no longer
//   knows (a reinstall elsewhere, the account deleted) is forgotten.
// - Open in MitCad Cloud (openInCloud): the one-time web link, opened in
//   the browser signed in.
// - Off until turned on (mitcad#2322, CloudConsent.hpp): while
//   cloudEnabled() is false nothing here reaches the service or reads a
//   session from the keychain; a working copy opened then is a local
//   folder with the note "MitCad Cloud is off" in the project indicator.
//   The one exception, once: on the first start where cloud/enabled was
//   never written the keychain is asked (read only, no network) whether a
//   refresh token or an app key is kept for the service; one that is
//   turns it on (the cloud branch's test builds keep it), none writes it
//   off.
//   Turning it on is the one step that connects: signIn() while off (Turn
//   On MitCad Cloud…, Preferences, the start page) is the sign-in in the
//   browser, and the terms are accepted with it (setCloudEnabled(true)
//   once it succeeds); a sign-in that does not finish leaves it off. The
//   app's own identity registered while off (Send Without an Account)
//   connects too. After that the kept sign-in or key resumes silently at
//   each start.
//   Signing out and turning off are one thing: signOut() revokes the
//   sign-in (sign_out), removes the refresh token and turns the cloud off.
//   Turned off from elsewhere (another window, Preferences): this computer
//   is signed out here (the tasks cancelled, the session forgotten, the
//   refresh token removed from the keychain), the uploads, lock and live
//   events stopped and the band hidden. A sign-in that ends (sign_in_ended
//   from resume or any call: the service signed this computer out, or a
//   refresh was refused) turns it off with a status line. In every case
//   the app's own key stays in the keychain, so that the reports it sent
//   stay linked to it; it resumes only once the cloud is on again.
//
// Logs "Cloud: …", "Cloud band: <text> [<buttons>]" and the band buttons'
// places ("Cloud band <button> at x,y") for the UI tests; never tokens,
// keys or the web link.

#include <functional>

#include <QHash>
#include <QImage>
#include <QJsonObject>
#include <QMap>
#include <QObject>
#include <QPointer>
#include <QSet>
#include <QString>

#include "../files/Projects.hpp"

class QMainWindow;
class QTimer;
class QToolBar;

namespace mitcad {

class CloudActivity;
class CloudBand;
class CloudCommunity;
class CloudSpaces;
class ProjectIndicator;
class RemoteTask;

class CloudController : public QObject {
  Q_OBJECT

public:
  struct Host {
    // The open design has unsaved changes.
    std::function<bool()> modified;
    // The status bar's message, red when `error`.
    std::function<void(const QString& message, bool error)> status;
    // Opens `design` ("" the project's last or first) of the working copy
    // at `root` as the window's project.
    std::function<void(const QString& root, const QString& design)> openWorkingCopy;
    // Reads the open design again from its file (a newer version taken).
    std::function<void(const QString& path)> reload;
    // The window turned read-only or editable.
    std::function<void()> readOnlyChanged;
    // Save as Copy… (Open a Copy of a design someone else edits).
    std::function<void()> saveAsCopy;
    // The window's project now (its folder, its kind).
    std::function<ProjectState()> project;
    // Whether a window has the design file `path` open (its edit lock is
    // that window's, not an upload's to release).
    std::function<bool(const QString& path)> designOpen;
    // Finish Edit in Place, asking about unsaved changes: the band's button
    // when someone asks for the edit lock the mode holds.
    std::function<void()> finishInPlace;
  };

  CloudController(QMainWindow& window, ProjectIndicator& indicator, Host host, QObject* parent = nullptr);
  ~CloudController() override;

  // The band under the toolbar ("cloudBar"); the sign-in kept in the
  // keychain is resumed while MitCad Cloud is on (else the migration's
  // one-time question, above).
  void startUp();

  // MitCad Cloud is on as this window follows it (CloudConsent).
  bool enabled() const { return m_enabled; }
  QString service() const { return m_service; }
  // Signed in for projects (OAuth): not the app's own identity.
  bool signedIn() const { return !m_account.isEmpty() && !m_installation; }
  const QString& accountName() const { return m_account; }
  // The account reports go to: a sign-in's or the app's own identity's
  // ("" none).
  QString reportAccount() const { return m_account; }
  // The session is the app's own identity (a key sign-in).
  bool installation() const { return m_installation && !m_account.isEmpty(); }
  // The account's kind: "installation", or "ordinary" once an e-mail
  // address or GitHub was added on the web ("" not signed in).
  const QString& accountKind() const { return m_kind; }

  // "Send without an account" (mitcad-cloud#36): makes this computer's key
  // and registers it; `done` gets the answer (its error in words with
  // cloudErrorText) once the identity is signed in. The task is returned
  // for its progress.
  RemoteTask* registerInstallation(std::function<void(const QJsonObject& answer)> done);
  // Open in MitCad Cloud: the one-time web link to `next` (a path on the
  // site, "" the account's page) opened in the browser, signed in; `done`
  // with whether it opened (and the failure in words).
  void openInCloud(const QString& next, std::function<void(bool opened, const QString& error)> done);

  // File › MitCad Cloud. While off, signIn() is Turn on MitCad Cloud (the
  // connecting sign-in, above); signOut() also turns the cloud off.
  void signIn();
  void signOut();
  // Signed in for projects, or made so by the sign-in this run already has
  // for this window's service (the core's `session`, no network): another
  // window's sign-in, which a window opened after it does not know until
  // its own resume ends (or never, with the keychain off in the UI tests).
  // MitCad links ask it before they ask to sign in (mitcad#2403).
  bool signedInThisRun();
  // The sign-in kept in the keychain is still being resumed (its keychain
  // read or the service's answer pending): signedIn() may turn true
  // shortly. resumeEnded() follows. A MitCad link that starts MitCad waits
  // for it before it asks to sign in (mitcad#2458).
  bool resumingSignIn() const { return m_resumingSignIn; }
  void openFromCloud();
  // New Project in MitCad Cloud's dialog, where the Start page's add card
  // cannot show (it signs in first).
  void newProject();
  // Move Project to MitCad Cloud… (mitcad#2467): the local project `name`
  // was moved by the Start page's add card in its move form (mitcad#2486,
  // CloudSpaces::moveLocal) into `where` ("My public projects › Garden").
  // As one project (`answer` its create_project answer): its working copy
  // opens and the band of the window that opens it says where it went,
  // with View on the Web. As a project per folder (`made` projects in a
  // folder named `name`, `answer` empty): the status bar says where they
  // went. A failure of the tags (`tagsError`) is said with it.
  void projectMoved(const QString& name, const QString& where, bool publicCopy, int made, const QJsonObject& answer,
                    const QString& tagsError);
  // The name the Projects panel shows for the local project at `root`: its
  // display name set in Project Settings, else its default (a git remote's
  // address without the scheme, else the folder's name).
  static QString shownProjectName(const QString& root, const QString& remoteUrl);
  // Publish Design to MitCad Cloud… (mitcad#2470): a copy of the saved
  // design file `design` became the MitCad Cloud project `project` of its
  // own, named `name`, in `where` ("My public projects › Garden"), by the
  // Start page's add card (mitcad#2480, CloudSpaces::publishDesign); the
  // design, its folder and its project stay as they are and stay open. The
  // band of this window then says where the copy is, with View on the Web;
  // a failure of its tags (`tagsError`) goes to the status bar. Published
  // in one go (mitcad#2487): with its `publication` in the gallery the
  // band says so and View on the Web opens the publication's page; a
  // refused one (`publishError`) is said in the status bar, the copy left a
  // draft for the project card's Publish… to try again. `saved`: an
  // untitled design (owner 26.11.2026) that the window then saved in the
  // new project, which its band and status say instead of a copy.
  void designPublished(const QString& design, const QString& name, const QString& where, bool publicCopy,
                       const QJsonObject& project, const QString& tagsError, const QJsonObject& publication = {},
                       const QString& publishError = QString(), bool saved = false);
  void showRights();
  void retryNow();
  void pullNow();
  // File › Project › Open in Browser (mitcad#2628): the current project's
  // page in MitCad Cloud, signed in through a one-time link where it can.
  void openProjectPage();

  // The window's project and design. A design that leaves the window which
  // stays open (mitcad#6925) releases its edit lock as windowClosing does,
  // and takes its band and read-only state with it: another design shown, a
  // project other than its own, or designClosed, an untitled design in its
  // place (the last design closed to the Start page).
  void projectChanged(const ProjectState& project);
  void designShown(const QString& path);
  void designClosed();
  // A save of `path`, queued and uploaded. `picture`: the 3D view for the
  // project's `.mitcad/preview.png` (mitcad#2357, CloudPreview.hpp; null:
  // none), made into its PNG and written on a thread when it changed; the
  // upload waits for it, so the picture goes with the save. Logs "Cloud:
  // preview written: .mitcad/preview.png (<w> x <h>, <n> kB), <n> waiting",
  // "Cloud: preview unchanged" or "Cloud: preview not written: <why>".
  // `over`: the SHA-256 of what the file was when the window last compared
  // it before the write, of a missing file what the window opened or last
  // saved (mitcad#7035); "": not compared. A newer version an update put
  // there since is not taken for the save's own: the upload asks
  // (mitcad#6895). Returns what the user was told when the save could not be
  // queued ("" otherwise).
  QString designSaved(const QString& path, const QImage& picture = QImage(), const QString& over = QString());
  // Whether `path` is in this window's MitCad Cloud project, so that
  // designSaved queues it.
  bool holds(const QString& path) const;
  // Designs written into the MitCad Cloud working copy at `root` without
  // opening them (Duplicate Design, mitcad#6254; `paths`: the linked ones
  // it brings along first, mitcad#6383): queued and uploaded in that order;
  // this window's project as designSaved does. Also a design of another
  // project that this window wrote (MainWindow::uploadWrittenDesign):
  // `over` as in designSaved, with one path; the answer as there. A save
  // there that needs a choice is said in the status bar: that project's own
  // window asks.
  QString designsAdded(const QString& root, const QStringList& paths, const QString& over = QString());
  // The working copy whose picture a save of `path` writes: this window's
  // MitCad Cloud project while MitCad Cloud is on ("" any other project or
  // file, cloudpreview::rootFor).
  QString previewRoot(const QString& path) const;
  // The window closes: the design's lock is released, by a task of the
  // application's own that the window does not wait for (mitcad#6469), after
  // an upload still under way. The destructor leaves that upload, and the
  // other work on the working copy, to end by itself too (mitcad#6484), and
  // so every other task (mitcad#6498): a report, a registration, a copy of a
  // Community project and a sign-out go on, the rest is stopped.
  void windowClosing();
  // What came of work a closed window left, in the status bar of a window
  // still open (the active one first); nothing without one.
  static void tellOpenWindow(const QString& text, bool warning);

  // A link of the open design (its path as saved) to a file of the project
  // the user cannot read (A7).
  bool linkWithoutAccess(const QString& link) const;

  // Another design written from this window (mitcad#6900): a linked design
  // edited in place without a tab of its own, or one the Bill of Materials
  // of the project sets a cell of. holdLock takes its edit lock as its own
  // tab does and holds it, renewed as the window's own, until releaseHeld.
  // Not `allowed`, with `refusal` in words ("" canceled), when someone else
  // holds it or the user can only read the design. Allowed without a lock
  // where a design opens without one: outside a MitCad Cloud project, not
  // uploaded yet (the lock its first upload takes is then kept), signed out,
  // or the service out of reach (then asked for again at each renewal). It waits for the answer, with a dialog that
  // Cancel ends. A request for a lock held for Edit in Place shows in the
  // band; a lock someone took over is said in the status bar. Logs "Cloud:
  // holds the edit lock of <file> for Edit in Place" (or "the Bill of
  // Materials"), "Cloud: <file> not taken for ...: <why>" and "Cloud:
  // released the edit lock of <file> taken for ...".
  enum class LockUse { EditInPlace, BillOfMaterials };
  struct WriteLock {
    bool allowed = true;
    QString refusal;
  };
  WriteLock holdLock(const QString& path, LockUse use);
  // Released after the work under way on the working copy, such as the
  // upload of what was saved; nothing when this window holds none for `use`
  // (the list may set a design that is edited in place, whose lock stays).
  void releaseHeld(const QString& path, LockUse use);
  // Why the designs `files` (absolute paths) of the working copy at `root`
  // cannot be set from the Bill of Materials, by path, those that can be
  // left out: someone else holds the edit lock, or the user can only read
  // them. Asks the service once per design, with a dialog that Cancel ends;
  // out of reach, only the user's right counts.
  QHash<QString, QString> readOnlyDesigns(const QString& root, const QStringList& files);

  bool isReadOnly() const { return !m_readOnlyReason.isEmpty(); }
  const QString& readOnlyReason() const { return m_readOnlyReason; }

  // A core command (reference/documents.md "MitCad Cloud") on a thread of its own,
  // the sign-in kept: its rotated refresh token stored, an ended sign-in
  // shown. `done` gets its answer on the UI thread; the task is returned
  // for its progress and Cancel (Help › Send Feedback, mitcad#1961).
  RemoteTask* runTask(const QJsonObject& command, std::function<void(const QJsonObject& answer)> done);

  // The community's gallery and Copy to My Projects (mitcad#2335,
  // CloudCommunity.hpp): made on first use, its commands run here (nothing
  // sent while off), a copy opened as the window's project.
  CloudCommunity* community();

  // The account's spaces for the Start page's groups (mitcad#2336,
  // CloudSpaces.hpp): made on first use, its commands run here (nothing sent
  // while off or without an account), what it fetched forgotten when the
  // cloud turns off.
  CloudSpaces* spaces();

  // The account's activity for the Start page's MitCad Cloud card
  // (mitcad#2347, CloudActivity.hpp): made on first use, its commands run
  // here (nothing sent while off or without an account), what it read
  // forgotten when the cloud turns off or the account signs out.
  CloudActivity* activity();

signals:
  // Signed in or out, the app's identity included (the reports' notices
  // are read then).
  void accountChanged();
  // This window's MitCad Cloud turned on or off (also under
  // MITCAD_TEST_CLOUD_ENABLED, which keeps the preference's own answer).
  void enabledChanged(bool on);
  // The kept sign-in's resume ended, signed in or not (resumingSignIn).
  void resumeEnded();
  // A new notice or activity entry of the account came on the live events
  // (`notification.created`, mitcad#2347; heard while a design of a cloud
  // project is open).
  void notificationArrived();

private:
  // A task of the core; `done` gets its answer on the UI thread. The
  // answer's rotated refresh token is stored first.
  // While off it answers "MitCad Cloud is off" without sending, unless
  // `connecting`: the step that connects (the app's identity registered)
  // or the sign-out's revocation right after turning off.
  // `queue`: the version queue the task waits in ("" the command's own,
  // writtenCopy).
  RemoteTask* run(const QJsonObject& command, std::function<void(const QJsonObject& answer)> done,
                  bool connecting = false, const QString& queue = QString());
  // run() waited for, under a progress dialog `label`. Canceled there, the
  // answer has the class "cancelled" and `late` gets the task's own when it
  // comes.
  QJsonObject ask(const QJsonObject& command, const QString& label, const QString& queue,
                  std::function<void(const QJsonObject& answer)> late);
  // Waits, under a progress dialog `label` once it takes longer, until
  // `completed`; false when it was canceled first.
  bool waitUntil(const std::function<bool()>& completed, const QString& label);
  void keepSession(const QJsonObject& answer);
  void storeToken(const QString& token);
  void resume();
  // The kept sign-in's resume over (resumingSignIn false, resumeEnded).
  void endResume();
  // MitCad Cloud turned on or off (CloudConsent::enabledChanged).
  void followConsent(bool on);
  // Turned off: signed out on this computer, everything stopped.
  void stopAll();
  // The first start without cloud/enabled: a sign-in or an app key kept
  // in the keychain turns it on (mitcad#2322).
  void migrate();
  // The connecting step succeeded: on, recorded and told.
  void connected();
  // The sign-in ended (sign_in_ended): off, with a status line.
  void signedOutElsewhere();
  // The app's own key: kept in the keychain ("" removes it), and the
  // sign-in with it at the start.
  void storeInstallationKey(const QString& key);
  void resumeInstallation();
  void setAccount(const QJsonObject& account, bool installation = false);
  QJsonObject withRoot(QJsonObject command) const;

  // The project's picture written on a thread, queued when it changed,
  // then the upload (designSaved).
  void savePreview(const QString& root, const QImage& picture);
  void upload();
  // The edit locks an upload took for designs open in no window
  // (`uploaded`'s `locks`), released: a linked design saved from the design
  // that links it has no window to do it (mitcad#6898).
  void releaseUploadLocks(const QString& root, const QJsonObject& uploaded);
  void afterUpload(const QJsonObject& answer);
  void askChoices();
  void setStatus(const QJsonObject& status);
  void refreshStatus();
  void updateIndicator();
  // A window closed while an upload, an update or a choice ran in this
  // working copy left it to end by itself (mitcad#6484): this window's own
  // tasks wait for it in the copy's queue, and once it has ended the state
  // is read again, and the design when its file was replaced.
  void followLeftTasks();
  void leftTaskEnded(const QJsonObject& answer);

  // The design leaves the window: its lock released, all that is known of
  // it forgotten (the band is the caller's).
  void letDesignGo();
  // Whether a window shows `design` now.
  static bool shownInWindow(const QString& design);
  // An upload stored saves of designs closed meanwhile, which took their
  // locks again: released.
  void releaseSent(const QString& root, const QJsonObject& answer);
  void checkLock();
  void showLock(const QJsonObject& answer);
  // The answer about the lock of `design` of the working copy `root`: shown
  // while the design is, else a lock it gave is released.
  void showLockOf(const QString& root, const QString& design, const QJsonObject& answer);

  // An edit lock held for another design than the window's (holdLock).
  struct HeldLock {
    QString root;   // its working copy
    QString fileId; // its file, for the live events
    LockUse use = LockUse::EditInPlace;
    bool mine = false; // the service said so; false: not reached yet, or lost
    QString holder;    // who has it instead, as told to the user
    QJsonObject state; // the service's LockState while `mine`
  };
  // The working copy `file` is in: this window's or another one ("" none,
  // or MitCad Cloud is off).
  QString workingCopyOf(const QString& file) const;
  // The window's controller that holds `file` with holdLock (null none).
  static CloudController* holderOf(const QString& file);
  // Every held lock asked for again: its renewal, and the way one that was
  // out of reach is taken.
  void renewHeld();
  void heldAnswered(const QString& file, const QString& root, const QJsonObject& answer);
  // The lock is the held design's: a renewal, an event or an upload that
  // took it said so. Then the one that someone else has.
  void heldTaken(HeldLock& held, const QString& file, const QJsonObject& state);
  void heldLost(const QString& file, const QString& holder);
  void pollEvents();
  void handleEvent(const QJsonObject& event);
  void updateBand();
  void bandClicked(const QString& button);
  void setReadOnly(const QString& reason);

  QMainWindow& m_window;
  ProjectIndicator& m_indicator;
  Host m_host;
  QToolBar* m_bar = nullptr;
  CloudBand* m_band = nullptr;
  QTimer* m_eventsTimer = nullptr;
  QTimer* m_retryTimer = nullptr;
  QTimer* m_renewTimer = nullptr;
  QList<QPointer<RemoteTask>> m_tasks;

  bool m_enabled = false;
  bool m_resumingSignIn = false;
  // The window's project as last told (a working copy while the cloud is
  // off keeps its note).
  ProjectState m_project;
  QString m_notedRoot; // the working copy the off note was shown for
  QString m_service;
  QString m_account;
  QString m_accountId;
  QString m_kind;
  bool m_installation = false;
  // The app's own key for this run (it signs in again after a sign-out).
  QString m_installationKey;
  qint64 m_generation = 0;
  bool m_signInEnded = false;

  QString m_root;      // the current MitCad Cloud working copy ("" none)
  QString m_projectId; // its project (or its lone file's id)
  QJsonObject m_status;
  bool m_uploading = false;
  bool m_uploadAgain = false;
  int m_uploadPercent = -1;
  bool m_choosing = false;
  QSet<QString> m_quotaDismissed;

  QString m_design;     // the shown design's path in the working copy ("" none)
  QString m_designFile; // its file id
  QString m_role;       // the user's role on it
  QJsonObject m_lock;   // its lock state (the service's LockState)
  bool m_lockMine = false;
  bool m_asked = false;          // Ask to Edit was sent
  QString m_finishedBy;          // the holder who just released it
  QStringList m_linkedNoAccess;  // linked files the user cannot read
  QString m_readOnlyReason;
  QString m_letButton; // the band's "Let … Edit" while a request is shown
  QMap<QString, HeldLock> m_held; // holdLock's, by the design's path
  QTimer* m_heldTimer = nullptr;
  QString m_heldAsked; // the held design whose request the band shows ("" none)
  bool m_movedShown = false; // the band shows a moved project's notice (mitcad#2467)
  // A design published from this window (mitcad#2470): the band's notice
  // ("" none) and its project's page, until Dismiss.
  QString m_publishedText;
  QString m_publishedPage;
  bool m_publishedShown = false; // the band shows it
  CloudCommunity* m_community = nullptr; // community(), made on first use
  CloudSpaces* m_spaces = nullptr;       // spaces(), made on first use
  CloudActivity* m_activity = nullptr;   // activity(), made on first use
};

} // namespace mitcad
