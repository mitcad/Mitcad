// SPDX-License-Identifier: MIT
#pragma once

// Editing the Bill of Materials (mitcad#3538, app/COMMANDS.md "Editing the
// Bill of Materials"): its Part Number, Supplier and property cells set the
// Property Sets value of the row's owner (the `parts_list` rows' `owner`
// and `edit`, reference/drawing-annotations.md "Bill of Materials editing"), in the design or,
// in the Project scope, in any design of the project; and the project's
// part numbering: missing numbers assigned from its sequence, a number
// another part has refused. What the window gives the list for it is
// ProjectBomHost (MainWindow, files/MainWindowProjectBom.cpp); the rest is
// plain Qt Core, read by the unit test project_bom.

#include <functional>

#include <QJsonArray>
#include <QJsonObject>
#include <QPair>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad::build {

// A design of the project as the Project scope lists it.
struct ProjectBomDesign {
  QString path;         // relative to the project, '/'
  QString name;         // the file's name without .mitcad
  bool current = false; // the design of the window the list opened from
  // Why its rows cannot be set, in words (another person edits it, its
  // file is read-only, it is open read-only); empty: they can.
  QString readOnly;
  QString error;      // why it could not be read; empty: it was
  QJsonObject answer; // its `parts_list` answer
};

// What the Bill of Materials needs of its window for editing: the
// project the design is in (none: `root` empty), its designs, a design's
// rows, its property commands run in its own design, and the project's part
// numbering.
struct ProjectBomHost {
  QString root;        // the project's folder; empty outside a project
  QString name;        // the project's name as the window shows it
  QString currentPath; // the window's design, relative to the project ("": not in it)
  // The project's designs, relative to it, by path.
  std::function<QStringList()> designs;
  // A design's `query` answer as it is now: its window's document when it
  // is open, else its saved file read without a window.
  std::function<ProjectBomDesign(const QString& path, const QJsonObject& query)> read;
  // `commands` (set_property) run in the design as one undo step `label`:
  // in its window when it is open, else in its saved file, which is saved
  // as a version under its edit lock, as Save does. False, with what went
  // wrong in `error` (naming the design), when it is refused; the design
  // stays as it was.
  std::function<bool(const QString& path, const QJsonArray& commands, const QString& label, QString& error)> run;
  // The project's part numbering and the numbers its saved designs store
  // (the project's `part_numbers` command): {"numbering": {...} or null,
  // "numbers": [{design, owner, number}]}; empty when it cannot be read.
  std::function<QJsonObject()> partNumbers;
  // `count` numbers of the sequence that neither a design of the project
  // nor `used` has, recorded as reserved; empty, with `error`, when
  // refused.
  std::function<QStringList(int count, const QStringList& used, QString& error)> reserve;
};

// The cells of a row that can be set.
enum class BomCell { PartNumber, Supplier, Property };

// Where a row's cell is set: its `edit` target {set, key} (a property
// column's by its key); empty when the cell cannot be set (a value worked
// out, a library's, a row of several owners).
QJsonObject cellTarget(const QJsonObject& row, BomCell cell, const QString& key = QString());

// The set_property command that sets the cell to `text`.
QJsonObject cellCommand(const QJsonObject& row, const QJsonObject& target, const QString& text);

// A part number of the project and whose it is.
struct NumberUse {
  QString design; // relative path
  QString owner;  // C3, F7.b0
  QString number;
  QString name; // the row's name, when the list has the row
  // The first of the design's equal library parts it is one of (the rows'
  // `equal_parts`): they have one number (mitcad#7323). Empty: none.
  QString equal;
};

// The uses of `numbers` (part_numbers' `numbers`) and the rows' (each
// with its `design_path`, else in `design`, and its `owner`), each
// (design, owner) once: a row's number, as the design is now, over the
// saved one of the same owner. A row of equal library parts gives each of
// them.
QVector<NumberUse> numberUses(const QJsonArray& numbers, const QVector<QJsonObject>& rows, const QString& design);

// Another part's use of `number` (case and spaces around ignored) than
// `design`'s `owner`; null when none has it. Equal library parts of the
// design are one part.
const NumberUse* otherUse(const QVector<NumberUse>& uses, const QString& number, const QString& design,
                          const QString& owner);

// The numbers given to more than one part, each once, as typed first.
QStringList sharedNumbers(const QVector<NumberUse>& uses);

// An owner without a part number and its Part number's {set, key}.
struct UnnumberedOwner {
  QString owner;
  QJsonObject target;
};

// A part without a part number that numbering gives one, of a design whose
// rows can be set, not a Reference: a row of one owner whose Part number
// can be set, or equal library parts, whatever rows they are in, with every
// one of them that has none (mitcad#7323). Each part once.
struct MissingNumber {
  QString design;
  QVector<UnnumberedOwner> owners;
  QString name;
  // The number equal parts have already (the one most of them have, the
  // first of as many), which the others take; empty: a new one is needed.
  QString number;
};
QVector<MissingNumber> missingNumbers(const QVector<QJsonObject>& rows, const QString& design);

// How many new numbers `missing` needs.
int newNumberCount(const QVector<MissingNumber>& missing);

// The set_property commands that number `missing`, per design, in the rows'
// order: with the number equal parts have, else with the next of `numbers`
// (newNumberCount of them), one for every owner of a part.
QVector<QPair<QString, QJsonArray>> assignCommands(const QVector<MissingNumber>& missing, const QStringList& numbers);

} // namespace mitcad::build
