// SPDX-License-Identifier: MIT
#pragma once

// What an ordinary launch does (mitcad#3546, GitHub mitcad/Mitcad#1198;
// app/COMMANDS.md "Start action"): Preferences › General › Start action,
// the setting documents/startAction (GeneralSettings::startAction). The
// Start page shows at the launch as before (MainWindow::
// showStartPageAtLaunch); once the window shows and the recovery question
// is done, the choice runs once through the window's own document actions
// (MainWindow::runStartActionAtLaunch): Show Start page (the default) does
// nothing more, New design runs the Start page's New Design, Open last
// design opens the newest native design of File › Open Recent as Open
// Recent does, and Browse for a file opens the system file dialog of
// Open…'s This computer. Whatever it cannot do (no recent design, the last
// one gone, the dialog canceled, an open that fails) leaves the Start page.
// A file or a link the launch opens, and recovery, come first: the choice
// does not run then. Plain Qt Core.

#include <optional>

#include <QList>
#include <QString>
#include <QStringList>

namespace mitcad {

enum class StartAction { StartPage, NewDesign, OpenLastDesign, BrowseForFile };

// The choices in Preferences' order, the default first.
QList<StartAction> startActions();
// The stored id ("start_page", "new_design", "open_last_design", "browse":
// GeneralSettings::startActionIds()), and back (none for another text).
QString startActionId(StartAction action);
std::optional<StartAction> startActionFromId(const QString& id);
// The choice as Preferences shows it (sentence case): Show Start page, New
// design, Open last design, Browse for a file; and its tooltip.
QString startActionLabel(StartAction action);
QString startActionToolTip(StartAction action);
// The preference as saved (the Start page for an unknown one).
StartAction savedStartAction();

// The design Open last design opens: the first native design (.mitcad) of
// File › Open Recent's list (newest first, the setting recentFiles), empty
// when the list has none. Imported files on the list are passed over.
QString lastNativeDesign(const QStringList& recentFiles);

// What the launch does after the Start page shows.
struct StartActionStep {
  // What runs: StartPage leaves the page as it is.
  StartAction run = StartAction::StartPage;
  // OpenLastDesign: the design to open.
  QString path;
  // Why the page stays instead of the choice (for the log): the launch's
  // own request or recovery, "no recent design", "the last design is
  // missing"; empty when the choice runs.
  QString why;
  // The last design's file is not there: the status line says so.
  bool lastMissing = false;
};

// The step for `chosen`, the preference: `before` non-empty says what comes
// first (a link or a file the launch opens, the recovery question), and
// then nothing runs; `recentFiles` is File › Open Recent's list.
StartActionStep planStartAction(StartAction chosen, const QString& before, const QStringList& recentFiles);

} // namespace mitcad
