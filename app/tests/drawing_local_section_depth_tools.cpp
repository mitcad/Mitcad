// SPDX-License-Identifier: MIT
// Section View's Local Section with its depth picked on a view across it
// (mitcad#3854): the Local Section Depth From option, the command for a
// boundary and the depth's click, and the commands of a local section
// changed from its view's panel (its depth picked again, its boundary drawn
// again).
#include "UnitTests.hpp"
#include "drawings/DrawingTools.hpp"

#include <cstdio>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drawing_local_section_depth_tools.cpp:%d: check failed: %s\n", line, expression);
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

int drawingLocalSectionDepthToolsTests() {
  using namespace mitcad::drawings;
  const DrawingToolDef* section = drawingTool(QStringLiteral("drawing.section_view"));
  CHECK(section != nullptr);
  if (section == nullptr) {
    return failures;
  }
  // Local Section Depth From: the value until chosen.
  bool from = false;
  for (const ToolOption& option : section->options) {
    if (option.id == QStringLiteral("local_depth_from")) {
      QStringList values;
      for (const auto& choice : option.choices) {
        values << choice.first;
      }
      from = option.kind == ToolOption::Kind::Choice && option.defaultValue == QStringLiteral("value") &&
             option.label == QStringLiteral("Local Section Depth From") &&
             values == QStringList({QStringLiteral("value"), QStringLiteral("picked")});
    }
  }
  CHECK(from);

  const QVector<QPointF> square{QPointF(90, 115), QPointF(110, 115), QPointF(110, 125), QPointF(90, 125)};
  QHash<QString, QString> picked{{QStringLiteral("local"), QStringLiteral("true")},
                                 {QStringLiteral("local_depth_from"), QStringLiteral("picked")}};
  // Picked: nothing before the depth's click on a view.
  CHECK(section->command(QStringLiteral("D1"), 0, clicksOn(1, square), picked).isEmpty());
  // The click on view 2: the boundary on view 1 cut to what is there.
  picked.insert(QStringLiteral("local_depth_view"), QStringLiteral("2"));
  picked.insert(QStringLiteral("local_depth_at"), QStringLiteral("160.5,121"));
  QJsonObject command = section->command(QStringLiteral("D1"), 0, clicksOn(1, square), picked);
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing_view"));
  CHECK(command.value(QStringLiteral("view")).toInt() == 1);
  const QJsonObject added = command.value(QStringLiteral("add_local_section")).toObject();
  CHECK(added.value(QStringLiteral("boundary")).toArray().size() == 4);
  CHECK(added.value(QStringLiteral("depth")).toDouble() == 10.0);
  const QJsonObject depthFrom = added.value(QStringLiteral("depth_from")).toObject();
  CHECK(depthFrom.value(QStringLiteral("view")).toInt() == 2);
  CHECK(depthFrom.value(QStringLiteral("at")).toArray() == QJsonArray({160.5, 121.0}));

  // The value: no depth_from, even with a click given.
  picked.insert(QStringLiteral("local_depth_from"), QStringLiteral("value"));
  command = section->command(QStringLiteral("D1"), 0, clicksOn(1, square), picked);
  CHECK(!command.value(QStringLiteral("add_local_section")).toObject().contains(QStringLiteral("depth_from")));

  // From the view's panel: the second local section of view 1 its depth
  // picked again on view 2.
  const QHash<QString, QString> depthOnly{{QStringLiteral("local"), QStringLiteral("true")},
                                          {QStringLiteral("local_depth_only"), QStringLiteral("true")},
                                          {QStringLiteral("local_index"), QStringLiteral("1")},
                                          {QStringLiteral("local_view"), QStringLiteral("1")},
                                          {QStringLiteral("local_depth_view"), QStringLiteral("2")},
                                          {QStringLiteral("local_depth_at"), QStringLiteral("150,118")}};
  command = section->command(QStringLiteral("D1"), 0, clicksOn(2, {QPointF(150, 118)}), depthOnly);
  CHECK(command.value(QStringLiteral("view")).toInt() == 1);
  CHECK(!command.contains(QStringLiteral("add_local_section")));
  const QJsonObject depthEdit = command.value(QStringLiteral("edit_local_section")).toObject();
  CHECK(depthEdit.value(QStringLiteral("index")).toInt() == 1);
  CHECK(depthEdit.value(QStringLiteral("depth_from")).toObject().value(QStringLiteral("view")).toInt() == 2);
  CHECK(!depthEdit.contains(QStringLiteral("boundary")) && !depthEdit.contains(QStringLiteral("depth")));

  // Its boundary drawn again: the corners and their shape, its depth kept.
  const QHash<QString, QString> redraw{{QStringLiteral("local"), QStringLiteral("true")},
                                       {QStringLiteral("local_boundary"), QStringLiteral("spline")},
                                       {QStringLiteral("local_index"), QStringLiteral("0")},
                                       {QStringLiteral("local_view"), QStringLiteral("1")}};
  command = section->command(QStringLiteral("D1"), 0, clicksOn(1, square), redraw);
  CHECK(command.value(QStringLiteral("view")).toInt() == 1);
  const QJsonObject redrawn = command.value(QStringLiteral("edit_local_section")).toObject();
  CHECK(redrawn.value(QStringLiteral("index")).toInt() == 0);
  CHECK(redrawn.value(QStringLiteral("boundary")).toArray().size() == 4);
  CHECK(redrawn.value(QStringLiteral("shape")).toString() == QStringLiteral("spline"));
  CHECK(!redrawn.contains(QStringLiteral("depth")) && !redrawn.contains(QStringLiteral("depth_from")));
  // Fewer than three corners: nothing yet.
  CHECK(section->command(QStringLiteral("D1"), 0, clicksOn(1, {QPointF(90, 115)}), redraw).isEmpty());
  return failures;
}

MITCAD_UNIT_TEST(drawingLocalSectionDepthToolsTests);
