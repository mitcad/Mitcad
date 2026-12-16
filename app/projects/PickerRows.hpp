// SPDX-License-Identifier: MIT
#pragma once

// The project picker's rows (projects/ProjectPicker.cpp) and what is chosen
// among them. Insert Component's picker takes several designs at once
// (mitcad#5090): Ctrl+click and Shift+click select more design rows, while
// the project and folder rows are not selectable there (they open and
// close, and a Shift+click range passes over them). Plain Qt Widgets, for
// the unit test picker_rows.

#include <QList>
#include <QString>
#include <QStringList>
#include <Qt>

class QTreeWidget;
class QTreeWidgetItem;

namespace mitcad {
namespace picker {

// What a row stands for.
constexpr int kTypeRole = Qt::UserRole + 1;
constexpr int kRootRole = Qt::UserRole + 2;
constexpr int kPathRole = Qt::UserRole + 3; // relative to the project, '/'
constexpr int kKeyRole = Qt::UserRole + 4;  // for the logs
constexpr int kProjectRow = 1;
constexpr int kFolderRow = 2;
constexpr int kDesignRow = 3;
constexpr int kNewFolderRow = 4; // a new folder's name being typed (mitcad#1649)
constexpr int kMessageRow = 5;   // its refusal, below it

// How the list selects: one row, or several design rows
// (`multipleDesigns`) with Ctrl+click and Shift+click. With several, a
// Shift+click on a design row is handled here rather than by the view: it
// chooses the visible design rows from the anchor (the design row last
// clicked without Shift, else the current design row) to the one clicked,
// in the list's order, across folders and over the project and folder rows
// between them (the view's own range does not cross into another folder's
// rows when an unselectable row lies between); with Ctrl held it adds them
// to the designs already chosen. A Ctrl+click on a design row takes it in
// or out, the others kept.
void setRowSelection(QTreeWidget* tree, bool multipleDesigns);

// The flags of a project, folder or design row: enabled and selectable;
// in a list of several designs the project and folder rows only enabled.
Qt::ItemFlags rowFlags(int type, bool multipleDesigns);

// The design rows chosen, in the list's order: the selected ones in a list
// of several designs, else the current row when it is a design.
QList<QTreeWidgetItem*> chosenDesigns(QTreeWidget* tree, bool multipleDesigns);

// A design row's file: absolute, '/'.
QString designFileOf(const QTreeWidgetItem* item);

// The rows' files, in their order.
QStringList designFilesOf(const QList<QTreeWidgetItem*>& rows);

} // namespace picker
} // namespace mitcad
