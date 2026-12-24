// SPDX-License-Identifier: MIT
#pragma once

// Automatic updates (mitcad#9, docs/updates.md): the check at start-up (at
// most once a day, unless turned off) and Help > Check for Updates; the
// notice of a newer release; with the user's consent the download, its
// verification, closing the windows (which ask to save) and the
// installation once Mitcad has quit, which starts the new version.
//
// One for the whole application (mitcad#1890): the update's state (an
// offer, a check or download under way, verified and waiting to install)
// and its row (UpdateRow) are the application's, every main window shows
// the same row, and closing a design's window keeps the download going
// while another window stays open. The last window asks before it drops a
// download under way (mayCloseLastWindow).
//
// Logs for the UI tests: "Update check: ...", "Update manifest: ...",
// "Update notice (<state>): <text> [<buttons>]", "Update row: in N
// window(s)", "Update download: N%", "Update verified: ...", "Update
// rejected: ...", "Update staged: ...", "Update installed: <from> -> <to>",
// "Update question: ...".

#include <functional>
#include <optional>

#include <QJsonObject>
#include <QObject>
#include <QPointer>
#include <QString>
#include <QWidget>

#include "TrialCloud.hpp"
#include "TrialOffer.hpp"
#include "UpdateClient.hpp"
#include "UpdateInstaller.hpp"

class QMainWindow;
class QTimer;
class QWidget;

namespace mitcad {

class CommandRegistry;
class UpdateRow;
struct ReleaseNotesList;

class UpdateController : public QObject {
  Q_OBJECT

public:
  // What the update needs of the application's windows.
  struct Host {
    // Closes every design's window as Quit does, each asking to save its
    // design's changes; true when they all closed.
    std::function<bool()> closeWindows;
    // Calls `call` once no window's model computes anything (a job's
    // progress dialog would otherwise be in the way of closing).
    std::function<void(std::function<void()> call)> whenIdle;
    // A trial version's channel (mitcad#5973).
    TrialCloud trialCloud;
  };

  // The application's one controller, made at the first call.
  static UpdateController& application();

  // The first window gives the host; later calls change nothing.
  void setHost(Host host);
  // Help > Check for Updates (help.check_updates) in a window's commands.
  void registerCommands(CommandRegistry& registry);
  // A window made: its bar under the toolbar, showing the update's row as
  // it is. The first window's also starts the updates: what an update just
  // installed did, and the automatic check when it is due.
  void attach(QMainWindow& window);
  // Help > Check for Updates, and the button of Preferences › Updates
  // (mitcad#3838), which gives the channel the page shows: that check alone
  // asks on it, whatever channel is saved, and nothing is saved by it.
  // A check or a download under way is shown instead of a new check.
  void checkNow(std::optional<UpdateSettings::Channel> channel = std::nullopt);
  // The last design's window asks before it closes (Quit or Close): a
  // download under way is not dropped silently. MitCad says it is still
  // downloading and offers to keep going (the window stays open, false) or
  // to stop it (true). A verified update waiting to install is staged, so
  // that it installs once MitCad has quit (true); a check is stopped.
  bool mayCloseLastWindow(QWidget* window);
  // The UI test driver's step update-fake-offer (mitcad#1890): from now
  // on the updates offer the tests' fake release, MitCad 999.0.0, without
  // a request and installable whatever the installation; its download
  // takes `seconds` in steps and is then neither verified nor installed.
  // Only the test driver (MITCAD_TEST_INPUT) calls it.
  void useTestFakeOffer(int seconds);

  // The row every window shows (the unit tests read it).
  UpdateRow& row() { return *m_row; }

private:
  enum class State { Idle, Checking, Downloading, Installing };

  explicit UpdateController(QObject* parent = nullptr);

  void startUp();
  // `channel`: a manual check's own channel (checkNow), else the saved one.
  void check(bool manual, std::optional<UpdateSettings::Channel> channel = std::nullopt);
  void onChecked(const UpdateOffer& offer);
  void onFailed(const QString& message);
  void offer(const UpdateOffer& offer);
  void install();
  void onProgress(qint64 received, qint64 total);
  void onDownloaded(const QString& path);
  // The verified download replaces the installation once Mitcad has quit.
  void finish(const QString& path);
  void cancelDownload();
  // Release Notes (mitcad#4362): the notes of every release since the
  // installed version in a window when the offer is more than one release
  // above it, else (or when the list cannot be read) the offer's page.
  void showReleaseNotes();
  void onReleaseNotesRead(const QString& json);
  void openReleasePage();
  void showNotesWindow(const ReleaseNotesList& list, QWidget* parent);
  // A trial version's updates (mitcad#5973, UpdateControllerTrial.cpp).
  bool trial() const;
  TrialNoticeContext trialContext() const;
  void checkTrial(bool manual);
  void onTrialManifest(const QJsonObject& answer);
  // The releases' check after the channel's: its offer, null when it failed.
  void onTrialRelease(const UpdateOffer* release);
  void showTrialNotice(const TrialNotice& notice);
  void skipTrial();
  void showTrialNotes();
  void onTrialAction(const QString& id);
  void installTrial();
  // The one question before untested builds, then the consent and the file.
  bool askUntested();
  void consentAndLink();
  void linkTrial(bool consented);
  // Shows why the channel gave nothing and ends the install; false for an
  // answer that is "ok".
  bool trialRefused(const QJsonObject& answer);
  bool installable() const;
  bool canInstall() const;
  // The tests' fake offer (useTestFakeOffer).
  bool fake() const;
  void fakeStep();

  Host m_host;
  Installation m_installation;
  UpdateClient* m_client = nullptr;
  UpdateRow* m_row = nullptr;
  bool m_started = false;
  State m_state = State::Idle;
  bool m_manual = false;
  UpdateOffer m_offer;
  // The tens of percent last logged ("Update download: N%").
  int m_loggedTenths = -1;
  // The verified download waiting to install (State::Installing).
  QString m_verified;
  // The windows close to install: the last one does not ask.
  bool m_closingToInstall = false;
  // The last window's question is open: the install waits for its answer.
  bool m_asking = false;
  QTimer* m_fakeTimer = nullptr;
  qint64 m_fakeReceived = 0;
  int m_fakeSeconds = 0;
  // Release Notes clicked: the offer's page and the window clicked in, kept
  // while the list is read; the window of the notes, while it is open.
  QString m_notesPage;
  QPointer<QWidget> m_notesParent;
  QPointer<QWidget> m_notesWindow;
  // A trial's check as answered, the answers of an earlier or cancelled one
  // told apart by their number, and whether the row offers the release
  // alone.
  TrialCheck m_trial;
  int m_trialRun = 0;
  bool m_trialReleaseOnly = false;
};

} // namespace mitcad
