// SPDX-License-Identifier: MIT
// Select Parent and Select Child (mitcad#5212; framework/SelectionStep.hpp)
// on a design with a root body, the component Part placed twice (O1, O3)
// and Inner nested in its first placement (O1/O2): a face, an edge and a
// vertex step to their body in the occurrence they were picked in, a body
// to its occurrence, an occurrence to the one it is placed in, sketch items
// to their sketch and a sketch to its component; the root's items and a
// top-level occurrence are at the top; a mixed selection merges what meets;
// the stack steps back exactly and drops itself on any other selection; the
// wheel's keys, its delta and the notches of a high-resolution wheel; what a
// click with Alt or Alt+Shift takes (mitcad#8142).
#include "UnitTests.hpp"
#include "framework/SelectionStep.hpp"

#include <array>
#include <cstdio>

#include <QPoint>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "selection_step.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(condition) check((condition), #condition, __LINE__)

using mitcad::parentSelection;
using mitcad::SelectionItem;
using mitcad::SelectionStepLookup;
using mitcad::SelectionStepNotches;
using mitcad::SelectionStepStack;
using mitcad::SelectKind;
using mitcad::Selection;

QString text(const char* s) { return QString::fromLatin1(s); }

SelectionItem item(SelectKind kind, const char* owner, const char* name = "", const char* occurrence = "") {
  return SelectionItem{kind, text(owner), text(name), QString(), text(occurrence)};
}

// Part (C1) at O1 and O3, Inner (C2) at O1/O2 and O3/O4; F9.b0 a mesh body.
SelectionStepLookup lookup() {
  SelectionStepLookup design;
  design.component = [](const QString& occurrence) {
    return occurrence.endsWith(QLatin1String("O2")) || occurrence.endsWith(QLatin1String("O4")) ? text("C2")
                                                                                                 : text("C1");
  };
  design.meshBody = [](const QString& body) { return body == QLatin1String("F9.b0"); };
  return design;
}

SelectionItem parentOf(const SelectionItem& picked) {
  return mitcad::selectionParent(picked, lookup()).value_or(SelectionItem());
}

void stepsUp() {
  // An edge of Core in Inner (O1/O2): its body there, the occurrence, Part:1.
  const SelectionItem edge = item(SelectKind::Edge, "F3.b0", "E{F3:side0|F3:top}", "O1/O2");
  const SelectionItem body = parentOf(edge);
  CHECK(body == item(SelectKind::Body, "F3.b0", "", "O1/O2"));
  CHECK(body.geometry.isEmpty());
  const SelectionItem inner = parentOf(body);
  CHECK(inner == item(SelectKind::Component, "C2", "", "O1/O2"));
  const SelectionItem part = parentOf(inner);
  CHECK(part == item(SelectKind::Component, "C1", "", "O1"));
  CHECK(!mitcad::selectionParent(part, lookup()).has_value());
  // A face and a vertex likewise; a mesh body's face to the body named so.
  CHECK(parentOf(item(SelectKind::Face, "F3.b0", "F3:top", "O1/O2")) == body);
  CHECK(parentOf(item(SelectKind::Vertex, "F3.b0", "V{F3:a|F3:b|F3:c}", "O1/O2")) == body);
  CHECK(parentOf(item(SelectKind::Face, "F9.b0", "F9:m0")).geometry == QStringLiteral("mesh"));
}

void placedTwice() {
  // A face of Plate in Part:2 (O3) steps to Plate in O3, then Part:2.
  const SelectionItem face = item(SelectKind::Face, "F2.b0", "F2:top", "O3");
  const SelectionItem body = parentOf(face);
  CHECK(body == item(SelectKind::Body, "F2.b0", "", "O3"));
  CHECK(body != item(SelectKind::Body, "F2.b0", "", "O1"));
  CHECK(parentOf(body) == item(SelectKind::Component, "C1", "", "O3"));
}

void rootAndSketches() {
  // A root body is at the top; its face steps to it.
  const SelectionItem block = item(SelectKind::Body, "F1.b0");
  CHECK(parentOf(item(SelectKind::Edge, "F1.b0", "E{F1:side0|F1:top}")) == block);
  CHECK(!mitcad::selectionParent(block, lookup()).has_value());
  // Sketch items to their sketch; a sketch in a component to it, in the
  // root nowhere.
  CHECK(parentOf(item(SelectKind::Profile, "F5", "r{c1}", "O1")) == item(SelectKind::Sketch, "F5", "", "O1"));
  CHECK(parentOf(item(SelectKind::SketchCurve, "F5", "c2", "O1")) == item(SelectKind::Sketch, "F5", "", "O1"));
  CHECK(parentOf(item(SelectKind::SketchPoint, "F5", "p3", "O1")) == item(SelectKind::Sketch, "F5", "", "O1"));
  CHECK(parentOf(item(SelectKind::Sketch, "F5", "", "O1")) == item(SelectKind::Component, "C1", "", "O1"));
  CHECK(!mitcad::selectionParent(item(SelectKind::Sketch, "F6"), lookup()).has_value());
  // A construction plane in Inner to Inner; features and fixed planes stay.
  CHECK(parentOf(item(SelectKind::Plane, "F7", "", "O1/O2")) == item(SelectKind::Component, "C2", "", "O1/O2"));
  CHECK(!mitcad::selectionParent(item(SelectKind::Feature, "F8"), lookup()).has_value());
  CHECK(!mitcad::selectionParent(item(SelectKind::Plane, "fixed", "{}"), lookup()).has_value());
}

void wholeSelections() {
  // Two edges of one body merge into the body; a root body stays beside it.
  const Selection edges{item(SelectKind::Edge, "F3.b0", "E{a|b}", "O1/O2"),
                        item(SelectKind::Edge, "F3.b0", "E{b|c}", "O1/O2"), item(SelectKind::Body, "F1.b0")};
  const auto up = parentSelection(edges, lookup());
  CHECK(up.has_value());
  CHECK(up && *up == (Selection{item(SelectKind::Body, "F3.b0", "", "O1/O2"), item(SelectKind::Body, "F1.b0")}));
  // A body and its occurrence: both to the occurrence's level, once.
  const Selection mixed{item(SelectKind::Body, "F2.b0", "", "O1/O2"), item(SelectKind::Component, "C2", "", "O1/O2")};
  const auto merged = parentSelection(mixed, lookup());
  CHECK(merged && *merged == (Selection{item(SelectKind::Component, "C2", "", "O1/O2"),
                                        item(SelectKind::Component, "C1", "", "O1")}));
  // At the top: none, also for an empty selection.
  CHECK(!parentSelection(Selection{item(SelectKind::Component, "C1", "", "O1"), item(SelectKind::Body, "F1.b0")},
                         lookup())
             .has_value());
  CHECK(!parentSelection(Selection(), lookup()).has_value());
}

void stack() {
  const Selection edge{item(SelectKind::Edge, "F3.b0", "E{a|b}", "O1/O2")};
  const Selection body{item(SelectKind::Body, "F3.b0", "", "O1/O2")};
  const Selection inner{item(SelectKind::Component, "C2", "", "O1/O2")};
  SelectionStepStack steps;
  CHECK(!steps.canStepDown(edge));
  steps.steppedUp(edge, body);
  steps.selectionChanged(body); // the step's own selection keeps it
  steps.steppedUp(body, inner);
  CHECK(steps.depth() == 2);
  CHECK(steps.canStepDown(inner));
  CHECK(!steps.canStepDown(body));
  CHECK(steps.stepDown() == body);
  CHECK(steps.canStepDown(body));
  CHECK(steps.stepDown() == edge);
  CHECK(!steps.canStepDown(edge));
  // Another selection drops it; the same items in another order do not.
  steps.steppedUp(edge, body);
  const Selection two{item(SelectKind::Body, "F1.b0"), item(SelectKind::Body, "F3.b0", "", "O1/O2")};
  steps.steppedUp(two, inner);
  CHECK(steps.depth() == 1); // `two` was not the step's selection: a new stack
  steps.selectionChanged(inner);
  CHECK(steps.canStepDown(inner));
  steps.selectionChanged(Selection{item(SelectKind::Body, "F1.b0")});
  CHECK(steps.depth() == 0);
  CHECK(!steps.canStepDown(inner));
  steps.steppedUp(edge, two);
  steps.selectionChanged(Selection{two.at(1), two.at(0)});
  CHECK(steps.canStepDown(Selection{two.at(1), two.at(0)}));
}

void wheel() {
  CHECK(mitcad::selectionStepKeys(Qt::ControlModifier | Qt::ShiftModifier));
  CHECK(mitcad::selectionStepKeys(Qt::ControlModifier | Qt::ShiftModifier | Qt::KeypadModifier));
  CHECK(!mitcad::selectionStepKeys(Qt::ControlModifier));
  CHECK(!mitcad::selectionStepKeys(Qt::ShiftModifier));
  CHECK(!mitcad::selectionStepKeys(Qt::NoModifier));
  CHECK(!mitcad::selectionStepKeys(Qt::ControlModifier | Qt::ShiftModifier | Qt::AltModifier));
  CHECK(!mitcad::selectionStepKeys(Qt::ControlModifier | Qt::ShiftModifier | Qt::MetaModifier));
  // Vertical, else sideways (Shift on macOS); the hand's direction.
  CHECK(mitcad::selectionStepDelta(QPoint(0, 120), false) == 120);
  CHECK(mitcad::selectionStepDelta(QPoint(-120, 0), false) == -120);
  CHECK(mitcad::selectionStepDelta(QPoint(0, 120), true) == -120);
  // A detented wheel: a notch a message, several in one.
  SelectionStepNotches notches;
  CHECK(notches.add(120, 0) == 1);
  CHECK(notches.add(240, 10) == 2);
  CHECK(notches.add(-360, 20) == -3);
  // A high-resolution wheel: one step per whole notch, not per message.
  notches.reset();
  int steps = 0;
  for (int i = 0; i < 16; ++i) {
    steps += notches.add(15, 100 + i * 5);
  }
  CHECK(steps == 2);
  CHECK(notches.add(0, 200) == 0);
  // A part notch is dropped after a pause and by a turn the other way.
  CHECK(notches.add(60, 300) == 0);
  CHECK(notches.add(60, 1000) == 0);
  CHECK(notches.add(-60, 1010) == 0);
  CHECK(notches.add(-60, 1020) == -1);
}

// What Alt, Alt+Shift and Ctrl with them pick (mitcad#8142) from a face, an
// edge and a vertex of Plate in Part:2, of Core in the nested Inner and of the
// root's Block.
void wholePicks() {
  using mitcad::WholePick;
  using mitcad::wholePickOf;
  CHECK(wholePickOf(Qt::AltModifier) == WholePick::Body);
  CHECK(wholePickOf(Qt::AltModifier | Qt::ControlModifier) == WholePick::Body);
  CHECK(wholePickOf(Qt::AltModifier | Qt::ShiftModifier) == WholePick::Component);
  CHECK(wholePickOf(Qt::AltModifier | Qt::ShiftModifier | Qt::ControlModifier) == WholePick::Component);
  CHECK(wholePickOf(Qt::ShiftModifier | Qt::ControlModifier) == WholePick::None);
  CHECK(wholePickOf(Qt::AltModifier | Qt::MetaModifier) == WholePick::None);
  // Shift with Alt does not add; Ctrl does.
  CHECK(mitcad::wholePickSelectionKeys(Qt::AltModifier | Qt::ShiftModifier) == Qt::AltModifier);
  CHECK(mitcad::wholePickSelectionKeys(Qt::AltModifier | Qt::ShiftModifier | Qt::ControlModifier) ==
        (Qt::AltModifier | Qt::ControlModifier));
  CHECK(mitcad::wholePickSelectionKeys(Qt::ShiftModifier) == Qt::ShiftModifier);
  const auto pick = [](SelectionItem picked, Qt::KeyboardModifiers keys) {
    picked.at = std::array<double, 3>{1.0, 2.0, 3.0};
    const auto taken = mitcad::wholePickItem(picked, wholePickOf(keys), lookup());
    CHECK(!taken || taken->at == picked.at);
    return taken.value_or(SelectionItem());
  };
  const Qt::KeyboardModifiers alt = Qt::AltModifier;
  const Qt::KeyboardModifiers altShift = Qt::AltModifier | Qt::ShiftModifier;
  const struct {
    SelectKind kind;
    const char* name;
  } parts[] = {{SelectKind::Face, "F:top"}, {SelectKind::Edge, "E{a|b}"}, {SelectKind::Vertex, "V{a|b|c}"},
               {SelectKind::Body, ""}};
  for (const auto& part : parts) {
    // A component placed twice: the placement under the pointer.
    CHECK(pick(item(part.kind, "F2.b0", part.name, "O3"), alt) == item(SelectKind::Body, "F2.b0", "", "O3"));
    CHECK(pick(item(part.kind, "F2.b0", part.name, "O3"), altShift) == item(SelectKind::Component, "C1", "", "O3"));
    // A nested one: the innermost.
    CHECK(pick(item(part.kind, "F3.b0", part.name, "O1/O2"), altShift) ==
          item(SelectKind::Component, "C2", "", "O1/O2"));
    // In no component: the body with either.
    CHECK(pick(item(part.kind, "F1.b0", part.name), alt) == item(SelectKind::Body, "F1.b0"));
    CHECK(pick(item(part.kind, "F1.b0", part.name), altShift) == item(SelectKind::Body, "F1.b0"));
  }
  // Without Alt the item itself; a sketch curve is no body's.
  const SelectionItem face = item(SelectKind::Face, "F2.b0", "F2:top", "O3");
  CHECK(pick(face, Qt::ControlModifier) == face);
  CHECK(!pick(item(SelectKind::SketchCurve, "F5", "c2", "O1"), alt).isValid());
}

} // namespace

int selectionStepTests() {
  stepsUp();
  placedTwice();
  rootAndSketches();
  wholeSelections();
  stack();
  wheel();
  wholePicks();
  return failures;
}
MITCAD_UNIT_TEST(selectionStepTests);
