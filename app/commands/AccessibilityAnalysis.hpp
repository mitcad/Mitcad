// SPDX-License-Identifier: MIT
#pragma once

// Accessibility Analysis (mitcad#2638, app/COMMANDS.md "Accessibility
// Analysis"): the analysis' definition, the model's
// `accessibility_analysis` query (reference/construction-measure.md, "Accessibility analysis")
// and its answer in words: the result's rows (each class with its area and
// share, each face not reached with its share, hovered and clicked), the
// log's line, and what the view draws over the bodies (the Print Analysis
// overlay's draft classes, PrintAnalysis.hpp). Plain Qt: the command
// (InspectCommands.cpp), the window's shown analysis
// (MainWindowPrintAnalysis.cpp) and the unit tests share it.

#include <array>
#include <optional>

#include <QColor>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>

#include "../framework/Command.hpp"
#include "PrintAnalysis.hpp"

namespace mitcad {

// The most faces the result's rows list per body; the others are counted.
constexpr int kAccessibilityFaceRows = 30;

// The definition (reference/construction-measure.md, "Analyses"): {"type": "accessibility",
// "bodies", "method" ("plane" only; the direction method is the default),
// "direction" (the direction method's reference, when one is picked) or
// "plane" (the plane method's), "occurrence" (the reference's, when not
// the root), "flip" (only when true, the direction method only),
// "tool_radius" (mm, only when more than 0), "obstacles" (picks, only when
// a selection is given: `obstacles` engaged)}.
QJsonObject accessibilityAnalysisDef(const QJsonArray& bodies, bool planeMethod, const QJsonValue& reference,
                                     const QString& occurrence, bool flip, double toolRadius,
                                     const std::optional<QJsonArray>& obstacles);
// A definition's tool radius (mm); 0 when it has none or none in range.
double accessibilityToolRadiusOf(const QJsonObject& def);
// Whether a definition uses the plane method.
bool accessibilityPlaneMethod(const QJsonObject& def);

// The query a definition asks: its fields with
// "query": "accessibility_analysis".
QJsonObject accessibilityAnalysisQuery(const QJsonObject& def);
// Runs the definition's query through `query` (slow: on the model's worker
// as a job that can be cancelled). The answer's error (a body, the
// reference or an obstacle gone), in words, is returned; empty when it
// answered.
QString runAccessibilityAnalysis(const QJsonObject& def, const PrintQuery& query, QJsonObject& answer);

// The colors of the classes: accessible, partly accessible, not accessible.
using AccessColors = std::array<QColor, 3>;

// The panel's result area as text (the panel's state for live MCP, and a
// panel without rows): where the tool comes from and its radius, then per
// body (and in total, for several) each class after a swatch of its color
// with its area and share (%). The areas, the plane's point and the tool's
// radius in the design's length unit `unit` (mitcad#3449: "0.620001 in²"); an
// empty unit is mm.
QString accessibilityAnalysisText(const QJsonObject& answer, const BodyNames& name, const AccessColors& colors,
                                  const QString& unit = QString());
// The result's rows (Inspection::values and groups): the three classes in
// total, each with its swatch, its area and share, its faces painted while
// the pointer is over the row and a click that shows them; then per body
// with faces not reached a group of those faces ("Face 3": "partly, 25 %
// reached" or "not accessible"), at most kAccessibilityFaceRows of them,
// each painted while hovered and shown when clicked. The areas in the
// design's length unit `unit` (mitcad#3449); an empty unit is mm.
void accessibilityRows(const QJsonObject& answer, const BodyNames& name, const AccessColors& colors,
                       Inspection& result, const QString& unit = QString());
// The log's words (UI tests): "direction (0, 0, 1), tool radius 0 mm, 1
// obstacle(s): Body1 accessible 400.0 mm^2 (16.7 %), partly 0.0 mm^2 (0.0
// %), not 2000.0 mm^2 (83.3 %)" ("plane (0, 0, 15) normal (0, 0, 1), …"
// for the plane method), bodies separated by "; ", with several then
// "; total …".
QString accessibilityAnalysisLog(const QJsonObject& answer, const BodyNames& name);
// What an inspection carries for the view (Inspection::printOverlay): each
// class' triangles and the legend's title.
QJsonObject accessibilityOverlayJson(const QJsonObject& answer, const QString& title);

} // namespace mitcad
