// SPDX-License-Identifier: MIT
// Editing the Bill of Materials (mitcad#3538): where a row's cell is set
// (its owner's edit target; none for a row of several owners, a value
// worked out or a read-only design's row), the command that sets it, whose
// each part number of the project is (the rows as they are now over the
// saved files), a number another part has, the numbers given twice, the
// rows that numbering gives a number (each owner once, none for a
// Reference or a row already numbered) and the commands per design; equal
// library parts, which have one number (mitcad#7323).
#include "UnitTests.hpp"
#include "build/ProjectBom.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QPair>
#include <QStringList>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "project_bom.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::build;

QJsonObject target(const char* set, const char* key) {
  return {{QStringLiteral("set"), QLatin1String(set)}, {QStringLiteral("key"), QLatin1String(key)}};
}

// A row of `owner` in `design` ("" the list's) with a number.
QJsonObject row(const QString& owner, const QString& number, const QString& design = QString()) {
  QJsonObject properties{{QStringLiteral("Mark"), target("Identity", "Mark")},
                         {QStringLiteral("Mass"), QJsonValue()}};
  QJsonObject edit{{QStringLiteral("part_number"), target("Identity", "Part number")},
                   {QStringLiteral("supplier"), target("Identity", "Supplier")},
                   {QStringLiteral("properties"), properties}};
  QJsonObject made{{QStringLiteral("owner"), owner},
                   {QStringLiteral("designation"), QStringLiteral("Part ") + owner},
                   {QStringLiteral("part_number"), number},
                   {QStringLiteral("bom_structure"), QStringLiteral("Normal")},
                   {QStringLiteral("edit"), edit}};
  if (!design.isEmpty()) {
    made.insert(QStringLiteral("design_path"), design);
  }
  return made;
}

void targetTests() {
  const QJsonObject plain = row(QStringLiteral("C2"), QString());
  CHECK(cellTarget(plain, BomCell::PartNumber) == target("Identity", "Part number"));
  CHECK(cellTarget(plain, BomCell::Supplier) == target("Identity", "Supplier"));
  CHECK(cellTarget(plain, BomCell::Property, QStringLiteral("Mark")) == target("Identity", "Mark"));
  // Worked out, or not a column of the list.
  CHECK(cellTarget(plain, BomCell::Property, QStringLiteral("Mass")).isEmpty());
  CHECK(cellTarget(plain, BomCell::Property, QStringLiteral("Grade")).isEmpty());
  // A row of several owners has none; a read-only design's row neither.
  QJsonObject combined{{QStringLiteral("owners"), 3}};
  CHECK(cellTarget(combined, BomCell::PartNumber).isEmpty());
  QJsonObject locked = plain;
  locked.insert(QStringLiteral("read_only"), QStringLiteral("Someone else is editing this design."));
  CHECK(cellTarget(locked, BomCell::PartNumber).isEmpty());

  const QJsonObject command = cellCommand(plain, target("Identity", "Part number"), QStringLiteral("  BR-1 "));
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("set_property"));
  CHECK(command.value(QStringLiteral("owner")).toString() == QStringLiteral("C2"));
  CHECK(command.value(QStringLiteral("set")).toString() == QStringLiteral("Identity"));
  CHECK(command.value(QStringLiteral("key")).toString() == QStringLiteral("Part number"));
  CHECK(command.value(QStringLiteral("value")).toString() == QStringLiteral("BR-1"));
}

void numberTests() {
  // The rows of two designs, then the saved numbers: a row's number as
  // the design is now over its saved one.
  const QVector<QJsonObject> rows{row(QStringLiteral("C2"), QStringLiteral("P-0001"), QStringLiteral("a.mitcad")),
                                  row(QStringLiteral("C2"), QStringLiteral("P-0002"), QStringLiteral("b.mitcad")),
                                  row(QStringLiteral("F4.b0"), QString(), QStringLiteral("b.mitcad"))};
  QJsonArray saved;
  saved.append(QJsonObject{{QStringLiteral("design"), QStringLiteral("a.mitcad")},
                           {QStringLiteral("owner"), QStringLiteral("C2")},
                           {QStringLiteral("number"), QStringLiteral("OLD-1")}});
  saved.append(QJsonObject{{QStringLiteral("design"), QStringLiteral("c.mitcad")},
                           {QStringLiteral("owner"), QStringLiteral("C7")},
                           {QStringLiteral("number"), QStringLiteral("p-0002 ")}});
  const QVector<NumberUse> uses = numberUses(saved, rows, QString());
  CHECK(uses.size() == 4);
  CHECK(uses[0].number == QStringLiteral("P-0001"));
  // Equal file-local ids in two designs are two owners.
  const NumberUse* other = otherUse(uses, QStringLiteral("p-0001"), QStringLiteral("b.mitcad"), QStringLiteral("C2"));
  CHECK(other != nullptr && other->design == QStringLiteral("a.mitcad"));
  CHECK(otherUse(uses, QStringLiteral("P-0001"), QStringLiteral("a.mitcad"), QStringLiteral("C2")) == nullptr);
  CHECK(otherUse(uses, QStringLiteral("P-0009"), QStringLiteral("a.mitcad"), QStringLiteral("C2")) == nullptr);
  CHECK(otherUse(uses, QStringLiteral(" "), QStringLiteral("a.mitcad"), QStringLiteral("C9")) == nullptr);
  // The saved number of another design given twice.
  CHECK(sharedNumbers(uses) == QStringList{QStringLiteral("P-0002")});
}

QStringList owners(const MissingNumber& part) {
  QStringList ids;
  for (const UnnumberedOwner& one : part.owners) {
    ids << one.owner;
  }
  return ids;
}

void missingTests() {
  QVector<QJsonObject> rows{row(QStringLiteral("C2"), QString()), row(QStringLiteral("C3"), QStringLiteral("X-1")),
                            row(QStringLiteral("C2"), QString()), row(QStringLiteral("F4.b0"), QString())};
  // A Reference is not numbered; nor a row of several owners.
  QJsonObject reference = row(QStringLiteral("C5"), QString());
  reference.insert(QStringLiteral("bom_structure"), QStringLiteral("Reference"));
  rows.append(reference);
  rows.append(QJsonObject{{QStringLiteral("owners"), 2}, {QStringLiteral("part_number"), QString()}});
  // An owner numbered in another of its rows (another material) has one.
  QJsonObject split = row(QStringLiteral("C3"), QString());
  rows.append(split);
  const QVector<MissingNumber> missing = missingNumbers(rows, QStringLiteral("a.mitcad"));
  CHECK(missing.size() == 2);
  CHECK(owners(missing.value(0)) == QStringList{QStringLiteral("C2")} &&
        missing.value(0).design == QStringLiteral("a.mitcad"));
  CHECK(owners(missing.value(1)) == QStringList{QStringLiteral("F4.b0")});
  CHECK(missing.value(0).name == QStringLiteral("Part C2") && missing.value(0).number.isEmpty());
  CHECK(newNumberCount(missing) == 2);

  // Per design, in the rows' order.
  QVector<MissingNumber> two = missing;
  two.append(MissingNumber{QStringLiteral("b.mitcad"),
                           {UnnumberedOwner{QStringLiteral("C2"), target("Properties", "Part number")}},
                           QStringLiteral("Bracket"),
                           QString()});
  const auto commands =
      assignCommands(two, {QStringLiteral("P-0003"), QStringLiteral("P-0004"), QStringLiteral("P-0005")});
  CHECK(commands.size() == 2);
  CHECK(commands.value(0).first == QStringLiteral("a.mitcad") && commands.value(0).second.size() == 2);
  CHECK(commands.value(0).second.at(1).toObject().value(QStringLiteral("value")).toString() ==
        QStringLiteral("P-0004"));
  const QJsonObject last = commands.value(1).second.at(0).toObject();
  CHECK(last.value(QStringLiteral("owner")).toString() == QStringLiteral("C2"));
  CHECK(last.value(QStringLiteral("set")).toString() == QStringLiteral("Properties"));
  CHECK(last.value(QStringLiteral("value")).toString() == QStringLiteral("P-0005"));
  // Fewer numbers than rows: only those numbered.
  CHECK(assignCommands(two, {QStringLiteral("P-0003")}).size() == 1);
}

// The `equal_parts` of a row: each component with its number.
QJsonArray equalParts(const QVector<QPair<QString, QString>>& parts) {
  QJsonArray equal;
  for (const auto& [owner, number] : parts) {
    equal.append(QJsonObject{{QStringLiteral("owner"), owner},
                             {QStringLiteral("part_number"), number},
                             {QStringLiteral("edit"), target("Identity", "Part number")}});
  }
  return equal;
}

// A row of one of the equal parts.
QJsonObject equalRow(const QString& owner, const QString& number, const QJsonArray& equal) {
  QJsonObject made = row(owner, number);
  made.insert(QStringLiteral("equal_parts"), equal);
  return made;
}

// The row that combines them.
QJsonObject combinedRow(const QString& number, const QJsonArray& equal) {
  return {{QStringLiteral("owners"), equal.size()},
          {QStringLiteral("designation"), QStringLiteral("Valve")},
          {QStringLiteral("part_number"), number},
          {QStringLiteral("equal_parts"), equal}};
}

// The value each command sets, by its owner.
QStringList settings(const QVector<QPair<QString, QJsonArray>>& commands) {
  QStringList set;
  for (const auto& entry : commands) {
    for (const QJsonValue& command : entry.second) {
      set << command.toObject().value(QStringLiteral("owner")).toString() + QLatin1Char('=') +
                 command.toObject().value(QStringLiteral("value")).toString();
    }
  }
  return set;
}

void equalPartTests() {
  const QString design = QStringLiteral("a.mitcad");
  const QString c1 = QStringLiteral("C1");
  const QString c4 = QStringLiteral("C4");
  const QString c7 = QStringLiteral("C7");
  const QString first = QStringLiteral("P-0001");
  const QString typed = QStringLiteral("BV-1");

  // One inserted after the first was numbered takes its number: no new one.
  const QJsonArray later = equalParts({{c1, first}, {c4, QString()}});
  QVector<MissingNumber> missing = missingNumbers({equalRow(c1, first, later), equalRow(c4, QString(), later)}, design);
  CHECK(missing.size() == 1 && newNumberCount(missing) == 0);
  CHECK(owners(missing.value(0)) == QStringList{c4});
  CHECK(settings(assignCommands(missing, {})) == QStringList{QStringLiteral("C4=P-0001")});

  // A row of two without a number takes one new number for both, beside
  // another part's.
  const QJsonArray both = equalParts({{c1, QString()}, {c4, QString()}});
  missing = missingNumbers({combinedRow(QString(), both), row(c7, QString())}, design);
  CHECK(missing.size() == 2 && newNumberCount(missing) == 2);
  CHECK(missing.value(0).name == QStringLiteral("Valve"));
  CHECK(settings(assignCommands(missing, {first, QStringLiteral("P-0002")})) ==
        (QStringList{QStringLiteral("C1=P-0001"), QStringLiteral("C4=P-0001"), QStringLiteral("C7=P-0002")}));
  // Numbered, nothing is missing; read-only, nothing can be set.
  CHECK(missingNumbers({combinedRow(first, equalParts({{c1, first}, {c4, first}}))}, design).isEmpty());
  QJsonObject locked = combinedRow(QString(), both);
  locked.insert(QStringLiteral("read_only"), QStringLiteral("Someone else is editing this design."));
  CHECK(missingNumbers({locked}, design).isEmpty());

  // A typed number stays: the others take the one that most have, the first
  // of as many.
  const QString c10 = QStringLiteral("C10");
  missing = missingNumbers(
      {combinedRow(typed, equalParts({{c1, typed}, {c4, first}, {c7, first}, {c10, QString()}}))}, design);
  CHECK(settings(assignCommands(missing, {})) == QStringList{QStringLiteral("C10=P-0001")});
  missing = missingNumbers({combinedRow(typed, equalParts({{c1, typed}, {c4, first}, {c7, QString()}}))}, design);
  CHECK(settings(assignCommands(missing, {})) == QStringList{QStringLiteral("C7=BV-1")});

  // One number on both is no number given twice, nor refused for either;
  // another part's use of it is.
  const QJsonArray numbered = equalParts({{c1, first}, {c4, first}});
  QVector<NumberUse> uses = numberUses({}, {combinedRow(first, numbered)}, design);
  CHECK(uses.size() == 2 && sharedNumbers(uses).isEmpty());
  CHECK(otherUse(uses, first, design, c1) == nullptr && otherUse(uses, first, design, c4) == nullptr);
  CHECK(otherUse(uses, first, design, c7) != nullptr);
  CHECK(otherUse(uses, first, QStringLiteral("b.mitcad"), c4) != nullptr);
  uses = numberUses({}, {combinedRow(first, numbered), row(c7, first)}, design);
  CHECK(sharedNumbers(uses) == QStringList{first});
}

} // namespace

int projectBomTests() {
  failures = 0;
  targetTests();
  numberTests();
  missingTests();
  equalPartTests();
  return failures;
}
MITCAD_UNIT_TEST(projectBomTests);
