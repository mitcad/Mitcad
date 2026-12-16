// SPDX-License-Identifier: MIT
#pragma once

// The machine's table (FX1, docs/cam.md "The machine's table") and a
// setup's fixtures (FX2) in Simulate: the `cam_table` query's table as a
// lit solid with its holes' rings, the `cam_fixtures` query's bodies as
// another, in the design's coordinates. Plain Qt Core and arithmetic: no
// view, no model.

#include <vector>

#include <QJsonObject>
#include <QString>

#include "CamToolSolid.hpp"
#include "CamToolpaths.hpp"

namespace mitcad::cam {

struct TableSolid {
  SolidPart part;
  // The holes' rings: two points (x, y, z each) per segment.
  std::vector<float> lines;
  // "CAM table: grid_plate, under_stock, 280 hole(s), 12 triangles": the
  // log line.
  QString log;

  bool empty() const { return part.empty(); }
};

// The table of a `cam_table` answer (empty when the machine has none).
TableSolid tableSolid(const QJsonObject& answer, const WorkFrame& frame);

// The fixtures of a `cam_fixtures` answer (FX2) as one solid, each
// triangle flat so that jaws and plates keep their edges (empty when the
// setup has none, or a mesh cannot be read). Its log: "CAM fixtures:
// Vise:1, Body2; 24 triangles".
TableSolid fixturesSolid(const QJsonObject& answer);

} // namespace mitcad::cam
