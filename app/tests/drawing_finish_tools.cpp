// SPDX-License-Identifier: MIT
// The Surface Finish tool (mitcad#4170): clicked on an edge of a view it
// adds a symbol of the view, clicked on the sheet away from every view a
// symbol of the sheet at that point (`sheet` and `at`, no view, no picks);
// its Rotation edited in the panel within its `finish`, empty back to
// Auto, a word or more than a whole turn refused.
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
    std::fprintf(stderr, "drawing_finish_tools.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int drawingFinishToolsTests() {
  using namespace mitcad::drawings;
  const DrawingToolDef* tool = drawingTool(QStringLiteral("drawing.finish"));
  CHECK(tool != nullptr);
  if (tool == nullptr) {
    return failures;
  }
  const QHash<QString, QString> options{{QStringLiteral("text"), QStringLiteral(" Ra 3.2 ")}};
  // On an edge of view 1: the view's symbol.
  ToolPicks onEdge;
  onEdge.view = 1;
  onEdge.picks.append(
      QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")}, {QStringLiteral("edge"), QStringLiteral("E1")}});
  QJsonObject command = tool->command(QStringLiteral("D1"), 2, onEdge, options);
  CHECK(command.value(QStringLiteral("view")).toInt() == 1);
  CHECK(command.value(QStringLiteral("picks")).toArray().size() == 1);
  CHECK(!command.contains(QStringLiteral("sheet")));
  // On the sheet away from every view: the sheet's, at the click.
  ToolPicks onSheet;
  onSheet.points = {QPointF(40.0, 250.0)};
  command = tool->command(QStringLiteral("D1"), 2, onSheet, options);
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("add_drawing_annotation"));
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("finish"));
  CHECK(command.value(QStringLiteral("sheet")).toInt() == 2);
  CHECK(command.value(QStringLiteral("at")).toArray() == QJsonArray({40.0, 250.0}));
  CHECK(!command.contains(QStringLiteral("view")) && !command.contains(QStringLiteral("picks")));
  const QJsonObject finish = command.value(QStringLiteral("finish")).toObject();
  CHECK(finish.value(QStringLiteral("process")).toString() == QStringLiteral("removal"));
  CHECK(finish.value(QStringLiteral("text")).toString() == QStringLiteral("Ra 3.2"));
  // Nothing clicked yet: no command.
  CHECK(tool->command(QStringLiteral("D1"), 0, ToolPicks(), options).isEmpty());

  // Its Rotation in the panel: within its finish, the rest kept.
  const QJsonObject shown{{QStringLiteral("process"), QStringLiteral("removal")},
                          {QStringLiteral("text"), QStringLiteral("Ra 3.2")},
                          {QStringLiteral("stand"), QStringLiteral("left")}};
  command = annotationEdit(QStringLiteral("D1"), 7, QStringLiteral("finish_rotation"), QStringLiteral(" 30 "), shown);
  CHECK(command.value(QStringLiteral("annotation")).toInt() == 7);
  QJsonObject turned = shown;
  turned.insert(QStringLiteral("rotation"), 30.0);
  CHECK(command.value(QStringLiteral("finish")).toObject() == turned);
  // Empty: Auto again.
  command = annotationEdit(QStringLiteral("D1"), 7, QStringLiteral("finish_rotation"), QString(), turned);
  CHECK(command.value(QStringLiteral("finish")).toObject() == shown);
  CHECK(annotationEdit(QStringLiteral("D1"), 7, QStringLiteral("finish_rotation"), QStringLiteral("up"), shown)
            .isEmpty());
  CHECK(annotationEdit(QStringLiteral("D1"), 7, QStringLiteral("finish_rotation"), QStringLiteral("400"), shown)
            .isEmpty());
  return failures;
}
MITCAD_UNIT_TEST(drawingFinishToolsTests);
