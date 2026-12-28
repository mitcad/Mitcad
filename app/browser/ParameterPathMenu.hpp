// SPDX-License-Identifier: MIT
// The context menu of a model path in Edit Parameters' grouped views
// (mitcad#3255): Find in Browser and Find in Timeline of its names
// (app/COMMANDS-3.md, "Parameters grouped by model location or by name").
#pragma once

#include <functional>

#include <QIcon>
#include <QList>
#include <QString>
#include <QStringList>

class QMenu;

namespace mitcad {

// A name of the path and where it can be found; no function: not there.
struct PathMenuName {
  QString name;
  std::function<void()> browser;
  std::function<void()> timeline;
};

struct PathMenuIcons {
  QIcon browser;
  QIcon timeline;
};

// The entries of the name under the pointer, in the menu itself.
QStringList addPathNameEntries(QMenu& menu, const PathMenuName& name, const PathMenuIcons& icons);

// The entries of every name, for a click beside them: a submenu of the
// name's two, or, when it is found in one place only, one entry that says so
// ("Find Peg in Timeline", mitcad#7264: no submenu of one entry). Both return
// the entries for the log, a submenu's as "Peg:1 ▸ Find in Browser".
QStringList addPathMenuEntries(QMenu& menu, const QList<PathMenuName>& names, const PathMenuIcons& icons);

} // namespace mitcad
