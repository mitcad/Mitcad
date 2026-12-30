// SPDX-License-Identifier: MIT
// Check Geometry (mitcad#3113): what is wrong with a body's B-rep, each
// finding with the faces, edges and vertices it is about
// (geometry_check.hpp). Read only: OCCT's checker, its non-destructive
// self-interference check and measures of the body; nothing is written into
// it. mitcad#3307: folds of a face's surface, and the gaps between bodies'
// free edges.
#include "mitcad/geometry/geometry_check.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <initializer_list>
#include <map>
#include <numeric>
#include <optional>
#include <set>
#include <sstream>
#include <stdexcept>
#include <string>
#include <tuple>
#include <utility>
#include <vector>

#include <BOPAlgo_ArgumentAnalyzer.hxx>
#include <BOPAlgo_CheckResult.hxx>
#include <BOPAlgo_CheckStatus.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_GTransform.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepCheck_Status.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <IntTools_Curve.hxx>
#include <IntTools_FaceFace.hxx>
#include <IntTools_PntOn2Faces.hxx>
#include <IntTools_PntOnFace.hxx>
#include <Message_ProgressRange.hxx>
#include <Message_ProgressScope.hxx>
#include <Message_ThreadUserBreak.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_GTrsf.hxx>
#include <gp_Mat.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "free_loops.hpp"
#include "mitcad/analysis/common.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/query.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

using Ancestors = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// Points along the shorter edge of a gap at which its distance to the other
// is measured for the largest, besides its start.
constexpr int kGapSamples = 16;
// A face's surface is looked at for folds on a grid of this many points
// each way over its parameter range (mitcad#3307).
constexpr int kFoldGrid = 24;
// How often the segment between two grid points whose normals are opposed
// is halved toward where the normal turns over: about 1e-9 of the range
// remains.
constexpr int kFoldSteps = 30;
// The normals either side of a fold point opposite ways: their angle's
// cosine below this (about 154 degrees). A crease of a smaller angle is
// no fold.
constexpr double kFoldCosine = -0.9;
// Two places of a face's surface are one where the surface between them stays
// this near (mm), looked at along so many points of a line of crossing.
constexpr double kSamePlace = 1.0e-4;
constexpr int kCrossingSamples = 8;

// While it lives, the kernel's computations on this thread that take no
// progress range ask for this thread's cancel request at their steps and end
// early, not done (the distance of two free edges, a face's crossing with
// itself; mitcad#7907). What they leave is not read: a throw_if_cancelled()
// follows them.
class BreakOnThisThread {
public:
  BreakOnThisThread() : m_scope(m_interrupt.range(), nullptr, 1), m_sentry(m_scope) {}

private:
  detail::Interrupt m_interrupt;
  Message_ProgressScope m_scope;
  Message_ThreadUserBreak::Sentry m_sentry;
};

// Indices without negatives, each once, in order.
std::vector<int> sorted_indices(std::vector<int> indices) {
  indices.erase(std::remove_if(indices.begin(), indices.end(), [](int i) { return i < 0; }), indices.end());
  std::sort(indices.begin(), indices.end());
  indices.erase(std::unique(indices.begin(), indices.end()), indices.end());
  return indices;
}

// An edge's length; none when OCCT cannot measure it.
std::optional<double> length_of(const TopoDS_Edge& edge) {
  try {
    GProp_GProps props;
    BRepGProp::LinearProperties(edge, props);
    const double length = props.Mass();
    return std::isfinite(length) ? std::optional<double>(std::abs(length)) : std::nullopt;
  } catch (const Standard_Failure&) {
    return std::nullopt;
  }
}

// The point in the middle of an edge (by parameter); none when its curve
// cannot be read.
std::optional<gp_Pnt> middle_of(const TopoDS_Edge& edge) {
  try {
    const BRepAdaptor_Curve curve(edge);
    return curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0);
  } catch (const Standard_Failure&) {
    return std::nullopt;
  }
}

// The distance from a point to a shape; none when OCCT cannot measure it.
// Asked for a cancel each time: a gap's largest distance takes seventeen.
std::optional<double> distance_to(const gp_Pnt& point, const TopoDS_Shape& shape) {
  throw_if_cancelled();
  try {
    const BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), shape);
    if (!distance.IsDone() || distance.NbSolution() == 0) {
      return std::nullopt;
    }
    return distance.Value();
  } catch (const Standard_Failure&) {
    return std::nullopt;
  }
}

// The name OCCT's checker gives a status ("BRepCheck_InvalidCurveOnSurface").
std::string status_name(BRepCheck_Status status) {
  std::ostringstream text;
  BRepCheck::Print(status, text);
  std::string name = text.str();
  name.erase(std::remove(name.begin(), name.end(), '\n'), name.end());
  return name;
}

// The finding's order among those of its kind: by its edges, then its
// faces, then its vertices.
bool earlier(const CheckFinding& a, const CheckFinding& b) {
  return std::tie(a.edges, a.faces, a.vertices) < std::tie(b.edges, b.faces, b.vertices);
}

// Whether the edge `shorter` runs along `other` within `limit`: its points
// a quarter, half and three quarters along it (by parameter) are all
// within the limit of `other`. Two edges that only cross or meet at a
// point (even at both their middles) do not.
bool alongside(const TopoDS_Edge& shorter, const TopoDS_Edge& other, double limit) {
  try {
    const BRepAdaptor_Curve curve(shorter);
    const double t0 = curve.FirstParameter();
    const double t1 = curve.LastParameter();
    for (const double share : {0.25, 0.5, 0.75}) {
      const std::optional<double> apart = distance_to(curve.Value(t0 + (t1 - t0) * share), other);
      if (!apart || *apart > limit) {
        return false;
      }
    }
    return true;
  } catch (const Standard_Failure&) {
    return false;
  }
}

// A free edge the gap search measures: its body (an index of the bodies
// searched together), its index in that body, the edge where it is
// measured (placed where its body is) and its length (-1 where it could
// not be measured).
struct GapEdge {
  int body = 0;
  int edge = -1;
  TopoDS_Edge shape;
  double length = -1.0;
  Bnd_Box box;
  TopoDS_Vertex first;
  TopoDS_Vertex last;
};

// Two free edges (indices of the searched edges, `a` the lower body and
// edge) that touch along each other within their tolerances, or come
// within the gap limit alongside each other; their closest points, `from`
// on `a`.
struct GapPair {
  std::size_t a = 0;
  std::size_t b = 0;
  std::size_t shorter = 0;
  std::size_t other = 0;
  double closest = 0.0;
  gp_Pnt from;
  gp_Pnt to;
  bool touching = false;
  bool gap = false;
};

// The pairs of free edges within the gap limit that share no vertex and
// run alongside each other: the shorter's points a quarter, half and three
// quarters along it lie within the limit of the other too (edges that only
// touch at a corner or cross at a point are no gap); also the pairs lying
// on each other within their tolerances (touching). With `across`, only
// pairs of edges of different bodies. The edges are sorted for the sweep;
// the pairs' indices are of the sorted edges.
std::vector<GapPair> gap_pairs(std::vector<GapEdge>& edges, double limit, bool across) {
  std::vector<GapEdge> measured;
  for (GapEdge& item : edges) {
    throw_if_cancelled();
    try {
      BRepBndLib::Add(item.shape, item.box, false);
    } catch (const Standard_Failure&) {
      continue;
    }
    if (item.box.IsVoid()) {
      continue;
    }
    item.box.Enlarge(limit / 2.0 + Precision::Confusion());
    TopExp::Vertices(item.shape, item.first, item.last);
    measured.push_back(std::move(item));
  }
  edges = std::move(measured);
  // Swept along X: a pair is measured only where the boxes meet.
  std::sort(edges.begin(), edges.end(), [](const GapEdge& a, const GapEdge& b) {
    return a.box.CornerMin().X() < b.box.CornerMin().X();
  });
  const auto shares_vertex = [](const GapEdge& a, const GapEdge& b) {
    for (const TopoDS_Vertex& v : {a.first, a.last}) {
      if (!v.IsNull() && (v.IsSame(b.first) || v.IsSame(b.last))) {
        return true;
      }
    }
    return false;
  };
  std::vector<GapPair> pairs;
  for (std::size_t i = 0; i < edges.size(); ++i) {
    const double end = edges[i].box.CornerMax().X();
    for (std::size_t j = i + 1; j < edges.size() && edges[j].box.CornerMin().X() <= end; ++j) {
      if ((across && edges[i].body == edges[j].body) || edges[i].box.IsOut(edges[j].box) ||
          shares_vertex(edges[i], edges[j])) {
        continue;
      }
      // Before each pair: the distance of two long splines alone takes far
      // longer than the question (mitcad#7139).
      throw_if_cancelled();
      GapPair pair;
      pair.a = i;
      pair.b = j;
      if (std::tie(edges[j].body, edges[j].edge) < std::tie(edges[i].body, edges[i].edge)) {
        std::swap(pair.a, pair.b);
      }
      const GapEdge& a = edges[pair.a];
      const GapEdge& b = edges[pair.b];
      std::optional<double> closest;
      try {
        const BRepExtrema_DistShapeShape distance(a.shape, b.shape);
        if (distance.IsDone() && distance.NbSolution() > 0) {
          closest = distance.Value();
          pair.from = distance.PointOnShape1(1);
          pair.to = distance.PointOnShape2(1);
        }
      } catch (const Standard_Failure&) {
        closest.reset();
      }
      if (!closest) {
        continue;
      }
      pair.closest = *closest;
      const bool a_shorter = a.length <= b.length;
      pair.shorter = a_shorter ? pair.a : pair.b;
      pair.other = a_shorter ? pair.b : pair.a;
      const TopoDS_Edge& shorter = edges[pair.shorter].shape;
      const TopoDS_Edge& other = edges[pair.other].shape;
      // Free edges lying on each other within their tolerances (the
      // shorter's points a quarter, half and three quarters along it on
      // the other too, not only a point where they cross).
      const double touch = BRep_Tool::Tolerance(a.shape) + BRep_Tool::Tolerance(b.shape) + Precision::Confusion();
      pair.touching = *closest <= touch && alongside(shorter, other, touch);
      pair.gap = *closest <= limit && alongside(shorter, other, limit);
      if (pair.touching || pair.gap) {
        pairs.push_back(pair);
      }
    }
  }
  return pairs;
}

// The largest distance along the shorter edge of a gap to the other, at
// least the smallest; the smallest where it cannot be measured.
double largest_gap(const TopoDS_Edge& shorter, const TopoDS_Edge& other, double smallest) {
  double largest = smallest;
  try {
    const BRepAdaptor_Curve curve(shorter);
    const double t0 = curve.FirstParameter();
    const double t1 = curve.LastParameter();
    for (int s = 0; s <= kGapSamples; ++s) {
      const gp_Pnt p = curve.Value(t0 + (t1 - t0) * s / kGapSamples);
      if (const std::optional<double> d = distance_to(p, other)) {
        largest = std::max(largest, *d);
      }
    }
  } catch (const Standard_Failure&) {
    // The smallest distance stands for the largest.
  }
  return largest;
}

// The openings of a body named as a definition names them (by the faces
// along each and its place among the loops along the same faces), in the
// order of its loops of free edges.
std::vector<OpeningName> opening_names(const Shape& body, const std::vector<std::vector<int>>& loops) {
  std::vector<OpeningName> names;
  for (const std::vector<int>& loop : loops) {
    OpeningName name;
    for (const int e : loop) {
      const int f = body.edge_faces(e)[0];
      if (f >= 0 && !body.face_names(f).empty()) {
        name.faces.push_back(body.face_names(f).front());
      }
    }
    std::sort(name.faces.begin(), name.faces.end());
    name.faces.erase(std::unique(name.faces.begin(), name.faces.end()), name.faces.end());
    name.index = static_cast<int>(std::count_if(names.begin(), names.end(), [&name](const OpeningName& earlier) {
      return earlier.faces == name.faces;
    }));
    names.push_back(std::move(name));
  }
  return names;
}

// The surface's normal direction at (u, v), not of unit length: the cross
// product of its first derivatives, null where they are parallel.
gp_Vec surface_normal(const BRepAdaptor_Surface& surface, double u, double v) {
  gp_Pnt point;
  gp_Vec du;
  gp_Vec dv;
  surface.D1(u, v, point, du, dv);
  return du.Crossed(dv);
}

bool opposed(const gp_Vec& a, const gp_Vec& b) {
  return a.Magnitude() > gp::Resolution() && b.Magnitude() > gp::Resolution() && a.Dot(b) < 0.0;
}

// Where the normal turns over between two points of the parameter range
// whose normals are opposed: the segment between them halved toward where
// it turns. A fold: it still turns over, by more than about 154 degrees,
// between two points kFoldSteps halvings apart. A smooth bend: the normal
// at a middle agrees with both ends' (none).
std::optional<gp_Pnt2d> fold_between(const BRepAdaptor_Surface& surface, gp_Pnt2d a, gp_Pnt2d b, gp_Vec at_a,
                                     gp_Vec at_b) {
  for (int step = 0; step < kFoldSteps; ++step) {
    const gp_Pnt2d middle((a.XY() + b.XY()) / 2.0);
    const gp_Vec at_middle = surface_normal(surface, middle.X(), middle.Y());
    if (at_middle.Magnitude() <= gp::Resolution()) {
      // The normal vanishes at the middle: a fold there when the ends turn
      // over.
      return at_a.Dot(at_b) < kFoldCosine * at_a.Magnitude() * at_b.Magnitude() ? std::optional<gp_Pnt2d>(middle)
                                                                                 : std::nullopt;
    }
    if (opposed(at_a, at_middle)) {
      b = middle;
      at_b = at_middle;
    } else if (opposed(at_middle, at_b)) {
      a = middle;
      at_a = at_middle;
    } else {
      return std::nullopt;
    }
  }
  if (at_a.Dot(at_b) >= kFoldCosine * at_a.Magnitude() * at_b.Magnitude()) {
    return std::nullopt;
  }
  return gp_Pnt2d((a.XY() + b.XY()) / 2.0);
}

// Whether the surface stays at the place `a` (parameters) all the way straight
// to the place `b` (kSamePlace).
bool stays_at(const occ::handle<Geom_Surface>& surface, const gp_Pnt2d& a, const gp_Pnt2d& b) {
  const gp_Pnt at = surface->Value(a.X(), a.Y());
  for (const double share : {0.25, 0.5, 0.75, 1.0}) {
    const gp_Pnt2d between(a.XY() + (b.XY() - a.XY()) * share);
    if (at.Distance(surface->Value(between.X(), between.Y())) > kSamePlace) {
      return false;
    }
  }
  return true;
}

// Whether two places of the surface are one place: it stays at the first all
// the way to the second, straight or across the line where the surface
// closes on itself.
bool same_place(const occ::handle<Geom_Surface>& surface, const gp_Pnt2d& a, const gp_Pnt2d& b) {
  if (stays_at(surface, a, b)) {
    return true;
  }
  if (surface->Value(a.X(), a.Y()).Distance(surface->Value(b.X(), b.Y())) > kSamePlace) {
    return false;
  }
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  surface->Bounds(u0, u1, v0, v1);
  if (surface->IsUClosed() && std::isfinite(u0) && std::isfinite(u1)) {
    for (const auto& [here, there] : {std::pair<double, double>(u0, u1), std::pair<double, double>(u1, u0)}) {
      if (stays_at(surface, a, gp_Pnt2d(here, a.Y())) && stays_at(surface, b, gp_Pnt2d(there, b.Y()))) {
        return true;
      }
    }
  }
  if (surface->IsVClosed() && std::isfinite(v0) && std::isfinite(v1)) {
    for (const auto& [here, there] : {std::pair<double, double>(v0, v1), std::pair<double, double>(v1, v0)}) {
      if (stays_at(surface, a, gp_Pnt2d(a.X(), here)) && stays_at(surface, b, gp_Pnt2d(b.X(), there))) {
        return true;
      }
    }
  }
  return false;
}

// Whether OCCT's crossing of the face with itself is none: every line and
// point it finds is one place of the surface taken twice. It looks for two
// places of the surface with one point; where two facets of its rough
// picture of the surface meet, it starts there and may end at one place taken
// as both, which every point of every surface is (mitcad#7198: a surface
// drafted from the parting line round a flat oval). False where it finds
// nothing now, or a line without its places on the surface.
bool crosses_itself_nowhere(const TopoDS_Face& face) {
  try {
    IntTools_FaceFace crossing; // as the check itself makes it
    crossing.Perform(face, face, true);
    if (!crossing.IsDone() || (crossing.Lines().IsEmpty() && crossing.Points().IsEmpty())) {
      return false;
    }
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
    for (const IntTools_Curve& line : crossing.Lines()) {
      const occ::handle<Geom2d_Curve>& one = line.FirstCurve2d();
      const occ::handle<Geom2d_Curve>& other = line.SecondCurve2d();
      if (line.Curve().IsNull() || one.IsNull() || other.IsNull()) {
        return false;
      }
      const double first = line.Curve()->FirstParameter();
      const double last = line.Curve()->LastParameter();
      if (!std::isfinite(first) || !std::isfinite(last)) {
        return false;
      }
      for (int k = 0; k <= kCrossingSamples; ++k) {
        const double t = first + (last - first) * k / kCrossingSamples;
        if (!same_place(surface, one->Value(t), other->Value(t))) {
          return false;
        }
      }
    }
    for (const IntTools_PntOn2Faces& point : crossing.Points()) {
      double ua = 0.0;
      double va = 0.0;
      double ub = 0.0;
      double vb = 0.0;
      point.P1().Parameters(ua, va);
      point.P2().Parameters(ub, vb);
      if (!same_place(surface, gp_Pnt2d(ua, va), gp_Pnt2d(ub, vb))) {
        return false;
      }
    }
    return true;
  } catch (const Standard_Failure&) {
    return false;
  }
}

// A point inside the face where its surface folds over itself, if any
// (OCCT's checker looks at a face's boundary, not at its surface between):
// the surface's normals on a grid of kFoldGrid x kFoldGrid points of the
// face's parameter range, each pair of neighbours whose normals are
// opposed followed to where the normal turns over (fold_between); a fold
// inside the face's boundary counts. A plane does not fold.
std::optional<gp_Pnt> fold_of(const TopoDS_Face& face) {
  try {
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() == GeomAbs_Plane) {
      return std::nullopt;
    }
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    if (!std::isfinite(u0) || !std::isfinite(u1) || !std::isfinite(v0) || !std::isfinite(v1) || !(u1 > u0) ||
        !(v1 > v0)) {
      return std::nullopt;
    }
    // The middles of the grid's cells, off the range's edges (a pole's
    // degenerate edge lies on them).
    const auto u_at = [&](int i) { return u0 + (u1 - u0) * (i + 0.5) / kFoldGrid; };
    const auto v_at = [&](int j) { return v0 + (v1 - v0) * (j + 0.5) / kFoldGrid; };
    std::vector<gp_Vec> normals(static_cast<std::size_t>(kFoldGrid * kFoldGrid));
    const auto index = [](int i, int j) { return static_cast<std::size_t>(i * kFoldGrid + j); };
    for (int i = 0; i < kFoldGrid; ++i) {
      for (int j = 0; j < kFoldGrid; ++j) {
        normals[index(i, j)] = surface_normal(surface, u_at(i), v_at(j));
      }
    }
    // Made when a fold is a candidate only: most faces have none.
    std::optional<BRepTopAdaptor_FClass2d> inside;
    const auto in_face = [&](const gp_Pnt2d& uv) {
      if (!inside) {
        inside.emplace(face, Precision::PConfusion());
      }
      return inside->Perform(uv) == TopAbs_IN;
    };
    for (int i = 0; i < kFoldGrid; ++i) {
      for (int j = 0; j < kFoldGrid; ++j) {
        for (const std::pair<int, int>& next : {std::make_pair(i + 1, j), std::make_pair(i, j + 1)}) {
          if (next.first >= kFoldGrid || next.second >= kFoldGrid) {
            continue;
          }
          const gp_Vec& here = normals[index(i, j)];
          const gp_Vec& there = normals[index(next.first, next.second)];
          if (!opposed(here, there)) {
            continue;
          }
          const gp_Pnt2d a(u_at(i), v_at(j));
          const gp_Pnt2d b(u_at(next.first), v_at(next.second));
          if (!in_face(a) || !in_face(b)) {
            continue;
          }
          const std::optional<gp_Pnt2d> fold = fold_between(surface, a, b, here, there);
          if (fold && in_face(*fold)) {
            return surface.Value(fold->X(), fold->Y());
          }
        }
      }
    }
  } catch (const Standard_Failure&) {
    // A surface that cannot be evaluated is the checker's.
  }
  return std::nullopt;
}

// A body's placement for the gaps between bodies: none, a location (a
// rotation and a translation) or a general map, each free edge then a
// mapped copy; and back into the body's coordinates.
struct Placing {
  bool identity = true;
  bool located = false;
  TopLoc_Location location;
  gp_GTrsf map;
  gp_GTrsf back;
};

Placing placing_of(const Affine& place) {
  Placing placing;
  const auto& m = place.linear;
  const auto& t = place.translation;
  for (std::size_t r = 0; r < 3; ++r) {
    for (std::size_t c = 0; c < 3; ++c) {
      placing.identity = placing.identity && m[r][c] == (r == c ? 1.0 : 0.0);
    }
    placing.identity = placing.identity && t[r] == 0.0;
  }
  if (placing.identity) {
    return placing;
  }
  const gp_Mat linear(m[0][0], m[0][1], m[0][2], m[1][0], m[1][1], m[1][2], m[2][0], m[2][1], m[2][2]);
  if (!(std::abs(linear.Determinant()) > 1e-12)) {
    throw std::invalid_argument("check geometry: a body's placement is degenerate");
  }
  placing.map.SetVectorialPart(linear);
  placing.map.SetTranslationPart(gp_XYZ(t[0], t[1], t[2]));
  placing.back = placing.map.Inverted();
  // A rotation (its columns unit and at right angles, no mirror) moves by
  // location, as OCCT allows.
  bool rotation = linear.Determinant() > 0.0;
  for (int r = 1; r <= 3 && rotation; ++r) {
    for (int c = 1; c <= 3 && rotation; ++c) {
      double dot = 0.0;
      for (int k = 1; k <= 3; ++k) {
        dot += linear.Value(k, r) * linear.Value(k, c);
      }
      rotation = std::abs(dot - (r == c ? 1.0 : 0.0)) <= 1e-9;
    }
  }
  if (rotation) {
    gp_Trsf trsf;
    trsf.SetValues(m[0][0], m[0][1], m[0][2], t[0], m[1][0], m[1][1], m[1][2], t[1], m[2][0], m[2][1], m[2][2], t[2]);
    placing.located = true;
    placing.location = TopLoc_Location(trsf);
  }
  return placing;
}

// The edge where its body is placed: by location, or a mapped copy (the
// body's own edge is not changed).
TopoDS_Edge placed_edge(const TopoDS_Edge& edge, const Placing& placing) {
  if (placing.identity) {
    return edge;
  }
  if (placing.located) {
    return TopoDS::Edge(edge.Moved(placing.location));
  }
  BRepBuilderAPI_GTransform copy(edge, placing.map, true);
  if (!copy.IsDone() || copy.Shape().ShapeType() != TopAbs_EDGE) {
    throw std::runtime_error("check geometry: a free edge could not be placed");
  }
  return TopoDS::Edge(copy.Shape());
}

gp_Pnt mapped(const gp_GTrsf& map, const gp_Pnt& point) {
  gp_XYZ xyz = point.XYZ();
  map.Transforms(xyz);
  return gp_Pnt(xyz);
}

class Checker {
public:
  Checker(const Shape& body, const GeometryCheckLimits& limits) : m_body(body), m_limits(limits) {
    const TopoDS_Shape& shape = m_body.occt();
    TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, m_edgeFaces);
    TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_VERTEX, TopAbs_FACE, m_vertexFaces);
    TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_VERTEX, TopAbs_EDGE, m_vertexEdges);
    m_inSolid.assign(static_cast<std::size_t>(m_body.face_count()), false);
    for (TopExp_Explorer solid(shape, TopAbs_SOLID); solid.More(); solid.Next()) {
      m_result.solid = true;
      for (TopExp_Explorer face(solid.Current(), TopAbs_FACE); face.More(); face.Next()) {
        const int f = m_body.face_index(face.Current());
        if (f >= 0) {
          m_inSolid[static_cast<std::size_t>(f)] = true;
        }
      }
    }
    m_lengths.assign(static_cast<std::size_t>(m_body.edge_count()), -1.0);
    for (int e = 0; e < m_body.edge_count(); ++e) {
      throw_if_cancelled();
      if (BRep_Tool::Degenerated(m_body.edge(e))) {
        m_lengths[static_cast<std::size_t>(e)] = 0.0;
      } else if (const std::optional<double> length = length_of(m_body.edge(e))) {
        m_lengths[static_cast<std::size_t>(e)] = *length;
      }
    }
    m_found.resize(static_cast<std::size_t>(kCheckKinds));
  }

  GeometryCheck run() {
    m_result.faces = m_body.face_count();
    m_result.edges = m_body.edge_count();
    m_result.vertices = m_body.vertex_count();
    openings();
    throw_if_cancelled();
    gaps();
    throw_if_cancelled();
    non_manifold();
    throw_if_cancelled();
    small_geometry();
    throw_if_cancelled();
    orientation();
    throw_if_cancelled();
    inside_out();
    throw_if_cancelled();
    checker();
    throw_if_cancelled();
    folds();
    throw_if_cancelled();
    if (m_limits.intersections) {
      intersections();
      throw_if_cancelled();
    }
    for (int k = 0; k < kCheckKinds; ++k) {
      std::vector<CheckFinding>& found = m_found[static_cast<std::size_t>(k)];
      m_result.counts[static_cast<std::size_t>(k)] = static_cast<int>(found.size());
      // The openings keep open_boundaries' order (their numbers there);
      // the gaps were ordered and cut where they were measured.
      if (static_cast<CheckKind>(k) != CheckKind::Opening && static_cast<CheckKind>(k) != CheckKind::Gap) {
        std::stable_sort(found.begin(), found.end(), earlier);
      }
      for (std::size_t i = 0; i < found.size() && i < static_cast<std::size_t>(kMostFindingsPerKind); ++i) {
        m_result.findings.push_back(std::move(found[i]));
      }
    }
    if (m_gapsFound > 0) {
      m_result.counts[static_cast<std::size_t>(CheckKind::Gap)] = m_gapsFound;
    }
    return m_result;
  }

private:
  double length(int e) const { return m_lengths[static_cast<std::size_t>(e)]; }

  // The faces at an edge, as indices.
  std::vector<int> faces_at_edge(const TopoDS_Shape& edge) const {
    std::vector<int> faces;
    if (m_edgeFaces.Contains(edge)) {
      for (const TopoDS_Shape& face : m_edgeFaces.FindFromKey(edge)) {
        faces.push_back(m_body.face_index(face));
      }
    }
    return sorted_indices(std::move(faces));
  }

  // Keeps a finding of its kind, with its references sorted, its box and
  // its point.
  void add(CheckFinding finding) {
    finding.faces = sorted_indices(std::move(finding.faces));
    finding.edges = sorted_indices(std::move(finding.edges));
    finding.vertices = sorted_indices(std::move(finding.vertices));
    // Its free edges without a name by the opening they lie on; an
    // opening's finding names its whole loop instead.
    finding.free_edges.clear();
    if (finding.kind != CheckKind::Opening) {
      for (const int e : finding.edges) {
        const auto loop = m_loopOf.find(e);
        if (loop == m_loopOf.end() || !m_body.edge_name(e).empty()) {
          continue;
        }
        const std::optional<gp_Pnt> middle = middle_of(m_body.edge(e));
        if (!middle) {
          continue; // an edge whose curve cannot be read cannot be named by it
        }
        FreeEdgeName free_edge;
        free_edge.edge = e;
        free_edge.opening = loop->second;
        free_edge.middle = *middle;
        finding.free_edges.push_back(free_edge);
      }
    }
    Bnd_Box box;
    try {
      for (const int f : finding.faces) {
        BRepBndLib::Add(m_body.face(f), box, false);
      }
      for (const int e : finding.edges) {
        BRepBndLib::Add(m_body.edge(e), box, false);
      }
      for (const int v : finding.vertices) {
        BRepBndLib::Add(m_body.vertex(v), box, false);
      }
    } catch (const Standard_Failure&) {
      // The box of what could be measured.
    }
    if (!box.IsVoid()) {
      box.Get(finding.box[0], finding.box[1], finding.box[2], finding.box[3], finding.box[4], finding.box[5]);
    }
    const gp_Pnt centre((finding.box[0] + finding.box[3]) / 2.0, (finding.box[1] + finding.box[4]) / 2.0,
                        (finding.box[2] + finding.box[5]) / 2.0);
    if (finding.kind == CheckKind::Gap) {
      finding.at = gp_Pnt((finding.from.XYZ() + finding.to.XYZ()) / 2.0);
    } else if (finding.detail == kFoldDetail) {
      // At the fold, where folds() found it.
    } else if (!finding.edges.empty()) {
      finding.at = middle_of(m_body.edge(finding.edges.front())).value_or(centre);
    } else if (!finding.vertices.empty()) {
      finding.at = BRep_Tool::Pnt(m_body.vertex(finding.vertices.front()));
    } else {
      finding.at = centre;
    }
    m_found[static_cast<std::size_t>(finding.kind)].push_back(std::move(finding));
  }

  bool found_any(CheckKind kind) const { return !m_found[static_cast<std::size_t>(kind)].empty(); }

  // Whether every vertex of the loop's edges ends two of them.
  bool closes(const std::vector<int>& loop) const {
    std::map<int, int> ends;
    for (const int e : loop) {
      TopoDS_Vertex a;
      TopoDS_Vertex b;
      TopExp::Vertices(m_body.edge(e), a, b);
      if (a.IsNull() || b.IsNull()) {
        return false;
      }
      ++ends[m_body.vertex_index(a)];
      ++ends[m_body.vertex_index(b)];
    }
    return !ends.empty() && std::all_of(ends.begin(), ends.end(), [](const std::pair<const int, int>& end) {
      return end.first >= 0 && end.second == 2;
    });
  }

  // The loops of free edges: a surface body's openings, a solid's holes,
  // each named as a definition names an opening (by the faces along it and
  // its place among the loops along the same faces).
  void openings() {
    m_loops = detail::free_edge_loops(m_body);
    for (std::size_t i = 0; i < m_loops.size(); ++i) {
      for (const int e : m_loops[i]) {
        m_loopOf[e] = static_cast<int>(i);
      }
    }
    m_result.openings = opening_names(m_body, m_loops);
    for (std::size_t i = 0; i < m_loops.size(); ++i) {
      throw_if_cancelled();
      const std::vector<int>& loop = m_loops[i];
      CheckFinding finding;
      finding.kind = CheckKind::Opening;
      finding.opening = static_cast<int>(i);
      bool solid = false;
      for (const int e : loop) {
        finding.edges.push_back(e);
        finding.value += std::max(length(e), 0.0);
        for (const int f : faces_at_edge(m_body.edge(e))) {
          solid = solid || m_inSolid[static_cast<std::size_t>(f)];
        }
      }
      finding.severity = solid ? CheckSeverity::Invalid : CheckSeverity::Opening;
      finding.closed = closes(loop);
      add(std::move(finding));
    }
  }

  // Pairs of free edges within the gap limit that share no vertex and run
  // alongside each other (gap_pairs); pairs lying on each other within
  // their tolerances are faces touching along them, which the check for
  // crossing faces is not to report (edges that only cross at a point
  // leave crossing faces to it).
  void gaps() {
    const double limit = std::max(m_limits.gap, Precision::Confusion());
    std::vector<GapEdge> free_edges;
    for (const std::vector<int>& loop : m_loops) {
      for (const int e : loop) {
        GapEdge item;
        item.edge = e;
        item.shape = m_body.edge(e);
        item.length = length(e);
        free_edges.push_back(std::move(item));
      }
    }
    struct Candidate {
      CheckFinding finding;
      int shorter = -1;
      int other = -1;
    };
    std::vector<Candidate> candidates;
    for (const GapPair& pair : gap_pairs(free_edges, limit, false)) {
      const int a = free_edges[pair.a].edge;
      const int b = free_edges[pair.b].edge;
      if (pair.touching) {
        const int fa = m_body.edge_faces(a)[0];
        const int fb = m_body.edge_faces(b)[0];
        if (fa >= 0 && fb >= 0) {
          m_touching.insert({std::min(fa, fb), std::max(fa, fb)});
        }
      }
      if (!pair.gap) {
        continue;
      }
      Candidate candidate;
      candidate.finding.kind = CheckKind::Gap;
      candidate.finding.severity = CheckSeverity::Warning;
      candidate.finding.edges = {a, b};
      candidate.finding.value = pair.closest;
      candidate.finding.from = pair.from;
      candidate.finding.to = pair.to;
      candidate.shorter = free_edges[pair.shorter].edge;
      candidate.other = free_edges[pair.other].edge;
      candidates.push_back(std::move(candidate));
    }
    std::stable_sort(candidates.begin(), candidates.end(),
                     [](const Candidate& x, const Candidate& y) { return earlier(x.finding, y.finding); });
    m_gapsFound = static_cast<int>(candidates.size());
    // The largest distance along the shorter edge, for those listed.
    for (std::size_t i = 0; i < candidates.size() && i < static_cast<std::size_t>(kMostFindingsPerKind); ++i) {
      throw_if_cancelled();
      Candidate& candidate = candidates[i];
      candidate.finding.largest =
          largest_gap(m_body.edge(candidate.shorter), m_body.edge(candidate.other), candidate.finding.value);
      add(std::move(candidate.finding));
    }
  }

  // Edges of three or more faces; vertices whose faces fall into more than
  // one fan (faces that meet there without an edge joining them).
  void non_manifold() {
    for (int e = 0; e < m_body.edge_count(); ++e) {
      const TopoDS_Edge& edge = m_body.edge(e);
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const std::vector<int> faces = faces_at_edge(edge);
      if (faces.size() > 2) {
        CheckFinding finding;
        finding.kind = CheckKind::NonManifoldEdge;
        finding.severity = CheckSeverity::Invalid;
        finding.edges = {e};
        add(std::move(finding));
      }
    }
    for (int v = 0; v < m_body.vertex_count(); ++v) {
      throw_if_cancelled();
      const TopoDS_Vertex& vertex = m_body.vertex(v);
      if (!m_vertexFaces.Contains(vertex)) {
        continue;
      }
      std::vector<int> faces;
      for (const TopoDS_Shape& face : m_vertexFaces.FindFromKey(vertex)) {
        faces.push_back(m_body.face_index(face));
      }
      faces = sorted_indices(std::move(faces));
      if (faces.size() < 2) {
        continue;
      }
      // The faces joined through the edges at the vertex (a union of sets).
      std::vector<std::size_t> parent(faces.size());
      std::iota(parent.begin(), parent.end(), std::size_t{0});
      const auto root = [&parent](std::size_t i) {
        while (parent[i] != i) {
          parent[i] = parent[parent[i]];
          i = parent[i];
        }
        return i;
      };
      const auto position = [&faces](int f) {
        const auto found = std::lower_bound(faces.begin(), faces.end(), f);
        return found != faces.end() && *found == f ? static_cast<std::ptrdiff_t>(found - faces.begin())
                                                   : std::ptrdiff_t{-1};
      };
      if (m_vertexEdges.Contains(vertex)) {
        for (const TopoDS_Shape& edge : m_vertexEdges.FindFromKey(vertex)) {
          std::ptrdiff_t first = -1;
          for (const int f : faces_at_edge(edge)) {
            const std::ptrdiff_t at = position(f);
            if (at < 0) {
              continue;
            }
            if (first < 0) {
              first = at;
            } else {
              parent[root(static_cast<std::size_t>(at))] = root(static_cast<std::size_t>(first));
            }
          }
        }
      }
      std::size_t fans = 0;
      for (std::size_t i = 0; i < parent.size(); ++i) {
        fans += root(i) == i ? 1 : 0;
      }
      if (fans > 1) {
        bool solid = false;
        for (const int f : faces) {
          solid = solid || m_inSolid[static_cast<std::size_t>(f)];
        }
        CheckFinding finding;
        finding.kind = CheckKind::NonManifoldVertex;
        // A surface body may touch itself at a point on purpose.
        finding.severity = solid ? CheckSeverity::Invalid : CheckSeverity::Warning;
        finding.vertices = {v};
        add(std::move(finding));
      }
    }
  }

  // Each face's area (mm²), -1 where it cannot be measured: those the body
  // keeps, measured on all cores (face_infos, mitcad#7461: the integrals of
  // a body of 178 spline faces, one after another, took seconds). Where one
  // of them fails, face by face.
  std::vector<double> face_areas() const {
    std::vector<double> areas;
    try {
      for (const FaceInfo& face : face_infos(m_body)) {
        areas.push_back(std::abs(face.area));
      }
      return areas;
    } catch (const Cancelled&) {
      throw;
    } catch (const std::runtime_error&) {
      areas.assign(static_cast<std::size_t>(m_body.face_count()), -1.0);
    }
    for (int f = 0; f < m_body.face_count(); ++f) {
      throw_if_cancelled();
      try {
        areas[static_cast<std::size_t>(f)] = std::abs(analysis::surface_properties(m_body.face(f)).Mass());
      } catch (const Standard_Failure&) {
        continue;
      } catch (const analysis::Stopped&) {
        throw Cancelled(); // the faces' integrals asked this thread's break
      } catch (const analysis::Error&) {
        continue;
      }
    }
    return areas;
  }

  // Edges no longer than their tolerance (collapsed) or shorter than the
  // limit (small); faces no wider than their tolerance or narrower than the
  // limit, a face's width being twice its area over its perimeter.
  void small_geometry() {
    for (int e = 0; e < m_body.edge_count(); ++e) {
      const TopoDS_Edge& edge = m_body.edge(e);
      if (BRep_Tool::Degenerated(edge) || length(e) < 0.0) {
        continue;
      }
      const double tolerance = std::max(BRep_Tool::Tolerance(edge), Precision::Confusion());
      CheckFinding finding;
      finding.edges = {e};
      finding.value = length(e);
      if (length(e) <= tolerance) {
        finding.kind = CheckKind::CollapsedEdge;
        finding.severity = CheckSeverity::Invalid;
      } else if (length(e) < m_limits.small) {
        finding.kind = CheckKind::SmallEdge;
        finding.severity = CheckSeverity::Warning;
      } else {
        continue;
      }
      add(std::move(finding));
    }
    const std::vector<double> areas = face_areas();
    for (int f = 0; f < m_body.face_count(); ++f) {
      throw_if_cancelled();
      const TopoDS_Face& face = m_body.face(f);
      const double area = areas[static_cast<std::size_t>(f)];
      if (area < 0.0) {
        continue;
      }
      double perimeter = 0.0;
      bool measured = true;
      for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
        const int e = m_body.edge_index(it.Current());
        if (e < 0 || length(e) < 0.0) {
          measured = false;
          break;
        }
        perimeter += length(e);
      }
      if (!measured || !std::isfinite(area) || !(perimeter > 0.0)) {
        continue;
      }
      const double width = 2.0 * area / perimeter;
      const double tolerance = std::max(BRep_Tool::Tolerance(face), Precision::Confusion());
      CheckFinding finding;
      finding.faces = {f};
      finding.value = width;
      if (width <= tolerance) {
        finding.kind = CheckKind::CollapsedFace;
        finding.severity = CheckSeverity::Invalid;
      } else if (width < m_limits.small) {
        finding.kind = CheckKind::SmallFace;
        finding.severity = CheckSeverity::Warning;
      } else {
        continue;
      }
      add(std::move(finding));
    }
  }

  // Faces whose normals disagree across an edge between two of them: the
  // edge runs the same way in both. A face every one of whose neighbours
  // disagrees with it is the one turned over: one finding of that face;
  // the edges it leaves are findings of the two faces.
  void orientation() {
    std::map<int, std::vector<std::pair<int, TopAbs_Orientation>>> uses;
    for (TopExp_Explorer face(m_body.occt(), TopAbs_FACE); face.More(); face.Next()) {
      const int f = m_body.face_index(face.Current());
      if (f < 0) {
        continue;
      }
      for (TopExp_Explorer edge(face.Current(), TopAbs_EDGE); edge.More(); edge.Next()) {
        const TopAbs_Orientation way = edge.Current().Orientation();
        const int e = m_body.edge_index(edge.Current());
        if (e < 0 || (way != TopAbs_FORWARD && way != TopAbs_REVERSED) ||
            BRep_Tool::Degenerated(TopoDS::Edge(edge.Current()))) {
          continue;
        }
        std::vector<std::pair<int, TopAbs_Orientation>>& at = uses[e];
        if (std::find(at.begin(), at.end(), std::make_pair(f, way)) == at.end()) {
          at.emplace_back(f, way);
        }
      }
    }
    struct Disagreement {
      int edge;
      int a;
      int b;
    };
    std::vector<Disagreement> disagreements;
    std::map<int, int> shared; // edges a face shares with one other face
    std::map<int, int> against;
    for (const auto& [e, at] : uses) {
      if (at.size() != 2 || at[0].first == at[1].first) {
        continue; // a free edge, a seam or a non-manifold edge
      }
      ++shared[at[0].first];
      ++shared[at[1].first];
      if (at[0].second == at[1].second) {
        disagreements.push_back({e, std::min(at[0].first, at[1].first), std::max(at[0].first, at[1].first)});
        ++against[at[0].first];
        ++against[at[1].first];
      }
    }
    if (disagreements.empty()) {
      return;
    }
    std::vector<bool> covered(disagreements.size(), false);
    for (const auto& [f, count] : against) {
      if (count != shared[f]) {
        continue;
      }
      CheckFinding finding;
      finding.kind = CheckKind::Orientation;
      finding.severity = CheckSeverity::Invalid;
      finding.faces = {f};
      for (std::size_t i = 0; i < disagreements.size(); ++i) {
        if (!covered[i] && (disagreements[i].a == f || disagreements[i].b == f)) {
          covered[i] = true;
          finding.edges.push_back(disagreements[i].edge);
        }
      }
      if (!finding.edges.empty()) {
        // The face is what is turned; its edges say where it meets the
        // others, and are not shown.
        finding.edges.clear();
        add(std::move(finding));
      }
    }
    std::map<std::pair<int, int>, CheckFinding> pairs;
    for (std::size_t i = 0; i < disagreements.size(); ++i) {
      if (covered[i]) {
        continue;
      }
      CheckFinding& finding = pairs[{disagreements[i].a, disagreements[i].b}];
      finding.kind = CheckKind::Orientation;
      finding.severity = CheckSeverity::Invalid;
      finding.faces = {disagreements[i].a, disagreements[i].b};
    }
    for (auto& entry : pairs) {
      add(std::move(entry.second));
    }
  }

  // Closed solids whose faces all agree with each other but point into
  // them: their volume is negative.
  void inside_out() {
    if (found_any(CheckKind::Orientation)) {
      return; // the orientation findings say what is turned
    }
    for (TopExp_Explorer solid(m_body.occt(), TopAbs_SOLID); solid.More(); solid.Next()) {
      throw_if_cancelled();
      std::vector<int> faces;
      bool open = false;
      for (TopExp_Explorer face(solid.Current(), TopAbs_FACE); face.More(); face.Next()) {
        faces.push_back(m_body.face_index(face.Current()));
      }
      for (TopExp_Explorer edge(solid.Current(), TopAbs_EDGE); edge.More() && !open; edge.Next()) {
        const TopoDS_Edge& e = TopoDS::Edge(edge.Current());
        open = !BRep_Tool::Degenerated(e) && faces_at_edge(e).size() == 1 &&
               !BRep_Tool::IsClosed(e, m_body.face(faces_at_edge(e).front()));
      }
      if (open || faces.empty()) {
        continue;
      }
      // (On all cores, mitcad#7461; a mesh's faces have no surface to
      // integrate, and OCCT's own call leaves them out.)
      double volume = 0.0;
      try {
        if (detail::has_mesh_faces(solid.Current())) {
          GProp_GProps props;
          BRepGProp::VolumeProperties(solid.Current(), props);
          volume = props.Mass();
        } else {
          volume = analysis::volume_properties(solid.Current()).Mass();
        }
      } catch (const Standard_Failure&) {
        continue;
      } catch (const analysis::Stopped&) {
        throw Cancelled(); // the faces' integrals asked this thread's break
      } catch (const analysis::Error&) {
        continue;
      }
      if (volume < 0.0) {
        CheckFinding finding;
        finding.kind = CheckKind::InsideOut;
        finding.severity = CheckSeverity::Invalid;
        finding.faces = std::move(faces);
        add(std::move(finding));
      }
    }
  }

  // The faces of a wire, a shell or a solid.
  std::vector<int> faces_of(const TopoDS_Shape& shape) const {
    std::vector<int> faces;
    for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
      faces.push_back(m_body.face_index(face.Current()));
    }
    return faces;
  }

  // Whether another finding already says what a status of OCCT's checker
  // says.
  bool said_otherwise(BRepCheck_Status status) const {
    switch (status) {
    case BRepCheck_NotClosed:
    case BRepCheck_FreeEdge:
      return !m_loops.empty();
    case BRepCheck_BadOrientation:
    case BRepCheck_BadOrientationOfSubshape:
      return found_any(CheckKind::Orientation) || found_any(CheckKind::InsideOut);
    case BRepCheck_InvalidMultiConnexity:
      return found_any(CheckKind::NonManifoldEdge);
    default:
      return false;
    }
  }

  // The statuses OCCT's checker gives a sub-shape, in the context of
  // another (a face, an edge, a solid) or on its own (null context).
  void statuses(const TopoDS_Shape& shape, const TopoDS_Shape& context,
                const NCollection_List<BRepCheck_Status>& found) {
    std::vector<std::string> crossing;
    std::vector<std::string> other;
    for (const BRepCheck_Status status : found) {
      if (status == BRepCheck_NoError || said_otherwise(status)) {
        continue;
      }
      std::vector<std::string>& into =
          status == BRepCheck_SelfIntersectingWire || status == BRepCheck_IntersectingWires ? crossing : other;
      const std::string name = status_name(status);
      if (std::find(into.begin(), into.end(), name) == into.end()) {
        into.push_back(name);
      }
    }
    if (crossing.empty() && other.empty()) {
      return;
    }
    const bool in_face = !context.IsNull() && context.ShapeType() == TopAbs_FACE;
    CheckFinding finding;
    finding.severity = CheckSeverity::Invalid;
    switch (shape.ShapeType()) {
    case TopAbs_VERTEX:
      finding.part = CheckPart::Vertex;
      finding.vertices = {m_body.vertex_index(shape)};
      break;
    case TopAbs_EDGE:
      finding.part = CheckPart::Edge;
      finding.edges = {m_body.edge_index(shape)};
      break;
    case TopAbs_WIRE:
      finding.part = CheckPart::Face;
      finding.faces = in_face ? std::vector<int>{m_body.face_index(context)} : wire_faces(shape);
      break;
    case TopAbs_FACE:
      finding.part = CheckPart::Face;
      finding.faces = {m_body.face_index(shape)};
      break;
    default:
      finding.part = CheckPart::Shell;
      finding.faces = faces_of(shape);
      break;
    }
    const auto keep = [this](CheckFinding item, const std::vector<std::string>& names) {
      std::string detail;
      for (const std::string& name : names) {
        detail += (detail.empty() ? "" : ", ") + name;
      }
      item.detail = detail;
      merge(std::move(item));
    };
    if (!crossing.empty()) {
      CheckFinding self = finding;
      self.kind = CheckKind::SelfIntersectingFace;
      self.part = CheckPart::None;
      keep(std::move(self), crossing);
    }
    if (!other.empty()) {
      finding.kind = CheckKind::InvalidGeometry;
      keep(std::move(finding), other);
    }
  }

  // The faces a wire bounds.
  std::vector<int> wire_faces(const TopoDS_Shape& wire) {
    if (m_wireFaces.IsEmpty()) {
      TopExp::MapShapesAndUniqueAncestors(m_body.occt(), TopAbs_WIRE, TopAbs_FACE, m_wireFaces);
    }
    std::vector<int> faces;
    if (m_wireFaces.Contains(wire)) {
      for (const TopoDS_Shape& face : m_wireFaces.FindFromKey(wire)) {
        faces.push_back(m_body.face_index(face));
      }
    }
    return faces;
  }

  // Keeps a finding of OCCT's checker, joined with one about the same
  // sub-shapes and of the same kind and part (their statuses together).
  void merge(CheckFinding finding) {
    finding.faces = sorted_indices(std::move(finding.faces));
    finding.edges = sorted_indices(std::move(finding.edges));
    finding.vertices = sorted_indices(std::move(finding.vertices));
    if (finding.faces.empty() && finding.edges.empty() && finding.vertices.empty()) {
      return;
    }
    for (CheckFinding& kept : m_found[static_cast<std::size_t>(finding.kind)]) {
      if (kept.part == finding.part && kept.faces == finding.faces && kept.edges == finding.edges &&
          kept.vertices == finding.vertices) {
        std::size_t start = 0;
        while (start < finding.detail.size()) {
          const std::size_t comma = finding.detail.find(", ", start);
          const std::string name =
              finding.detail.substr(start, comma == std::string::npos ? std::string::npos : comma - start);
          if (kept.detail.find(name) == std::string::npos) {
            kept.detail += (kept.detail.empty() ? "" : ", ") + name;
          }
          start = comma == std::string::npos ? finding.detail.size() : comma + 2;
        }
        return;
      }
    }
    add(std::move(finding));
  }

  // What OCCT's checker finds, each sub-shape's statuses on it and in the
  // context of the shapes it is in. A cancel stops the analyzer on all its
  // threads (its progress range is OCCT port patch 7907's, mitcad#7907).
  void checker() {
    const TopoDS_Shape& shape = m_body.occt();
    std::optional<BRepCheck_Analyzer> checked;
    detail::interruptible(
        [&](const Message_ProgressRange& range) { checked.emplace(shape, true, true, false, range); });
    const BRepCheck_Analyzer& analyzer = *checked;
    m_result.valid = analyzer.IsValid();
    if (m_result.valid) {
      return;
    }
    for (const TopAbs_ShapeEnum type :
         {TopAbs_VERTEX, TopAbs_EDGE, TopAbs_WIRE, TopAbs_FACE, TopAbs_SHELL, TopAbs_SOLID}) {
      ShapeMap map;
      TopExp::MapShapes(shape, type, map);
      for (int i = 1; i <= map.Extent(); ++i) {
        throw_if_cancelled();
        try {
          const occ::handle<BRepCheck_Result>& result = analyzer.Result(map(i));
          if (result.IsNull()) {
            continue;
          }
          statuses(map(i), TopoDS_Shape(), result->Status());
          for (result->InitContextIterator(); result->MoreShapeInContext(); result->NextShapeInContext()) {
            statuses(map(i), result->ContextualShape(), result->StatusOnShape());
          }
        } catch (const Standard_Failure&) {
          // A sub-shape the checker kept no result for.
        }
      }
    }
  }

  // Faces whose surface folds over itself inside their boundary (fold_of,
  // mitcad#3307), which OCCT's checker does not look for: a face crossing
  // itself, joined with a crossing of its boundary the checker found.
  void folds() {
    for (int f = 0; f < m_body.face_count(); ++f) {
      throw_if_cancelled();
      const std::optional<gp_Pnt> fold = fold_of(m_body.face(f));
      if (!fold) {
        continue;
      }
      // A face whose boundary crosses itself too: one finding, at the fold.
      std::vector<CheckFinding>& crossing = m_found[static_cast<std::size_t>(CheckKind::SelfIntersectingFace)];
      const auto kept = std::find_if(crossing.begin(), crossing.end(), [f](const CheckFinding& c) {
        return c.part == CheckPart::None && c.faces == std::vector<int>{f} && c.edges.empty() && c.vertices.empty();
      });
      if (kept != crossing.end()) {
        kept->detail += (kept->detail.empty() ? "" : ", ") + std::string(kFoldDetail);
        kept->at = *fold;
        continue;
      }
      CheckFinding finding;
      finding.kind = CheckKind::SelfIntersectingFace;
      finding.severity = CheckSeverity::Invalid;
      finding.faces = {f};
      finding.detail = kFoldDetail;
      finding.at = *fold;
      add(std::move(finding));
    }
  }

  // The faces a sub-shape of the body is on: a face itself, the faces at an
  // edge or at a vertex.
  std::vector<int> faces_on(const TopoDS_Shape& shape) const {
    std::vector<int> faces;
    if (shape.ShapeType() == TopAbs_FACE) {
      faces.push_back(m_body.face_index(shape));
    } else if (shape.ShapeType() == TopAbs_EDGE) {
      faces = faces_at_edge(shape);
    } else if (shape.ShapeType() == TopAbs_VERTEX && m_vertexFaces.Contains(shape)) {
      for (const TopoDS_Shape& face : m_vertexFaces.FindFromKey(shape)) {
        faces.push_back(m_body.face_index(face));
      }
    }
    return sorted_indices(std::move(faces));
  }

  // Whether an interference is only faces touching at free edges within
  // their tolerances (the faces of a body not stitched, which the gaps
  // report): its two sub-shapes lie on faces that touch so.
  bool only_touching(const NCollection_List<TopoDS_Shape>& faulty) const {
    if (faulty.Size() != 2) {
      return false;
    }
    for (const int a : faces_on(faulty.First())) {
      for (const int b : faces_on(faulty.Last())) {
        if (m_touching.count({std::min(a, b), std::max(a, b)}) > 0) {
          return true;
        }
      }
    }
    return false;
  }

  // Faces, edges and vertices of the body that cross each other where they
  // share nothing: OCCT's self-interference check, non-destructive (it
  // works on its own copies of what it would change). Pairs of edges and
  // vertices only touching, and faces touching at free edges, are the
  // gaps' and are left out here.
  void intersections() {
    BOPAlgo_ArgumentAnalyzer analyzer;
    analyzer.SetShape1(m_body.occt());
    analyzer.ArgumentTypeMode() = false;
    analyzer.SelfInterMode() = true;
    analyzer.SmallEdgeMode() = false;
    analyzer.SetRunParallel(true);
    detail::interruptible([&](const Message_ProgressRange& range) { analyzer.Perform(range); });
    if (analyzer.HasErrors()) {
      m_result.intersections_failed = true;
    }
    for (const BOPAlgo_CheckResult& result : analyzer.GetCheckResult()) {
      throw_if_cancelled();
      const BOPAlgo_CheckStatus status = result.GetCheckStatus();
      if (status != BOPAlgo_SelfIntersect) {
        m_result.intersections_failed = m_result.intersections_failed || status == BOPAlgo_OperationAborted ||
                                        status == BOPAlgo_CheckUnknown;
        continue;
      }
      CheckFinding finding;
      finding.kind = CheckKind::IntersectingFaces;
      finding.severity = CheckSeverity::Invalid;
      finding.detail = "BOPAlgo_SelfIntersect";
      for (const TopoDS_Shape& faulty : result.GetFaultyShapes1()) {
        switch (faulty.ShapeType()) {
        case TopAbs_FACE:
          finding.faces.push_back(m_body.face_index(faulty));
          break;
        case TopAbs_EDGE:
          finding.edges.push_back(m_body.edge_index(faulty));
          break;
        case TopAbs_VERTEX:
          finding.vertices.push_back(m_body.vertex_index(faulty));
          break;
        default:
          break;
        }
      }
      if (sorted_indices(finding.faces).empty() || only_touching(result.GetFaultyShapes1())) {
        continue;
      }
      // One face alone: said to cross itself.
      if (result.GetFaultyShapes1().Size() == 1 && result.GetFaultyShapes1().First().ShapeType() == TopAbs_FACE &&
          crosses_itself_nowhere(TopoDS::Face(result.GetFaultyShapes1().First()))) {
        continue;
      }
      merge(std::move(finding));
    }
  }

  const Shape& m_body;
  GeometryCheckLimits m_limits;
  Ancestors m_edgeFaces;
  Ancestors m_vertexFaces;
  Ancestors m_vertexEdges;
  Ancestors m_wireFaces;
  std::vector<bool> m_inSolid;
  std::vector<double> m_lengths; // -1 where an edge could not be measured
  std::vector<std::vector<int>> m_loops;
  std::map<int, int> m_loopOf; // a free edge's loop
  // Pairs of faces (the smaller index first) touching at free edges within
  // their tolerances.
  std::set<std::pair<int, int>> m_touching;
  int m_gapsFound = 0;
  std::vector<std::vector<CheckFinding>> m_found;
  GeometryCheck m_result;
};

} // namespace

const char* check_kind_word(CheckKind kind) {
  switch (kind) {
  case CheckKind::Opening:
    return "opening";
  case CheckKind::Gap:
    return "gap";
  case CheckKind::NonManifoldEdge:
    return "non_manifold_edge";
  case CheckKind::NonManifoldVertex:
    return "non_manifold_vertex";
  case CheckKind::CollapsedEdge:
    return "collapsed_edge";
  case CheckKind::SmallEdge:
    return "small_edge";
  case CheckKind::CollapsedFace:
    return "collapsed_face";
  case CheckKind::SmallFace:
    return "small_face";
  case CheckKind::SelfIntersectingFace:
    return "self_intersecting_face";
  case CheckKind::IntersectingFaces:
    return "intersecting_faces";
  case CheckKind::Orientation:
    return "orientation";
  case CheckKind::InsideOut:
    return "inside_out";
  case CheckKind::InvalidGeometry:
    break;
  }
  return "invalid";
}

const char* check_severity_word(CheckSeverity severity) {
  switch (severity) {
  case CheckSeverity::Opening:
    return "opening";
  case CheckSeverity::Warning:
    return "warning";
  case CheckSeverity::Invalid:
    break;
  }
  return "invalid";
}

const char* check_part_word(CheckPart part) {
  switch (part) {
  case CheckPart::Vertex:
    return "vertex";
  case CheckPart::Edge:
    return "edge";
  case CheckPart::Face:
    return "face";
  case CheckPart::Shell:
    return "shell";
  case CheckPart::None:
    break;
  }
  return "";
}

GeometryCheck check_geometry(const Shape& body, const GeometryCheckLimits& limits) {
  if (!(std::isfinite(limits.gap) && limits.gap >= 0.0)) {
    throw std::invalid_argument("check geometry: the gap limit must be 0 mm or more");
  }
  if (!(std::isfinite(limits.small) && limits.small >= 0.0)) {
    throw std::invalid_argument("check geometry: the small geometry limit must be 0 mm or more");
  }
  detail::require_surfaces(body.occt(), "check geometry");
  return detail::run("check geometry", [&] {
    const BreakOnThisThread stops;
    return Checker(body, limits).run();
  });
}

BodyGaps check_gaps_between(const std::vector<ShapePtr>& bodies, const std::vector<Affine>& places,
                            const GeometryCheckLimits& limits) {
  if (!(std::isfinite(limits.gap) && limits.gap >= 0.0)) {
    throw std::invalid_argument("check geometry: the gap limit must be 0 mm or more");
  }
  if (places.size() != bodies.size()) {
    throw std::invalid_argument("check geometry: each body needs its placement");
  }
  for (const ShapePtr& body : bodies) {
    if (!body) {
      throw std::invalid_argument("check geometry: a body is missing");
    }
    detail::require_surfaces(body->occt(), "check geometry");
  }
  return detail::run("check geometry", [&] {
    const BreakOnThisThread stops;
    BodyGaps result;
    const double limit = std::max(limits.gap, Precision::Confusion());
    std::vector<Placing> placings;
    std::vector<std::map<int, int>> loop_of(bodies.size());
    std::vector<GapEdge> free_edges;
    for (std::size_t b = 0; b < bodies.size(); ++b) {
      const Shape& body = *bodies[b];
      placings.push_back(placing_of(places[b]));
      const std::vector<std::vector<int>> loops = detail::free_edge_loops(body);
      result.openings.push_back(opening_names(body, loops));
      for (std::size_t l = 0; l < loops.size(); ++l) {
        for (const int e : loops[l]) {
          throw_if_cancelled();
          loop_of[b][e] = static_cast<int>(l);
          GapEdge item;
          item.body = static_cast<int>(b);
          item.edge = e;
          item.shape = placed_edge(body.edge(e), placings.back());
          item.length = length_of(item.shape).value_or(-1.0);
          free_edges.push_back(std::move(item));
        }
      }
      throw_if_cancelled();
    }
    std::vector<GapPair> pairs;
    for (const GapPair& pair : gap_pairs(free_edges, limit, true)) {
      if (pair.gap) {
        pairs.push_back(pair);
      }
    }
    const auto key = [&free_edges](const GapPair& pair) {
      const GapEdge& a = free_edges[pair.a];
      const GapEdge& b = free_edges[pair.b];
      return std::make_tuple(a.body, b.body, a.edge, b.edge);
    };
    std::stable_sort(pairs.begin(), pairs.end(), [&key](const GapPair& x, const GapPair& y) { return key(x) < key(y); });
    result.found = static_cast<int>(pairs.size());
    for (std::size_t i = 0; i < pairs.size() && i < static_cast<std::size_t>(kMostFindingsPerKind); ++i) {
      throw_if_cancelled();
      const GapPair& pair = pairs[i];
      BodyGap gap;
      const std::array<const GapEdge*, 2> edges = {&free_edges[pair.a], &free_edges[pair.b]};
      Bnd_Box box;
      for (std::size_t s = 0; s < 2; ++s) {
        const GapEdge& edge = *edges[s];
        const Shape& body = *bodies[static_cast<std::size_t>(edge.body)];
        GapSide& side = gap.sides[s];
        side.body = edge.body;
        side.edge = edge.edge;
        side.free_edge.edge = edge.edge;
        // An edge without a name by the opening it lies on and its middle
        // in its body's coordinates, as the view names a free edge.
        const std::map<int, int>& loops = loop_of[static_cast<std::size_t>(edge.body)];
        const auto loop = loops.find(edge.edge);
        const std::optional<gp_Pnt> middle = middle_of(body.edge(edge.edge));
        if (body.edge_name(edge.edge).empty() && loop != loops.end() && middle) {
          side.free_edge.opening = loop->second;
          side.free_edge.middle = *middle;
        }
        try {
          BRepBndLib::Add(edge.shape, box, false);
        } catch (const Standard_Failure&) {
          // The box of what could be measured.
        }
      }
      gap.value = pair.closest;
      gap.largest = largest_gap(free_edges[pair.shorter].shape, free_edges[pair.other].shape, pair.closest);
      gap.from = pair.from;
      gap.to = pair.to;
      const Placing& first = placings[static_cast<std::size_t>(edges[0]->body)];
      gap.from_in_first = first.identity ? pair.from : mapped(first.back, pair.from);
      gap.to_in_first = first.identity ? pair.to : mapped(first.back, pair.to);
      if (!box.IsVoid()) {
        box.Get(gap.box[0], gap.box[1], gap.box[2], gap.box[3], gap.box[4], gap.box[5]);
      }
      result.gaps.push_back(gap);
    }
    throw_if_cancelled();
    return result;
  });
}

} // namespace mitcad::geometry
