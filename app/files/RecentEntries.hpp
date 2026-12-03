// SPDX-License-Identifier: MIT
#pragma once

// File › Open Recent (mitcad#2628): the recent designs and the recent
// projects in one list, each with its kind: a design, a Local, a Git or a
// MitCad Cloud project. The kind gives the entry's icon and the words of
// its tooltip, which also says where it is. The designs come first, newest
// first (File › Open Recent's list, files/RecentDesigns.hpp), then the
// projects MitCad knows, newest first (ProjectsSettings' known projects);
// Recover Designs… follows them in the menu
// (MainWindow::updateRecentMenu). Plain Qt Core: the menu reads each
// project's kind from its folder and passes it in.

#include <QList>
#include <QString>
#include <QStringList>

namespace mitcad {

enum class RecentKind {
  Design,      // a design file (or a file Open takes)
  Local,       // a Local project: its versions on this computer
  Git,         // a project shared through a git repository
  MitCadCloud, // a MitCad Cloud project's working copy
};

// A project for the list: its folder, the name shown and its kind.
struct RecentProject {
  QString root;
  QString name;
  RecentKind kind = RecentKind::Local;
};

// An entry of the list.
struct RecentEntry {
  RecentKind kind = RecentKind::Design;
  QString path;    // the design's file or the project's folder (absolute)
  QString label;   // what the menu shows ("bracket.mitcad - Robot arm", "Garden")
  QString tooltip; // the kind and the place ("Git project: C:\Projects\Garden")
};

namespace recent {

// The projects Open Recent lists at most.
inline constexpr int kRecentProjectCount = 5;

// The kind's key in the logs: "design", "local", "git", "mitcad-cloud".
QString kindKey(RecentKind kind);
// The kind's icon (app/icons): "design", "home", "remote-open", "cloud",
// as the Projects panel and the Start page show them.
QString kindIcon(RecentKind kind);
// The kind in words: "Design", "Local project", "Git project", "MitCad
// Cloud project".
QString kindText(RecentKind kind);

// A design's entry and a project's.
RecentEntry designEntry(const QString& path, const QString& label);
RecentEntry projectEntry(const RecentProject& project);

// The list: the designs as given, then at most kRecentProjectCount
// projects, each folder once.
QList<RecentEntry> entries(const QList<RecentEntry>& designs, const QList<RecentProject>& projects);

// The log's line of the list ("design a.mitcad | local Shop | git
// Garden"), for the UI tests.
QString logLine(const QList<RecentEntry>& entries);

} // namespace recent
} // namespace mitcad
