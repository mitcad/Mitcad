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

// The icon of a quick action's tile at the top of the page (New Design,
// Open…, Open Project…, Import…; mitcad#5860): its command's,
// as the menus draw it ("11. Icons": a Start page tile uses the command's
// or the thing's key), so that Open Project… is drawn as its command, not
// as New Project…'s folder with the plus. New Design draws the thing it
// makes, a design's page with the action's plus (`new-design`), where its
// command (Quick New) draws the bare plus. Empty when the window has no
// such command.
QString startActionIcon(const QString& id, const std::function<StartCommandLook(const QString& id)>& look);

// The name of a quick action's tile (mitcad#5913): its command's, as the
// menus show it, so that one command has one name in the menus and on the
// page (Open…, Open Project…, Import…). New Design alone keeps the page's
// own name, as it draws the thing it makes rather than its command (Quick
// New). Empty when the window has no such command.
QString startActionName(const QString& id, const std::function<StartCommandLook(const QString& id)>& look);

} // namespace mitcad
