// SPDX-License-Identifier: MIT
// Flatten (mitcad#6260; flatten.hpp): faces laid flat one by one
// (face_flat.hpp for the curved ones), placed beside each other from the
// first across the edges they share, and built as one surface body whose
// faces share the edges they fold at.
#include "mitcad/geometry/flatten.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <deque>
#include <limits>
#include <map>
#include <numeric>
#include <set>
#include <stdexcept>
#include <utility>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BndLib_Add2dCurve.hxx>
#include <Bnd_Box.hxx>
#include <Bnd_Box2d.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_BezierCurve.hxx>
#include <Geom2d_Circle.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Ellipse.hxx>
#include <Geom2d_Line.hxx>
#include <GeomAPI.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Ellipse.hxx>
#include <Geom_Line.hxx>
#include <Geom_Plane.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax2d.hxx>
#include <gp_Ax22d.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf2d.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>
#include <gp_XY.hxx>
#include <gp_XYZ.hxx>

#include "face_flat.hpp"
#include "face_select.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/sheet_develop.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

using detail::EdgeCuts;
using detail::FlatEdge;
using detail::FlatFace;
using detail::kFlatSamples;

// Outlines meet within this (mm) where the source's edges are exact; else
// within twice the edge's tolerance.
constexpr double kMeet = 1.0e-5;
constexpr double kFlatTurn = 2 * 3.14159265358979323846;
// Two faces go on smoothly into each other below this angle (radians): no
// fold.
constexpr double kNoFold = 1.0e-3;
// A seam's point lies on its face within this (mm), the import's geometric
// tolerance (mitcad#224).
constexpr double kOnFace = 1.0e-2;
// How far a face may bend two ways and still be a cylinder or a cone: its
// Gaussian curvature times the square of its size (BENDS_TWO_WAYS in
// core/model-api's cut_sheets.rs).
constexpr double kBendsTwoWays = 1.0e-6;

// The messages a person reads; core/model-base's KernelError lists them
// (FLATTEN_…) so that the application translates them: keep both alike.
const char* const kTwoWays = "this face is curved two ways and cannot be laid flat: pick a flat, cylindrical or "
                             "conical face of a body";
const char* const kNoCone = "this face is curved, but not as a cylinder or a cone is, so it cannot be laid flat: "
                            "pick a flat, cylindrical or conical face of a body";
const char* const kNotFollowed = "this face cannot be laid flat, because its edges cannot be laid flat with it: "
                                 "leave the face out";
const char* const kNotJoined = "the faces are not joined: pick faces that share edges, and leave each face joined "
                               "to the others by an edge that is no Cut Edge";
const char* const kDoesNotClose = "the faces cannot all stay joined when they are laid flat: add the edges shown to "
                                  "Cut Edges";
const char* const kOverlap = "two of the faces would lie over each other when they are laid flat: add an edge "
                             "between them to Cut Edges";
const char* const kSeamElsewhere = "the seam point is on none of the picked cylindrical and conical faces that "
                                   "close round their axis: pick a point on the edge of such a face";
const char* const kSeamAtApex = "the seam point is the tip of the cone, where every line of the face ends: pick a "
                                "point on the cone's base edge";
const char* const kFallsApart = "the cut through the seam point would take a piece off the face: pick another seam "
                                "point";

// A face of the net.
struct NetFace {
  int source = -1; // the body's face
  TopoDS_Face face;
  FlatFace flat; // seen from the net's side once `placed`
  bool placed = false;
  // The net shows the face from behind: its outward side is turned the
  // other way from the first face's across the edges between them.
  bool over = false;
  gp_Trsf2d move; // from the face's chart into the net
  int joined_at = -1; // the source edge it was placed by
  std::vector<std::vector<std::size_t>> loops;
};

// A piece of a net face's outline.
using PieceKey = std::pair<std::size_t, std::size_t>;

// Whether a point sequence runs straight.
bool runs_straight(const std::vector<gp_Pnt2d>& points) {
  const gp_Vec2d chord(points.front(), points.back());
  const double length = chord.Magnitude();
  if (length <= 1.0e-9) {
    return false;
  }
  return std::all_of(points.begin(), points.end(), [&](const gp_Pnt2d& p) {
    return std::abs(chord.Crossed(gp_Vec2d(points.front(), p))) <= 1.0e-6 * length;
  });
}

// A flat face in its own plane, seen from the side its outward normal points
// to; its edges split at `cuts`.
FlatFace plane_flat(const TopoDS_Face& face, const gp_Pln& outward, const EdgeCuts& cuts) {
  const gp_Dir normal = outward.Axis().Direction();
  gp_Vec x(1, 0, 0);
  if (std::abs(x.Dot(gp_Vec(normal))) > 0.9) {
    x = gp_Vec(0, 1, 0);
  }
  x -= x.Dot(gp_Vec(normal)) * gp_Vec(normal);
  FlatFace result;
  result.plane = gp_Pln(gp_Ax3(outward.Location(), normal, gp_Dir(x)));
  const gp_Pnt origin = result.plane.Location();
  const gp_Vec ex(result.plane.XAxis().Direction()), ey(result.plane.YAxis().Direction());
  const auto flat = [&](const gp_Pnt& p) {
    const gp_Vec d(origin, p);
    return gp_Pnt2d(d.Dot(ex), d.Dot(ey));
  };
  const auto flat_direction = [&](const gp_Dir& d) { return gp_Dir2d(gp_Vec(d).Dot(ex), gp_Vec(d).Dot(ey)); };
  const auto flat_poles = [&](const NCollection_Array1<gp_Pnt>& poles) {
    NCollection_Array1<gp_Pnt2d> out(1, poles.Length());
    for (int i = 0; i < poles.Length(); ++i) {
      out.SetValue(i + 1, flat(poles.Value(poles.Lower() + i)));
    }
    return out;
  };
  // Lines, circles, ellipses and splines as they are, their parameters kept;
  // other curves as splines through their points.
  const auto flat_curve = [&](const occ::handle<Geom_Curve>& stored, const BRepAdaptor_Curve& edge,
                              double first, double last) -> occ::handle<Geom2d_Curve> {
    occ::handle<Geom_Curve> curve = stored;
    while (!curve.IsNull()) {
      const auto trimmed = occ::down_cast<Geom_TrimmedCurve>(curve);
      if (trimmed.IsNull()) {
        break;
      }
      curve = trimmed->BasisCurve();
    }
    if (const auto line = occ::down_cast<Geom_Line>(curve); !line.IsNull()) {
      return new Geom2d_Line(flat(line->Position().Location()), flat_direction(line->Position().Direction()));
    }
    if (const auto circle = occ::down_cast<Geom_Circle>(curve); !circle.IsNull()) {
      const gp_Ax2 at = circle->Position();
      return new Geom2d_Circle(
          gp_Ax22d(flat(at.Location()), flat_direction(at.XDirection()), flat_direction(at.YDirection())),
          circle->Radius());
    }
    if (const auto ellipse = occ::down_cast<Geom_Ellipse>(curve); !ellipse.IsNull()) {
      const gp_Ax2 at = ellipse->Position();
      return new Geom2d_Ellipse(
          gp_Ax22d(flat(at.Location()), flat_direction(at.XDirection()), flat_direction(at.YDirection())),
          ellipse->MajorRadius(), ellipse->MinorRadius());
    }
    if (const auto spline = occ::down_cast<Geom_BSplineCurve>(curve); !spline.IsNull()) {
      const NCollection_Array1<gp_Pnt2d> poles = flat_poles(spline->Poles());
      if (const NCollection_Array1<double>* weights = spline->Weights()) {
        return new Geom2d_BSplineCurve(poles, *weights, spline->Knots(), spline->Multiplicities(), spline->Degree(),
                                       spline->IsPeriodic());
      }
      return new Geom2d_BSplineCurve(poles, spline->Knots(), spline->Multiplicities(), spline->Degree(),
                                     spline->IsPeriodic());
    }
    if (const auto bezier = occ::down_cast<Geom_BezierCurve>(curve); !bezier.IsNull()) {
      const NCollection_Array1<gp_Pnt2d> poles = flat_poles(bezier->Poles());
      if (const NCollection_Array1<double>* weights = bezier->Weights()) {
        return new Geom2d_BezierCurve(poles, *weights);
      }
      return new Geom2d_BezierCurve(poles);
    }
    return detail::fitted_flat_curve([&](double t) { return flat(edge.Value(t)); }, first, last);
  };
  // An edge the face lies on both sides of is in its wires twice.
  std::vector<TopoDS_Edge> edges;
  for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(e.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const auto twin = std::find_if(edges.begin(), edges.end(), [&](const TopoDS_Edge& g) { return g.IsSame(edge); });
    if (twin != edges.end()) {
      edges.erase(twin);
    } else {
      edges.push_back(edge);
    }
  }
  for (const TopoDS_Edge& edge : edges) {
    throw_if_cancelled();
    const BRepAdaptor_Curve adaptor(edge);
    const double first = adaptor.FirstParameter(), last = adaptor.LastParameter();
    double stored_first = 0, stored_last = 0;
    const occ::handle<Geom2d_Curve> curve =
        flat_curve(BRep_Tool::Curve(edge, stored_first, stored_last), adaptor, first, last);
    std::vector<double> at{first};
    std::vector<double> inside;
    for (const auto& [cut, t] : cuts) {
      if (cut.IsSame(edge)) {
        inside.push_back(t);
      }
    }
    std::sort(inside.begin(), inside.end());
    const double least = 1.0e-9 * (last - first);
    for (const double t : inside) {
      if (t > at.back() + least && t < last - least) {
        at.push_back(t);
      }
    }
    at.push_back(last);
    TopoDS_Vertex first_vertex, last_vertex;
    TopExp::Vertices(edge, first_vertex, last_vertex);
    for (std::size_t i = 0; i + 1 < at.size(); ++i) {
      FlatEdge piece;
      piece.edge = edge;
      piece.first = piece.from = at[i];
      piece.last = piece.to = at[i + 1];
      piece.reversed = edge.Orientation() == TopAbs_REVERSED;
      piece.curve = curve;
      for (int k = 0; k <= kFlatSamples; ++k) {
        piece.points.push_back(
            curve->Value(k == kFlatSamples ? piece.last : piece.first + (piece.last - piece.first) * k / kFlatSamples));
      }
      piece.start = i == 0 && !first_vertex.IsNull() ? flat(BRep_Tool::Pnt(first_vertex)) : piece.points.front();
      piece.end = i + 2 == at.size() && !last_vertex.IsNull() ? flat(BRep_Tool::Pnt(last_vertex)) : piece.points.back();
      piece.straight = runs_straight(piece.points);
      piece.round = !occ::down_cast<Geom2d_Circle>(curve).IsNull();
      result.edges.push_back(std::move(piece));
    }
  }
  return result;
}

// The face as the net shows it: from its outward side, or from behind
// (`over`), its chart turned over where it shows the other side.
FlatFace shown(FlatFace flat, bool over) {
  if (over) {
    for (FlatEdge& edge : flat.edges) {
      edge.reversed = !edge.reversed;
    }
  }
  if (flat.front_up != over) {
    return flat;
  }
  gp_Trsf2d mirror;
  mirror.SetMirror(gp_Ax2d(gp_Pnt2d(0, 0), gp_Dir2d(0, 1)));
  for (FlatEdge& edge : flat.edges) {
    edge.curve = occ::down_cast<Geom2d_Curve>(edge.curve->Transformed(mirror));
    edge.start.Transform(mirror);
    edge.end.Transform(mirror);
    for (gp_Pnt2d& p : edge.points) {
      p.Transform(mirror);
    }
  }
  const gp_Pln plane = flat.plane;
  flat.plane = gp_Pln(gp_Ax3(plane.Location(), plane.Axis().Direction().Reversed(), plane.XAxis().Direction().Reversed()));
  flat.front_up = !flat.front_up;
  return flat;
}

// The pieces of a face's outline on a source edge, in the edge's direction.
std::vector<std::size_t> pieces_on(const NetFace& face, const TopoDS_Edge& edge) {
  std::vector<std::size_t> found;
  for (std::size_t i = 0; i < face.flat.edges.size(); ++i) {
    if (!face.flat.edges[i].edge.IsNull() && face.flat.edges[i].edge.IsSame(edge)) {
      found.push_back(i);
    }
  }
  std::sort(found.begin(), found.end(),
            [&](std::size_t a, std::size_t b) { return face.flat.edges[a].first < face.flat.edges[b].first; });
  return found;
}

// How near two outlines must be along an edge to be joined there.
double meeting_tolerance(const TopoDS_Edge& edge) { return std::max(kMeet, 2 * BRep_Tool::Tolerance(edge)); }

// The angle the faces are turned by at the edge (FlattenFold::angle) at the
// share `t` of it, seen from the net's side of `a`.
double fold_angle(const TopoDS_Edge& edge, const NetFace& a, bool a_reversed, const NetFace& b, bool b_over, double t) {
  gp_Vec na(detail::normal_on_edge(a.face, edge, t)), nb(detail::normal_on_edge(b.face, edge, t));
  if (a.over) {
    na.Reverse();
  }
  if (b_over) {
    nb.Reverse();
  }
  const BRepAdaptor_Curve curve(edge);
  gp_Pnt p;
  gp_Vec along;
  curve.D1(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * t, p, along);
  if (!(along.Magnitude() > 0)) {
    throw std::runtime_error("flatten: an edge between two faces has no direction");
  }
  along.Normalize();
  if (a_reversed) {
    along.Reverse();
  }
  // Into each face from the edge: on the left of the way its outline runs.
  const gp_Vec into_a = na.Crossed(along);
  const gp_Vec into_b = nb.Crossed(along.Reversed());
  return std::atan2(into_b.Dot(na), -into_b.Dot(into_a));
}

// The rigid motion that lays the points `from` on `to` best.
gp_Trsf2d laid_on(const std::vector<gp_Pnt2d>& from, const std::vector<gp_Pnt2d>& to) {
  gp_XY centre_from(0, 0), centre_to(0, 0);
  const double count = static_cast<double>(from.size());
  for (std::size_t i = 0; i < from.size(); ++i) {
    centre_from += from[i].XY();
    centre_to += to[i].XY();
  }
  centre_from /= count;
  centre_to /= count;
  double dot = 0, cross = 0;
  for (std::size_t i = 0; i < from.size(); ++i) {
    const gp_XY a = from[i].XY() - centre_from, b = to[i].XY() - centre_to;
    dot += a.Dot(b);
    cross += a.Crossed(b);
  }
  gp_Trsf2d turn, shift;
  turn.SetRotation(gp_Pnt2d(centre_from), std::atan2(cross, dot));
  shift.SetTranslation(gp_Vec2d(centre_to - centre_from));
  return shift * turn;
}

// The points of the pieces of a face on an edge, moved into the net where
// `placed`.
std::vector<gp_Pnt2d> points_on(const NetFace& face, const std::vector<std::size_t>& pieces, bool placed) {
  std::vector<gp_Pnt2d> points;
  for (const std::size_t i : pieces) {
    for (const gp_Pnt2d& p : face.flat.edges[i].points) {
      points.push_back(placed ? p.Transformed(face.move) : p);
    }
  }
  return points;
}

// Whether the pieces of the two faces on an edge are the same parts of it.
bool same_parts(const NetFace& a, const std::vector<std::size_t>& on_a, const NetFace& b,
                const std::vector<std::size_t>& on_b) {
  if (on_a.empty() || on_a.size() != on_b.size()) {
    return false;
  }
  for (std::size_t i = 0; i < on_a.size(); ++i) {
    const FlatEdge &p = a.flat.edges[on_a[i]], &q = b.flat.edges[on_b[i]];
    const double least = 1.0e-7 * (p.last - p.first);
    if (std::abs(p.first - q.first) > least || std::abs(p.last - q.last) > least) {
      return false;
    }
  }
  return true;
}

double farthest_apart(const std::vector<gp_Pnt2d>& a, const std::vector<gp_Pnt2d>& b) {
  double worst = 0;
  for (std::size_t i = 0; i < a.size(); ++i) {
    worst = std::max(worst, a[i].Distance(b[i]));
  }
  return worst;
}

// Whether the faces can lie joined along the edge: a sheet folds only along a
// straight line; along a curve they must go on smoothly into each other.
bool folds_at(const TopoDS_Edge& edge, const NetFace& a, const std::vector<std::size_t>& on_a, const NetFace& b,
              bool b_over) {
  const bool straight =
      std::all_of(on_a.begin(), on_a.end(), [&](std::size_t i) { return a.flat.edges[i].straight; });
  if (straight) {
    return true;
  }
  const bool reversed = a.flat.edges[on_a.front()].reversed;
  for (const double t : {0.1, 0.5, 0.9}) {
    if (std::abs(fold_angle(edge, a, reversed, b, b_over, t)) > kNoFold) {
      return false;
    }
  }
  return true;
}

// Places `b` beside the placed `a` across the edge; false where they do not
// lie joined along it.
bool place_beside(const NetFace& a, NetFace& b, const TopoDS_Edge& edge) {
  const std::vector<std::size_t> on_a = pieces_on(a, edge), on_b = pieces_on(b, edge);
  if (!same_parts(a, on_a, b, on_b)) {
    return false;
  }
  // The outlines of two faces that meet run opposite ways along the edge;
  // where they run the same way, `b` is seen from behind.
  const bool over = a.flat.edges[on_a.front()].reversed == b.flat.edges[on_b.front()].reversed;
  if (!folds_at(edge, a, on_a, b, over)) {
    return false;
  }
  NetFace turned = b;
  turned.flat = shown(b.flat, over);
  turned.over = over;
  const std::vector<gp_Pnt2d> there = points_on(a, on_a, true);
  const std::vector<gp_Pnt2d> here = points_on(turned, on_b, false);
  turned.move = laid_on(here, there);
  if (farthest_apart(points_on(turned, on_b, true), there) > meeting_tolerance(edge)) {
    return false;
  }
  turned.placed = true;
  b = std::move(turned);
  return true;
}

// Whether two placed faces lie joined along the edge.
bool lie_joined(const NetFace& a, const NetFace& b, const TopoDS_Edge& edge) {
  const std::vector<std::size_t> on_a = pieces_on(a, edge), on_b = pieces_on(b, edge);
  return same_parts(a, on_a, b, on_b) &&
         a.flat.edges[on_a.front()].reversed != b.flat.edges[on_b.front()].reversed &&
         farthest_apart(points_on(a, on_a, true), points_on(b, on_b, true)) <= meeting_tolerance(edge) &&
         folds_at(edge, a, on_a, b, b.over);
}

// Where the outline comes from and goes to along a piece.
const gp_Pnt2d& tail(const FlatEdge& e) { return e.reversed ? e.end : e.start; }
const gp_Pnt2d& head(const FlatEdge& e) { return e.reversed ? e.start : e.end; }

// The direction the outline leaves a piece's tail in, and arrives at its
// head in.
gp_Vec2d leaving(const FlatEdge& e) {
  const std::size_t n = e.points.size();
  return e.reversed ? gp_Vec2d(e.points[n - 1], e.points[n - 2]) : gp_Vec2d(e.points[0], e.points[1]);
}
gp_Vec2d arriving(const FlatEdge& e) {
  const std::size_t n = e.points.size();
  return e.reversed ? gp_Vec2d(e.points[1], e.points[0]) : gp_Vec2d(e.points[n - 2], e.points[n - 1]);
}

// The pieces put end to end into closed loops, the material on the left.
// Where several leave one point, the one that bounds the same material: the
// first met turning clockwise from the way back.
std::vector<std::vector<std::size_t>> loops_of(const std::vector<FlatEdge>& edges, double tolerance) {
  std::vector<std::vector<std::size_t>> loops;
  std::vector<char> used(edges.size(), 0);
  for (std::size_t i = 0; i < edges.size(); ++i) {
    if (used[i]) {
      continue;
    }
    std::vector<std::size_t> loop{i};
    used[i] = 1;
    for (;;) {
      const FlatEdge& last = edges[loop.back()];
      const gp_Vec2d back = arriving(last).Reversed();
      std::optional<std::size_t> next;
      double best = std::numeric_limits<double>::infinity();
      for (std::size_t j = 0; j < edges.size(); ++j) {
        if ((used[j] && j != loop.front()) || head(last).Distance(tail(edges[j])) > tolerance) {
          continue;
        }
        const gp_Vec2d out = leaving(edges[j]);
        double turn = std::atan2(back.Crossed(out), back.Dot(out)); // counter-clockwise
        turn = turn >= -1.0e-9 ? kFlatTurn - turn : -turn;          // clockwise, 0 last
        if (turn < best) {
          best = turn;
          next = j;
        }
      }
      if (!next) {
        throw std::runtime_error("flatten: the outline of a face laid flat does not close");
      }
      if (*next == loop.front()) {
        break;
      }
      used[*next] = 1;
      loop.push_back(*next);
    }
    loops.push_back(std::move(loop));
  }
  return loops;
}

std::vector<gp_Pnt2d> polygon_of(const std::vector<FlatEdge>& edges, const std::vector<std::size_t>& loop) {
  std::vector<gp_Pnt2d> polygon;
  for (const std::size_t i : loop) {
    const FlatEdge& e = edges[i];
    const std::size_t n = e.points.size();
    for (std::size_t k = 0; k + 1 < n; ++k) {
      polygon.push_back(e.points[e.reversed ? n - 1 - k : k]);
    }
  }
  return polygon;
}

double signed_area(const std::vector<gp_Pnt2d>& polygon) {
  double twice = 0;
  for (std::size_t i = 0; i < polygon.size(); ++i) {
    const gp_Pnt2d &a = polygon[i], &b = polygon[(i + 1) % polygon.size()];
    twice += (a.X() - polygon[0].X()) * (b.Y() - polygon[0].Y()) - (b.X() - polygon[0].X()) * (a.Y() - polygon[0].Y());
  }
  return twice / 2;
}

// The two parts of one circle or of one straight edge beside each other at a
// place where only the source's edge starts and ends (a round edge's vertex
// at the face's own seam): one piece again.
std::optional<FlatEdge> made_one(const FlatEdge& a, const FlatEdge& b) {
  if (a.edge.IsNull() || b.edge.IsNull() || !a.edge.IsSame(b.edge)) {
    return std::nullopt;
  }
  const double a0 = a.reversed ? a.to : a.from, a1 = a.reversed ? a.from : a.to;
  const double b0 = b.reversed ? b.to : b.from, b1 = b.reversed ? b.from : b.to;
  FlatEdge one = a;
  one.reversed = false;
  one.start = tail(a);
  one.end = head(b);
  const auto circle_a = occ::down_cast<Geom2d_Circle>(a.curve), circle_b = occ::down_cast<Geom2d_Circle>(b.curve);
  if (!circle_a.IsNull() && !circle_b.IsNull()) {
    if (circle_a->Location().Distance(circle_b->Location()) > 1.0e-9 ||
        std::abs(circle_a->Radius() - circle_b->Radius()) > 1.0e-9 || std::abs(a1 - b0) > 1.0e-9 ||
        (a1 > a0) != (b1 > b0) || std::abs(b1 - a0) > kFlatTurn + 1.0e-9) {
      return std::nullopt;
    }
    one.from = a0;
    one.to = b1;
    return one;
  }
  const auto line_a = occ::down_cast<Geom2d_Line>(a.curve), line_b = occ::down_cast<Geom2d_Line>(b.curve);
  if (line_a.IsNull() || line_b.IsNull() || one.start.Distance(one.end) <= 1.0e-7) {
    return std::nullopt;
  }
  const gp_Vec2d chord(one.start, one.end);
  if (std::abs(chord.Crossed(gp_Vec2d(one.start, head(a)))) > 1.0e-9 * chord.Magnitude() ||
      chord.Dot(arriving(a)) <= 0 || chord.Dot(leaving(b)) <= 0) {
    return std::nullopt;
  }
  one.curve = new Geom2d_Line(one.start, gp_Dir2d(chord));
  one.from = 0;
  one.to = chord.Magnitude();
  one.points = {one.start, one.end};
  return one;
}

// The pieces of the net's outlines and their ends, those that meet made one
// vertex.
class Corners {
public:
  explicit Corners(const std::vector<NetFace>& net) {
    for (const NetFace& face : net) {
      m_first.push_back(m_parent.size());
      for (std::size_t i = 0; i < 2 * face.flat.edges.size(); ++i) {
        m_parent.push_back(m_parent.size());
      }
    }
  }
  // The piece's end at its `first` parameter, or at its `last`.
  std::size_t of(const PieceKey& piece, bool last) { return root(m_first[piece.first] + 2 * piece.second + (last ? 1 : 0)); }
  void join(std::size_t a, std::size_t b) { m_parent[root(a)] = root(b); }

private:
  std::size_t root(std::size_t i) {
    while (m_parent[i] != i) {
      m_parent[i] = m_parent[m_parent[i]];
      i = m_parent[i];
    }
    return i;
  }
  std::vector<std::size_t> m_parent;
  std::vector<std::size_t> m_first;
};

bool boxes_meet(const Bnd_Box& a, const Bnd_Box& b) { return !a.IsVoid() && !b.IsVoid() && !a.IsOut(b); }

} // namespace

Flattened flatten_faces(const std::string& feature, const Shape& body, const FlattenInput& input) {
  detail::require_surfaces(body.occt(), "flatten");
  return detail::run("flatten", [&] {
    std::vector<int> picked;
    if (input.faces.empty()) {
      picked.resize(static_cast<std::size_t>(body.face_count()));
      std::iota(picked.begin(), picked.end(), 0);
    } else {
      picked = detail::resolve_faces(body, input.faces);
    }
    if (picked.empty()) {
      throw std::invalid_argument("no faces selected");
    }
    std::set<int> cut;
    if (!input.cut_edges.empty()) {
      const std::vector<int> found = detail::resolve_edges(body, input.cut_edges);
      cut.insert(found.begin(), found.end());
    }

    // What each face is.
    std::vector<NetFace> net;
    std::vector<std::optional<gp_Pln>> planes;
    for (const int f : picked) {
      throw_if_cancelled();
      NetFace face;
      face.source = f;
      face.face = body.face(f);
      const std::string name = detail::primary_name(body, f);
      std::optional<gp_Pln> plane = detail::reference_plane(face.face);
      if (!plane && !develops_flat(face.face)) {
        FaceBending bending;
        if (!name.empty()) {
          bending = face_bending(body, name);
        }
        const bool two_ways = bending.gaussian * bending.size * bending.size > kBendsTwoWays;
        throw std::invalid_argument(face_error(name, two_ways ? kTwoWays : kNoCone,
                                               "face " + name + (two_ways ? " is curved two ways" : " is no cylinder or cone") +
                                                   " and cannot be laid flat"));
      }
      planes.push_back(plane);
      net.push_back(std::move(face));
    }

    // Each face laid flat by itself.
    const auto lay = [&](std::size_t i, const std::optional<gp_Pnt>& seam, const EdgeCuts& cuts) {
      if (planes[i]) {
        return plane_flat(net[i].face, *planes[i], cuts);
      }
      try {
        return detail::flat_face(net[i].face, seam, cuts);
      } catch (const Cancelled&) {
        throw;
      } catch (const std::invalid_argument& e) {
        const std::string name = detail::primary_name(body, net[i].source);
        throw std::invalid_argument(face_error(name, kNotFollowed, "face " + name + " cannot be laid flat: " + e.what()));
      } catch (const std::runtime_error& e) {
        const std::string name = detail::primary_name(body, net[i].source);
        throw std::runtime_error(face_error(name, kNotFollowed, "face " + name + " cannot be laid flat: " + e.what()));
      }
    };
    for (std::size_t i = 0; i < net.size(); ++i) {
      throw_if_cancelled();
      net[i].flat = lay(i, std::nullopt, {});
    }
    if (input.seam) {
      // The closed faces the point lies on, opened along their line through
      // it; the edges that line meets are split in every face that has them.
      std::vector<char> opened(net.size(), 0);
      EdgeCuts splits;
      const TopoDS_Vertex point = BRepBuilderAPI_MakeVertex(*input.seam);
      bool any = false, at_apex = false;
      for (std::size_t i = 0; i < net.size(); ++i) {
        if (planes[i] || !net[i].flat.closed) {
          continue;
        }
        const BRepExtrema_DistShapeShape distance(point, net[i].face);
        if (!distance.IsDone() || distance.Value() > kOnFace) {
          continue;
        }
        if (net[i].flat.about_apex && net[i].flat.plane.Location().Distance(*input.seam) <= kOnFace) {
          at_apex = true;
          continue;
        }
        opened[i] = 1;
        any = true;
        const FlatFace flat = lay(i, input.seam, {});
        splits.insert(splits.end(), flat.splits.begin(), flat.splits.end());
      }
      if (!any) {
        throw std::invalid_argument(placed_error(at_apex ? kSeamAtApex : kSeamElsewhere,
                                                 at_apex ? "the seam's point is the cone's apex"
                                                         : "no picked face that closes round its axis is within 0.01 mm of the seam's point",
                                                 {point_place(*input.seam)}));
      }
      for (std::size_t i = 0; i < net.size(); ++i) {
        const bool split = std::any_of(splits.begin(), splits.end(), [&](const auto& s) {
          return !pieces_on(net[i], s.first).empty();
        });
        if (opened[i] || split) {
          net[i].flat = lay(i, opened[i] ? input.seam : std::nullopt, splits);
        }
      }
    }

    // The picked faces at each edge that is not cut.
    std::map<int, std::vector<std::size_t>> at_edge;
    for (std::size_t i = 0; i < net.size(); ++i) {
      for (const FlatEdge& e : net[i].flat.edges) {
        const int edge = e.edge.IsNull() ? -1 : body.edge_index(e.edge);
        if (edge < 0 || cut.count(edge) > 0) {
          continue;
        }
        std::vector<std::size_t>& faces = at_edge[edge];
        if (std::find(faces.begin(), faces.end(), i) == faces.end()) {
          faces.push_back(i);
        }
      }
    }

    // From the first face outwards, each beside the one it was reached from.
    net.front().flat = shown(std::move(net.front().flat), false);
    net.front().placed = true;
    std::deque<std::size_t> reached{0};
    while (!reached.empty()) {
      throw_if_cancelled();
      const std::size_t i = reached.front();
      reached.pop_front();
      // (In the outline's order; the faces placed meanwhile do not change it.)
      std::vector<int> edges;
      for (const FlatEdge& e : net[i].flat.edges) {
        const int edge = e.edge.IsNull() ? -1 : body.edge_index(e.edge);
        if (edge >= 0 && std::find(edges.begin(), edges.end(), edge) == edges.end()) {
          edges.push_back(edge);
        }
      }
      for (const int edge : edges) {
        const auto found = at_edge.find(edge);
        if (found == at_edge.end() || found->second.size() != 2) {
          continue;
        }
        const std::size_t j = found->second[0] == i ? found->second[1] : found->second[0];
        if (!net[j].placed && place_beside(net[i], net[j], body.edge(edge))) {
          net[j].joined_at = edge;
          reached.push_back(j);
        }
      }
    }
    // The faces must lie joined along every edge they share that is not cut.
    std::vector<ErrorPlace> open;
    std::string open_names;
    struct Fold {
      int edge = -1;
      std::size_t a = 0, b = 0;
    };
    std::vector<Fold> joined;
    for (const auto& [edge, faces] : at_edge) {
      if (faces.size() < 2) {
        continue;
      }
      const NetFace &a = net[faces[0]], &b = net[faces[1]];
      if (!a.placed && !b.placed) {
        continue;
      }
      if (faces.size() == 2 && a.placed && b.placed && lie_joined(a, b, body.edge(edge))) {
        joined.push_back({edge, faces[0], faces[1]});
        continue;
      }
      open.push_back(edge_place(body.edge_name(edge)));
      open_names += (open_names.empty() ? "" : ", ") + body.edge_name(edge);
    }
    if (!open.empty()) {
      throw std::invalid_argument(
          placed_error(kDoesNotClose,
                       "the faces cannot all stay joined when they are laid flat: they do not meet along " +
                           open_names + "; add these edges to the cut edges",
                       open));
    }
    std::vector<ErrorPlace> apart;
    std::string apart_names;
    for (const NetFace& face : net) {
      if (!face.placed) {
        const std::string name = detail::primary_name(body, face.source);
        apart.push_back(face_place(name));
        apart_names += (apart_names.empty() ? "" : ", ") + name;
      }
    }
    if (!apart.empty()) {
      throw std::invalid_argument(
          placed_error(kNotJoined, "not joined to the first face: " + apart_names, apart));
    }

    // Which outline pieces are one edge of the flat body.
    std::map<PieceKey, PieceKey> shared; // the second face's piece to the first's
    std::set<PieceKey> folded;
    Corners corners(net);
    std::vector<std::pair<int, PieceKey>> fold_pieces;
    for (const Fold& fold : joined) {
      const std::vector<std::size_t> on_a = pieces_on(net[fold.a], body.edge(fold.edge));
      const std::vector<std::size_t> on_b = pieces_on(net[fold.b], body.edge(fold.edge));
      for (std::size_t k = 0; k < on_a.size(); ++k) {
        const PieceKey a{fold.a, on_a[k]}, b{fold.b, on_b[k]};
        shared[b] = a;
        folded.insert(a);
        folded.insert(b);
        corners.join(corners.of(a, false), corners.of(b, false));
        corners.join(corners.of(a, true), corners.of(b, true));
        fold_pieces.emplace_back(static_cast<int>(&fold - joined.data()), a);
      }
    }

    // Each face's outline: one closed loop round it and one round each hole.
    std::vector<std::size_t> outer(net.size(), 0);
    for (std::size_t i = 0; i < net.size(); ++i) {
      std::vector<FlatEdge>& edges = net[i].flat.edges;
      double tolerance = kMeet;
      for (TopExp_Explorer v(net[i].face, TopAbs_VERTEX); v.More(); v.Next()) {
        tolerance = std::max(tolerance, 2 * BRep_Tool::Tolerance(TopoDS::Vertex(v.Current())));
      }
      net[i].loops = loops_of(edges, tolerance);
      double largest = 0;
      std::vector<double> areas;
      for (std::size_t k = 0; k < net[i].loops.size(); ++k) {
        areas.push_back(signed_area(polygon_of(edges, net[i].loops[k])));
        if (std::abs(areas[k]) > std::abs(largest)) {
          largest = areas[k];
          outer[i] = k;
        }
      }
      if (!(largest > 0)) {
        throw std::runtime_error("flatten: the outline of a face laid flat runs the wrong way round");
      }
      for (std::size_t k = 0; k < areas.size(); ++k) {
        if (k != outer[i] && areas[k] > 0) {
          const std::string name = detail::primary_name(body, net[i].source);
          throw std::invalid_argument(face_error(name, kFallsApart, "face " + name + " laid flat is in several pieces"));
        }
      }
      // Parts of one round or straight edge that no fold needs apart.
      for (std::vector<std::size_t>& loop : net[i].loops) {
        for (std::size_t k = 0; loop.size() > 2 && k < loop.size();) {
          const std::size_t next = (k + 1) % loop.size();
          const std::size_t a = loop[k], b = loop[next];
          std::optional<FlatEdge> one;
          if (folded.count({i, a}) == 0 && folded.count({i, b}) == 0) {
            one = made_one(edges[a], edges[b]);
          }
          if (!one) {
            ++k;
            continue;
          }
          edges[a] = std::move(*one);
          loop.erase(loop.begin() + static_cast<std::ptrdiff_t>(next));
          if (next < k) {
            --k;
          }
        }
        for (std::size_t k = 0; k < loop.size(); ++k) {
          const std::size_t a = loop[k], b = loop[(k + 1) % loop.size()];
          corners.join(corners.of({i, a}, !edges[a].reversed), corners.of({i, b}, edges[b].reversed));
        }
      }
    }

    // Where the net lies.
    gp_Pln plane = net.front().flat.plane;
    if (input.on_xy) {
      Bnd_Box2d box;
      for (const NetFace& face : net) {
        for (const std::size_t e : face.loops[outer[static_cast<std::size_t>(&face - net.data())]]) {
          const FlatEdge& edge = face.flat.edges[e];
          const auto curve = occ::down_cast<Geom2d_Curve>(edge.curve->Transformed(face.move));
          BndLib_Add2dCurve::AddOptimal(curve, std::min(edge.from, edge.to), std::max(edge.from, edge.to), 0.0, box);
        }
      }
      double x0 = 0, y0 = 0, x1 = 0, y1 = 0;
      box.Get(x0, y0, x1, y1);
      gp_Trsf2d to_corner;
      to_corner.SetTranslation(gp_Vec2d(-(x0 + box.GetGap()), -(y0 + box.GetGap())));
      for (NetFace& face : net) {
        face.move = to_corner * face.move;
      }
      plane = gp_Pln(gp_Ax3(gp::XOY()));
    }

    // The vertices, each at the middle of the ends that meet there.
    const auto in_space = [&](const gp_Pnt2d& p) {
      return plane.Location().Translated(gp_Vec(plane.XAxis().Direction()) * p.X() +
                                         gp_Vec(plane.YAxis().Direction()) * p.Y());
    };
    struct Corner {
      gp_XYZ sum;
      int count = 0;
      double tolerance = 1.0e-7;
      TopoDS_Vertex vertex;
    };
    std::map<std::size_t, Corner> met;
    for (std::size_t i = 0; i < net.size(); ++i) {
      for (const auto& loop : net[i].loops) {
        for (const std::size_t e : loop) {
          const FlatEdge& edge = net[i].flat.edges[e];
          for (const bool last : {false, true}) {
            Corner& corner = met[corners.of({i, e}, last)];
            corner.sum += in_space((last ? edge.end : edge.start).Transformed(net[i].move)).XYZ();
            ++corner.count;
          }
        }
      }
    }
    BRep_Builder builder;
    for (auto& [key, corner] : met) {
      builder.MakeVertex(corner.vertex, gp_Pnt(corner.sum / corner.count), corner.tolerance);
    }
    // The edges, along their curves' own direction; a fold's once.
    std::map<PieceKey, TopoDS_Edge> made;
    for (std::size_t i = 0; i < net.size(); ++i) {
      for (const auto& loop : net[i].loops) {
        for (const std::size_t e : loop) {
          throw_if_cancelled();
          if (shared.count({i, e}) > 0) {
            continue;
          }
          const FlatEdge& edge = net[i].flat.edges[e];
          const auto flat = occ::down_cast<Geom2d_Curve>(edge.curve->Transformed(net[i].move));
          const occ::handle<Geom_Curve> curve = GeomAPI::To3d(flat, plane);
          const double low = std::min(edge.from, edge.to), high = std::max(edge.from, edge.to);
          TopoDS_Edge result;
          builder.MakeEdge(result, curve, 1.0e-7);
          for (const bool at_high : {false, true}) {
            Corner& corner = met[corners.of({i, e}, at_high == (edge.from < edge.to))];
            const double gap = curve->Value(at_high ? high : low).Distance(BRep_Tool::Pnt(corner.vertex));
            if (gap + 1.0e-7 > corner.tolerance) {
              corner.tolerance = gap + 1.0e-7;
              builder.UpdateVertex(corner.vertex, corner.tolerance);
            }
            builder.Add(result, corner.vertex.Oriented(at_high ? TopAbs_REVERSED : TopAbs_FORWARD));
          }
          builder.Range(result, low, high);
          made[{i, e}] = result;
        }
      }
    }
    // The faces.
    TopoDS_Shell shell;
    builder.MakeShell(shell);
    std::vector<TopoDS_Face> flats;
    std::vector<Shape::NamedFace> named;
    for (std::size_t i = 0; i < net.size(); ++i) {
      TopoDS_Face face;
      builder.MakeFace(face, new Geom_Plane(plane), 1.0e-7);
      std::vector<std::size_t> order{outer[i]};
      for (std::size_t k = 0; k < net[i].loops.size(); ++k) {
        if (k != outer[i]) {
          order.push_back(k);
        }
      }
      for (const std::size_t k : order) {
        TopoDS_Wire wire;
        builder.MakeWire(wire);
        for (const std::size_t e : net[i].loops[k]) {
          // Whether the outline runs the piece along its curve; a fold's
          // edge is the other face's, whose outline runs it the other way.
          const auto other = shared.find({i, e});
          const PieceKey own = other == shared.end() ? PieceKey{i, e} : other->second;
          const FlatEdge& edge = net[own.first].flat.edges[own.second];
          bool along = (edge.from < edge.to) != edge.reversed;
          if (other != shared.end()) {
            along = !along;
          }
          builder.Add(wire, made.at(own).Oriented(along ? TopAbs_FORWARD : TopAbs_REVERSED));
        }
        wire.Closed(true);
        builder.Add(face, wire);
      }
      builder.Add(shell, face);
      flats.push_back(face);
      named.push_back({face, {face_name(feature, "flat", detail::primary_name(body, net[i].source))}});
    }
    shell.Closed(false);
    detail::require_valid(shell, "flatten");

    // No two faces over each other.
    std::vector<Bnd_Box> boxes(flats.size());
    std::vector<double> outlines(flats.size(), 0);
    for (std::size_t i = 0; i < flats.size(); ++i) {
      BRepBndLib::Add(flats[i], boxes[i]);
      GProp_GProps length;
      BRepGProp::LinearProperties(flats[i], length);
      outlines[i] = length.Mass();
    }
    for (std::size_t i = 0; i < flats.size(); ++i) {
      for (std::size_t j = i + 1; j < flats.size(); ++j) {
        if (!boxes_meet(boxes[i], boxes[j])) {
          continue;
        }
        NCollection_List<TopoDS_Shape> first, second;
        first.Append(flats[i]);
        second.Append(flats[j]);
        BRepAlgoAPI_Common common;
        common.SetArguments(first);
        common.SetTools(second);
        common.SetNonDestructive(true);
        detail::build(common);
        if (!common.IsDone()) {
          throw std::runtime_error("flatten: whether two faces lie over each other could not be told");
        }
        GProp_GProps area;
        BRepGProp::SurfaceProperties(common.Shape(), area);
        // Wider than what the outlines meet within, all along them.
        if (std::abs(area.Mass()) <= 2 * kMeet * std::min(outlines[i], outlines[j])) {
          continue;
        }
        const std::string a = detail::primary_name(body, net[i].source);
        const std::string b = detail::primary_name(body, net[j].source);
        std::vector<ErrorPlace> places{face_place(a), face_place(b)};
        if (net[j].joined_at >= 0) {
          places.push_back(edge_place(body.edge_name(net[j].joined_at)));
        }
        throw std::invalid_argument(
            placed_error(kOverlap, "faces " + a + " and " + b + " lie over each other when laid flat", places));
      }
    }

    Flattened result;
    result.body = std::make_shared<Shape>(shell, named);
    for (const auto& [index, piece] : fold_pieces) {
      const Fold& fold = joined[static_cast<std::size_t>(index)];
      const bool reversed = net[piece.first].flat.edges[piece.second].reversed;
      const double angle = fold_angle(body.edge(fold.edge), net[fold.a], reversed, net[fold.b], net[fold.b].over, 0.5);
      const int edge = result.body->edge_index(made.at(piece));
      if (std::abs(angle) > kNoFold && edge >= 0) {
        result.folds.push_back({result.body->edge_name(edge), angle});
      }
    }
    return result;
  });
}

} // namespace mitcad::geometry
