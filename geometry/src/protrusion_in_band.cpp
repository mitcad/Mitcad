// SPDX-License-Identifier: MIT
#include "protrusion_in_band.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <initializer_list>
#include <map>
#include <optional>
#include <stdexcept>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Curve2d.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepExtrema_SupportType.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ChFi3d.hxx>
#include <ChFiDS_TypeOfConcavity.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomLProp_SLProps.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopAbs_State.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

#include "mitcad/geometry/cancel.hpp"

#include "util.hpp"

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
// goes on there), or `edge` is closed (a circle's rim: its one vertex lies
// within it, mitcad#3267).
bool chain_goes_on(const Shape& input, const std::vector<int>& owner, const Ancestors& edges_at,
                   const TopoDS_Shape& vertex, const TopoDS_Edge& edge) {
  const TopoDS_Vertex first = TopExp::FirstVertex(edge);
  if (!first.IsNull() && first.IsSame(TopExp::LastVertex(edge))) {
    return true;
  }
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

// Whether `wall`, meeting `face` tangentially along `rim`, rises out of
// `face`'s surface beside the rim (the rounded foot of material standing on
// the face, mitcad#3267) rather than falling below it (a hole's rounded
// rim): a point of the wall a little way in from the rim's middle lies on
// the face's outer side of the face's surface, by more than `tolerance`.
// False where the geometry kernel cannot tell.
bool rises_beside(const TopoDS_Face& face, const TopoDS_Face& wall, const TopoDS_Edge& rim, double tolerance) {
  const BRepAdaptor_Curve2d on_wall(rim, wall);
  gp_Pnt2d uv;
  gp_Vec2d along;
  on_wall.D1(0.5 * (on_wall.FirstParameter() + on_wall.LastParameter()), uv, along);
  if (along.Magnitude() <= gp::Resolution()) {
    return false;
  }
  // (Across the rim on the wall's parameters; which way is into the wall
  // the face classifier tells, whatever the faces' orientations.)
  const gp_Vec2d across = gp_Vec2d(-along.Y(), along.X()).Normalized();
  const BRepAdaptor_Surface surface(wall, false);
  gp_Pnt at;
  gp_Vec du;
  gp_Vec dv;
  surface.D1(uv.X(), uv.Y(), at, du, dv);
  const double rate = (du * across.X() + dv * across.Y()).Magnitude();
  if (rate <= gp::Resolution()) {
    return false;
  }
  Bnd_Box box;
  BRepBndLib::Add(wall, box);
  if (box.IsVoid()) {
    return false;
  }
  const double size = std::sqrt(box.SquareExtent());
  const occ::handle<Geom_Surface> base = BRep_Tool::Surface(face);
  if (base.IsNull()) {
    return false;
  }
  // (Steps of a twentieth of the wall's size and smaller, for a narrow
  // wall: the first point found inside the wall decides.)
  for (const double fraction : {0.05, 0.01, 0.002}) {
    for (const double way : {1.0, -1.0}) {
      const double step = way * fraction * size / rate;
      const gp_Pnt2d in(uv.X() + step * across.X(), uv.Y() + step * across.Y());
      const BRepClass_FaceClassifier classifier(wall, in, Precision::PConfusion());
      if (classifier.State() != TopAbs_IN) {
        continue;
      }
      const gp_Pnt q = surface.Value(in.X(), in.Y());
      GeomAPI_ProjectPointOnSurf foot(q, base);
      if (!foot.IsDone() || foot.NbPoints() == 0) {
        return false;
      }
      double u = 0.0;
      double v = 0.0;
      foot.LowerDistanceParameters(u, v);
      GeomLProp_SLProps props(base, u, v, 1, 1.0e-9);
      if (!props.IsNormalDefined()) {
        return false;
      }
      gp_Dir normal = props.Normal();
      if (face.Orientation() == TopAbs_REVERSED) {
        normal.Reverse();
      }
      return gp_Vec(props.Value(), q).Dot(gp_Vec(normal)) > tolerance;
    }
  }
  return false;
}

// Whether the loop `wire` comes within `within` of every point of `edge`
// (eleven points along it, a little in from its ends): the material whose
// foot it is runs along the whole edge, as a wall beyond a narrow ledge
// does (mitcad#2352), where a boss or pin stands beside a part of it only.
bool along_whole_edge(const TopoDS_Wire& wire, const TopoDS_Edge& edge, double within) {
  const BRepAdaptor_Curve curve(edge);
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  constexpr int kSamples = 11;
  for (int k = 0; k < kSamples; ++k) {
    const double t = first + (last - first) * (k + 0.5) / kSamples;
    const TopoDS_Vertex at = BRepBuilderAPI_MakeVertex(curve.Value(t)).Vertex();
    BRepExtrema_DistShapeShape nearest(at, wire);
    if (!nearest.IsDone() || nearest.NbSolution() == 0 || nearest.Value() >= within) {
      return false;
    }
  }
  return true;
}

// The selected edges (`owner`) of the face `face` joined end to end with
// the selected `edge` (its chain on that face, whatever their angle where
// they meet), `edge` first (mitcad#4420).
std::vector<int> chain_on_face(const Shape& input, const std::vector<int>& owner, const Ancestors& edges_at,
                               int edge, int face) {
  std::vector<int> chain{edge};
  for (std::size_t k = 0; k < chain.size(); ++k) {
    const TopoDS_Edge& current = input.edge(chain[k]);
    for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(current), TopExp::LastVertex(current)}) {
      const int iv = vertex.IsNull() ? 0 : edges_at.FindIndex(vertex);
      if (iv == 0) {
        continue;
      }
      for (const TopoDS_Shape& other : edges_at.FindFromIndex(iv)) {
        const int index = input.edge_index(other);
        if (index < 0 || index >= static_cast<int>(owner.size()) || owner[static_cast<std::size_t>(index)] < 0) {
          continue;
        }
        const std::array<int, 2> beside = input.edge_faces(index);
        if ((beside[0] == face || beside[1] == face) && std::find(chain.begin(), chain.end(), index) == chain.end()) {
          chain.push_back(index);
        }
      }
    }
  }
  return chain;
}

// Whether the loop `wire` of the face `face` lies no farther than the
// dressup reaches along that face (`reach`, kLedgeSlack more) from every
// point of every edge of the selected `edge`'s chain on the face
// (chain_on_face): the far edge of a strip the bevel takes whole all along
// its chain, the material beyond it a rim (mitcad#4420), not a boss beside
// a part of the chain.
bool ledge_along_chain(const Shape& input, const std::vector<int>& owner, const Ancestors& edges_at,
                       const SectionReach& reach, const TopoDS_Wire& wire, int edge, int face) {
  for (const int e : chain_on_face(input, owner, edges_at, edge, face)) {
    throw_if_cancelled();
    const double leg = reach(e, face);
    if (!(leg > 0.0) || !along_whole_edge(wire, input.edge(e), leg + kLedgeSlack)) {
      return false;
    }
  }
  return true;
}

} // namespace

std::optional<ProtrusionInBand> protrusion_in_band(const Shape& input, const std::vector<int>& owner,
                                                   const SectionReach& reach, bool partial_only,
                                                   bool ledge_chain) {
  try {
    OCC_CATCH_SIGNALS
    const TopoDS_Shape& solid = input.occt();
    // (Asked at each edge only where a vertex is wide.)
    const double widest = BRep_Tool::MaxTolerance(solid, TopAbs_VERTEX);
    Ancestors edges_at;
    TopExp::MapShapesAndUniqueAncestors(solid, TopAbs_VERTEX, TopAbs_EDGE, edges_at);
    std::optional<ProtrusionInBand> found;
    // (Whether any of the material in a band has a sharp foot or a rounded
    // one that does not touch the edge, mitcad#3944.)
    bool not_rolled_onto = false;
    // (Each face's outer wire looked for once: with more wires than one the
    // geometry kernel measures the box of each in the face's parameters, on
    // a gear's side face at each of its 205 selected edges, mitcad#7266.)
    std::map<int, TopoDS_Wire> outer_wires;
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
        // (Any surface: a boss on a cylinder's side within a bevel of its
        // rim, mitcad#3267, as on a flat face, mitcad#3164.)
        const double tolerance =
            std::max(1.0e-6, 2.0 * (widest > kWideVertex && leg > 0.0 ? widest_vertex_near(solid, edge, leg) : widest));
        if (!(leg > 2.0 * tolerance)) {
          continue;
        }
        // (Only what lies within the bevel's reach of the edge.)
        Bnd_Box band;
        BRepBndLib::Add(edge, band);
        band.Enlarge(leg + tolerance);
        const auto [known, first_time] = outer_wires.try_emplace(f);
        if (first_time) {
          known->second = BRepTools::OuterWire(face);
        }
        const TopoDS_Wire& outer = known->second;
        for (TopExp_Explorer wx(face, TopAbs_WIRE); wx.More(); wx.Next()) {
          const TopoDS_Wire& wire = TopoDS::Wire(wx.Current());
          if (outer.IsNull() || wire.IsSame(outer) || holds(wire, edge)) {
            continue;
          }
          // (Whether the loop is the far edge of a strip the bevel takes
          // whole along its chain on the face, mitcad#4420: asked once per
          // loop, where a piece of it is found in the band.)
          std::optional<bool> ledge;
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
            if (wall < 0 || wall == f) {
              continue;
            }
            const std::optional<double> clear = distance_beside(input, owner, edges_at, rim, edge);
            if (!clear || *clear >= leg - tolerance) {
              continue;
            }
            // (A face rising from the face: the edge between them concave,
            // or tangent with the face rising beside it, a rounded foot,
            // mitcad#3267; a hole's rim, sharp or rounded, falls away.)
            const TopoDS_Face& rising = input.face(wall);
            const ChFiDS_TypeOfConcavity meeting = ChFi3d::DefineConnectType(rim, face, rising, 1.0e-4, false);
            if (meeting != ChFiDS_Concave &&
                !(meeting == ChFiDS_Tangential && rises_beside(face, rising, rim, tolerance))) {
              continue;
            }
            // (Material whose foot lies within reach all along the edge is
            // a wall beyond a narrow ledge, not a boss within a wide face,
            // where asked: mitcad#2352's way rolls the ball onto it.)
            if (partial_only && along_whole_edge(wire, edge, leg - tolerance)) {
              continue;
            }
            // (A rim beyond a strip the bevel takes whole all along its
            // chain on the face, where asked: met as a narrow face's far
            // edge, mitcad#4420.)
            if (ledge_chain) {
              if (!ledge) {
                ledge = ledge_along_chain(input, owner, edges_at, reach, wire, e, f);
              }
              if (*ledge) {
                continue;
              }
            }
            not_rolled_onto = not_rolled_onto || meeting == ChFiDS_Concave || *clear > kFootTouching;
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
    if (found) {
      found->rounded_feet_at_edge_only = !not_rolled_onto;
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
