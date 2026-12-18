// SPDX-License-Identifier: MIT
#pragma once

// Insert Parameter in a drawing's text editors (mitcad#2483, app/COMMANDS.md
// "Drawings"): the Text and Note tools' Text field, the Note dialog (a
// Text's or a Note's Edit Text…) and Edit Title Block's field Text. Their
// standard context menu (a right-click, or the Menu key / Shift+F10) ends
// with Insert Parameter…, which lists the design's parameters (the user
// parameters first) with their values; the one chosen goes in at the
// cursor as {param:Name} (ParameterReferences.hpp). A field that refers to
// a parameter the design lacks says so under it. Insert Property… beside
// it puts in a property's name in braces ({Mass}, mitcad#4505 and #5049).
//
// Logs, for the UI tests: "Insert Parameter menu: <field>" when the menu
// opens, "Insert Parameter dialog opened: <n> parameters", "Insert
// Parameter dialog: <name>" on OK and "Parameter inserted in <field>:
// <reference>"; Insert Property… (mitcad#4505): "Insert Property dialog
// opened: <n> names", "Insert Property dialog: <name>" and "Property
// inserted in <field>: {<name>}".

#include <functional>
#include <optional>

#include <QJsonArray>
#include <QList>
#include <QString>
#include <QStringList>

class QLabel;
class QLineEdit;
class QPlainTextEdit;
class QWidget;

namespace mitcad::drawings {

// The design's parameters, as the model's `parameters` query gives them.
using ParameterList = std::function<QJsonArray()>;

// A name a title block's field can show (mitcad#4505): as written in its
// braces, and what it shows.
struct PropertyEntry {
  QString name;
  QString shows;
};
using PropertyList = std::function<QList<PropertyEntry>()>;

// The names a title block's field fills in by itself (the model's
// TITLE_NAMES, titleBlockNames()), each with what it shows, then the
// template's own properties (`own`).
QList<PropertyEntry> titleBlockPropertyEntries(const QStringList& own);

// The names a drawing's Text and Note offer under Insert Property…
// (mitcad#5049): the component's values worked out (Mass, Volume, Area,
// …) and its Part number and Description, each with what it shows; the
// model fills them in from what the text is about. Then, as a title
// block's field offers them (mitcad#5145), the names it fills in by
// itself and the sheet's template's own properties (`own`).
QList<PropertyEntry> notePropertyEntries(const QStringList& own);

// The Insert Parameter dialog: the parameters (a filter over their names),
// the one chosen; none when cancelled or when there are none.
std::optional<QString> askParameter(QWidget* parent, const QJsonArray& parameters);

// The Insert Property dialog (mitcad#4505): the names (a filter over
// them), the one chosen; none when cancelled.
std::optional<QString> askProperty(QWidget* parent, const QList<PropertyEntry>& properties);

// Gives the field's context menu Insert Parameter…; `inserted` (when set)
// runs after a reference went in. With `properties` (Edit Title Block's
// field Text, mitcad#4505; the Text and Note tools' Text and the Note
// dialog, mitcad#5049) the menu also has Insert Property…, which puts the
// name chosen in at the cursor in braces ({material}, {Mass}).
void addInsertParameter(QLineEdit* edit, ParameterList parameters, std::function<void()> inserted = {},
                        PropertyList properties = {});
void addInsertParameter(QPlainTextEdit* edit, ParameterList parameters, PropertyList properties = {});

// The warning under a field whose text refers to parameters the design
// lacks (`missing`); empty when it lacks none.
QString missingParametersText(const QStringList& missing);

// A warning label for under a field (its object name `name`), hidden; and
// shows on it the warning of `text`'s parameters the design lacks.
QLabel* missingParametersLabel(const QString& name);
void showMissingParameters(QLabel* label, const QString& text, const QJsonArray& parameters);

} // namespace mitcad::drawings
