// SPDX-License-Identifier: MIT
#pragma once

// Curvature Comb kept as an analysis (mitcad#3636, app/COMMANDS.md
// "Curvature Comb"): the definition the command's OK keeps, the
// curvature_comb query it asks with its own Density, Scale and Radius
// Limit, and its answer as what the view draws over the design while it is
// shown (the Print Analysis overlay's curves and markers,
// PrintAnalysis.hpp): the teeth and the envelope, the teeth and portions
// under the limit in the under-limit color, each curve's tightest bend
// marked with its radius and the inflections. Plain Qt Core and Gui: the
// command (CurvatureCombCommand.cpp), the window's shown analysis
// (MainWindowPrintAnalysis.cpp) and the unit test curvature_comb_analysis
// share it.

#include <QColor>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>

#include "CurvatureComb.hpp"
#include "PrintAnalysis.hpp"

namespace mitcad {

// The definition (reference/construction-measure.md, "Analyses"): {"type": "curvature_comb",
// "curves" (sketch curves and edges as the query takes them, with their
// occurrences), "teeth", "size", "limit" (mm, only when more than 0)}.
QJsonObject curvatureCombAnalysisDef(const QJsonArray& curves, const CurvatureCombSettings& settings, double limit);
// A definition's Density and Scale (the defaults for those left out) and
// its limit (mm; 0 when it has none).
CurvatureCombSettings curvatureCombSettingsOf(const QJsonObject& def);
double curvatureCombLimitOf(const QJsonObject& def);

// The query a definition asks: its curves, teeth, size and limit.
QJsonObject curvatureCombAnalysisQuery(const QJsonObject& def);
// Runs it through `query`. When no curve could be combed, the first
// curve's error, in words, is returned; empty when one was.
QString runCurvatureCombAnalysis(const QJsonObject& def, const PrintQuery& query, QJsonObject& answer);

// What an inspection carries for the view (Inspection::printOverlay): the
// answer and the legend's title.
QJsonObject curvatureCombOverlayJson(const QJsonObject& answer, const QString& title);

// The colors a Curvature Comb is drawn in: the comb's (what an inspection
// points at) and the under-limit one (Minimum Radius' faces under its
// limit).
struct CurvatureCombColors {
  QColor comb;
  QColor under;
};

// Adds a Curvature Comb's overlay (`curvature_comb`) to `overlay`: its
// teeth (2 points each), envelopes and portions under the limit as curves,
// its markers ("Radius 3 mm" at each tightest bend, the inflections
// unlabelled), and its legend, in the design's length unit (the overlay's
// "unit", withDesignUnit); nothing for another overlay.
void addCurvatureCombOverlay(const QJsonObject& json, const CurvatureCombColors& colors, PrintOverlay& overlay);

// A marker's label: "Radius 3 mm" in `unit` (mm when empty).
QString curvatureCombRadiusLabel(double radius, const QString& unit);

// A shown Curvature Comb in an open sketch (mitcad#5804): the curves of
// `sketch` it combs, which the sketch draws itself so that they follow a
// drag (SketchCurvatureComb; empty for another analysis, no sketch or none
// of its curves), and the definition without them, which the view's
// overlay draws (its "curves" emptied when all were the sketch's; the
// definition as it is for another analysis or no sketch).
SketchCurvatureComb sketchCurvatureCombOf(const QJsonObject& analysis, const QString& sketch);
QJsonObject curvatureCombWithoutSketch(const QJsonObject& analysis, const QString& sketch);

} // namespace mitcad
