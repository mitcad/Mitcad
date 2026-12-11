// SPDX-License-Identifier: MIT
// Where a symbol's pick was clicked, sent with its command (mitcad#4109,
// GitHub mitcad/Mitcad#1429): the Surface Finish tool, which has no placing
// click, and Datum Label, Feature Control Frame and Weld Symbol, whose
// placing click is where the label goes, send the click on their pick as
// `picked_at`, so the model puts the arrow on the outline of a round face
// seen from the side that was clicked. Without a click (a command made
// another way) nothing is sent, and the tools that draw a whole face send
// nothing.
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
    std::fprintf(stderr, "drawing_picked_at_tools.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// One round face picked on view 1, clicked at `clicks`, placed at
// `points`.
mitcad::drawings::ToolPicks onBore(QVector<QPointF> points, QVector<QPointF> clicks) {
  mitcad::drawings::ToolPicks out;
  out.view = 1;
  out.points = std::move(points);
  out.clicks = std::move(clicks);
  out.picks.append(QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                               {QStringLiteral("face"), QStringLiteral("F2:side(c1[c4,c2])")}});
  return out;
}

} // namespace

int drawingPickedAtToolsTests() {
  using namespace mitcad::drawings;
  const QHash<QString, QString> none;
  const DrawingToolDef* finish = drawingTool(QStringLiteral("drawing.finish"));
  const DrawingToolDef* datum = drawingTool(QStringLiteral("drawing.datum"));
  const DrawingToolDef* frame = drawingTool(QStringLiteral("drawing.frame"));
  const DrawingToolDef* weld = drawingTool(QStringLiteral("drawing.weld"));
  const DrawingToolDef* mark = drawingTool(QStringLiteral("drawing.center_mark"));
  CHECK(finish && datum && frame && weld && mark);
  if (!(finish && datum && frame && weld && mark)) {
    return failures;
  }
  const QPointF lower(80.4, 114.0);
  const QJsonArray clicked{80.4, 114.0};

  // The reported case: Surface Finish clicked on the bore's lower outline.
  // Its command carries the click, and no placing point.
  QJsonObject command = finish->command(QStringLiteral("D1"), 0, onBore({}, {lower}), none);
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("finish"));
  CHECK(command.value(QStringLiteral("picked_at")).toArray() == clicked);
  CHECK(!command.contains(QStringLiteral("at")));
  // Without a click: as before.
  command = finish->command(QStringLiteral("D1"), 0, onBore({}, {}), none);
  CHECK(!command.isEmpty() && !command.contains(QStringLiteral("picked_at")));

  // Datum Label, Feature Control Frame and Weld Symbol: the click on the
  // pick as `picked_at`, the label where the placing click is (`at`).
  const QJsonArray label{120.0, 140.0};
  command = datum->command(QStringLiteral("D1"), 0, onBore({QPointF(120, 140)}, {lower}), none);
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("datum"));
  CHECK(command.value(QStringLiteral("picked_at")).toArray() == clicked);
  CHECK(command.value(QStringLiteral("at")).toArray() == label);
  command = frame->command(QStringLiteral("D1"), 0, onBore({QPointF(120, 140)}, {lower}),
                           {{QStringLiteral("frame"), QStringLiteral(R"({"characteristic": "flatness", "value": 0.1})")}});
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("frame"));
  CHECK(command.value(QStringLiteral("picked_at")).toArray() == clicked);
  CHECK(command.value(QStringLiteral("at")).toArray() == label);
  command = weld->command(QStringLiteral("D1"), 0, onBore({QPointF(120, 140)}, {lower}),
                          {{QStringLiteral("size"), QStringLiteral("5")}});
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("weld"));
  CHECK(command.value(QStringLiteral("picked_at")).toArray() == clicked);
  CHECK(command.value(QStringLiteral("at")).toArray() == label);
  // The first pick's click when there are more.
  command = datum->command(QStringLiteral("D1"), 0, onBore({QPointF(120, 140)}, {lower, QPointF(1, 2)}), none);
  CHECK(command.value(QStringLiteral("picked_at")).toArray() == clicked);

  // A centre mark draws the whole face: no click sent.
  command = mark->command(QStringLiteral("D1"), 0, onBore({}, {lower}), none);
  CHECK(!command.isEmpty() && !command.contains(QStringLiteral("picked_at")));
  return failures;
}
MITCAD_UNIT_TEST(drawingPickedAtToolsTests);
