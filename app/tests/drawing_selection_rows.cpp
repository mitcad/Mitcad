// SPDX-License-Identifier: MIT
// The Drawing panel of several selected items (mitcad#5471, GitHub
// mitcad/Mitcad#1749): the rows it shows besides Color and Delete are those
// of the single panels that every selected item takes (selectionRows):
// a view's rows only when only views are selected (no Rotation with a
// detail among them, none with a view of a linked drawing), a dimension's
// for dimensions, Text Height for whatever writes letters, nothing for
// views and annotations together.
#include "UnitTests.hpp"
#include "drawings/DrawingTools.hpp"

#include <cstdio>
#include <initializer_list>

#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drawing_selection_rows.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QStringList list(std::initializer_list<const char*> items) {
  QStringList out;
  for (const char* item : items) {
    out << QString::fromLatin1(item);
  }
  return out;
}

} // namespace

int drawingSelectionRowsTests() {
  using mitcad::drawings::selectionRows;
  using mitcad::drawings::selectionRowTakes;
  const QStringList none;
  // Two views: the reporter's six rows.
  CHECK(selectionRows(list({"base", "projected"}), none) ==
        list({"scale", "rotation", "hidden_lines", "tangent_edges", "shaded", "center_marks"}));
  // A detail turns with its parent: no Rotation.
  CHECK(selectionRows(list({"base", "detail"}), none) ==
        list({"scale", "hidden_lines", "tangent_edges", "shaded", "center_marks"}));
  // A section keeps the row (its own draws none; the panel leaves it out).
  CHECK(selectionRows(list({"base", "section"}), none).contains(QStringLiteral("hidden_lines")));
  // A view of a linked drawing takes none of them.
  CHECK(selectionRows(list({"base", "linked"}), none).isEmpty());
  // Three length dimensions: the dimension's rows.
  CHECK(selectionRows(none, list({"linear", "linear", "linear"})) ==
        list({"prefix", "tolerance", "decimals", "before", "after", "arrows", "height"}));
  // A length and an angle: no Prefix, no Tolerance (degrees and lengths).
  CHECK(selectionRows(none, list({"linear", "angle"})) == list({"decimals", "before", "after", "arrows", "height"}));
  // Two angles: their Tolerance; an ordinate has no Arrows.
  CHECK(selectionRows(none, list({"angle", "angle"})).contains(QStringLiteral("tolerance")));
  CHECK(!selectionRows(none, list({"linear", "ordinate"})).contains(QStringLiteral("arrows")));
  // A dimension and a hole callout: Text Before and After, Text Height.
  CHECK(selectionRows(none, list({"diameter", "hole_callout"})) == list({"before", "after", "height"}));
  // Notes and texts, balloons: Text Height.
  CHECK(selectionRows(none, list({"note", "text"})) == list({"height"}));
  CHECK(selectionRows(none, list({"balloon", "balloon"})) == list({"height"}));
  // Datum symbols: Terminator and Text Height.
  CHECK(selectionRows(none, list({"datum", "datum"})) == list({"terminator", "height"}));
  // Surface finish symbols: Surface, Requirement, Rotation, Text Height.
  CHECK(selectionRows(none, list({"finish", "finish"})) ==
        list({"process", "finish_text", "finish_rotation", "height"}));
  // Weld symbols: their fields and Text Height.
  CHECK(selectionRows(none, list({"weld", "weld"})) == list({"weld", "height"}));
  // A note and a dimension: Text Height only (Color is the panel's own).
  CHECK(selectionRows(none, list({"note", "linear"})) == list({"height"}));
  // A note and a line: nothing they share.
  CHECK(selectionRows(none, list({"note", "line"})).isEmpty());
  // A view and an annotation: no rows of either.
  CHECK(selectionRows(list({"base"}), list({"linear"})).isEmpty());
  CHECK(selectionRows(none, none).isEmpty());
  // An item not known (gone meanwhile) takes nothing.
  CHECK(selectionRows(none, list({"linear", ""})).isEmpty());
  CHECK(!selectionRowTakes(QStringLiteral("height"), QStringLiteral("centerline"), false));
  CHECK(selectionRowTakes(QStringLiteral("before"), QStringLiteral("hole_callout"), false));
  CHECK(!selectionRowTakes(QStringLiteral("scale"), QStringLiteral("linear"), false));
  return failures;
}

MITCAD_UNIT_TEST(drawingSelectionRowsTests);
