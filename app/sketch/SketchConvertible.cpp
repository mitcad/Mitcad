// SPDX-License-Identifier: MIT
// Which sketch curves and points Convert to Unlinked Sketch Geometry takes
// (mitcad#2840, GitHub mitcad/Mitcad#906): the toolbar command's state and
// the sketch context menus' entry follow the model's own test
// (`SketchEdit::projected` and the offsets' curves in
// core/sketch/src/convert.rs), so that a curve or point a linked projection
// lists without the reference flag converts as reference geometry does.
// Only the sketch model's data: the app's unit tests take this file alone.
#include "SketchModel.hpp"

#include <algorithm>

namespace mitcad::sketch {

bool SketchModel::convertible(const QString& id) const {
  if (id.isEmpty()) {
    return false;
  }
  const bool listed = std::any_of(projections.cbegin(), projections.cend(),
                                  [&id](const ProjectionData& p) { return p.entities.contains(id); });
  // A curve or a point of an airfoil: the airfoil becomes ordinary geometry
  // whole (mitcad#6184).
  if (std::any_of(airfoils.cbegin(), airfoils.cend(),
                  [&id](const AirfoilData& a) { return a.members.contains(id); })) {
    return true;
  }
  for (const PointData& p : points) {
    if (p.id == id) {
      return p.reference || listed;
    }
  }
  for (const CurveData& c : curves) {
    if (c.id == id) {
      // A curve an offset made converts too: the offset's curves are freed
      // from its source (mitcad#1755).
      const bool offsetCurve =
          std::any_of(offsets.cbegin(), offsets.cend(), [&id](const OffsetData& o) { return o.made.contains(id); });
      // So does a spline that follows its original pieces: its record
      // goes (mitcad#4153).
      const bool fitted = std::any_of(curveFits.cbegin(), curveFits.cend(),
                                      [&id](const CurveFitData& f) { return f.splines.contains(id); });
      return c.reference || listed || offsetCurve || fitted;
    }
  }
  return false;
}

} // namespace mitcad::sketch
