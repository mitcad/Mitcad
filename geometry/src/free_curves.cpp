// SPDX-License-Identifier: MIT
#include "mitcad/geometry/free_curves.hpp"

#include <memory>
#include <stdexcept>
#include <vector>

#include <BRep_Builder.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>

#include "spine.hpp"
#include "util.hpp"

namespace mitcad::geometry {

ShapePtr free_curves(const std::vector<ModelCurve>& curves) {
  if (curves.empty()) {
    throw std::invalid_argument("free curves: no curves are given");
  }
  for (const ModelCurve& curve : curves) {
    if (curve.kind == ModelCurveKind::Point) {
      throw std::invalid_argument("free curves: a point is not a curve");
    }
  }
  return detail::run("free curves", [&] {
    BRep_Builder builder;
    TopoDS_Compound result;
    builder.MakeCompound(result);
    for (const ModelCurve& curve : curves) {
      // Each curve an edge of its own (detail::model_edge, as a path's
      // curves are built): edges that meet share no vertex.
      const TopoDS_Edge edge = detail::model_edge(curve);
      builder.Add(result, edge);
    }
    return std::make_shared<Shape>(result);
  });
}

} // namespace mitcad::geometry
