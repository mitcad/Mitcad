// SPDX-License-Identifier: MIT
#pragma once

#include <QJsonArray>
#include <QString>
#include <QVector>

namespace mitcad {

namespace forms {
struct Form;
}

// The Parameters window's Search across its tabs (mitcad#4492, GitHub
// mitcad/Mitcad#1572): what matches on the Form tab and on the Tables
// tab, and which tab a search opens. The parameter trees keep their own
// filter (ParametersDialog::applyFilter); these are its other two tabs'
// matches, in the order the tabs show them, so that the first hit is the
// one revealed. Plain Qt Core, read by the unit test parameters_search.
namespace parameters_search {

// Whether `text` holds `query` (trimmed, case-insensitive); an empty
// query matches nothing.
bool matches(const QString& text, const QString& query);

// A hit on the Form tab: a shown field's label, help or value (its value
// as the field shows it: a choice's label, a number in its unit, a text),
// or a shown section's title or help.
struct FormHit {
  QString field;   // the field's name; empty for a section's heading
  QString section; // the section's group path: the field's, or the heading's own
  QString what;    // "label", "help", "value", "section"
};
QVector<FormHit> formHits(const forms::Form& form, const QString& query);

// A hit on the Tables tab, in the `tables` query's answer: a table's
// name or comment, a column's label ("name [unit]", as its header shows
// it) or a cell's text (a number as the grid shows it).
struct TableHit {
  QString table;
  QString what; // "name", "comment", "column", "cell"
  int row = -1;
  int column = -1;
};
QVector<TableHit> tableHits(const QJsonArray& tables, const QString& query);

// The tab a search opens, by its place in the tab bar: the current one
// when it matches, else the first matching one in the tabs' order; -1
// when none matches (the current tab then stays).
int tabToOpen(const QVector<bool>& matching, int current);

} // namespace parameters_search
} // namespace mitcad
