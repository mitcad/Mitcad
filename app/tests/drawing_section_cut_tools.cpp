// SPDX-License-Identifier: MIT
// Section View's Cut (mitcad#3954): Straight by default; an Offset
// Section's or an Angled Section's corners clicked on a view go to the
// model as the section's path of that kind, the last click where the view
// goes; a straight line's two ends as before.
#include "UnitTests.hpp"
#include "drawings/DrawingTools.hpp"

#include <cstdio>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drawing_section_cut_tools.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

mitcad::drawings::ToolPicks clicksOn(int view, QVector<QPointF> points) {
  mitcad::drawings::ToolPicks out;
  out.view = view;
  out.points = std::move(points);
  return out;
}

} // namespace

int drawingSectionCutToolsTests() {
  using namespace mitcad::drawings;
  const DrawingToolDef* section = drawingTool(QStringLiteral("drawing.section_view"));
  CHECK(section != nullptr);
  if (section == nullptr) {
    return failures;
  }
  // Cut: Straight until chosen, with Offset Section and Angled Section.
  bool cut = false;
  for (const ToolOption& option : section->options) {
    if (option.id == QStringLiteral("cut")) {
      cut = option.kind == ToolOption::Kind::Choice && option.defaultValue == QStringLiteral("straight") &&
            option.label == QStringLiteral("Cut") && option.choices.size() == 3 &&
            option.choices.at(1).second == QStringLiteral("Offset Section") &&
            option.choices.at(2).second == QStringLiteral("Angled Section");
    }
  }
  CHECK(cut);

  // An offset section: four corners, then where the view goes.
  const QVector<QPointF> offset{QPointF(80, 110), QPointF(95, 110), QPointF(95, 120), QPointF(120, 120),
                                QPointF(100, 60)};
  QJsonObject command = section->command(QStringLiteral("D1"), 0, clicksOn(1, offset),
                                         {{QStringLiteral("cut"), QStringLiteral("offset")}});
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("add_drawing_view"));
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("section"));
  CHECK(command.value(QStringLiteral("parent")).toInt() == 1);
  CHECK(command.value(QStringLiteral("cut")).toString() == QStringLiteral("offset"));
  const QJsonArray path = command.value(QStringLiteral("path")).toArray();
  CHECK(path.size() == 4);
  CHECK(path.at(2).toArray() == QJsonArray({95.0, 120.0}));
  CHECK(command.value(QStringLiteral("at")).toArray() == QJsonArray({100.0, 60.0}));
  CHECK(!command.contains(QStringLiteral("line")));

  // An angled section: start, bend and end, then where the view goes.
  command = section->command(QStringLiteral("D1"), 0,
                             clicksOn(1, {QPointF(80, 110), QPointF(100, 110), QPointF(115, 125), QPointF(100, 60)}),
                             {{QStringLiteral("cut"), QStringLiteral("angled")}});
  CHECK(command.value(QStringLiteral("cut")).toString() == QStringLiteral("angled"));
  CHECK(command.value(QStringLiteral("path")).toArray().size() == 3);
  // Too few clicks for a path: nothing yet.
  CHECK(section
            ->command(QStringLiteral("D1"), 0, clicksOn(1, {QPointF(80, 110), QPointF(100, 110), QPointF(100, 60)}),
                      {{QStringLiteral("cut"), QStringLiteral("angled")}})
            .isEmpty());

  // Straight, as before: the line's two ends and the view's place.
  command = section->command(QStringLiteral("D1"), 0,
                             clicksOn(1, {QPointF(85, 105), QPointF(85, 135), QPointF(150, 120)}), {});
  CHECK(command.value(QStringLiteral("line")).toArray().size() == 2);
  CHECK(!command.contains(QStringLiteral("path")) && !command.contains(QStringLiteral("cut")));
  CHECK(command.value(QStringLiteral("at")).toArray() == QJsonArray({150.0, 120.0}));
  return failures;
}

MITCAD_UNIT_TEST(drawingSectionCutToolsTests);
