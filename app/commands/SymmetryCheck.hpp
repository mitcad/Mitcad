// SPDX-License-Identifier: MIT
#pragma once

// Symmetry Check (mitcad#3867, app/COMMANDS.md "Symmetry Check"): the
// analysis' definition, the model's `symmetry_check` query (reference/construction-measure.md,
// "Symmetry check") and its answer in words, in the log's line and as what
// the view draws over the bodies: each face in the color of its class
// (symmetric, asymmetric, unique) with the legend, in the Print Analysis
// overlay's three classes (PrintAnalysis.hpp, the places Draft Analysis'
// classes take) in colors of their own, and the class under the pointer.
// Plain Qt: the command (InspectCommands.cpp), the window's shown analysis
// (MainWindowPrintAnalysis.cpp), the view's hover (view/PrintOverlay.cpp)
// and the unit tests share it.

#include <array>
#include <optional>
#include <vector>

#include <QColor>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "PrintAnalysis.hpp"

namespace mitcad {

// The largest distance (mm) from a reflected point of a face to the body
// that still counts as matching, when none is given.
constexpr double kDefaultSymmetryTolerance = 0.01;

// The plane modes, the definition's "mode": one reference (an origin or
// construction plane, or a planar face's plane), two parallel planar faces
// (their mid-plane), two points (the plane through their middle across
// the line joining them).
extern const char* const kSymmetryByReference; // "reference"
extern const char* const kSymmetryByFaces;     // "faces"
extern const char* const kSymmetryByPoints;    // "points"

// The definition (reference/construction-measure.md, "Analyses"): {"type": "symmetry", "bodies"
// (uids), "mode", "references" (one for "reference", two for "faces" and
// "points": the selections' references), "occurrences" (one per reference,
// a string or null; left out when every one is empty), "tolerance" (mm)}.
QJsonObject symmetryCheckDef(const QJsonArray& bodies, const QString& mode, const QJsonArray& references,
                             const QStringList& occurrences, double tolerance);
// A definition's mode, "reference" when it has none of the three.
QString symmetryModeOf(const QJsonObject& def);
// How many references a mode needs: 1 or 2.
int symmetryReferenceCount(const QString& mode);
// A definition's tolerance (mm), the default when it has none above 0.
double symmetryToleranceOf(const QJsonObject& def);

// The query a definition asks: its fields with "query": "symmetry_check" in
// place of "type", and "triangles" (the classes' triangles for the view).
QJsonObject symmetryCheckQuery(const QJsonObject& def, bool triangles = true);
// Runs the definition's query through `query` (slow: on the model's worker
// as a job that can be cancelled). The answer's error (a body or a
// reference gone, faces not parallel, a failed computation), in words, is
// returned; empty when it answered.
QString runSymmetryCheck(const QJsonObject& def, const PrintQuery& query, QJsonObject& answer);

// The classes' words, in the order of the answer's classes and the
// colours: "Symmetric", "Asymmetric", "Unique".
std::array<QString, 3> symmetryClassWords();
// The view's colors of the classes (Theme.hpp: SymmetrySymmetric,
// SymmetryAsymmetric, SymmetryUnique) for a light or a dark background.
std::array<QColor, 3> symmetryColors(bool dark);
// The tolerance as the panel shows it, in the design's length unit `unit`
// (an empty unit is mm): "0.01 mm", "0.000394 in".
QString symmetryToleranceText(double millimetres, const QString& unit);

// The panel's result area: the plane and the tolerance, then per body (and
// in total, for several) each class' area and share after a swatch of its
// colour (`colors`: symmetric, asymmetric, unique) and the status line,
// "Symmetric within 0.01 mm" when every face is symmetric, else "Not
// symmetric within 0.01 mm". The areas and the tolerance in the design's
// length unit `unit` (mitcad#3449); an empty unit is mm.
QString symmetryCheckText(const QJsonObject& answer, const BodyNames& name, const std::array<QColor, 3>& colors,
                          const QString& unit = QString());
// The log's words (UI tests), always in mm: "plane (0, 0, 0) normal (1, 0,
// 0), tolerance 0.01 mm: Body1 symmetric 6 face(s) 2400.0 mm^2 (100.0 %),
// asymmetric 0 face(s) 0.0 mm^2 (0.0 %), unique 0 face(s) 0.0 mm^2 (0.0 %),
// symmetric within 0.01 mm" (", not symmetric within 0.01 mm" when a face
// is not), bodies separated by "; ", with several then "; total …" (the
// faces and areas summed).
QString symmetryCheckLog(const QJsonObject& answer, const BodyNames& name);
// What an inspection carries for the view (Inspection::printOverlay):
// {"symmetry": {"symmetric", "asymmetric", "unique": each an array per body
// of its triangles}, "title"}.
QJsonObject symmetryOverlayJson(const QJsonObject& answer, const QString& title);
// Adds an overlay object's symmetry part (symmetryOverlayJson) to
// `overlay`: the classes' triangles in `draft` (symmetric, asymmetric,
// unique) in `colors`, `symmetry` set, and the legend naming the classes.
void addSymmetryOverlay(const QJsonObject& json, const std::array<QColor, 3>& colors, PrintOverlay& overlay);

// The class (0 symmetric, 1 asymmetric, 2 unique) of the triangle the ray
// from `origin` along `direction` meets first, of the classes' triangles
// (9 numbers each): the hover's (view/PrintOverlay.cpp); none when it
// meets none.
std::optional<int> symmetryClassAt(const std::array<std::vector<float>, 3>& classes,
                                   const std::array<double, 3>& origin, const std::array<double, 3>& direction);
// The hover's words of a class: "Symmetric face", "Asymmetric face",
// "Unique face".
QString symmetryHoverText(int symmetryClass);

} // namespace mitcad
