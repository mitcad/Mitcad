// SPDX-License-Identifier: MIT
// The Edge Break Symbol tool (ISO 13715, mitcad#3793): its place in the
// Symbols group, its options and the model's command they make for the
// reported external corners (+1, -1), one-sided and paired limits and
// either way, and a selected symbol's fields edited one at a time.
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
    std::fprintf(stderr, "drawing_edge_break_tools.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

mitcad::drawings::ToolPicks pickedOn(int view, QVector<QPointF> points) {
  mitcad::drawings::ToolPicks out;
  out.view = view;
  out.points = std::move(points);
  out.picks.append(QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                               {QStringLiteral("edge"), QStringLiteral("E1")}});
  return out;
}

// The tool's `edge_break` for these options.
QJsonObject edgeOf(const mitcad::drawings::DrawingToolDef& tool, const QHash<QString, QString>& options) {
  return tool.command(QStringLiteral("D1"), 0, pickedOn(1, {QPointF(140, 140)}), options)
      .value(QStringLiteral("edge_break"))
      .toObject();
}

bool limits(const QJsonObject& edge, const QString& deviation, const QJsonValue& upper, const QJsonValue& lower) {
  return edge.value(QStringLiteral("deviation")).toString() == deviation &&
         edge.value(QStringLiteral("upper")) == upper && edge.value(QStringLiteral("lower")) == lower;
}

} // namespace

int drawingEdgeBreakToolsTests() {
  using namespace mitcad::drawings;
  const QHash<QString, QString> none;
  const QJsonValue missing(QJsonValue::Undefined);
  const DrawingToolDef* tool = drawingTool(QStringLiteral("drawing.edge_break"));
  CHECK(tool != nullptr);
  if (tool == nullptr) {
    return failures;
  }
  // In Symbols, one pick (an edge or a corner), then where its reference
  // line starts; shown as its icon.
  CHECK(tool->name == QStringLiteral("Edge Break Symbol") && toolGroup(*tool) == 4);
  CHECK(tool->icon == QStringLiteral("drawing-edge-break"));
  CHECK(tool->pick == SheetPick::Picks && tool->place && tool->iconOnly);
  CHECK(tool->pickCount(none) == 1 && tool->annotationType(none) == QStringLiteral("edge_break"));
  CHECK(tool->options.size() == 3);
  CHECK(tool->options.value(0).id == QStringLiteral("deviation"));
  CHECK(tool->options.value(0).choices == edgeDeviationChoices());
  CHECK(optionValue(*tool, none, QStringLiteral("deviation")) == QStringLiteral("undercut"));
  CHECK(edgeDeviationChoices().size() == 3);
  // Nothing before its pick and its place.
  CHECK(tool->command(QStringLiteral("D1"), 0, pickedOn(1, {}), none).isEmpty());
  // The reported external corners: +1 and -1.
  QJsonObject command = tool->command(QStringLiteral("D1"), 0, pickedOn(1, {QPointF(140, 140)}),
                                      {{QStringLiteral("deviation"), QStringLiteral("passing")},
                                       {QStringLiteral("size"), QStringLiteral("1")}});
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("add_drawing_annotation"));
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("edge_break"));
  CHECK(command.value(QStringLiteral("at")).toArray() == QJsonArray({140.0, 140.0}));
  CHECK(limits(command.value(QStringLiteral("edge_break")).toObject(), QStringLiteral("passing"), 1.0, missing));
  CHECK(limits(edgeOf(*tool, {{QStringLiteral("size"), QStringLiteral("1")}}), QStringLiteral("undercut"), missing,
               -1.0));
  // A sign alone; a decimal comma taken.
  CHECK(limits(edgeOf(*tool, none), QStringLiteral("undercut"), missing, missing));
  CHECK(limits(edgeOf(*tool, {{QStringLiteral("size"), QStringLiteral("0,5")}}), QStringLiteral("undercut"), missing,
               -0.5));
  // A range: the upper limit the larger number, whichever size is given
  // first.
  CHECK(limits(edgeOf(*tool, {{QStringLiteral("size"), QStringLiteral("0.1")},
                              {QStringLiteral("second_size"), QStringLiteral("0.5")}}),
               QStringLiteral("undercut"), -0.1, -0.5));
  CHECK(limits(edgeOf(*tool, {{QStringLiteral("deviation"), QStringLiteral("passing")},
                              {QStringLiteral("size"), QStringLiteral("0.2")},
                              {QStringLiteral("second_size"), QStringLiteral("0.8")}}),
               QStringLiteral("passing"), 0.8, 0.2));
  // Either way: one size both ways, or the undercut's of its own.
  CHECK(limits(edgeOf(*tool, {{QStringLiteral("deviation"), QStringLiteral("either")},
                              {QStringLiteral("size"), QStringLiteral("0.05")}}),
               QStringLiteral("either"), 0.05, -0.05));
  CHECK(limits(edgeOf(*tool, {{QStringLiteral("deviation"), QStringLiteral("either")},
                              {QStringLiteral("size"), QStringLiteral("0.3")},
                              {QStringLiteral("second_size"), QStringLiteral("0.1")}}),
               QStringLiteral("either"), 0.3, -0.1));
  // A size that is no number more than 0 makes no command.
  CHECK(tool->command(QStringLiteral("D1"), 0, pickedOn(1, {QPointF(140, 140)}),
                      {{QStringLiteral("size"), QStringLiteral("-1")}})
            .isEmpty());
  CHECK(edgeBreakOf({{QStringLiteral("size"), QStringLiteral("a lot")}}).isEmpty());
  // A selected symbol's fields as the panel shows them, and back.
  const QJsonObject range{{QStringLiteral("deviation"), QStringLiteral("undercut")},
                          {QStringLiteral("upper"), -0.1},
                          {QStringLiteral("lower"), -0.5}};
  const QHash<QString, QString> fields = edgeBreakFields(range);
  CHECK(fields.value(QStringLiteral("deviation")) == QStringLiteral("undercut"));
  CHECK(fields.value(QStringLiteral("size")) == QStringLiteral("0.5"));
  CHECK(fields.value(QStringLiteral("second_size")) == QStringLiteral("0.1"));
  CHECK(edgeBreakOf(fields) == range);
  const QJsonObject sharp{{QStringLiteral("deviation"), QStringLiteral("either")},
                          {QStringLiteral("upper"), 0.05},
                          {QStringLiteral("lower"), -0.05}};
  CHECK(edgeBreakFields(sharp).value(QStringLiteral("second_size")).isEmpty());
  CHECK(edgeBreakOf(edgeBreakFields(sharp)) == sharp);
  // One field changed at a time: the second size taken away, the type
  // changed with the sizes kept.
  CHECK(limits(edgeBreakEdit(range, QStringLiteral("second_size"), QString()), QStringLiteral("undercut"), missing,
               -0.5));
  CHECK(limits(edgeBreakEdit(range, QStringLiteral("deviation"), QStringLiteral("passing")), QStringLiteral("passing"),
               0.5, 0.1));
  CHECK(edgeBreakEdit(range, QStringLiteral("size"), QStringLiteral("0")).isEmpty());
  CHECK(edgeBreakEdit(range, QStringLiteral("tail"), QStringLiteral("1")).isEmpty());
  CHECK(annotationName(QStringLiteral("edge_break")) == QStringLiteral("Edge Break Symbol"));
  CHECK(toolKeywords(QStringLiteral("drawing.edge_break")).contains(QStringLiteral("iso 13715")));
  CHECK(toolKeywords(QStringLiteral("drawing.edge_break")).contains(QStringLiteral("deburr")));
  return failures;
}
MITCAD_UNIT_TEST(drawingEdgeBreakToolsTests);
