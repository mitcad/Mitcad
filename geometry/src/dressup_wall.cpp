// SPDX-License-Identifier: MIT
#include "dressup_wall.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <stdexcept>
#include <utility>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepExtrema_SupportType.hxx>
#include <BRep_Tool.hxx>
#include <ChFi3d.hxx>
#include <ChFiDS_TypeOfConcavity.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_Surface.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Dir.hxx>
#include <gp_Vec.hxx>

#include "face_select.hpp"
#include "mitcad/geometry/cancel.hpp"

namespace mitcad::geometry::detail {

namespace {

// Points straight across the edge looked at before the face's end is
// narrowed down between two of them, and the halvings that narrow it.
constexpr int kCoarse = 12;
constexpr int kNarrow = 30;

// How far a point straight across may lie off the face's surface and still
// be on it (mm), and the classifier's tolerance there.
constexpr double kOnSurface = 1.0e-4;
constexpr double kClassify = 1.0e-7;

// How far a line straight across an edge may lie off a face's surface that
// runs straight away from it (mm).
constexpr double kStraight = 1.0e-6;

// How much less room than the reach still fits (mm): a reach equal to the
// room, as both are typed, fits.
constexpr double kRoomSlack = 1.0e-6;

// How far from the point where the face ends the edge it ends at may lie
// (mm): the point is found to far less than this.
constexpr double kBoundaryGap = 1.0e-3;

// The angle between the faces' normals at the face's end above which the
// face ends there in a sharp edge (rad, about half a degree); below it the
// face runs on tangentially into the next.
constexpr double kSharp = 1.0e-2;

enum class Across { In, Out, Unknown };

// Where `point`, on the line straight across an edge of `face`, lies: on
// the face (inside it or on its boundary), past its end (off the face, or
// past where its surface ends), or unknown where it lies off a curved
// surface over the face's inside (the line left the surface, not the face).
Across where(const TopoDS_Face& face, const occ::handle<Geom_Surface>& surface, const gp_Pnt& point) {
  GeomAPI_ProjectPointOnSurf projected(point, surface);
  if (!projected.IsDone() || projected.NbPoints() == 0) {
    return Across::Out;
  }
  BRepClass_FaceClassifier classifier;
  if (projected.LowerDistance() > kOnSurface) {
    classifier.Perform(face, projected.NearestPoint(), kClassify);
    return classifier.State() == TopAbs_IN ? Across::Unknown : Across::Out;
  }
  classifier.Perform(face, point, kClassify);
  return classifier.State() == TopAbs_OUT ? Across::Out : Across::In;
}

// The edge as the face's boundary runs (the face's orientation composed
// in): the face lies on its left, seen from the side the face's normal
// points to. None where the edge is on the face other than once (a seam).
std::optional<TopoDS_Edge> as_bounded(const TopoDS_Edge& edge, const TopoDS_Face& face) {
  TopoDS_Edge found;
  int count = 0;
  for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
    if (ex.Current().IsSame(edge)) {
      found = TopoDS::Edge(ex.Current());
      ++count;
    }
  }
  if (count != 1) {
    return std::nullopt;
  }
  return found;
}

// The relative parameter (0 at its start, 1 at its end) of the point of
// `edge` nearest to where `measured` found it.
double relative_on(const TopoDS_Edge& edge, const BRepExtrema_DistShapeShape& measured) {
  double first = 0.0;
  double last = 0.0;
  BRep_Tool::Range(edge, first, last);
  if (!(last - first > 0.0)) {
    return 0.5;
  }
  double t = 0.5 * (first + last);
  if (measured.SupportTypeShape2(1) == BRepExtrema_IsOnEdge) {
    measured.ParOnEdgeS2(1, t);
  } else if (measured.SupportTypeShape2(1) == BRepExtrema_IsVertex) {
    t = BRep_Tool::Parameter(TopoDS::Vertex(measured.SupportOnShape2(1)), edge);
  }
  // (Kept off the ends, where a face's normal may be undefined.)
  return std::clamp((t - first) / (last - first), 1.0e-3, 1.0 - 1.0e-3);
}

// The line straight across the edge `e` along the face `f`, from the edge's
// middle to the face's inside; none where the edge is on the face other than
// once, or has no direction there.
std::optional<std::pair<gp_Pnt, gp_Vec>> line_across(const Shape& body, int e, int f) {
  const TopoDS_Edge& edge = body.edge(e);
  const TopoDS_Face& face = body.face(f);
  const std::optional<TopoDS_Edge> bounded = as_bounded(edge, face);
  if (!bounded) {
    return std::nullopt;
  }
  const BRepAdaptor_Curve curve(*bounded);
  gp_Pnt middle;
  gp_Vec d1;
  curve.D1(0.5 * (curve.FirstParameter() + curve.LastParameter()), middle, d1);
  if (d1.Magnitude() < 1.0e-12) {
    return std::nullopt;
  }
  gp_Vec along = d1.Normalized();
  if (bounded->Orientation() == TopAbs_REVERSED) {
    along.Reverse();
  }
  gp_Vec inward = gp_Vec(normal_on_edge(face, edge, 0.5)).Crossed(along);
  if (inward.Magnitude() < 1.0e-9) {
    return std::nullopt;
  }
  inward.Normalize();
  return std::make_pair(middle, inward);
}

// How far the face `f` runs from the middle of edge `e` straight across it
// before it ends, looked at up to `limit`; with the point where it ends.
// None where it runs on that far, and where it cannot be told.
std::optional<std::pair<double, gp_Pnt>> room_across(const Shape& body, int e, int f, double limit) {
  const TopoDS_Face& face = body.face(f);
  const std::optional<std::pair<gp_Pnt, gp_Vec>> line = line_across(body, e, f);
  if (!line) {
    return std::nullopt;
  }
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (surface.IsNull()) {
    return std::nullopt;
  }
  const auto at = [&](double s) { return line->first.Translated(line->second * s); };
  double in = 0.0;
  double out = -1.0;
  for (int k = 1; k <= kCoarse; ++k) {
    const double s = limit * static_cast<double>(k) / static_cast<double>(kCoarse);
    const Across state = where(face, surface, at(s));
    if (state == Across::Unknown) {
      return std::nullopt;
    }
    if (state == Across::Out) {
      out = s;
      break;
    }
    in = s;
  }
  if (out < 0.0) {
    return std::nullopt;
  }
  for (int k = 0; k < kNarrow; ++k) {
    const double s = 0.5 * (in + out);
    const Across state = where(face, surface, at(s));
    if (state == Across::Unknown) {
      return std::nullopt;
    }
    (state == Across::Out ? out : in) = s;
  }
  const double room = 0.5 * (in + out);
  return std::make_pair(room, at(room));
}

} // namespace

bool straight_across(const Shape& body, int e, int f, double length) {
  const std::optional<std::pair<gp_Pnt, gp_Vec>> line = line_across(body, e, f);
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(body.face(f));
  if (!line || surface.IsNull()) {
    return false;
  }
  for (const double part : {0.5, 1.0}) {
    GeomAPI_ProjectPointOnSurf projected(line->first.Translated(line->second * (part * length)), surface);
    if (!projected.IsDone() || projected.NbPoints() == 0 || projected.LowerDistance() > kStraight) {
      return false;
    }
  }
  return true;
}

std::optional<WallRoom> wall_room(const Shape& body, const std::vector<int>& chain,
                                  const std::function<double(int, int)>& reach, int most) {
  // The chain's edges looked at, and the farthest any of them reaches: a
  // face is looked at as far as its own edge's dressup and another's
  // reaching back from its far end together could need.
  std::vector<int> edges;
  double farthest = 0.0;
  for (int e = 0; e < body.edge_count() && e < static_cast<int>(chain.size()); ++e) {
    if (chain[static_cast<std::size_t>(e)] < 0) {
      continue;
    }
    if (static_cast<int>(edges.size()) >= most) {
      break;
    }
    const std::array<int, 2> faces = body.edge_faces(e);
    if (faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1] || BRep_Tool::Degenerated(body.edge(e))) {
      continue;
    }
    edges.push_back(e);
    for (const int f : faces) {
      try {
        OCC_CATCH_SIGNALS
        farthest = std::max(farthest, reach(e, f));
      } catch (const Standard_Failure&) {
        continue;
      } catch (const std::runtime_error&) {
        continue;
      }
    }
  }
  std::optional<WallRoom> worst;
  for (const int e : edges) {
    throw_if_cancelled();
    const std::array<int, 2> faces = body.edge_faces(e);
    for (std::size_t k = 0; k < 2; ++k) {
      const int f = faces[k];
      try {
        OCC_CATCH_SIGNALS
        const double own = reach(e, f);
        if (!(own > 0.0)) {
          continue;
        }
        const std::optional<std::pair<double, gp_Pnt>> across = room_across(body, e, f, own + farthest);
        if (!across) {
          continue;
        }
        // The sharp edge the face ends at: the face's edge nearest to where
        // it ends, other than the chain's edge itself. Where the face has
        // the room for this edge's own reach, only an edge of the chain
        // reaching back can make it short: only those are measured (a large
        // face has hundreds of edges).
        const bool short_alone = across->first + kRoomSlack < own;
        const TopoDS_Vertex end = BRepBuilderAPI_MakeVertex(across->second).Vertex();
        int boundary = -1;
        double nearest = 0.0;
        double t = 0.5;
        for (TopExp_Explorer ex(body.face(f), TopAbs_EDGE); ex.More(); ex.Next()) {
          const TopoDS_Edge& candidate = TopoDS::Edge(ex.Current());
          const int b = body.edge_index(candidate);
          if (b < 0 || b == e || BRep_Tool::Degenerated(candidate) ||
              (!short_alone && chain[static_cast<std::size_t>(b)] < 0)) {
            continue;
          }
          BRepExtrema_DistShapeShape measured(end, candidate);
          if (!measured.IsDone() || measured.NbSolution() < 1) {
            continue;
          }
          if (boundary < 0 || measured.Value() < nearest) {
            boundary = b;
            nearest = measured.Value();
            t = relative_on(candidate, measured);
          }
        }
        // (None at the point where the face ends: it cannot be told which.)
        if (boundary < 0 || nearest > kBoundaryGap) {
          continue;
        }
        const std::array<int, 2> sides = body.edge_faces(boundary);
        const int beyond = sides[0] == f ? sides[1] : sides[0];
        if (beyond < 0 || beyond == f) {
          continue;
        }
        const TopoDS_Edge& far_edge = body.edge(boundary);
        // (A face running on tangentially into the next does not end there.)
        if (!(normal_angle(far_edge, body.face(f), body.face(beyond), t) > kSharp)) {
          continue;
        }
        const double back = chain[static_cast<std::size_t>(boundary)] >= 0 ? reach(boundary, f) : 0.0;
        const double room = across->first;
        if (room + kRoomSlack >= own + back) {
          continue;
        }
        if (worst && room / (own + back) >= worst->room / (worst->reach + worst->back)) {
          continue;
        }
        WallRoom found;
        found.edge = e;
        found.face = f;
        found.boundary = boundary;
        found.beyond = beyond;
        found.inside = ChFi3d::DefineConnectType(far_edge, body.face(f), body.face(beyond), 1.0e-4, false) ==
                       ChFiDS_Concave;
        found.reach = own;
        found.back = back;
        found.room = room;
        found.end = across->second;
        worst = found;
      } catch (const Standard_Failure&) {
        continue;
      } catch (const std::runtime_error&) {
        continue;
      }
    }
  }
  return worst;
}

} // namespace mitcad::geometry::detail
