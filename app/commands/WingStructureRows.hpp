// SPDX-License-Identifier: MIT
#pragma once

// What the files of Wing Structure's panel share and no other file needs
// (mitcad#7196, mitcad#7785; app/command-notes/wing-structure.md): the inputs
// that rows of several lists have, the ids of new rows, what is highlighted,
// and how a value goes into the definition and back. The first part is in
// WingStructureInputs.cpp, the second in WingStructureDefinition.cpp.

#include <functional>
#include <memory>

#include <QChar>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QList>
#include <QPair>
#include <QString>
#include <QStringList>
#include <QVector>

#include "../framework/Command.hpp"
#include "../framework/EditedRows.hpp"

namespace mitcad::cmd {
struct WingStructureShared;
}

namespace mitcad::cmd::wingstructure {

using Shown = std::function<bool(const CommandState&)>;
using Options = QVector<QPair<QString, QString>>;
using SharedPtr = std::shared_ptr<WingStructureShared>;
using RowsPtr = std::shared_ptr<const EditedRows>;
using Changed = std::function<void(CommandState&, const CommandContext&)>; // InputDef::onChange

// The buttons under a table, in their order.
enum RowAction { Add, Duplicate, Remove };

// ---------------------------------------------------------------------------
// Inputs (WingStructureInputs.cpp)

// A choice's label as the panel shows it.
QString word(const char* choice);
QString word(const QString& choice);
// A choice's label in English, for the log and to translate.
QString labelOf(const Options& options, const QString& value);

Shown is(const QString& key, const QString& value);
// An input of a list's row: shown while the list has one.
Shown inRow(const QString& list, Shown also = nullptr);
// What a new command does not repeat: what the inputs of a row hold.
QVector<InputDef> ofRows(QVector<InputDef> inputs);

// The options with the value chosen before that is gone now, in words.
Options withLost(Options options, const QString& value, const QString& label);
// The ids of the panels the structure reaches over, from the root.
QStringList structurePanels(const WingStructureShared& shared, const CommandState& state);
InputDef panelChoice(const SharedPtr& shared, const QString& id, const QString& label, bool ofStructure);
// A list of panels, a new row the first one that is not in it.
InputDef panelList(const SharedPtr& shared, const QString& list, bool ofStructure);
// A list that just became the choice `use` starts with its first row.
Changed startsList(const InputDef& list, const QString& use);

InputDef materialChoice(const SharedPtr& shared, const QString& id, bool ofGroup);
InputDef sparChoice(const RowsPtr& spars, const QString& id, const QString& label);
// The ribs by their keys, each once for both halves; `value`: the one chosen.
Options ribKeyOptions(const WingStructureShared& shared, const QString& value);
// The group a rib's key is of: "r1" of "r1:p1.3".
QString ribGroupOf(const QString& key);
// The ways a wood's grain can run (WingStructureParts.cpp).
const Options& grains();
// "3 × 6 mm": sizes by their texts, a unit that all of them have only once.
QString sizesInWords(const QStringList& sizes);

// The greatest number of the ids of a list's rows, kept so that one of a row
// taken out is not given again; and a new id.
void rememberRows(CommandState& state, const EditedRows& rows, const QString& id);
QString nextId(CommandState& state, const EditedRows& rows, const QString& id, QChar letter);
// The row selected in a list, as kMarked says it; empty: none.
QString rowMark(const CommandState& state, const QString& list);
// What is highlighted follows the row chosen in a list.
void markRow(CommandState& state, const QString& list);
// The line under a table and its buttons. `name`: of the row shown.
InputNote rowsNote(const CommandState& state, const EditedRows& rows, const QString& none, const QString& name,
                   const QStringList& actions, const QStringList& icons, const QList<int>& needRow);

// ---------------------------------------------------------------------------
// The definition (WingStructureDefinition.cpp)

QString str(const QJsonObject& object, const char* key);
// Whether an expression is no more than a zero, "0 mm", "-0.0 deg".
bool isZero(const QString& expression);
// A value that says no more than what is meant without it (`plain`: "0 mm",
// "100 %") is left out, unless a parameter has its name.
void putUnlessPlain(QJsonObject& into, const QString& field, const CommandState& state, const QString& key,
                    const QString& plain);
// An empty field is left out: the group's value, the skin's.
void putGiven(QJsonObject& into, const QString& field, const CommandState& state, const QString& key);
void putMaterial(QJsonObject& into, const CommandState& state, const QString& key,
                 const QString& field = QStringLiteral("material"));
// A stored value into its field: the feature's own parameter by its
// expression, its name with the field. None: the field stays as it is.
void loadSlot(CommandState& state, const QString& key, const QJsonValue& slot, const QString& owner,
              const CommandContext& context);
// A list whose rows each choose one thing: those chosen, each once.
QJsonArray chosenIn(const CommandState& state, const QString& list, const QString& child);
void loadChosen(CommandState& state, const QString& list, const QString& child, const QJsonArray& values);

} // namespace mitcad::cmd::wingstructure
