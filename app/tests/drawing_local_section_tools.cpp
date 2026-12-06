// SPDX-License-Identifier: MIT
// Section View's Local Section (mitcad#3519): its options, and the model's
// command for the corners of a boundary drawn on a view: the view's local
// section to the depth the panel gives, not a section view of its own; its
// boundary freehand, a spline, straight or sketched (mitcad#3589).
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
    std::fprintf(stderr, "drawing_local_section_tools.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

mitcad::drawings::ToolPicks cornersOn(int view, QVector<QPointF> points) {
  mitcad::drawings::ToolPicks out;
  out.view = view;
  out.points = std::move(points);
  return out;
}

} // namespace

int drawingLocalSectionToolsTests() {
  using namespace mitcad::drawings;
  const DrawingToolDef* section = drawingTool(QStringLiteral("drawing.section_view"));
  CHECK(section != nullptr);
  if (section == nullptr) {
    return failures;
  }
  // Local Section off, its depth 10 mm, until chosen.
  bool local = false;
  bool depth = false;
  for (const ToolOption& option : section->options) {
    if (option.id == QStringLiteral("local")) {
      local = option.kind == ToolOption::Kind::Check && option.defaultValue == QStringLiteral("false") &&
              option.label == QStringLiteral("Local Section");
    }
    if (option.id == QStringLiteral("local_depth")) {
      depth = option.kind == ToolOption::Kind::Text && option.defaultValue == QStringLiteral("10");
    }
  }
  CHECK(local && depth);

  const QVector<QPointF> square{QPointF(90, 115), QPointF(110, 115), QPointF(110, 125), QPointF(90, 125)};
  const QHash<QString, QString> on{{QStringLiteral("local"), QStringLiteral("true")}};
  // The view's own local section, its corners as drawn on the sheet.
  QJsonObject command = section->command(QStringLiteral("D1"), 0, cornersOn(1, square), on);
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing_view"));
  CHECK(command.value(QStringLiteral("drawing")).toString() == QStringLiteral("D1"));
  CHECK(command.value(QStringLiteral("view")).toInt() == 1);
  const QJsonObject added = command.value(QStringLiteral("add_local_section")).toObject();
  CHECK(added.value(QStringLiteral("depth")).toDouble() == 10.0);
  const QJsonArray boundary = added.value(QStringLiteral("boundary")).toArray();
  CHECK(boundary.size() == 4);
  CHECK(boundary.at(2).toArray() == QJsonArray({110.0, 125.0}));
  CHECK(!command.contains(QStringLiteral("type")) && !command.contains(QStringLiteral("line")));

  // The depth typed in the panel; one that is no number goes as 0, which
  // the model refuses in words.
  command = section->command(QStringLiteral("D1"), 0, cornersOn(1, square),
                             {{QStringLiteral("local"), QStringLiteral("true")},
                              {QStringLiteral("local_depth"), QStringLiteral(" 7.5 ")}});
  CHECK(command.value(QStringLiteral("add_local_section")).toObject().value(QStringLiteral("depth")).toDouble() ==
        7.5);
  command = section->command(QStringLiteral("D1"), 0, cornersOn(1, square),
                             {{QStringLiteral("local"), QStringLiteral("true")},
                              {QStringLiteral("local_depth"), QStringLiteral("deep")}});
  CHECK(command.value(QStringLiteral("add_local_section")).toObject().value(QStringLiteral("depth")).toDouble() ==
        0.0);

  // Nothing before three corners on a view.
  CHECK(section->command(QStringLiteral("D1"), 0, cornersOn(1, {QPointF(90, 115), QPointF(110, 115)}), on).isEmpty());
  CHECK(section->command(QStringLiteral("D1"), 0, cornersOn(0, square), on).isEmpty());

  // Its boundary (mitcad#3589): a thin freehand line until chosen, a
  // spline or straight on choice, given as the boundary's shape.
  bool shapes = false;
  for (const ToolOption& option : section->options) {
    if (option.id == QStringLiteral("local_boundary")) {
      QStringList values;
      for (const auto& choice : option.choices) {
        values << choice.first;
      }
      shapes = option.kind == ToolOption::Kind::Choice && option.defaultValue == QStringLiteral("freehand") &&
               option.label == QStringLiteral("Local Section Boundary") &&
               values == QStringList({QStringLiteral("freehand"), QStringLiteral("spline"), QStringLiteral("straight"),
                                      QStringLiteral("sketched")});
    }
  }
  CHECK(shapes);
  command = section->command(QStringLiteral("D1"), 0, cornersOn(1, square), on);
  CHECK(command.value(QStringLiteral("add_local_section")).toObject().value(QStringLiteral("shape")).toString() ==
        QStringLiteral("freehand"));
  command = section->command(QStringLiteral("D1"), 0, cornersOn(1, square),
                             {{QStringLiteral("local"), QStringLiteral("true")},
                              {QStringLiteral("local_boundary"), QStringLiteral("spline")}});
  CHECK(command.value(QStringLiteral("add_local_section")).toObject().value(QStringLiteral("shape")).toString() ==
        QStringLiteral("spline"));
  // Sketched: the one click on a drawn line or arc, no corners or shape.
  const QHash<QString, QString> sketched{{QStringLiteral("local"), QStringLiteral("true")},
                                         {QStringLiteral("local_boundary"), QStringLiteral("sketched")}};
  command = section->command(QStringLiteral("D1"), 0, cornersOn(1, {QPointF(100, 115)}), sketched);
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing_view"));
  const QJsonObject picked = command.value(QStringLiteral("add_local_section")).toObject();
  CHECK(picked.value(QStringLiteral("sketch_at")).toArray() == QJsonArray({100.0, 115.0}));
  CHECK(picked.value(QStringLiteral("depth")).toDouble() == 10.0);
  CHECK(!picked.contains(QStringLiteral("boundary")) && !picked.contains(QStringLiteral("shape")));
  CHECK(section->command(QStringLiteral("D1"), 0, cornersOn(0, {QPointF(100, 115)}), sketched).isEmpty());

  // Off: the section view of a line, as before.
  command = section->command(QStringLiteral("D1"), 0, cornersOn(1, {QPointF(85, 105), QPointF(85, 135)}), {});
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("add_drawing_view"));
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("section"));
  return failures;
}

MITCAD_UNIT_TEST(drawingLocalSectionToolsTests);
