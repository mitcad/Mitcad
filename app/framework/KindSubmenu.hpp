// SPDX-License-Identifier: MIT
// A kind's commands in the view's context menu (Solid, Build, Construct,
// Make; mitcad#494; app/COMMANDS-3.md, "The view's context menu"): a submenu
// of those the selection completes, then More with those that need further
// picks. No submenu of one entry (mitcad#7264): the only command is an entry
// of the menu itself, More's only one an entry of the submenu, and with none
// that the selection completes the others are the submenu's own.
#pragma once

#include <QList>
#include <QString>

class QAction;
class QMenu;

namespace mitcad {

// Adds the kind's commands to the menu and returns the entry's text for the
// menu's log, empty without a command. A submenu's entries are logged as
// "Context menu <key>: A | B | More" and "Context menu <key> More: C | D".
QString addKindSubmenu(QMenu& menu, const QString& title, const QString& key, const QString& moreTitle,
                       const QList<QAction*>& first, const QList<QAction*>& further);

} // namespace mitcad
