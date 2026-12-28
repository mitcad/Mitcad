// SPDX-License-Identifier: MIT
#pragma once

// The list the library windows share (mitcad#7226): Printers, Processes
// and Materials (mitcad#1135) and the CNC Libraries window. A tree of the
// places as groups with their counts ("This design (2)"), sub-groups in
// them where a window has some, and an item a row each: a copy with
// changes "* Fine" (mitcad#7111), the design's marked, a hidden built-in
// grayed (mitcad#1270). What the UI tests read of it is said the same way
// in every window.

#include <QSet>
#include <QString>
#include <QStringList>
#include <QVector>

#include "PrintLibrary.hpp"

class QCheckBox;
class QTreeWidget;
class QTreeWidgetItem;

namespace mitcad::librarylist {

// The rows' data in column 0: an item's key ("<place>/<id>"; empty on a
// heading), a place heading's count, the sub-group an item is under or a
// sub-group's title, and an item's own name, for the logs (the list shows
// a copy with changes as "* Fine"). In column 1 with kKeyRole a heading's
// place, or a sub-group's key.
int keyRole();
int countRole();
int groupRole();
int nameRole();

// The tree, two columns: the names, then the marks.
QTreeWidget* makeList(const QString& objectName, const QString& accessibleName);
// A place's heading: bold, not a choice.
QTreeWidgetItem* addPlace(QTreeWidget* list, const QString& place, int count);
// A sub-group's heading in a place: grey, not a choice.
QTreeWidgetItem* addGroup(QTreeWidgetItem* place, const QString& title, const QString& key, const QString& identifier);
// An item's row; `identifier` its native control's.
QTreeWidgetItem* addItem(QTreeWidgetItem* under, const LibraryItem& item, const QString& identifier);

// Every group open but the `folded` places; a search shows every match, and
// the selected row's place opens (and leaves `folded`).
void unfold(QTreeWidget* list, QSet<QString>& folded, const QTreeWidgetItem* selected, bool searching);

// Whether a list shows `item` now: the search, and a hidden one only with
// Show hidden.
bool listed(const LibraryItem& item, const QString& search, const QCheckBox* showHidden);
// How many of `place` are listed.
int listedCount(const QVector<LibraryItem>& items, const QString& place, const QString& search,
                const QCheckBox* showHidden);
// Show hidden is offered while an item is hidden, or while it is on.
void offerShowHidden(QCheckBox* box, const QVector<LibraryItem>& items);

// For the logs: "This design 1", "My library 2"; the folded places' names;
// the names of the hidden items listed.
QStringList counts(const QTreeWidget* list);
QStringList foldedPlaces(const QTreeWidget* list);
QStringList grayed(QTreeWidget* list, const QVector<LibraryItem>& items);

} // namespace mitcad::librarylist
