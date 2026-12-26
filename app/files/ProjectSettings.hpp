// SPDX-License-Identifier: MIT
#pragma once

// File > Project Settings (mitcad#89, section 6): everything about a Local
// or Git project in one place (the git-shared kind, ProjectState::Kind::Cloud
// in code, is named Git for the user since mitcad#2628). Changes apply at
// once.
//
// - The display name the Projects panel shows on this computer (mitcad#152;
//   `local.name`, .mitcad/local/name.json; empty: a Git project's
//   repository address, github.com/owner/repository, else the folder's
//   name; never renames anything).
// - The folder, the Storage as one control of Local, Git and, while it is
//   on, MitCad Cloud (mitcad#2628; ProjectStorage.hpp): Local -> Git, the
//   Git Remote section and Share, which sends the whole history; Git ->
//   Local, Stop Syncing, the remote removed; Local or Git -> MitCad Cloud,
//   the move to MitCad Cloud (Move Project to MitCad Cloud's card and checks,
//   after the dialog closed). The address with Change... and Open in
//   Browser, the state with Sync Now.
// - For everyone in the project (the marker, recorded as a version and
//   sent): edit locks (idle time, poll interval) and live updates (a
//   broker and a topic prefix).
// - On this computer (.mitcad/local and the repository's configuration):
//   the author, sending each version at once, how often the remote is
//   checked, live updates here.
//
// The edit locks and live updates themselves are the lock controller's
// (a later change): the dialog reads and writes their settings and calls
// the hooks below.

#include <functional>

#include <QJsonObject>
#include <QString>

class QWidget;

namespace mitcad {

struct ProjectSettingsHost {
  // The project's kind or address changed (shared, stopped syncing, a new
  // address): the window's project and indicator follow.
  std::function<void()> projectChanged;
  // Stops the project's running remote work before work that changes its
  // remote; false (said) while a sync runs.
  std::function<bool(const QString& why)> settle;
  // A version was recorded (the shared settings): sent as a saved one is.
  std::function<void()> versionRecorded;
  // Sync Now (after the dialog closed) and Open in Browser.
  std::function<void()> sync;
  std::function<void()> openInBrowser;
  // The project's sync state for the Status row ("Up to date, last sync
  // 10:42").
  std::function<QString()> status;
  // Hooks of the lock and live-update controller: before the project stops
  // syncing (this session's lock refs released, live updates stopped), and
  // after the project's settings changed (project_settings' answer).
  std::function<void()> stoppingSync;
  std::function<void(const QJsonObject& settings)> settingsChanged;
  // Test of a broker (connect, subscribe, publish once under the prefix);
  // empty: the Test button is off.
  std::function<void(QWidget* parent, const QString& broker, const QString& prefix)> testBroker;
  // Whether the Cloud project's remote accepts Mitcad's lock refs
  // (lock_probe, once per remote): `done` gets it unless `context` is gone;
  // a remote that does not disables the Edit locks row with the message.
  std::function<void(QObject* context, std::function<void(bool accepted, const QString& message)> done)> probeLocks;
  // Remove Project... (mitcad#1562), after the dialog closed: the folder
  // stops being a project and keeps its designs (the host confirms it);
  // empty: no such button.
  std::function<void()> removeProject;
  // The Storage's MitCad Cloud choice (mitcad#2628): the project moved to
  // MitCad Cloud after the dialog closed (Move Project to MitCad Cloud's
  // card and checks); empty while MitCad Cloud is off, which hides the
  // choice.
  std::function<void()> moveToMitCadCloud;
  // A MitCad Cloud project's Sharing (mitcad#2628): Rights… (who has access
  // and why) over the dialog; empty: no Rights… button.
  std::function<void(QWidget* parent)> rights;
};

// The dialog for the project in `root` (a project with versions): the
// window's current project, or another one of the Projects panel, whose
// host then refreshes the panel.
void showProjectSettings(QWidget* parent, const QString& root, const ProjectSettingsHost& host);

// The name the project in `root` (Local or Git) is shown by on this
// computer, the dialog's Display name ("" the default name comes back):
// written by the dialog and by the Start page's Rename… (mitcad#6695).
// set_project_settings' answer, with the core's `error` when refused.
QJsonObject setProjectDisplayName(const QString& root, const QString& name);

// Project Settings of a MitCad Cloud project's working copy (mitcad#2628):
// its folder, the Storage (MitCad Cloud; a MitCad Cloud project is not
// moved back here, so Local and Git are off), where it is in MitCad Cloud
// (`space`), and its Sharing with Rights… (`host.rights`), which File ›
// MitCad Cloud › Rights… was. `name` is the project's shown name.
void showMitCadCloudProjectSettings(QWidget* parent, const QString& root, const QString& name, const QString& space,
                                    const ProjectSettingsHost& host);

// What a project's check_minutes setting means: the interval in minutes (0:
// never), the application's default when unset.
struct ProjectSync {
  bool sendAtOnce = true;
  int checkMinutes = 10;
  // Get newer versions automatically (mitcad#2348).
  bool takeNewer = true;
};
// The sync settings of the project in `root` on this computer, with the
// application's defaults for what it does not set.
ProjectSync projectSync(const QString& root);
// The same from a `project_settings` answer, over `defaults` (the
// application's): for a thread that read the answer itself.
ProjectSync projectSyncOf(const QJsonObject& settings, ProjectSync defaults);

} // namespace mitcad
