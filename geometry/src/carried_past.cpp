// SPDX-License-Identifier: MIT
// Moved and offset faces whose neighbour would run on past the edge where
// it blends smoothly into the next face (carried_past.hpp, mitcad#5838).

#include "carried_past.hpp"

#include <algorithm>
#include <cmath>
#include <limits>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>

#include "face_select.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace mitcad::geometry::detail {

namespace {

// Whether a CarriedPastUnchecked lives on this thread.
thread_local bool g_unchecked = false;

using Ancestors = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;
using ShapeSet = NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>;

// How far a point must lie off a face, edge or surface to count as off it
// (mm), at least: a foot carried a few hundredths of a millimetre past the
// edge already lies this far off the face beyond.
constexpr double kOff = 1.0e-4;

// The points taken along each new edge, its ends left out.
constexpr int kSamples = 24;

// A neighbour of the moved faces (`neighbour`), an edge of it where it runs
// smoothly into a face that stays (`beyond`), and their surfaces.
struct SmoothEdge {
  TopoDS_Edge edge;
  TopoDS_Face neighbour;
  TopoDS_Face beyond;
  occ::handle<Geom_Surface> neighbour_surface;
  occ::handle<Geom_Surface> beyond_surface;
  Bnd_Box box;
  double off = kOff;
};

// The distance from the point to the shape (infinite where it cannot be
// measured).
double distance_to(const TopoDS_Shape& shape, const gp_Pnt& point) {
  try {
    const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(point).Vertex();
    BRepExtrema_DistShapeShape between(vertex, shape);
    if (between.IsDone() && between.NbSolution() > 0) {
      return between.Value();
    }
  } catch (const Standard_Failure&) {
  }
  return std::numeric_limits<double>::infinity();
}

// The point's nearest point on the surface, where there is one.
bool nearest_on(const occ::handle<Geom_Surface>& surface, const gp_Pnt& point, gp_Pnt& nearest) {
  try {
    GeomAPI_ProjectPointOnSurf projection(point, surface);
    if (projection.NbPoints() > 0) {
      nearest = projection.NearestPoint();
      return true;
    }
  } catch (const Standard_Failure&) {
  }
  return false;
}

// Whether the point lies on the surface (within `off`).
bool on_surface(const occ::handle<Geom_Surface>& surface, const gp_Pnt& point, double off) {
  gp_Pnt nearest;
  return nearest_on(surface, point, nearest) && nearest.Distance(point) <= off;
}

// Points of the face's surface within its parameter bounds (not
// necessarily inside its boundary): enough to tell the surface it lies on.
std::vector<gp_Pnt> surface_points(const TopoDS_Face& face) {
  std::vector<gp_Pnt> points;
  try {
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    const BRepAdaptor_Surface surface(face, false);
    const double at[3][2] = {{0.5, 0.5}, {0.3, 0.7}, {0.7, 0.4}};
    for (const auto& ab : at) {
      points.push_back(surface.Value(u0 + ab[0] * (u1 - u0), v0 + ab[1] * (v1 - v0)));
    }
  } catch (const Standard_Failure&) {
    points.clear();
  }
  return points;
}

// Whether the face lies on the surface (its points do).
bool face_on(const TopoDS_Face& face, const occ::handle<Geom_Surface>& surface, double off) {
  const std::vector<gp_Pnt> points = surface_points(face);
  return !points.empty() && std::all_of(points.begin(), points.end(),
                                        [&](const gp_Pnt& p) { return on_surface(surface, p, off); });
}

// The smooth edges between a neighbour of the chosen faces and another face
// that stays, the two on different surfaces.
std::vector<SmoothEdge> smooth_edges(const Shape& body, const std::vector<int>& chosen) {
  ShapeSet moved;
  for (const int f : chosen) {
    moved.Add(body.face(f));
  }
  Ancestors edgeFaces;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, edgeFaces);
  const auto faces_at = [&](const TopoDS_Shape& edge) {
    std::vector<TopoDS_Face> faces;
    if (edgeFaces.Contains(edge)) {
      for (const TopoDS_Shape& face : edgeFaces.FindFromKey(edge)) {
        faces.push_back(TopoDS::Face(face));
      }
    }
    return faces;
  };
  ShapeSet neighbours;
  std::vector<TopoDS_Face> around;
  for (const int f : chosen) {
    for (TopExp_Explorer e(body.face(f), TopAbs_EDGE); e.More(); e.Next()) {
      for (const TopoDS_Face& face : faces_at(e.Current())) {
        if (!moved.Contains(face) && neighbours.Add(face)) {
          around.push_back(face);
        }
      }
    }
  }
  std::vector<SmoothEdge> found;
  for (const TopoDS_Face& neighbour : around) {
    for (TopExp_Explorer e(neighbour, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      for (const TopoDS_Face& beyond : faces_at(edge)) {
        if (beyond.IsSame(neighbour) || moved.Contains(beyond)) {
          continue;
        }
        try {
          if (!is_smooth(edge, neighbour, beyond)) {
            continue;
          }
        } catch (const Standard_Failure&) {
          continue;
        }
        SmoothEdge smooth;
        smooth.edge = edge;
        smooth.neighbour = neighbour;
        smooth.beyond = beyond;
        smooth.neighbour_surface = BRep_Tool::Surface(neighbour);
        smooth.beyond_surface = BRep_Tool::Surface(beyond);
        if (smooth.neighbour_surface.IsNull() || smooth.beyond_surface.IsNull()) {
          continue;
        }
        smooth.off = std::max(kOff, 10.0 * BRep_Tool::Tolerance(edge));
        // Pieces of one surface (a face split along a seam) are no face
        // running into another.
        if (face_on(beyond, smooth.neighbour_surface, smooth.off)) {
          continue;
        }
        BRepBndLib::Add(edge, smooth.box);
        smooth.box.Enlarge(smooth.off);
        found.push_back(smooth);
      }
    }
  }
  return found;
}

// Whether the point of a new edge of the result shows the neighbour
// carried past the smooth edge (require_not_carried_past).
bool carried_past(const Shape& body, const SmoothEdge& smooth, const gp_Pnt& point) {
  // Over the face beyond: its foot on that face's surface inside the face,
  // the point itself off that surface.
  gp_Pnt foot;
  if (!nearest_on(smooth.beyond_surface, point, foot) || foot.Distance(point) <= smooth.off) {
    return false;
  }
  if (distance_to(smooth.beyond, foot) > smooth.off) {
    return false;
  }
  // Off the neighbour as it was, its nearest point on the neighbour on the
  // smooth edge: past that edge, not past another of its edges.
  const double fromNear = distance_to(smooth.neighbour, point);
  if (!(fromNear > smooth.off) || !std::isfinite(fromNear)) {
    return false;
  }
  if (distance_to(smooth.edge, point) - fromNear > smooth.off) {
    return false;
  }
  // Off the body as it was.
  return distance_to(body.occt(), point) > smooth.off;
}

// The name of the body's face, empty where it has none.
std::string face_name_of(const Shape& body, const TopoDS_Face& face) {
  const int index = body.face_index(face);
  return index < 0 ? std::string() : primary_name(body, index);
}

// The refusal (kCarriedPast) with its places (mitcad#6048): the face around
// the moved faces that would be carried on along its surface and the smooth
// edge it would run past, so that the person sees on the model which face
// runs past which edge. The detail is the refusal's words, then their names
// and the face beyond for agents (the command line and scripts read the
// detail: cli.move_face_reported's "error_contains").
[[noreturn]] void refuse_carried_past(const Shape& body, const SmoothEdge& smooth) {
  const std::string neighbour = face_name_of(body, smooth.neighbour);
  const std::string beyond = face_name_of(body, smooth.beyond);
  const std::string edge = body.name_of_edge(smooth.edge).value_or(std::string());
  std::vector<ErrorPlace> places;
  if (!neighbour.empty()) {
    places.push_back(face_place(neighbour));
  }
  if (!edge.empty()) {
    places.push_back(edge_place(edge));
  }
  throw CarriedPast(placed_error(
      kCarriedPast,
      std::string(kCarriedPast) + ": " +
          (neighbour.empty() ? std::string("a face around them") : "face " + neighbour) +
          " would run on along its surface past its smooth edge " + (edge.empty() ? std::string() : edge + " ") +
          "with " + (beyond.empty() ? std::string("the next face") : "face " + beyond),
      places));
}

} // namespace

CarriedPastUnchecked::CarriedPastUnchecked() : m_was(g_unchecked) { g_unchecked = true; }

CarriedPastUnchecked::~CarriedPastUnchecked() { g_unchecked = m_was; }

void require_not_carried_past(const Shape& body, const std::vector<int>& chosen, const TopoDS_Shape& result) {
  if (g_unchecked) {
    return;
  }
  const std::vector<SmoothEdge> smooth = smooth_edges(body, chosen);
  if (smooth.empty()) {
    return;
  }
  ShapeSet old_edges;
  for (TopExp_Explorer e(body.occt(), TopAbs_EDGE); e.More(); e.Next()) {
    old_edges.Add(e.Current());
  }
  for (TopExp_Explorer f(result, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    Bnd_Box box;
    BRepBndLib::Add(face, box);
    for (const SmoothEdge& edge : smooth) {
      // A face carried past the smooth edge reaches it, and lies on the
      // neighbour's surface.
      if (box.IsOut(edge.box) || !face_on(face, edge.neighbour_surface, edge.off)) {
        continue;
      }
      for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
        const TopoDS_Edge& candidate = TopoDS::Edge(e.Current());
        if (BRep_Tool::Degenerated(candidate) || old_edges.Contains(candidate)) {
          continue;
        }
        try {
          const BRepAdaptor_Curve curve(candidate);
          const double first = curve.FirstParameter();
          const double last = curve.LastParameter();
          for (int k = 0; k < kSamples; ++k) {
            const double t = first + (k + 0.5) / kSamples * (last - first);
            if (carried_past(body, edge, curve.Value(t))) {
              refuse_carried_past(body, edge);
            }
          }
        } catch (const Standard_Failure&) {
          continue;
        }
      }
    }
  }
}

} // namespace mitcad::geometry::detail
