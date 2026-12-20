// SPDX-License-Identifier: MIT
// The Start page's Resources (mitcad#5576): each row runs a command of the
// window and shows that command's own name and icon, as its definition
// gives them to the menus, the toolbar and the command search, so that one
// command is never named twice ("11. Icons": a Start page tile uses the
// command's key and name). Only the dim line under the name is the page's.
// Plain Qt Core, read by StartPage and the unit test start_resources.
#pragma once

#include <functional>

#include <QString>
#include <QVector>

namespace mitcad {

// A command's name and icon key as its definition has them ("Keyboard and
// Mouse Overview", "keyboard"); an empty name: the window has no such
// command.
struct StartCommandLook {
  QString name;
  QString icon;
};

// One row of Resources.
struct StartResource {
  QString id;   // the command it runs ("help.shortcuts")
  QString name; // the command's name
  QString icon; // the command's icon key
  QString line; // what it brings, in one dim line
};

// The Resources' command ids in their order; Tutorials only with
// `tutorials` (the window shows them on the page, mitcad#2346).
QVector<QString> startResourceIds(bool tutorials);

// The rows of Resources: each id of startResourceIds with the name and
// icon `look` gives for it; a command the window does not have (an empty
// name) has no row.
QVector<StartResource> startResources(const std::function<StartCommandLook(const QString& id)>& look, bool tutorials);

} // namespace mitcad
