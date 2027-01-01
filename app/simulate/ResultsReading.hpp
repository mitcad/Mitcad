// SPDX-License-Identifier: MIT
// What the pointer reads on a structural study's results (mitcad#8205,
// app/command-notes/simulate-results-reading.md): the frontmost triangle of
// the drawn shape under it, the element that triangle is of, and the nearest
// of its nodes with the stress, the strain and the displacement there. Plain
// Qt Core; the view's part is view/SimulationReadingOverlay.cpp.
#pragma once

#include <array>
#include <limits>
#include <optional>
#include <vector>

#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "SimulationResults.hpp"
#include "SimulationUnits.hpp"

namespace mitcad::simulate {

// Whether the solve keeps each element's own value of a quantity, so that
// Results offers it unaveraged: the stresses and the strains, not a
// displacement, which is the node's alone, nor what is worked out at the
// nodes (a safety factor).
bool hasElementValues(const QString& quantity);

// The line of sight through a place of the view, into the scene.
struct ReadingLine {
  std::array<double, 3> from{};
  std::array<double, 3> along{}; // a unit vector
  // Nothing nearer along it is seen: the eye of a perspective.
  double least = -std::numeric_limits<double>::infinity();
  // The planes the view is cut by, each a, b, c, d of a x + b y + c z + d, below
  // zero on the side taken away. A place is gone where every plane of one of
  // the groups takes it away.
  std::vector<std::vector<std::array<double, 4>>> cuts;
};

// The frontmost triangle a line meets and where; -1 for none.
struct ResultsHit {
  int triangle = -1;
  std::array<double, 3> at{};
};
ResultsHit frontHit(const ResultsMesh& mesh, const ReadingLine& line);

// A node as it is read, the values in the design's units.
struct NodeReading {
  std::array<double, 3> at{}; // where the shape is drawn
  double vonMises = 0.0;
  std::optional<double> strain; // a beam's and a shell's is not known
  double displacement = 0.0;
  std::optional<double> shown; // the shown quantity's
};

// The nodes of one element.
struct ElementReading {
  std::vector<NodeReading> nodes;
  Units units;

  // The answer of `simulation_element`, the element drawn `offset` along X;
  // no nodes when its lists do not agree.
  static ElementReading of(const QJsonObject& answer, const Units& units, double offset = 0.0);
  // The number of the node nearest a place; -1 without nodes.
  int nearest(const std::array<double, 3>& at) const;
};

// The `simulation_element` query for a triangle of the picture: its study and
// load case, those shown beside where the triangle is theirs.
QJsonObject elementQuery(const ResultsMesh& mesh, int triangle);
// How far along X its element is drawn from where the answer has it.
double elementOffset(const ResultsMesh& mesh, int triangle);

// What is read at a node, a line each: the shown quantity first where it is
// none of the three, then Von Mises stress, Equivalent strain and
// Displacement.
QStringList readingLines(const ElementReading& element, int node, const ResultsMesh& mesh);

} // namespace mitcad::simulate
