// SPDX-License-Identifier: MIT
#pragma once

// Measure's face sets and a sheet body's Flat Pattern (mitcad#5421, GitHub
// mitcad/Mitcad#1740; app/COMMANDS.md "Measure: face sets with Tangent
// Chain and a sheet's Flat Pattern"), the parts that need neither the view
// nor the geometry kernel:
// - the Flat Pattern group's rows from the `measure` query's
//   `flat_pattern` of a whole sheet body: Total boundary length, Outer and
//   Inner of the developed blank, or one row saying why there is none;
// - the boundary of a set of faces of one body, from the body's topology:
//   the edges that bound exactly one face of the set (an edge two picked
//   faces share, a bend's tangent line, and a seam are left out), joined
//   into loops at their shared vertices, the outer loop told from the
//   holes' loops, and the loop that holds a given edge.

#include <array>
#include <functional>
#include <vector>

#include <QJsonObject>
#include <QString>

#include "../framework/LengthUnits.hpp"

namespace mitcad {

// A row of Measure's panel: its name, its value as shown and its tooltip.
struct MeasureRow {
  QString name;
  QString value;
  QString tip;
};

// The rows of a sheet body's Flat Pattern group from what the `measure`
// query says of the body (`flat_pattern`, construction-measure.md "Measure:
// a sheet body's Flat Pattern boundary lengths"): Total boundary length,
// Outer and Inner in the design's unit (the other unit too when Measure
// shows it), as a face's; or one row, Flat Pattern, with the Flat
// Pattern's own words why it cannot be developed, given to `words` (the
// interface language's model message) where it is set. Empty for a body
// that is no sheet, a face, an edge or anything else.
std::vector<MeasureRow> flatPatternRows(const QJsonObject& measured, const LengthFormat& unit,
                                        const std::function<QString(const QString&)>& words = {});

// One edge of a body, as a face set's boundary reads it.
struct FaceSetEdge {
  // The faces it lies between (indices of the body's faces); -1 where it
  // has none (a free edge); the same face twice for a seam.
  std::array<int, 2> faces{{-1, -1}};
  // Its end vertices (indices of the body's vertices); the same one twice
  // for a closed edge; -1 where it has none.
  std::array<int, 2> vertices{{-1, -1}};
  double length = 0.0;
  // It lies on the outer wire of the face of the set it bounds (not on a
  // hole of that face).
  bool outerWire = false;
};

// The boundary of a set of faces.
struct FaceSetBoundary {
  // The edges that bound exactly one face of the set, by their index in
  // the edges given, in that order.
  std::vector<int> edges;
  // Those edges joined into loops where they share a vertex, each loop in
  // the order of the edges given; their lengths.
  std::vector<std::vector<int>> loops;
  std::vector<double> loopLengths;
  // The outer loop (an index of `loops`): the longest of the loops on the
  // faces' outer wires, the longest of all where none is; -1 without
  // loops.
  int outer = -1;
  double total = 0.0;
  // The outer loop's length, and the other loops' (the holes') added
  // together.
  double outerLength = 0.0;
  double innerLength = 0.0;
};

// The boundary of the faces `faces` (indices of a body's faces) among the
// body's `edges`; each face once, however often it is given.
FaceSetBoundary faceSetBoundary(const std::vector<FaceSetEdge>& edges, const std::vector<int>& faces);

// The edges of the boundary loop that holds `edge` (an index of the edges
// given), in the loop's order; empty when it is not on the boundary.
std::vector<int> boundaryLoopOf(const FaceSetBoundary& boundary, int edge);

} // namespace mitcad
