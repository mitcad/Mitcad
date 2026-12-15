// SPDX-License-Identifier: MIT
// Cycling the sketch tool families (mitcad#4711, GitHub mitcad/Mitcad#1606;
// sketch/SketchToolCycle.hpp) on the shipped layout: the four family
// commands and their submenus; Rectangles' five variants in the toolbar
// menu's order, five presses through them and the sixth back to 2-Point
// Rectangle; Lines, Circles and Arcs in their layout order; a variant
// started directly is where the next press goes on from; Next and Previous
// Sketch Tool step both ways and wrap, and do nothing while no variant runs;
// the remembered entry only with Remember variants and Share variants with
// toolbar both on; a variant that does not apply (a 3D sketch's) is skipped.
#include "UnitTests.hpp"
#include "framework/CommandLayout.hpp"
#include "sketch/SketchToolCycle.hpp"

#include <cstdio>
#include <functional>

#include <QFile>
#include <QJsonDocument>
#include <QSet>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_tool_cycle.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(condition) check((condition), #condition, __LINE__)

using mitcad::CommandLayout;
using namespace mitcad::sketch;

QString id(const char* text) { return QString::fromLatin1(text); }

CommandLayout shippedLayout() {
  QFile file(QStringLiteral(":/layout/default.json"));
  CHECK(file.open(QIODevice::ReadOnly));
  QString error;
  const CommandLayout layout = CommandLayout::fromJson(QJsonDocument::fromJson(file.readAll()).object(), &error);
  CHECK(error.isEmpty());
  return layout;
}

// Presses of a family key from nothing running: the variants started.
QStringList presses(const QStringList& variants, int count, const QString& entry = QString(),
                    const std::function<bool(const QString&)>& available = {}) {
  QStringList started;
  QString active;
  for (int i = 0; i < count; ++i) {
    active = toolCycleTarget(variants, active, entry, 1, true, available);
    started << active;
  }
  return started;
}

void familyTests(const CommandLayout& layout) {
  CHECK(toolCycleCommands() == QStringList({id("sketch.cycle_lines"), id("sketch.cycle_rectangles"),
                                            id("sketch.cycle_circles"), id("sketch.cycle_arcs")}));
  CHECK(toolCycleFamilyPath(id("sketch.cycle_rectangles")) == id("SKETCH/CREATE/Rectangles"));
  CHECK(toolCycleFamilyPath(id("sketch.rectangle")).isEmpty());
  CHECK(isToolCycleCommand(id("sketch.cycle_arcs")));
  CHECK(isToolCycleCommand(id(kNextSketchToolCommand)));
  CHECK(isToolCycleCommand(id(kPreviousSketchToolCommand)));
  CHECK(!isToolCycleCommand(id("sketch.line")));
  // Every family command has its submenu in the shipped layout.
  for (const QString& command : toolCycleCommands()) {
    CHECK(toolCycleVariants(layout, toolCycleFamilyPath(command)).size() >= 2);
  }
  CHECK(toolCycleVariants(layout, id("SKETCH/CREATE/Nothing")).isEmpty());
  CHECK(toolCycleFamilyOf(layout, id("sketch.rectangle_center")) == id("SKETCH/CREATE/Rectangles"));
  CHECK(toolCycleFamilyOf(layout, id("sketch.line_midpoint")) == id("SKETCH/CREATE/Lines"));
  CHECK(toolCycleFamilyOf(layout, id("sketch.point")).isEmpty());
  CHECK(toolCycleFamilyOf(layout, id("sketch.ellipse")).isEmpty()); // Other Geometry is no family
  CHECK(toolCycleFamilyOf(layout, QString()).isEmpty());
}

void rectanglesTests(const CommandLayout& layout) {
  const QStringList rectangles = toolCycleVariants(layout, id("SKETCH/CREATE/Rectangles"));
  const QStringList order = {id("sketch.rectangle"), id("sketch.rectangle_3pt"), id("sketch.rectangle_center"),
                             id("sketch.rectangle_rounded"), id("sketch.rectangle_rounded_center")};
  CHECK(rectangles == order);
  // The report's example: five presses through the five, the sixth back
  // to 2-Point Rectangle.
  CHECK(presses(rectangles, 6) == order + QStringList{id("sketch.rectangle")});
  // A variant started directly (Center Rectangle from the menu): the next
  // press goes on from it.
  CHECK(toolCycleTarget(rectangles, id("sketch.rectangle_center"), QString(), 1, true, {}) ==
        id("sketch.rectangle_rounded"));
  // A tool of another family running: the family is entered at its first.
  CHECK(toolCycleTarget(rectangles, id("sketch.circle_3pt"), QString(), 1, true, {}) == id("sketch.rectangle"));
}

void otherFamiliesTests(const CommandLayout& layout) {
  const QStringList lines = toolCycleVariants(layout, id("SKETCH/CREATE/Lines"));
  CHECK(lines == QStringList({id("sketch.line"), id("sketch.line_midpoint")}));
  CHECK(presses(lines, 3) == QStringList({id("sketch.line"), id("sketch.line_midpoint"), id("sketch.line")}));
  const QStringList circles = toolCycleVariants(layout, id("SKETCH/CREATE/Circles"));
  CHECK(circles.size() == 6);
  CHECK(circles.front() == id("sketch.circle"));
  CHECK(presses(circles, 7) == circles + QStringList{circles.front()});
  const QStringList arcs = toolCycleVariants(layout, id("SKETCH/CREATE/Arcs"));
  CHECK(arcs == QStringList({id("sketch.arc"), id("sketch.arc_center"), id("sketch.arc_tangent")}));
  CHECK(presses(arcs, 4) == arcs + QStringList{id("sketch.arc")});
}

void nextPreviousTests(const CommandLayout& layout) {
  const QStringList rectangles = toolCycleVariants(layout, id("SKETCH/CREATE/Rectangles"));
  CHECK(toolCycleTarget(rectangles, id("sketch.rectangle_3pt"), QString(), 1, false, {}) ==
        id("sketch.rectangle_center"));
  CHECK(toolCycleTarget(rectangles, id("sketch.rectangle_3pt"), QString(), -1, false, {}) == id("sketch.rectangle"));
  // Wrapping either way.
  CHECK(toolCycleTarget(rectangles, id("sketch.rectangle"), QString(), -1, false, {}) ==
        id("sketch.rectangle_rounded_center"));
  CHECK(toolCycleTarget(rectangles, id("sketch.rectangle_rounded_center"), QString(), 1, false, {}) ==
        id("sketch.rectangle"));
  // No variant running: nothing.
  CHECK(toolCycleTarget(rectangles, QString(), QString(), 1, false, {}).isEmpty());
  CHECK(toolCycleTarget(rectangles, QString(), QString(), -1, false, {}).isEmpty());
}

void entryTests(const CommandLayout& layout) {
  const QStringList rectangles = toolCycleVariants(layout, id("SKETCH/CREATE/Rectangles"));
  const QString chosen = id("sketch.rectangle_rounded");
  CHECK(toolCycleEntry(true, true, chosen) == chosen);
  CHECK(toolCycleEntry(true, false, chosen).isEmpty());
  CHECK(toolCycleEntry(false, true, chosen).isEmpty());
  CHECK(toolCycleEntry(false, false, chosen).isEmpty());
  // Entered at the remembered variant, then on in the menu's order.
  CHECK(presses(rectangles, 3, chosen) ==
        QStringList({chosen, id("sketch.rectangle_rounded_center"), id("sketch.rectangle")}));
  // A remembered id of no variant (a layout changed since): the first.
  CHECK(toolCycleTarget(rectangles, QString(), id("sketch.circle"), 1, true, {}) == id("sketch.rectangle"));
}

void availabilityTests(const CommandLayout& layout) {
  // As in a 3D sketch: Line and the arcs but Center Point Arc apply.
  const QSet<QString> applies = {id("sketch.line"), id("sketch.arc"), id("sketch.arc_tangent")};
  const auto available = [&applies](const QString& command) { return applies.contains(command); };
  const QStringList lines = toolCycleVariants(layout, id("SKETCH/CREATE/Lines"));
  CHECK(toolCycleTarget(lines, QString(), QString(), 1, true, available) == id("sketch.line"));
  // The only one that applies runs: no other to go to.
  CHECK(toolCycleTarget(lines, id("sketch.line"), QString(), 1, true, available).isEmpty());
  const QStringList arcs = toolCycleVariants(layout, id("SKETCH/CREATE/Arcs"));
  CHECK(presses(arcs, 3, QString(), available) ==
        QStringList({id("sketch.arc"), id("sketch.arc_tangent"), id("sketch.arc")}));
  CHECK(toolCycleTarget(arcs, id("sketch.arc"), QString(), -1, false, available) == id("sketch.arc_tangent"));
  // A remembered entry that does not apply: the first that does.
  CHECK(toolCycleTarget(arcs, QString(), id("sketch.arc_center"), 1, true, available) == id("sketch.arc"));
  // No variant applies (Rectangles in a 3D sketch): nothing.
  const QStringList rectangles = toolCycleVariants(layout, id("SKETCH/CREATE/Rectangles"));
  CHECK(toolCycleTarget(rectangles, QString(), QString(), 1, true, available).isEmpty());
}

int sketchToolCycleTests() {
  failures = 0;
  const CommandLayout layout = shippedLayout();
  familyTests(layout);
  rectanglesTests(layout);
  otherFamiliesTests(layout);
  nextPreviousTests(layout);
  entryTests(layout);
  availabilityTests(layout);
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(sketchToolCycleTests);
