// SPDX-License-Identifier: MIT
// The Material and Appearance tools' Default entry on the copies of a
// pattern (mitcad#3158): a copy that takes its source's material has none
// of its own (the picker starts on Default), and Default names the
// material it then takes, from the rows of the `bodies` query; with a body
// made otherwise, or a component, among the targets it is the root's
// default as before.
#include "UnitTests.hpp"
#include "commands/MaterialBinding.hpp"

#include <cstdio>
#include <initializer_list>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "material_default_entry.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonObject row(std::initializer_list<std::pair<const char*, const char*>> fields) {
  QJsonObject object;
  for (const auto& [key, value] : fields) {
    object.insert(QString::fromUtf8(key), QString::fromUtf8(value));
  }
  return object;
}

// Board (F2.b0) of Wood - Oak painted red; its pattern's copies F3.b0
// (following it) and F3.b1 (PLA of its own); Block (F4.b0), made
// otherwise; F5.b0 a copy of Block, which has no material.
QJsonArray bodies() {
  QJsonArray rows;
  rows.append(row({{"uid", "F2.b0"}, {"name", "Board"}, {"material", "wood_oak"}, {"appearance", "paint_red"}}));
  rows.append(row({{"uid", "F3.b0"},
                   {"name", "Body2"},
                   {"material", "wood_oak"},
                   {"material_from", "F2.b0"},
                   {"default_material", "wood_oak"},
                   {"default_material_from", "F2.b0"},
                   {"appearance", "paint_red"},
                   {"appearance_from", "F2.b0"},
                   {"default_appearance_from", "F2.b0"}}));
  rows.append(row({{"uid", "F3.b1"},
                   {"name", "Body3"},
                   {"material", "pla"},
                   {"default_material", "wood_oak"},
                   {"default_material_from", "F2.b0"},
                   {"appearance", "paint_red"},
                   {"appearance_from", "F2.b0"},
                   {"default_appearance_from", "F2.b0"}}));
  rows.append(row({{"uid", "F4.b0"}, {"name", "Block"}, {"material", "abs"}}));
  rows.append(row({{"uid", "F5.b0"}, {"name", "Body5"}}));
  return rows;
}

void ownTests() {
  const QJsonArray rows = bodies();
  // The copy that follows the board has no material of its own: Default.
  CHECK(mitcad::ownMaterialOf(rows[1].toObject()).isEmpty());
  CHECK(mitcad::ownMaterialOf(rows[2].toObject()) == QStringLiteral("pla"));
  CHECK(mitcad::ownMaterialOf(rows[0].toObject()) == QStringLiteral("wood_oak"));
  CHECK(mitcad::ownAppearanceOf(rows[1].toObject()).isEmpty());
  CHECK(mitcad::ownAppearanceOf(rows[0].toObject()) == QStringLiteral("paint_red"));
}

void defaultTests() {
  const QJsonArray rows = bodies();
  // One copy: Default gives the board's material, its line says whose.
  mitcad::DefaultTaken taken = mitcad::defaultTaken(rows, {QStringLiteral("F3.b0")}, false);
  CHECK(taken.material == QStringLiteral("wood_oak"));
  CHECK(taken.from == QStringLiteral("Board"));
  CHECK(mitcad::defaultEntryLine(taken) == QStringLiteral("No material of its own: Board's, which it was made from"));
  // A copy with a material of its own: Default still gives the board's.
  taken = mitcad::defaultTaken(rows, {QStringLiteral("F3.b0"), QStringLiteral("F3.b1")}, false);
  CHECK(taken.material == QStringLiteral("wood_oak"));
  CHECK(taken.from == QStringLiteral("Board"));
  // A body made otherwise, a copy of a body without a material, or a
  // component among the targets: the root's default, as before.
  CHECK(mitcad::defaultTaken(rows, {QStringLiteral("F3.b0"), QStringLiteral("F4.b0")}, false).material.isEmpty());
  CHECK(mitcad::defaultTaken(rows, {QStringLiteral("F5.b0")}, false).material.isEmpty());
  CHECK(mitcad::defaultTaken(rows, {QStringLiteral("F3.b0")}, true).material.isEmpty());
  CHECK(mitcad::defaultTaken(rows, {}, false).material.isEmpty());
  CHECK(mitcad::defaultEntryLine(mitcad::DefaultTaken()) == QStringLiteral("No material of its own"));
  // Copies of two sources of one material: named, without one body.
  QJsonArray two = rows;
  two.append(row({{"uid", "F6.b0"},
                  {"name", "Body6"},
                  {"material_from", "F7.b0"},
                  {"default_material", "wood_oak"},
                  {"default_material_from", "F7.b0"}}));
  taken = mitcad::defaultTaken(two, {QStringLiteral("F3.b0"), QStringLiteral("F6.b0")}, false);
  CHECK(taken.material == QStringLiteral("wood_oak"));
  CHECK(taken.from.isEmpty());
  CHECK(mitcad::defaultEntryLine(taken) ==
        QStringLiteral("No material of its own: that of the bodies they were made from"));
  // The Appearance tool's Default on the copies: the board's look.
  CHECK(mitcad::defaultAppearanceFrom(rows, {QStringLiteral("F3.b0"), QStringLiteral("F3.b1")}) ==
        QStringLiteral("Board"));
  CHECK(mitcad::defaultAppearanceFrom(rows, {QStringLiteral("F3.b0"), QStringLiteral("F4.b0")}).isEmpty());
  CHECK(mitcad::defaultAppearanceEntryLine(QStringLiteral("Board")) ==
        QStringLiteral("No appearance of its own: Board's, which it was made from"));
}

} // namespace

int materialDefaultEntryTests() {
  ownTests();
  defaultTests();
  return failures;
}
MITCAD_UNIT_TEST(materialDefaultEntryTests);
