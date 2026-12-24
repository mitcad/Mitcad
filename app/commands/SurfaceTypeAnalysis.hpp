// SPDX-License-Identifier: MIT
#pragma once

// The types of faces' surfaces (mitcad#5960, app/COMMANDS.md "Surface Type
// Analysis"): Measure's titles of a face or an edge by its geometry
// ("cylindrical face", "spline face", "cylindrical face (spline)", "spline
// edge"), and Surface Type Analysis: the analysis' definition, the model's
// `surface_type_analysis` query (reference/construction-measure.md,
// "Surface type analysis") and its answer in words, in the log's line and
// as what the view draws over the bodies (each face unlit in its class'
// color, the Print Analysis overlay's `shaded` triangles, with the legend).
// The command (InspectCommands.cpp), the window's shown analysis
// (MainWindowPrintAnalysis.cpp) and the unit tests share it.

#include <array>

#include <QColor>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>

#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>

#include "PrintAnalysis.hpp"

namespace mitcad {

// Measure's title of a face by its surface (mitcad#1010, mitcad#5960):
// "planar face", "cylindrical face", "conical face", "spherical face",
// "toroidal face"; a spline face within 1e-7 mm of one of those surfaces
// "cylindrical face (spline)" and so on (geometry/surface_type.hpp); a
// flat spline face within 1e-6 mm of a plane "planar face" (mitcad#1537);
// one within 1e-6 mm of a cylinder, cone, sphere or torus
// (geometry::analytic_kind, mitcad#6252) that surface's face, "(spline)"
// when stored as a spline; another spline face "spline face", a surface of
// revolution "revolved face", of linear extrusion "extruded face", an
// offset surface "offset face" (each "planar face" when it lies flat).
// Empty for any other face (the pick's kind, "face").
QString faceTypeTitle(const TopoDS_Face& face);
// Measure's title of an edge by its curve: "straight edge", "circular
// edge", "elliptical edge", a curved B-spline or Bezier edge "spline edge"
// (a straight one "straight edge", mitcad#1537), "parabolic edge",
// "hyperbolic edge", "offset edge"; an edge of any of these types that runs
// on a circle "circular edge" (geometry::is_circular, mitcad#6252); with
// `sketch` a sketch curve's words ("sketch line", "sketch arc", "sketch
// circle", "sketch ellipse", "sketch elliptical arc", "sketch spline").
// Empty for any other curve.
QString edgeTypeTitle(const TopoDS_Edge& edge, bool sketch);

// The classes in the answers' words and order: "planar", "cylindrical",
// "conical", "spherical", "toroidal", "spline", "other".
constexpr int kSurfaceTypeClasses = 7;
extern const char* const kSurfaceTypeClassNames[kSurfaceTypeClasses];

// The definition (reference/construction-measure.md, "Analyses"):
// {"type": "surface_type", "bodies" (uids), "faces" (face references of
// other bodies, left out when none)}.
QJsonObject surfaceTypeAnalysisDef(const QJsonArray& bodies, const QJsonArray& faces);
// The query a definition asks: its bodies and faces with "query":
// "surface_type_analysis", and "triangles" (the classes' triangles for the
// view).
QJsonObject surfaceTypeAnalysisQuery(const QJsonObject& def, bool triangles = true);
// Runs the definition's query through `query` (slow: on the model's worker
// as a job that can be cancelled). The answer's error (a body or a face
// gone), in words, is returned; empty when it answered.
QString runSurfaceTypeAnalysis(const QJsonObject& def, const PrintQuery& query, QJsonObject& answer);

// The classes' words, in the answer's order: "Planar", "Cylindrical",
// "Conical", "Spherical", "Toroidal", "Spline", "Other".
std::array<QString, kSurfaceTypeClasses> surfaceTypeClassWords();
// The classes' colors (Theme.hpp: SurfaceTypePlanar … SurfaceTypeOther),
// the same on either background.
std::array<QColor, kSurfaceTypeClasses> surfaceTypeColors();

// The panel's result area: per body (and in total, for several) each class
// after a swatch of its color with its face count (and how many of them
// are spline faces on its surface), its area and its share. The areas in
// the design's length unit `unit` (mitcad#3449); an empty unit is mm.
QString surfaceTypeAnalysisText(const QJsonObject& answer, const BodyNames& name,
                                const std::array<QColor, kSurfaceTypeClasses>& colors,
                                const QString& unit = QString());
// The log's words (UI tests), always in mm: "Body1 planar 6 face(s) 2400.0
// mm^2 (100.0 %)", each class with faces after the body's name, separated
// by ", ", a class with spline faces on its surface then " (1 spline)";
// bodies separated by "; ", with several then "; total …"; "no face" for
// a body without any.
QString surfaceTypeAnalysisLog(const QJsonObject& answer, const BodyNames& name);
// What an inspection carries for the view (Inspection::printOverlay):
// {"surface_type": {"planar", …, "other": each an array per body of its
// triangles}, "title"}.
QJsonObject surfaceTypeOverlayJson(const QJsonObject& answer, const QString& title);
// Adds an overlay object's surface type part (surfaceTypeOverlayJson) to
// `overlay`: each class' triangles in `shaded` in its color, the legend
// naming the classes (its colors kept on another background), and each
// class' triangle count for the overlay's log (PrintOverlay::surfaceTypes).
void addSurfaceTypeOverlay(const QJsonObject& json, const std::array<QColor, kSurfaceTypeClasses>& colors,
                           PrintOverlay& overlay);

} // namespace mitcad
