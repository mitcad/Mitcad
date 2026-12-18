// SPDX-License-Identifier: MIT
#pragma once

// Thickness Analysis (mitcad#2639, app/COMMANDS.md "Thickness Analysis"):
// the analysis' definition, the model's `thickness_analysis` query
// (reference/construction-measure.md, "Thickness analysis") and its answer in words, in the log's
// line and as what the view draws over the bodies: every face's pieces
// colored by the wall behind them on a scale, the walls under the minimum
// as Print Analysis' thin walls, those over the maximum in their own color,
// the thinnest and the thickest wall marked, and the legend (the Print
// Analysis overlay, PrintAnalysis.hpp). Plain Qt: the command
// (InspectCommands.cpp), the window's shown analysis
// (MainWindowPrintAnalysis.cpp), the view's hover (view/PrintOverlay.cpp)
// and the unit tests share it.

#include <array>
#include <optional>
#include <vector>

#include <QColor>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>

#include "PrintAnalysis.hpp"

namespace mitcad {

// The thinnest wall a printer makes (mm): the minimum without Plastic Rules.
constexpr double kDefaultThicknessMinimum = 0.8;

// The definition (reference/construction-measure.md, "Analyses"): {"type": "thickness", "bodies"
// (uids), "scale": "limits" when so}; with `rules` off "rules": false,
// "minimum" and "maximum" (only when more than 0). With `rules` on the
// limits are left out: the model takes the design's Plastic Rules', else
// 0.8 mm and none.
QJsonObject thicknessAnalysisDef(const QJsonArray& bodies, bool rules, double minimum, double maximum,
                                 bool scaleLimits);
// A definition's fields: whether its limits follow the Plastic Rules (true
// when left out), its minimum and maximum (0 when it has none) and whether
// its scale runs between the limits.
bool thicknessRulesOf(const QJsonObject& def);
double thicknessMinimumOf(const QJsonObject& def);
double thicknessMaximumOf(const QJsonObject& def);
bool thicknessScaleLimitsOf(const QJsonObject& def);

// The query a definition asks: its fields with "query": "thickness_analysis".
QJsonObject thicknessAnalysisQuery(const QJsonObject& def);
// Runs the definition's query through `query` (on the model's worker as a
// job that can be cancelled). The answer's error (a body gone), in words,
// is returned; empty when it answered.
QString runThicknessAnalysis(const QJsonObject& def, const PrintQuery& query, QJsonObject& answer);

// The colors of the analysis: the scale's thin end, middle and thick end,
// the walls over the maximum, and those under the minimum (Print Analysis'
// thin walls, by the view's background).
struct ThicknessColors {
  std::array<QColor, 3> scale;
  QColor over;
  QColor thin;
};
// The view's colors (Theme.hpp) for a light or a dark background.
ThicknessColors thicknessColors(bool dark);
// A wall's color on the scale from `low` to `high` (mm): the thin end at
// `low` and below, through the middle to the thick end at `high` and
// above; the thin end when the two are equal.
QColor thicknessColor(double wall, double low, double high, const std::array<QColor, 3>& scale);

// The panel's result area: the thinnest and the thickest wall (links that
// show where) with their bodies, after swatches of `colors` the walls under
// the minimum and over the maximum (their area and regions, and where the
// limits come from), the scale's ends, per body when there are several,
// and how the walls are measured. Lengths and areas in the design's length
// unit `unit` (mitcad#3449: "Thinnest wall: 0.0787 in"); an empty unit is
// mm.
QString thicknessAnalysisText(const QJsonObject& answer, const BodyNames& name, const ThicknessColors& colors,
                              const QString& unit = QString());
// The log's words (UI tests): "thinnest 2.000 mm on Body1, thickest
// 40.000 mm on Body1, under 2.5 mm: 1 region(s) 2382.0 mm^2, over 4 mm: 2
// region(s) 298.0 mm^2" (", no maximum" without one), or "no wall found".
QString thicknessAnalysisLog(const QJsonObject& answer, const BodyNames& name);
// What an inspection carries for the view (Inspection::printOverlay): the
// pieces with their walls, the thin pieces, the scale's ends, the limits,
// the thinnest and the thickest spot, and the legend's title.
QJsonObject thicknessOverlayJson(const QJsonObject& answer, const QString& title);
// Adds an overlay object's thickness part (thicknessOverlayJson) to
// `overlay`: the colored pieces with their walls, the thin pieces, the
// two markers and the legend.
void addThicknessOverlay(const QJsonObject& json, const ThicknessColors& colors, PrintOverlay& overlay);

// The wall (mm) of the piece the ray from `origin` along `direction` meets
// first, of the pieces `triangles` (9 numbers each) with their `walls` (one
// each, NaN where none): the hover's (view/PrintOverlay.cpp); none when it
// meets none with a wall.
std::optional<double> thicknessAt(const std::vector<float>& triangles, const std::vector<float>& walls,
                                  const std::array<double, 3>& origin, const std::array<double, 3>& direction);

} // namespace mitcad
