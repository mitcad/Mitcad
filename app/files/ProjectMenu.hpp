// SPDX-License-Identifier: MIT
#pragma once

// File › Project (mitcad#2628): the submenu named after the current
// project and its kind ("Project: Garden (MitCad Cloud)", "Project: Bracket
// (Git)", "Project: Rama (Local)", "Project: Notes (No versions)"; "Project"
// with none), and what its one
// Sync does for each kind: a Git project's sync with its remote (the newer
// versions taken, this computer's sent: Check for Newer Versions folded
// in), a MitCad Cloud project's Get Newer Versions and its waiting uploads
// retried; nothing for a Local project or none. Plain Qt Core.

#include <QString>

#include "Projects.hpp"

namespace mitcad::projectmenu {

enum class SyncWay {
  None,        // a Local project, a folder without versions, no project
  Git,         // RemoteController::sync
  MitCadCloud, // CloudController::pullNow and retryNow
};

// What Sync does for the project. `cloudOn`: MitCad Cloud is on (off, a
// working copy is a local folder, mitcad#2322).
SyncWay syncWay(ProjectState::Kind kind, bool cloudOn);

// Why Sync is not offered, in words; empty when it is.
QString syncRefusal(ProjectState::Kind kind, bool cloudOn);

// Whether Open in Browser has a page to show: a Git project's remote, a
// MitCad Cloud project's page (while it is on).
bool hasWebPage(ProjectState::Kind kind, bool cloudOn);

// The submenu's title with its underlined letter: "&Project: Garden
// (MitCad Cloud)" ("&&" for an "&" of the name), "&Project" with no project.
// The kind is projectKindName's (ProjectStorage.hpp, mitcad#2634), as the
// project indicator, the Projects panel and Project Settings name it;
// `remotes`: a Local repository with remotes it follows none of, "Git".
QString title(ProjectState::Kind kind, const QString& name, bool remotes = false);

} // namespace mitcad::projectmenu
