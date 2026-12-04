// SPDX-License-Identifier: MIT
#include "protrusion_in_band.hpp"

#include <algorithm>
#include <array>
#include <cstddef>
#include <optional>
#include <stdexcept>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepExtrema_SupportType.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ChFi3d.hxx>
#include <ChFiDS_TypeOfConcavity.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>

#include "mitcad/geometry/cancel.hpp"

namespace mitcad::geometry::detail {
namespace {

using Ancestors = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// Whether `wire` holds `edge`.
bool holds(const TopoDS_Wire& wire, const TopoDS_Edge& edge) {
  for (TopExp_Explorer ex(wire, TopAbs_EDGE); ex.More(); ex.Next()) {
    if (ex.Current().IsSame(edge)) {
      return true;
    }
  }
  return false;
}

// Whether another selected edge than `edge` meets it at `vertex` (its chain
// goes on there).
bool chain_goes_on(const Shape& input, const std::vector<int>& owner, const Ancestors& edges_at,
                   const TopoDS_Shape& vertex, const TopoDS_Edge& edge) {
  const int iv = edges_at.FindIndex(vertex);
  if (iv == 0) {
    return false;
  }
  for (const TopoDS_Shape& other : edges_at.FindFromIndex(iv)) {
    if (other.IsSame(edge)) {
      continue;
    }
    const int index = input.edge_index(other);
    if (index >= 0 && index < static_cast<int>(owner.size()) && owner[static_cast<std::size_t>(index)] >= 0) {
      return true;
    }
  }
  return false;
}

// How far `rim` lies from the selected `edge` where its nearest point on
// the edge lies within the edge (or at a vertex where the edge's chain
// goes on); none where it lies only past the edge's ends, beside the band.
std::optional<double> distance_beside(const Shape& input, const std::vector<int>& owner, const Ancestors& edges_at,
                                      const TopoDS_Edge& rim, const TopoDS_Edge& edge) {
  BRepExtrema_DistShapeShape nearest(rim, edge);
  if (!nearest.IsDone() || nearest.NbSolution() == 0) {
    return std::nullopt;
  }
  for (int i = 1; i <= nearest.NbSolution(); ++i) {
    const BRepExtrema_SupportType support = nearest.SupportTypeShape2(i);
    if (support == BRepExtrema_IsOnEdge ||
        (support == BRepExtrema_IsVertex &&
         chain_goes_on(input, owner, edges_at, nearest.SupportOnShape2(i), edge))) {
      return nearest.Value();
    }
  }
  return std::nullopt;
}

} // namespace

std::optional<ProtrusionInBand> protrusion_in_band(const Shape& input, const std::vector<int>& owner,
                                                   const SectionReach& reach) {
  try {
    OCC_CATCH_SIGNALS
    const TopoDS_Shape& solid = input.occt();
    const double tolerance = std::max(1.0e-6, 2.0 * BRep_Tool::MaxTolerance(solid, TopAbs_VERTEX));
    Ancestors edges_at;
    TopExp::MapShapesAndUniqueAncestors(solid, TopAbs_VERTEX, TopAbs_EDGE, edges_at);
    std::optional<ProtrusionInBand> found;
    for (int e = 0; e < input.edge_count() && e < static_cast<int>(owner.size()); ++e) {
      if (owner[static_cast<std::size_t>(e)] < 0) {
        continue;
      }
      const TopoDS_Edge& edge = input.edge(e);
      const std::array<int, 2> faces = input.edge_faces(e);
      if (BRep_Tool::Degenerated(edge) || faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1] ||
          ChFi3d::DefineConnectType(edge, input.face(faces[0]), input.face(faces[1]), 1.0e-4, false) !=
              ChFiDS_Convex) {
        continue;
      }
      for (const int f : faces) {
        throw_if_cancelled();
        const double leg = reach(e, f);
        const TopoDS_Face& face = input.face(f);
        if (!(leg > 2.0 * tolerance) || BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Plane) {
          continue;
        }
        // (Only what lies within the bevel's reach of the edge.)
        Bnd_Box band;
        BRepBndLib::Add(edge, band);
        band.Enlarge(leg + tolerance);
        const TopoDS_Wire outer = BRepTools::OuterWire(face);
        for (TopExp_Explorer wx(face, TopAbs_WIRE); wx.More(); wx.Next()) {
          const TopoDS_Wire& wire = TopoDS::Wire(wx.Current());
          if (outer.IsNull() || wire.IsSame(outer) || holds(wire, edge)) {
            continue;
          }
          for (TopExp_Explorer ex(wire, TopAbs_EDGE); ex.More(); ex.Next()) {
            const TopoDS_Edge& rim = TopoDS::Edge(ex.Current());
            const int r = input.edge_index(rim);
            if (r < 0 || BRep_Tool::Degenerated(rim)) {
              continue;
            }
            Bnd_Box near;
            BRepBndLib::Add(rim, near);
            if (band.IsOut(near)) {
              continue;
            }
            const std::array<int, 2> pair = input.edge_faces(r);
            const int wall = pair[0] == f ? pair[1] : pair[0];
            // (A face rising from the face: the edge between them concave.)
            if (wall < 0 || wall == f ||
                ChFi3d::DefineConnectType(rim, face, input.face(wall), 1.0e-4, false) != ChFiDS_Concave) {
              continue;
            }
            const std::optional<double> clear = distance_beside(input, owner, edges_at, rim, edge);
            if (!clear || *clear >= leg - tolerance) {
              continue;
            }
            if (!found || *clear < found->clear) {
              ProtrusionInBand in_band;
              in_band.edge = e;
              in_band.face = f;
              in_band.wall = wall;
              in_band.clear = *clear;
              in_band.reach = leg;
              found = in_band;
            }
          }
        }
      }
    }
    return found;
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure&) {
    return std::nullopt;
  } catch (const std::runtime_error&) {
    return std::nullopt;
  }
}

} // namespace mitcad::geometry::detail
