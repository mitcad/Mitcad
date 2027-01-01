// SPDX-License-Identifier: MIT
#include "unmerged_curves.hpp"

#include <cstddef>
#include <utility>

#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>

namespace mitcad::geometry::detail {

UnmergedCurves::UnmergedCurves(const TopoDS_Shape& shape) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  m_edges.reserve(static_cast<std::size_t>(edges.Extent()));
  for (int i = 1; i <= edges.Extent(); ++i) {
    const occ::handle<BRep_TEdge> edge = occ::down_cast<BRep_TEdge>(edges(i).TShape());
    if (edge.IsNull()) {
      continue;
    }
    Stored stored;
    stored.edge = edge;
    stored.tolerance = edge->Tolerance();
    for (const occ::handle<BRep_CurveRepresentation>& curve : edge->Curves()) {
      const occ::handle<BRep_GCurve> ranged = occ::down_cast<BRep_GCurve>(curve);
      stored.curves.push_back({curve, ranged, ranged.IsNull() ? 0.0 : ranged->First(),
                               ranged.IsNull() ? 0.0 : ranged->Last()});
    }
    m_edges.push_back(std::move(stored));
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
  TopExp::MapShapes(shape, TopAbs_VERTEX, vertices);
  m_vertices.reserve(static_cast<std::size_t>(vertices.Extent()));
  for (int i = 1; i <= vertices.Extent(); ++i) {
    const occ::handle<BRep_TVertex> vertex = occ::down_cast<BRep_TVertex>(vertices(i).TShape());
    if (!vertex.IsNull()) {
      m_vertices.push_back({vertex, vertex->Tolerance()});
    }
  }
}

void UnmergedCurves::restore() {
  if (m_restored) {
    return;
  }
  m_restored = true;
  for (const Stored& stored : m_edges) {
    NCollection_List<occ::handle<BRep_CurveRepresentation>>& curves = stored.edge->ChangeCurves();
    curves.Clear();
    for (const Curve& curve : stored.curves) {
      if (!curve.ranged.IsNull() && (curve.ranged->First() != curve.first || curve.ranged->Last() != curve.last)) {
        curve.ranged->SetRange(curve.first, curve.last);
      }
      curves.Append(curve.curve);
    }
    stored.edge->Tolerance(stored.tolerance);
  }
  for (const Corner& corner : m_vertices) {
    corner.vertex->Tolerance(corner.tolerance);
  }
}

} // namespace mitcad::geometry::detail
