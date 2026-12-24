// SPDX-License-Identifier: MIT
// The constraints of 2D drafting on the canvas (mitcad#4753): what
// drafting_view's `constraints` gives is read whole; the symbols of one
// point make one row of the sketch's boxes beside it, a symbol out of sight
// is left out; a dynamic constraint's value stands off its line above it on
// the screen; the pointer finds the mark under it; the log says what is
// drawn, hidden ones as hidden. Plain Qt (no painter: the layout alone).
#include "UnitTests.hpp"
#include "drawings/DraftConstraintMarks.hpp"

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QPointF>
#include <QRectF>
#include <QString>

#include <cmath>
#include <cstdio>

namespace {

using mitcad::drawings::DraftConstraintHit;
using mitcad::drawings::DraftConstraintLook;
using mitcad::drawings::DraftConstraintMarks;
using mitcad::drawings::DraftConstraintPlaced;

// What drafting_view answers of a paper space with a horizontal line from
// 0,0 to 100,0 (Horizontal and Parallel symbols at its middle, a Fix far
// off), its length d1 dynamic, conflicting, and one fully constrained line.
const char* const kAnswer = R"({
  "symbols_shown": true,
  "dynamic_shown": true,
  "symbols": [
    {"constraint": "2A", "kind": "horizontal", "entity": "20", "at": [50, 0]},
    {"constraint": "2B", "kind": "parallel", "entity": "20", "at": [50, 0]},
    {"constraint": "2C", "kind": "fix", "entity": "21", "at": [5000, 0], "state": "conflicting"}
  ],
  "dynamic": [
    {"constraint": "2D", "kind": "aligned", "name": "d1", "expression": "80", "text": "d1=80",
     "shape": {"type": "linear", "a": [0, 0], "b": [100, 0], "angle": 0}, "state": "conflicting"}
  ],
  "fully_constrained": [[0, 10, 100, 10]],
  "groups": 2,
  "unmet": 1,
  "fully": 1
})";

bool samePoint(const QPointF& a, const QPointF& b) { return std::hypot(a.x() - b.x(), a.y() - b.y()) < 1e-9; }

} // namespace

int draftConstraintMarksTests() {
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "draft_constraint_marks: %s\n", message);
      ++failures;
    }
  };
  const QJsonObject answer = QJsonDocument::fromJson(QByteArray(kAnswer)).object();
  const DraftConstraintMarks marks = mitcad::drawings::parseDraftConstraintMarks(answer);
  check(marks.present && marks.symbolsShown && marks.dynamicShown, "read: present and shown");
  check(marks.symbols.size() == 3 && marks.dynamic.size() == 1, "read: three symbols, one value");
  check(marks.symbols.at(2).state == QStringLiteral("conflicting"), "read: a symbol's state");
  check(marks.dynamic.at(0).shape.type == QStringLiteral("linear") && marks.dynamic.at(0).name == QStringLiteral("d1"),
        "read: the value's shape and name");
  check(marks.fullyConstrained.size() == 1 && marks.fullyConstrained.at(0).size() == 2,
        "read: the fully constrained outline");
  check(marks.groups == 2 && marks.unmet == 1 && marks.fully == 1, "read: the counts");
  check(!mitcad::drawings::parseDraftConstraintMarks(QJsonObject()).present, "an empty answer: none");

  // The space on the screen: y down, its origin at 200,200, a pixel a unit.
  const auto toWidget = [](const QPointF& p) { return QPointF(200.0 + p.x(), 200.0 - p.y()); };
  const QRectF area(0.0, 0.0, 800.0, 600.0);
  const auto width = [](const QString& text) { return 7.0 * static_cast<double>(text.size()); };
  const DraftConstraintPlaced placed = mitcad::drawings::placeDraftConstraintMarks(
      nullptr, marks, toWidget, area, DraftConstraintLook(), QString(), QString(), width);
  int symbols = 0;
  int values = 0;
  QRectF first;
  QRectF second;
  QRectF value;
  for (const DraftConstraintHit& hit : placed.hits) {
    if (hit.dynamic) {
      ++values;
      value = hit.box;
    } else {
      ++symbols;
      if (hit.kind == QStringLiteral("horizontal")) {
        first = hit.box;
      } else if (hit.kind == QStringLiteral("parallel")) {
        second = hit.box;
      }
    }
  }
  check(symbols == 2, "the symbol out of sight left out");
  check(values == 1, "the value drawn");
  // One row beside the line's middle (250,200 on the screen): the boxes
  // the sketch's size, side by side.
  check(std::abs(first.width() - mitcad::drawings::kDraftSymbolSize) < 1e-9, "a symbol's box the sketch's size");
  check(first.left() > 250.0 && std::abs(first.top() - second.top()) < 1e-9, "one row beside its point");
  check(std::abs(second.left() - first.right() - mitcad::drawings::kDraftSymbolGap) < 1e-9,
        "the second symbol after the first");
  // The value above the line, its middle over the line's middle.
  check(samePoint(value.center(), QPointF(250.0, 200.0 - mitcad::drawings::kDraftDimensionOffset)),
        "the value stands off above the line's middle");
  check(std::abs(value.width() - (7.0 * 5 + 8.0)) < 1e-9, "the value's box round its text");
  // Under the pointer.
  const auto hit = mitcad::drawings::draftConstraintHitAt(placed.hits, value.center());
  check(hit && hit->dynamic && hit->name == QStringLiteral("d1") && hit->constraint == QStringLiteral("2D"),
        "the value found under the pointer");
  const auto symbol = mitcad::drawings::draftConstraintHitAt(placed.hits, second.center());
  check(symbol && !symbol->dynamic && symbol->constraint == QStringLiteral("2B"), "a symbol found under the pointer");
  check(!mitcad::drawings::draftConstraintHitAt(placed.hits, QPointF(5.0, 5.0)), "nothing elsewhere");
  // What the log says.
  check(placed.text ==
            QStringLiteral("symbols: horizontal, parallel; dynamic: d1=80; unmet 1; conflicting 2; fully constrained 1"),
        "what the log says");
  {
    DraftConstraintMarks hidden = marks;
    hidden.symbolsShown = false;
    hidden.symbols.clear();
    hidden.dynamicShown = false;
    hidden.dynamic.clear();
    const DraftConstraintPlaced none = mitcad::drawings::placeDraftConstraintMarks(
        nullptr, hidden, toWidget, area, DraftConstraintLook(), QString(), QString(), width);
    check(none.hits.isEmpty(), "hidden: nothing drawn");
    check(none.text == QStringLiteral("symbols: hidden; dynamic: hidden; unmet 1; conflicting 0; fully constrained 1"),
          "hidden: what the log says");
  }
  // An annotational constraint's label (mitcad#5926): read, placed where
  // its label is to be picked and edited as a value, said apart in the log.
  {
    QJsonObject withLabel = answer;
    withLabel.insert(QStringLiteral("labels"),
                     QJsonDocument::fromJson(R"([{"constraint": "2E", "kind": "aligned", "name": "d2",
                                                  "expression": "2*6", "at": [40, 30]}])")
                         .array());
    const DraftConstraintMarks labelled = mitcad::drawings::parseDraftConstraintMarks(withLabel);
    check(labelled.labels.size() == 1 && labelled.labels.at(0).name == QStringLiteral("d2") &&
              samePoint(labelled.labels.at(0).at, QPointF(40.0, 30.0)),
          "read: an annotational constraint's label");
    const DraftConstraintPlaced placedLabel = mitcad::drawings::placeDraftConstraintMarks(
        nullptr, labelled, toWidget, area, DraftConstraintLook(), QString(), QString(), width);
    const auto label = mitcad::drawings::draftConstraintHitAt(placedLabel.hits, QPointF(240.0, 170.0));
    check(label && label->dynamic && label->annotational && label->constraint == QStringLiteral("2E") &&
              label->expression == QStringLiteral("2*6"),
          "the annotational constraint's label found under the pointer, editable");
    check(placedLabel.text == QStringLiteral("symbols: horizontal, parallel; dynamic: d1=80; unmet 1; conflicting 2; "
                                             "fully constrained 1; annotational: d2=2*6"),
          "the log says the annotational labels after the rest");
  }
  return failures;
}
MITCAD_UNIT_TEST(draftConstraintMarksTests);
