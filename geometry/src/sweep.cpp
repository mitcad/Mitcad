// SPDX-License-Identifier: MIT
#include "sweep.hpp"

#include <algorithm>
#include <array>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <initializer_list>
#include <limits>
#include <map>
#include <memory>
#include <new>
#include <optional>
#include <set>
#include <string>
#include <stdexcept>
#include <thread>
#include <utility>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepOffsetAPI_MakeOffset.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <ElCLib.hxx>
#include <ElSLib.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_BezierCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_OffsetCurve.hxx>
#include <GeomAPI.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_ExtremaCurveCurve.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <GeomConvert.hxx>
#include <GeomConvert_ApproxCurve.hxx>
#include <GeomConvert_CompCurveToBSplineCurve.hxx>
#include <IntCurvesFace_ShapeIntersector.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_Conic.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Line.hxx>
#include <Geom_OffsetCurve.hxx>
#include <Geom_Plane.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_XY.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>
#include <gp_XYZ.hxx>

#include "face_select.hpp"
#include "history.hpp"
#include "spine.hpp"
#include "taper_events.hpp"
#include "taper_front.hpp"
#include "union_groups.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

constexpr double kTwoPi = 6.28318530717958647692;

gp_Pln plane_of(const Frame& frame) {
  return gp_Pln(gp_Ax3(frame.origin, frame.normal(), frame.x_axis));
}

// The face `base` without its wires, forward: a face on the very surface
// and location of `base`, on which the edges an offset of `base` makes
// carry their 2D curves (mitcad#2594). A band is made on it, and its offset
// edges' 2D curves then made exact (`exact_offset_pcurves`): on a new
// surface OCCT projected their 3D curves, an offset of a B-spline or an
// ellipse only approximately, and BRepCheck refused the band
// (InvalidCurveOnSurface): along a spline through points at any thickness,
// along an arch by its control points 1 mm thick centred.
TopoDS_Face bare(const TopoDS_Face& base) {
  return TopoDS::Face(base.EmptyCopied().Oriented(TopAbs_FORWARD));
}

// True when the wire runs clockwise about the normal of `base`'s surface.
// The wire is added as it is: a face made with Inside = true would be
// turned round to hold the wire's inside, and the test would always say
// counter-clockwise.
bool is_clockwise(const TopoDS_Face& base, const TopoDS_Wire& wire) {
  BRepBuilderAPI_MakeFace face(bare(base), wire);
  if (!face.IsDone()) {
    throw std::runtime_error("a thin wall outline does not bound a planar region");
  }
  return BRepTopAdaptor_FClass2d(face.Face(), Precision::Confusion()).PerformInfinitePoint() ==
         TopAbs_IN;
}

TopoDS_Wire oriented(const TopoDS_Face& base, const TopoDS_Wire& wire, bool counter_clockwise) {
  return is_clockwise(base, wire) == counter_clockwise ? TopoDS::Wire(wire.Reversed()) : wire;
}

// The face inside `outline` and outside `hole`, on the surface of `base`
// (the face their offsets were made on, `bare`), facing along the plane's
// normal.
TopoDS_Face band(const gp_Pln& plane, const TopoDS_Face& base, const TopoDS_Wire& outline,
                 const std::optional<TopoDS_Wire>& hole) {
  BRepBuilderAPI_MakeFace maker(bare(base), oriented(base, outline, true));
  if (hole) {
    maker.Add(oriented(base, *hole, false));
  }
  if (!maker.IsDone()) {
    throw std::runtime_error("the thin wall could not be built");
  }
  TopoDS_Face face = maker.Face();
  // The offset edges' 2D curves made exact (mitcad#2594).
  exact_offset_pcurves(face);
  // A plane's derivatives are the same everywhere.
  const BRepAdaptor_Surface surface(face, false);
  gp_Pnt at;
  gp_Vec du;
  gp_Vec dv;
  surface.D1(0.0, 0.0, at, du, dv);
  if (du.Crossed(dv).Dot(gp_Vec(plane.Axis().Direction())) < 0.0) {
    face.Reverse();
  }
  return face;
}

// Sharp corners next to splines (mitcad#2730). OCCT's wire offset with the
// intersection join (GeomAbs_Intersection) runs the offsets of lines and
// circles on until they meet their neighbours' (BRepFill_OffsetWire.cxx,
// MakeOffset: a line's offset made endless, a circle's a whole circle), but
// the offset of any other curve (a B-spline, an ellipse) ends where the
// curve ends, and with that join its bisecting locus has no element for a
// corner (MAT2d_Circuit::IsSharpCorner). Outside a corner where such a
// curve ends the two offsets therefore never meet, and the offset fell
// apart into several wires (an open chain) or failed (a loop). Such a chain
// is offset with round joins (GeomAbs_Arc), the exact offset, which joins
// the two offsets outside a corner with an arc about it, tangent to both;
// each of those arcs is then replaced by the sharp corner the intersection
// join makes: the two offsets run on to where they meet, a line's along
// itself, a circle's along its circle and any other curve's straight on
// along its end tangent.

// Corners where unit tangents differ by less than this are smooth joins
// (MAT2d_Circuit's angular tolerance).
constexpr double kCornerAngle = 1.0e-8;

std::vector<TopoDS_Edge> edges_of(const TopoDS_Wire& wire) {
  std::vector<TopoDS_Edge> edges;
  for (BRepTools_WireExplorer it(wire); it.More(); it.Next()) {
    edges.push_back(it.Current());
  }
  return edges;
}

// The edge's start (`at_end` false) or end as the wire runs it.
gp_Pnt run_point(const TopoDS_Edge& edge, bool at_end) {
  TopoDS_Vertex first;
  TopoDS_Vertex last;
  TopExp::Vertices(edge, first, last, true);
  return BRep_Tool::Pnt(at_end ? last : first);
}

// The edge's unit tangent at its start or end, the way the wire runs it;
// zero where it has none.
gp_Vec run_tangent(const TopoDS_Edge& edge, bool at_end) {
  const BRepAdaptor_Curve curve(edge);
  const bool reversed = edge.Orientation() == TopAbs_REVERSED;
  const double u = at_end != reversed ? curve.LastParameter() : curve.FirstParameter();
  gp_Pnt at;
  gp_Vec tangent;
  curve.D1(u, at, tangent);
  if (reversed) {
    tangent.Reverse();
  }
  const double length = tangent.Magnitude();
  return length > gp::Resolution() ? tangent / length : gp_Vec(0.0, 0.0, 0.0);
}

// Whether OCCT's intersection join runs the edge's offset on to its
// neighbours': lines and circles.
bool joins_by_intersection(const TopoDS_Edge& edge) {
  const GeomAbs_CurveType type = BRepAdaptor_Curve(edge).GetType();
  return type == GeomAbs_Line || type == GeomAbs_Circle;
}

// Whether the edges, in order (`closed`: the last joins the first), meet
// at a corner where at least one of the two is neither a line nor a circle.
bool free_curve_corner(const std::vector<TopoDS_Edge>& edges, bool closed) {
  if (edges.empty()) {
    return false;
  }
  const std::size_t joins = closed ? edges.size() : edges.size() - 1;
  for (std::size_t i = 0; i < joins; ++i) {
    const TopoDS_Edge& one = edges[i];
    const TopoDS_Edge& two = edges[(i + 1) % edges.size()];
    if (joins_by_intersection(one) && joins_by_intersection(two)) {
      continue;
    }
    const gp_Vec a = run_tangent(one, true);
    const gp_Vec b = run_tangent(two, false);
    if (a.Magnitude() < 0.5 || b.Magnitude() < 0.5) {
      continue;
    }
    if (a.Crossed(b).Magnitude() > kCornerAngle || a.Dot(b) < 0.0) {
      return true;
    }
  }
  return false;
}

gp_Pnt2d in_plane(const gp_Pln& plane, const gp_Pnt& point) {
  double u = 0.0;
  double v = 0.0;
  ElSLib::Parameters(plane, point, u, v);
  return gp_Pnt2d(u, v);
}

gp_Vec2d in_plane(const gp_Pln& plane, const gp_Vec& vector) {
  return gp_Vec2d(vector.Dot(gp_Vec(plane.XAxis().Direction())), vector.Dot(gp_Vec(plane.YAxis().Direction())));
}

// How an offset edge runs on past one of its ends towards a sharp corner,
// in the plane's coordinates: from `from` in the direction `along` (unit),
// round its circle when `circle`, else straight on.
struct Reach {
  gp_Pnt2d from;
  gp_Vec2d along;
  bool circle = false;
  gp_Pnt2d centre;
  double radius = 0.0;
};

// How the edge runs on past its end (`at_end`) or back past its start.
Reach reach_of(const gp_Pln& plane, const TopoDS_Edge& edge, bool at_end) {
  Reach reach;
  reach.from = in_plane(plane, run_point(edge, at_end));
  gp_Vec tangent = run_tangent(edge, at_end);
  if (!at_end) {
    tangent.Reverse();
  }
  reach.along = in_plane(plane, tangent);
  if (reach.along.Magnitude() > gp::Resolution()) {
    reach.along.Normalize();
  }
  const BRepAdaptor_Curve curve(edge);
  if (curve.GetType() == GeomAbs_Circle) {
    const gp_Circ circle = curve.Circle();
    reach.circle = true;
    reach.centre = in_plane(plane, circle.Location());
    reach.radius = circle.Radius();
  }
  return reach;
}

// How far the reach runs from its end to `point`, which lies on its line
// or circle; below zero when the point lies behind it on its line.
double travel(const Reach& reach, const gp_Pnt2d& point) {
  if (!reach.circle) {
    return gp_Vec2d(reach.from, point).Dot(reach.along);
  }
  const gp_Vec2d a(reach.centre, reach.from);
  const gp_Vec2d b(reach.centre, point);
  const double sense = a.Crossed(reach.along) >= 0.0 ? 1.0 : -1.0;
  double angle = sense * std::atan2(a.Crossed(b), a.Dot(b));
  if (angle < -1.0e-9) {
    angle += kTwoPi;
  }
  return angle * reach.radius;
}

// The points where a line through `from` along `along` (unit) crosses the
// circle.
std::vector<gp_Pnt2d> line_circle(const gp_Pnt2d& from, const gp_Vec2d& along, const gp_Pnt2d& centre,
                                  double radius) {
  const gp_Vec2d f(centre, from);
  const double b = f.Dot(along);
  double square = b * b - (f.SquareMagnitude() - radius * radius);
  if (square < 0.0 && square > -1.0e-12 * radius * radius) {
    square = 0.0;
  }
  if (square < 0.0) {
    return {};
  }
  const double root = std::sqrt(square);
  return {from.Translated(along * (-b - root)), from.Translated(along * (-b + root))};
}

// Where the two reaches meet: of the points their lines or circles share,
// the one both run to (neither behind its end) the shortest way together.
std::optional<gp_Pnt2d> meeting(const Reach& one, const Reach& two) {
  std::vector<gp_Pnt2d> shared;
  if (!one.circle && !two.circle) {
    const double cross = one.along.Crossed(two.along);
    if (std::abs(cross) > 1.0e-12) {
      const double s = gp_Vec2d(one.from, two.from).Crossed(two.along) / cross;
      shared.push_back(one.from.Translated(one.along * s));
    }
  } else if (!one.circle) {
    shared = line_circle(one.from, one.along, two.centre, two.radius);
  } else if (!two.circle) {
    shared = line_circle(two.from, two.along, one.centre, one.radius);
  } else {
    const gp_Vec2d between(one.centre, two.centre);
    const double d = between.Magnitude();
    if (d > gp::Resolution()) {
      const double a = (one.radius * one.radius - two.radius * two.radius + d * d) / (2.0 * d);
      double square = one.radius * one.radius - a * a;
      if (square < 0.0 && square > -1.0e-12 * one.radius * one.radius) {
        square = 0.0;
      }
      if (square >= 0.0) {
        const gp_Vec2d e = between / d;
        const gp_Vec2d across(-e.Y(), e.X());
        const gp_Pnt2d foot = one.centre.Translated(e * a);
        const double h = std::sqrt(square);
        shared.push_back(foot.Translated(across * h));
        shared.push_back(foot.Translated(across * -h));
      }
    }
  }
  std::optional<gp_Pnt2d> best;
  double shortest = std::numeric_limits<double>::infinity();
  for (const gp_Pnt2d& point : shared) {
    const double a = travel(one, point);
    const double b = travel(two, point);
    if (a < -Precision::Confusion() || b < -Precision::Confusion()) {
      continue;
    }
    if (a + b < shortest) {
      shortest = a + b;
      best = point;
    }
  }
  return best;
}

// The line or circle edge with its start and end moved to the points
// given, running the same way.
TopoDS_Edge moved_ends(const TopoDS_Edge& edge, const std::optional<gp_Pnt>& start,
                       const std::optional<gp_Pnt>& end) {
  const gp_Pnt from = start ? *start : run_point(edge, false);
  const gp_Pnt to = end ? *end : run_point(edge, true);
  const BRepAdaptor_Curve curve(edge);
  if (curve.GetType() == GeomAbs_Line) {
    return BRepBuilderAPI_MakeEdge(from, to).Edge();
  }
  // An arc of the circle, round it the way the edge runs.
  const gp_Circ circle = curve.Circle();
  const double u = ElCLib::Parameter(circle, run_point(edge, false));
  const bool counter_clockwise = ElCLib::DN(u, circle, 1).Dot(run_tangent(edge, false)) > 0.0;
  if (counter_clockwise) {
    return BRepBuilderAPI_MakeEdge(circle, from, to).Edge();
  }
  return TopoDS::Edge(BRepBuilderAPI_MakeEdge(circle, to, from).Edge().Reversed());
}

// The wire of an offset made with round joins on a face in `plane`, its
// corner arcs (its circular edges not in `generated`, the edges the offset
// made from the curves) replaced by sharp corners (see above). `pieces`
// gets each edge of the result and the offset edge it comes from or
// continues.
TopoDS_Wire sharp_corners(const gp_Pln& plane, const TopoDS_Wire& wire, const ShapeMap& generated, bool closed,
                          std::vector<std::pair<TopoDS_Edge, TopoDS_Edge>>& pieces) {
  const std::vector<TopoDS_Edge> edges = edges_of(wire);
  const std::size_t count = edges.size();
  std::vector<bool> corner(count, false);
  for (std::size_t i = 0; i < count; ++i) {
    if (generated.FindIndex(edges[i]) > 0) {
      continue;
    }
    const BRepAdaptor_Curve curve(edges[i]);
    // An arc too short to tell its tangents apart is left as it is.
    corner[i] = curve.GetType() == GeomAbs_Circle &&
                curve.Circle().Radius() * std::abs(curve.LastParameter() - curve.FirstParameter()) >
                    10.0 * Precision::Confusion();
  }
  std::vector<std::optional<gp_Pnt>> new_start(count);
  std::vector<std::optional<gp_Pnt>> new_end(count);
  std::vector<std::optional<gp_Pnt>> lead_in(count);
  std::vector<std::optional<gp_Pnt>> lead_out(count);
  for (std::size_t i = 0; i < count; ++i) {
    if (!corner[i]) {
      continue;
    }
    if (count < 3 || (!closed && (i == 0 || i + 1 == count))) {
      throw std::invalid_argument("the thin wall is too thick for the curves it follows");
    }
    const std::size_t before = (i + count - 1) % count;
    const std::size_t after = (i + 1) % count;
    if (corner[before] || corner[after]) {
      // A curve between two corners whose offset vanished.
      throw std::invalid_argument("the thin wall is too thick for the curves it follows");
    }
    const std::optional<gp_Pnt2d> meet =
        meeting(reach_of(plane, edges[before], true), reach_of(plane, edges[after], false));
    if (!meet) {
      throw std::invalid_argument("the thin wall's corner could not be closed; it may be too thick for its curves");
    }
    const gp_Pnt at = ElSLib::Value(meet->X(), meet->Y(), plane);
    if (joins_by_intersection(edges[before])) {
      new_end[before] = at;
    } else {
      lead_out[before] = at;
    }
    if (joins_by_intersection(edges[after])) {
      new_start[after] = at;
    } else {
      lead_in[after] = at;
    }
  }
  BRepBuilderAPI_MakeWire maker;
  const auto add = [&](const TopoDS_Edge& edge, const TopoDS_Edge& source) {
    maker.Add(edge);
    if (!maker.IsDone()) {
      throw std::runtime_error("the thin wall's outline does not close at a corner");
    }
    pieces.emplace_back(maker.Edge(), source);
  };
  // A straight edge between two points, none where they are one.
  const auto add_straight = [&](const gp_Pnt& from, const gp_Pnt& to, const TopoDS_Edge& source) {
    if (from.Distance(to) > Precision::Confusion()) {
      add(BRepBuilderAPI_MakeEdge(from, to).Edge(), source);
    }
  };
  for (std::size_t i = 0; i < count; ++i) {
    if (corner[i]) {
      continue;
    }
    const TopoDS_Edge& edge = edges[i];
    if (lead_in[i]) {
      add_straight(*lead_in[i], run_point(edge, false), edge);
    }
    if (new_start[i] || new_end[i]) {
      add(moved_ends(edge, new_start[i], new_end[i]), edge);
    } else {
      add(edge, edge);
    }
    if (lead_out[i]) {
      add_straight(run_point(edge, true), *lead_out[i], edge);
    }
  }
  return maker.Wire();
}

} // namespace

// Declared in sweep.hpp: every outline of the offset, with the loop of its
// first edge that comes from a loop edge (mitcad#3211's profile offsets
// tell a loop the offset splits from one it keeps whole).
std::vector<std::pair<int, TopoDS_Wire>> offset_outlines(const TopoDS_Face& face,
                                                         const std::vector<TopoDS_Wire>& loops, double distance,
                                                         ShapeMap& offset_edges, std::vector<TopoDS_Shape>& origin) {
  bool round = false;
  for (const TopoDS_Wire& loop : loops) {
    round = round || free_curve_corner(edges_of(loop), true);
  }
  BRepOffsetAPI_MakeOffset offset(face, round ? GeomAbs_Arc : GeomAbs_Intersection);
  offset.Perform(distance);
  if (!offset.IsDone()) {
    throw std::runtime_error("the thin wall could not be offset from the profile; it may be too thick");
  }
  std::vector<int> loop_of;
  for (std::size_t i = 0; i < loops.size(); ++i) {
    for (TopExp_Explorer e(loops[i], TopAbs_EDGE); e.More(); e.Next()) {
      for (const TopoDS_Shape& image : offset.Generated(e.Current())) {
        if (image.ShapeType() == TopAbs_EDGE && offset_edges.FindIndex(image) == 0) {
          offset_edges.Add(image);
          origin.push_back(e.Current());
          loop_of.push_back(static_cast<int>(i));
        }
      }
    }
  }
  const gp_Pln plane = BRepAdaptor_Surface(face, false).Plane();
  std::vector<std::pair<int, TopoDS_Wire>> result;
  for (TopExp_Explorer w(offset.Shape(), TopAbs_WIRE); w.More(); w.Next()) {
    TopoDS_Wire outline = TopoDS::Wire(w.Current());
    if (round) {
      std::vector<std::pair<TopoDS_Edge, TopoDS_Edge>> pieces;
      outline = sharp_corners(plane, outline, offset_edges, true, pieces);
      // The edges the corners changed or added come from the curve of the
      // offset edge they replace or continue.
      for (const auto& [piece, source] : pieces) {
        const int from = offset_edges.FindIndex(source);
        if (from > 0 && offset_edges.FindIndex(piece) == 0) {
          const TopoDS_Shape curve = origin[static_cast<std::size_t>(from - 1)];
          const int loop = loop_of[static_cast<std::size_t>(from - 1)];
          offset_edges.Add(piece);
          origin.push_back(curve);
          loop_of.push_back(loop);
        }
      }
    }
    for (TopExp_Explorer e(outline, TopAbs_EDGE); e.More(); e.Next()) {
      const int index = offset_edges.FindIndex(e.Current());
      if (index > 0) {
        result.emplace_back(loop_of[static_cast<std::size_t>(index - 1)], outline);
        break;
      }
    }
  }
  return result;
}

namespace {

// The planar face rebuilt from its edges' curves as they lie, with no
// location on it or on any of its edges, each new edge beside the edge of
// `face` it is made of (`made`). OCCT's offset of a face places the offset
// of a closed circle edge that carries a location of its own (a body's face
// does) by that location once more: a disc's top at z = 10 offset to a
// circle at z = 20, a plate's round hole closing in lifted 5 mm off its
// top at z = 5, and the prism of such a face is invalid (mitcad#3903).
// Throws `cannot` when the face cannot be rebuilt.
TopoDS_Face unlocated(const TopoDS_Face& face, std::vector<std::pair<TopoDS_Shape, TopoDS_Shape>>& made,
                      const char* cannot) {
  const TopoDS_Wire outer = BRepTools::OuterWire(face);
  std::vector<TopoDS_Wire> loops{outer};
  for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next()) {
    if (!w.Current().IsSame(outer)) {
      loops.push_back(TopoDS::Wire(w.Current()));
    }
  }
  BRep_Builder builder;
  TopoDS_Face result;
  builder.MakeFace(result, new Geom_Plane(BRepAdaptor_Surface(face, false).Plane()), Precision::Confusion());
  for (const TopoDS_Wire& loop : loops) {
    BRepBuilderAPI_MakeWire wire;
    for (BRepTools_WireExplorer e(loop, face); e.More(); e.Next()) {
      const TopoDS_Edge& edge = e.Current();
      double first = 0.0;
      double last = 0.0;
      // The curve with the edge's location applied.
      const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
      if (curve.IsNull()) {
        throw std::invalid_argument(cannot);
      }
      BRepBuilderAPI_MakeEdge maker(curve, first, last);
      if (!maker.IsDone()) {
        throw std::invalid_argument(cannot);
      }
      const TopoDS_Edge piece = maker.Edge();
      // The tolerances of the edge and its vertices, so the pieces join as
      // the edges did.
      builder.UpdateEdge(piece, BRep_Tool::Tolerance(edge));
      const TopoDS_Vertex start = TopExp::FirstVertex(edge);
      const TopoDS_Vertex end = TopExp::LastVertex(edge);
      if (!start.IsNull()) {
        builder.UpdateVertex(TopExp::FirstVertex(piece), BRep_Tool::Tolerance(start));
      }
      if (!end.IsNull()) {
        builder.UpdateVertex(TopExp::LastVertex(piece), BRep_Tool::Tolerance(end));
      }
      wire.Add(edge.Orientation() == TopAbs_REVERSED ? TopoDS::Edge(piece.Reversed()) : piece);
      if (!wire.IsDone()) {
        throw std::invalid_argument(cannot);
      }
      made.emplace_back(wire.Edge(), edge);
    }
    if (!wire.IsDone()) {
      throw std::invalid_argument(cannot);
    }
    // Forward: the explorer gave the edges as the face runs along them.
    builder.Add(result, wire.Wire());
  }
  return result;
}

} // namespace

SweepFace offset_sweep_face(const SweepFace& input, double distance) {
  const char* const split = "the inward profile offset splits the face into separate pieces: use a smaller offset";
  const char* const cannot = "the profile offset cannot be made at this distance: try a smaller one";
  // Forward: the same area, its loops as its surface sees them.
  const TopoDS_Face source = TopoDS::Face(input.face.Oriented(TopAbs_FORWARD));
  // The area is offset on a copy without locations (`unlocated`).
  std::vector<std::pair<TopoDS_Shape, TopoDS_Shape>> made;
  const OffsetArea area = offset_area(unlocated(source, made, cannot), distance, split, "face");
  const TopoDS_Wire& outer = area.outer;
  const std::vector<TopoDS_Wire>& holes = area.holes;
  // The outlines' offset edges, each with the edge of the source face it
  // comes from.
  ShapeMap offset_edges;
  std::vector<TopoDS_Shape> origin;
  for (int i = 1; i <= area.offset_edges.Extent(); ++i) {
    const TopoDS_Shape& from = area.origin[static_cast<std::size_t>(i - 1)];
    for (const auto& [copy, edge] : made) {
      if (copy.IsSame(from)) {
        offset_edges.Add(area.offset_edges(i));
        origin.push_back(edge);
        break;
      }
    }
  }
  // The face on the surface of the source (its offset edges carry their 2D
  // curves there, made exact as a thin wall's band's are), facing as the
  // source does.
  BRepBuilderAPI_MakeFace maker(bare(source), oriented(source, outer, true));
  for (const TopoDS_Wire& hole : holes) {
    maker.Add(oriented(source, hole, false));
  }
  if (!maker.IsDone()) {
    throw std::invalid_argument(cannot);
  }
  SweepFace result{maker.Face(), {}, input.regions};
  exact_offset_pcurves(result.face);
  // An offset OCCT made wrongly is refused in words, not swept into an
  // invalid solid. (An inward one whose holes break through the outline,
  // once left as one crossing outline, offset_area refuses as a hole
  // reaching the outline, mitcad#4079.)
  if (!BRepCheck_Analyzer(result.face).IsValid()) {
    throw std::invalid_argument(cannot);
  }
  const BRepAdaptor_Surface surface(input.face, false);
  const gp_Dir normal = planar_normal(input.face, surface.Plane());
  if (planar_normal(result.face, surface.Plane()).Dot(normal) < 0.0) {
    result.face.Reverse();
  }
  // The names each offset edge sweeps: those of the edge it comes from, or
  // of the edge before it along its outline.
  const auto names_of = [&](const TopoDS_Shape& edge) {
    std::vector<std::string> names;
    const int offset = offset_edges.FindIndex(edge);
    if (offset > 0) {
      const TopoDS_Shape& from = origin[static_cast<std::size_t>(offset - 1)];
      for (const auto& [named, name] : input.edges) {
        if (named.IsSame(from)) {
          names.push_back(name);
        }
      }
    }
    return names;
  };
  for (TopExp_Explorer w(result.face, TopAbs_WIRE); w.More(); w.Next()) {
    std::vector<TopoDS_Edge> edges;
    std::vector<std::vector<std::string>> names;
    for (BRepTools_WireExplorer e(TopoDS::Wire(w.Current())); e.More(); e.Next()) {
      edges.push_back(e.Current());
      names.push_back(names_of(e.Current()));
    }
    const std::size_t count = edges.size();
    for (std::size_t pass = 0; pass < 2; ++pass) {
      for (std::size_t i = 0; i < count; ++i) {
        const std::size_t before = (i + count - 1) % count;
        if (names[i].empty() && !names[before].empty()) {
          names[i] = names[before];
        }
      }
    }
    for (std::size_t i = 0; i < count; ++i) {
      if (names[i].empty() && !input.edges.empty()) {
        throw std::invalid_argument(cannot);
      }
      for (const std::string& name : names[i]) {
        result.edges.emplace_back(edges[i], name);
      }
    }
  }
  return result;
}

namespace {

// The outlines of the face's loops offset by `distance` (positive: away
// from the material), by the index of the loop's wire in `loops`. A loop
// that the offset closes up has none; of a loop the offset splits, the
// first outline. `origin` maps each offset edge to the loop edge it comes
// from. Loops with a corner next to a curve other than a line or a circle
// are offset with round joins and get their corners sharp again
// (`sharp_corners`, mitcad#2730).
std::map<int, TopoDS_Wire> offset_loops(const TopoDS_Face& face, const std::vector<TopoDS_Wire>& loops,
                                        double distance, ShapeMap& offset_edges,
                                        std::vector<TopoDS_Shape>& origin) {
  std::map<int, TopoDS_Wire> result;
  for (const auto& [loop, outline] : offset_outlines(face, loops, distance, offset_edges, origin)) {
    result.emplace(loop, outline);
  }
  return result;
}

std::array<gp_Pnt, 8> corners(const Bnd_Box& box) {
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  box.Get(x0, y0, z0, x1, y1, z1);
  std::array<gp_Pnt, 8> result;
  for (int i = 0; i < 8; ++i) {
    result[static_cast<std::size_t>(i)] =
        gp_Pnt(i & 1 ? x1 : x0, i & 2 ? y1 : y0, i & 4 ? z1 : z0);
  }
  return result;
}

double diagonal(const Bnd_Box& box) { return box.IsVoid() ? 0.0 : std::sqrt(box.SquareExtent()); }

gp_Pnt center_of(const Bnd_Box& box) {
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  box.Get(x0, y0, z0, x1, y1, z1);
  return gp_Pnt((x0 + x1) / 2.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0);
}

double along_of(const gp_Pnt& p, const gp_Dir& along) { return gp_Vec(p.XYZ()).Dot(gp_Vec(along)); }

// The face's surface continued past its edges, `size` far in every
// direction that has no natural end.
TopoDS_Face extended_face(const TopoDS_Face& face, double size) {
  const BRepAdaptor_Surface surface(face);
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const double vm = (v0 + v1) / 2.0;
  switch (surface.GetType()) {
  case GeomAbs_Cylinder:
    return BRepBuilderAPI_MakeFace(surface.Cylinder(), 0.0, kTwoPi, vm - size, vm + size).Face();
  case GeomAbs_Cone: {
    const gp_Cone cone = surface.Cone();
    // Up to the apex, on the side of it the face lies on.
    const double apex = -cone.RefRadius() / std::sin(cone.SemiAngle());
    const double gap = 1.0e-6 * std::max(1.0, size);
    const bool after = vm > apex;
    const double low = after ? std::max(apex + gap, vm - size) : vm - size;
    const double high = after ? vm + size : std::min(apex - gap, vm + size);
    return BRepBuilderAPI_MakeFace(cone, 0.0, kTwoPi, low, high).Face();
  }
  case GeomAbs_Sphere:
    return BRepBuilderAPI_MakeFace(surface.Sphere()).Face();
  case GeomAbs_Torus:
    return BRepBuilderAPI_MakeFace(surface.Torus()).Face();
  default: {
    TopLoc_Location location;
    const occ::handle<Geom_Surface> geometry = BRep_Tool::Surface(face, location);
    double a0 = 0, a1 = 0, b0 = 0, b1 = 0;
    geometry->Bounds(a0, a1, b0, b1);
    const auto clamp = [size](double value, double middle) {
      return std::isfinite(value) ? value : (value < 0 ? middle - size : middle + size);
    };
    const double um = (u0 + u1) / 2.0;
    BRepBuilderAPI_MakeFace maker(geometry, clamp(a0, um), clamp(a1, um), clamp(b0, vm), clamp(b1, vm),
                                  Precision::Confusion());
    if (!maker.IsDone()) {
      throw std::runtime_error("the target face cannot be extended");
    }
    return TopoDS::Face(maker.Face().Moved(location));
  }
  }
}

TopoDS_Shape translated(const TopoDS_Shape& shape, const gp_Vec& vector) {
  if (vector.Magnitude() <= Precision::Confusion()) {
    return shape;
  }
  gp_Trsf trsf;
  trsf.SetTranslation(vector);
  return BRepBuilderAPI_Transform(shape, trsf, true).Shape();
}

TopoDS_Face planar_face(const gp_Pln& plane, const gp_Pnt& center, double size) {
  const gp_Pnt middle = center.Translated(
      gp_Vec(plane.Axis().Direction()) *
      gp_Vec(plane.Location(), center).Dot(gp_Vec(plane.Axis().Direction())) * -1.0);
  return BRepBuilderAPI_MakeFace(gp_Pln(middle, plane.Axis().Direction()), -size, size, -size, size)
      .Face();
}

// Features of the shapes within a micron are one when a sweep is split by its
// target: the faces of a profile with a spline in place of a circle (a
// projected edge) deviate that much from the surface they stand for, and the
// splitting misses the target there.
constexpr double kSplitFuzzy = 1.0e-3;

std::vector<ShapePtr> split_pieces(const Shape& solid, const TopoDS_Shape& tool,
                                   const NameList& tool_names, const char* what) {
  BRepAlgoAPI_Splitter splitter;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(solid.occt());
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(tool);
  splitter.SetArguments(arguments);
  splitter.SetTools(tools);
  splitter.SetFuzzyValue(kSplitFuzzy);
  splitter.SetNonDestructive(true);
  detail::build(splitter);
  if (!splitter.IsDone() || splitter.HasErrors()) {
    throw std::runtime_error(std::string(what) + ": splitting with the target failed");
  }
  FaceNamer namer(splitter.Shape());
  namer.carry(splitter, solid);
  for (TopExp_Explorer f(tool, TopAbs_FACE); f.More(); f.Next()) {
    NCollection_List<TopoDS_Shape> images = splitter.Modified(f.Current());
    if (images.IsEmpty()) {
      images.Append(f.Current());
    }
    for (const TopoDS_Shape& image : images) {
      for (const std::string& name : tool_names) {
        namer.add(image, name);
      }
    }
  }
  std::vector<ShapePtr> pieces;
  for (const FaceNamer::Piece& piece : namer.pieces()) {
    pieces.push_back(piece.shape);
  }
  return pieces;
}

int count_named(const Shape& shape, const std::string& name) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    const NameList& names = shape.face_names(i);
    count += std::find(names.begin(), names.end(), name) != names.end() ? 1 : 0;
  }
  return count;
}

} // namespace

NameList cap_names(const std::string& feature, const std::string& role, const SweepFace& face) {
  NameList names;
  for (const std::string& region : face.regions) {
    names.push_back(face_name(feature, role, region));
  }
  return names;
}

std::vector<SweepFace> region_faces(const std::string& feature, const Frame& frame,
                                    const std::vector<Region>& regions) {
  // (Each region's face has its own topology, made from the region's curves
  // alone: several beside each other, mitcad#6127.)
  std::vector<ProfileFace> profiles(regions.size());
  if (regions.size() > 1) {
    parallel_jobs(regions.size(), [&](std::size_t k) { profiles[k] = make_profile(frame, regions[k]); });
  } else if (!regions.empty()) {
    profiles.front() = make_profile(frame, regions.front());
  }
  std::vector<SweepFace> faces;
  bool pinched = false;
  for (std::size_t k = 0; k < regions.size(); ++k) {
    const Region& region = regions[k];
    const ProfileFace& profile = profiles[k];
    pinched = pinched || profile.pinched;
    SweepFace face{profile.face, {}, {region.name}};
    for (const auto& [edge, segment] : profile.edges) {
      face.edges.emplace_back(edge, face_name(feature, "side", segment));
    }
    faces.push_back(std::move(face));
  }
  // The prism of a face whose hole touches its outer boundary is no
  // manifold solid and does not fuse with the prisms beside it: touching
  // faces are united as faces first.
  return pinched ? merged(faces) : faces;
}

std::vector<SweepFace> merged(const std::vector<SweepFace>& faces, bool join_edges) {
  if (faces.size() < 2) {
    return faces;
  }
  BRepAlgoAPI_Fuse fuse;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(faces.front().face);
  NCollection_List<TopoDS_Shape> tools;
  for (std::size_t i = 1; i < faces.size(); ++i) {
    tools.Append(faces[i].face);
  }
  fuse.SetArguments(arguments);
  fuse.SetTools(tools);
  fuse.SetNonDestructive(true);
  detail::build(fuse);
  if (!fuse.IsDone() || fuse.HasErrors()) {
    throw std::runtime_error("the profiles could not be merged");
  }
  fuse.SimplifyResult(join_edges, true);
  const auto images = [&fuse](const TopoDS_Shape& shape) {
    NCollection_List<TopoDS_Shape> result = fuse.Modified(shape);
    if (result.IsEmpty() && !fuse.IsDeleted(shape)) {
      result.Append(shape);
    }
    return result;
  };
  std::vector<SweepFace> result;
  for (TopExp_Explorer f(fuse.Shape(), TopAbs_FACE); f.More(); f.Next()) {
    SweepFace face{TopoDS::Face(f.Current()), {}, {}};
    ShapeMap edges;
    TopExp::MapShapes(face.face, TopAbs_EDGE, edges);
    for (const SweepFace& input : faces) {
      for (const TopoDS_Shape& image : images(input.face)) {
        if (image.IsSame(face.face)) {
          face.regions.insert(face.regions.end(), input.regions.begin(), input.regions.end());
        }
      }
      for (const auto& [edge, name] : input.edges) {
        for (const TopoDS_Shape& image : images(edge)) {
          const int index = edges.FindIndex(image);
          if (index > 0) {
            face.edges.emplace_back(TopoDS::Edge(edges(index)), name);
          }
        }
      }
    }
    result.push_back(std::move(face));
  }
  return result;
}

namespace {

using NamedEdges = std::vector<std::pair<TopoDS_Edge, std::string>>;

// How far the wall reaches to side 1 and to side 2 of its curves.
std::pair<double, double> wall_sides(const ThinWall& wall) {
  require_positive("thin wall thickness", wall.thickness);
  if (wall.location == WallLocation::Both) {
    require_positive("thin wall thickness on side 2", wall.thickness2);
    return {wall.thickness, wall.thickness2};
  }
  const double side1 = wall.location == WallLocation::Side1    ? wall.thickness
                       : wall.location == WallLocation::Center ? wall.thickness / 2.0
                                                               : 0.0;
  return {side1, wall.thickness - side1};
}

// The walls along the loops of a planar face whose edges follow the named
// segments: side 1 away from its material.
void loop_walls(const std::string& feature, const gp_Pln& plane, const TopoDS_Face& profile,
                const NamedEdges& named, const std::string& region, double side1, double side2,
                std::vector<SweepFace>& faces) {
  ShapeMap profile_edges;
  std::vector<std::string> segments;
  for (const auto& [edge, segment] : named) {
    profile_edges.Add(edge);
    segments.push_back(segment);
  }
  std::vector<TopoDS_Wire> loops{BRepTools::OuterWire(profile)};
  for (TopExp_Explorer w(profile, TopAbs_WIRE); w.More(); w.Next()) {
    if (!w.Current().IsSame(loops.front())) {
      loops.push_back(TopoDS::Wire(w.Current()));
    }
  }
  // The outlines on each side of the curves, and the curve each of their
  // edges follows.
  ShapeMap edges1;
  ShapeMap edges2;
  std::vector<TopoDS_Shape> origin1;
  std::vector<TopoDS_Shape> origin2;
  std::map<int, TopoDS_Wire> outline1;
  std::map<int, TopoDS_Wire> outline2;
  if (side1 > 0.0) {
    outline1 = offset_loops(profile, loops, side1, edges1, origin1);
  }
  if (side2 > 0.0) {
    outline2 = offset_loops(profile, loops, -side2, edges2, origin2);
  }
  for (std::size_t i = 0; i < loops.size(); ++i) {
    const int loop = static_cast<int>(i);
    if (side1 <= 0.0) {
      outline1[loop] = loops[i];
    }
    if (side2 <= 0.0) {
      outline2[loop] = loops[i];
    }
  }
  const auto segment_of = [&](const TopoDS_Shape& edge, const ShapeMap& offset_edges,
                              const std::vector<TopoDS_Shape>& origin) -> std::string {
    const int offset = offset_edges.FindIndex(edge);
    const TopoDS_Shape& source = offset > 0 ? origin[static_cast<std::size_t>(offset - 1)] : edge;
    const int index = profile_edges.FindIndex(source);
    return index > 0 ? segments[static_cast<std::size_t>(index - 1)] : std::string();
  };
  for (std::size_t i = 0; i < loops.size(); ++i) {
    const auto one = outline1.find(static_cast<int>(i));
    const auto two = outline2.find(static_cast<int>(i));
    const bool has1 = one != outline1.end();
    const bool has2 = two != outline2.end();
    // Side 1 lies away from the material: outside the outer loop, inside
    // a hole.
    const bool outer = i == 0;
    std::optional<TopoDS_Wire> outline;
    std::optional<TopoDS_Wire> hole;
    if (outer) {
      if (has1) outline = one->second;
      if (has2) hole = two->second;
    } else {
      if (has2) outline = two->second;
      if (has1) hole = one->second;
    }
    if (!outline) {
      continue;
    }
    SweepFace face{band(plane, profile, *outline, hole), {}, {region}};
    ShapeMap on1;
    if (has1) {
      TopExp::MapShapes(one->second, TopAbs_EDGE, on1);
    }
    for (TopExp_Explorer e(face.face, TopAbs_EDGE); e.More(); e.Next()) {
      const bool first = on1.FindIndex(e.Current()) > 0;
      const std::string segment = first ? segment_of(e.Current(), edges1, origin1)
                                        : segment_of(e.Current(), edges2, origin2);
      if (!segment.empty()) {
        face.edges.emplace_back(TopoDS::Edge(e.Current()),
                                face_name(feature, first ? "outer" : "inner", segment));
      }
    }
    faces.push_back(std::move(face));
  }
}

// The edges of a wire in order along it, and its first and last point.
struct WireRun {
  std::vector<TopoDS_Edge> edges;
  gp_Pnt first;
  gp_Pnt last;
};

WireRun run_of(const TopoDS_Wire& wire) {
  WireRun run;
  for (BRepTools_WireExplorer it(wire); it.More(); it.Next()) {
    run.edges.push_back(it.Current());
  }
  if (run.edges.empty()) {
    throw std::runtime_error("a thin wall outline has no edges");
  }
  TopoDS_Vertex a;
  TopoDS_Vertex b;
  TopExp::Vertices(run.edges.front(), a, b, true);
  run.first = BRep_Tool::Pnt(a);
  TopExp::Vertices(run.edges.back(), a, b, true);
  run.last = BRep_Tool::Pnt(b);
  return run;
}

// The open wire moved `distance` (> 0) to its left (`left`) or right in
// the plane of `base`, on whose surface its edges carry their exact 2D
// curves (`bare`), named by the curves they follow (`names` holds the
// wire's edges and their curves) with `role`.
std::pair<TopoDS_Wire, NamedEdges> offset_open(const gp_Pln& plane, const TopoDS_Face& base,
                                               const TopoDS_Wire& wire,
                                               const NamedEdges& names, double distance, bool left,
                                               const std::string& feature, const char* role) {
  // An open result lies to the left of the wire whatever the sign of the
  // distance, so the right side is the left of the wire reversed. Which
  // side it is, is checked by the point the wire's middle moves to.
  const TopoDS_Edge& probe = names.front().first;
  const BRepAdaptor_Curve curve(probe);
  const double middle = (curve.FirstParameter() + curve.LastParameter()) / 2.0;
  gp_Pnt at;
  gp_Vec tangent;
  curve.D1(middle, at, tangent);
  if (probe.Orientation() == TopAbs_REVERSED) {
    tangent.Reverse();
  }
  if (tangent.Magnitude() <= Precision::Confusion()) {
    throw std::invalid_argument("a thin wall curve has no direction");
  }
  const gp_Vec to_left = gp_Vec(plane.Axis().Direction()).Crossed(tangent).Normalized();
  // A corner next to a curve other than a line or a circle: round joins,
  // made sharp again (`sharp_corners`, mitcad#2730).
  const bool round = free_curve_corner(edges_of(wire), false);
  for (const bool reversed : {!left, left}) {
    BRepOffsetAPI_MakeOffset offset;
    offset.Init(base, round ? GeomAbs_Arc : GeomAbs_Intersection, true);
    offset.AddWire(reversed ? TopoDS::Wire(wire.Reversed()) : wire);
    offset.Perform(distance);
    if (!offset.IsDone()) {
      throw std::runtime_error("the thin wall could not be offset from its curves; it may be too thick");
    }
    std::vector<TopoDS_Wire> wires;
    for (TopExp_Explorer w(offset.Shape(), TopAbs_WIRE); w.More(); w.Next()) {
      wires.push_back(TopoDS::Wire(w.Current()));
    }
    if (wires.size() != 1) {
      throw std::invalid_argument("the thin wall is too thick for the curves it follows");
    }
    BRepExtrema_DistShapeShape nearest(BRepBuilderAPI_MakeVertex(at).Vertex(), wires.front());
    if (!nearest.IsDone() || nearest.NbSolution() == 0) {
      throw std::runtime_error("the thin wall could not be offset from its curves");
    }
    const double side = gp_Vec(at, nearest.PointOnShape2(1)).Dot(to_left);
    if ((side > 0.0) != left) {
      continue;
    }
    // Each edge of the outline and the offset edge it comes from.
    std::vector<std::pair<TopoDS_Edge, TopoDS_Edge>> pieces;
    TopoDS_Wire outline = wires.front();
    if (round) {
      ShapeMap generated;
      for (const auto& entry : names) {
        for (const TopoDS_Shape& image : offset.Generated(entry.first)) {
          if (image.ShapeType() == TopAbs_EDGE) {
            generated.Add(image);
          }
        }
      }
      outline = sharp_corners(plane, outline, generated, false, pieces);
    } else {
      for (TopExp_Explorer e(outline, TopAbs_EDGE); e.More(); e.Next()) {
        pieces.emplace_back(TopoDS::Edge(e.Current()), TopoDS::Edge(e.Current()));
      }
    }
    NamedEdges named;
    for (const auto& [edge, curve_name] : names) {
      for (const TopoDS_Shape& image : offset.Generated(edge)) {
        if (image.ShapeType() != TopAbs_EDGE) {
          continue;
        }
        for (const auto& [piece, source] : pieces) {
          if (source.IsSame(image)) {
            named.emplace_back(piece, face_name(feature, role, curve_name));
          }
        }
      }
    }
    return {outline, named};
  }
  throw std::runtime_error("the thin wall could not be offset to the side asked for");
}

// The wall along an open chain: the band between its two sides, square to
// it at its ends.
SweepFace open_wall(const std::string& feature, const gp_Pln& plane, const TopoDS_Wire& wire,
                    const NamedEdges& names, const Path& chain, const std::string& key, double side1,
                    double side2) {
  // Both sides offset on one face's surface, the band made on it too
  // (`bare`, mitcad#2594).
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(plane).Face();
  // Side 1 to the right, side 2 to the left.
  const auto outline = [&](double distance, bool left, const char* role) {
    if (distance > 0.0) {
      return offset_open(plane, base, wire, names, distance, left, feature, role);
    }
    NamedEdges named;
    for (const auto& [edge, curve_name] : names) {
      named.emplace_back(edge, face_name(feature, role, curve_name));
    }
    return std::make_pair(wire, named);
  };
  const auto [right, right_names] = outline(side1, false, "outer");
  const auto [left, left_names] = outline(side2, true, "inner");
  const WireRun chain_run = run_of(wire);
  WireRun one = run_of(right);
  WireRun two = run_of(left);
  // Both runs from the chain's start.
  const auto from_start = [&chain_run](WireRun& run) {
    if (run.last.Distance(chain_run.first) < run.first.Distance(chain_run.first)) {
      std::reverse(run.edges.begin(), run.edges.end());
      std::swap(run.first, run.last);
    }
  };
  from_start(one);
  from_start(two);
  std::map<int, std::string> roles;
  ShapeMap named_edges;
  for (const NamedEdges* list : {&right_names, &left_names}) {
    for (const auto& [edge, name] : *list) {
      const int index = named_edges.Add(edge);
      roles[index] = name;
    }
  }
  BRepBuilderAPI_MakeWire maker;
  SweepFace face{TopoDS_Face(), {}, {key}};
  std::vector<std::pair<TopoDS_Edge, std::string>> added;
  const auto add = [&](const TopoDS_Edge& edge, const std::string& name) {
    maker.Add(edge);
    if (!maker.IsDone()) {
      throw std::invalid_argument("the thin wall's outline does not close; it may be too thick");
    }
    if (!name.empty()) {
      added.emplace_back(maker.Edge(), name);
    }
  };
  const auto name_of = [&](const TopoDS_Edge& edge) {
    const int index = named_edges.FindIndex(edge);
    return index > 0 ? roles[index] : std::string();
  };
  // Side 1 from the start to the end, across the end, side 2 back, and
  // across the start.
  for (const TopoDS_Edge& edge : one.edges) {
    add(edge, name_of(edge));
  }
  add(BRepBuilderAPI_MakeEdge(one.last, two.last).Edge(), face_name(feature, "tip1", chain.back().name));
  for (auto it = two.edges.rbegin(); it != two.edges.rend(); ++it) {
    add(*it, name_of(*it));
  }
  add(BRepBuilderAPI_MakeEdge(two.first, one.first).Edge(), face_name(feature, "tip0", chain.front().name));
  face.face = band(plane, base, maker.Wire(), std::nullopt);
  if (!BRepCheck_Analyzer(face.face).IsValid()) {
    throw std::invalid_argument("the thin wall folds over itself; it may be too thick for its curves");
  }
  ShapeMap on_face;
  TopExp::MapShapes(face.face, TopAbs_EDGE, on_face);
  for (const auto& [edge, name] : added) {
    const int index = on_face.FindIndex(edge);
    if (index > 0) {
      face.edges.emplace_back(TopoDS::Edge(on_face(index)), name);
    }
  }
  return face;
}

} // namespace

std::vector<SweepFace> wall_faces(const std::string& feature, const Frame& frame,
                                  const std::vector<Region>& regions, const ThinWall& wall) {
  const auto [side1, side2] = wall_sides(wall);
  const gp_Pln plane = plane_of(frame);
  std::vector<SweepFace> faces;
  for (const Region& region : regions) {
    const ProfileFace profile = make_profile(frame, region);
    loop_walls(feature, plane, profile.face, profile.edges, region.name, side1, side2, faces);
  }
  return faces;
}

std::vector<SweepFace> chain_wall_faces(const std::string& feature, const Frame& frame,
                                        const std::vector<Path>& chains, const NameList& keys,
                                        const ThinWall& wall) {
  if (chains.empty()) {
    return {};
  }
  if (keys.size() != chains.size()) {
    throw std::invalid_argument("each chain of curves needs its key");
  }
  const auto [side1, side2] = wall_sides(wall);
  const gp_Pln plane = plane_of(frame);
  std::vector<SweepFace> faces;
  for (std::size_t i = 0; i < chains.size(); ++i) {
    const Path& chain = chains[i];
    if (chain.empty()) {
      throw std::invalid_argument("a chain of thin wall curves is empty");
    }
    BRepBuilderAPI_MakeWire maker;
    NamedEdges names;
    for (const PathCurve& piece : chain) {
      maker.Add(model_edge(piece.curve));
      if (!maker.IsDone()) {
        throw std::invalid_argument(placed_error("a thin wall curve does not join the curve before it",
                                                 "thin wall curve " + piece.name + " does not join the curve before it"));
      }
      names.emplace_back(maker.Edge(), piece.name);
    }
    const TopoDS_Wire wire = maker.Wire();
    const WireRun run = run_of(wire);
    const double length = std::max(1.0, diagonal(bounds_of(wire)));
    if (run.first.Distance(run.last) <= 1.0e-6 * length) {
      // A closed chain bounds an area: its walls as a region's.
      BRepBuilderAPI_MakeFace area(plane, wire, true);
      if (!area.IsDone() || !BRepCheck_Analyzer(area.Face()).IsValid()) {
        throw std::invalid_argument(placed_error("a closed chain of curves does not bound an area; it may cross "
                                                 "itself",
                                                 "the closed chain of " + chain.front().name +
                                                     " does not bound an area; it may cross itself"));
      }
      ShapeMap on_face;
      TopExp::MapShapes(area.Face(), TopAbs_EDGE, on_face);
      NamedEdges named;
      for (const auto& [edge, name] : names) {
        const int index = on_face.FindIndex(edge);
        if (index > 0) {
          named.emplace_back(TopoDS::Edge(on_face(index)), name);
        }
      }
      loop_walls(feature, plane, area.Face(), named, keys[i], side1, side2, faces);
    } else {
      faces.push_back(open_wall(feature, plane, wire, names, chain, keys[i], side1, side2));
    }
  }
  return faces;
}

SweptChain offset_chain(const gp_Pln& plane, const SweptChain& chain, double distance, bool left) {
  constexpr const char* folds = "the curves fold up where they are offset";
  // Named by the curves' places in the chain, as one name may be in it twice.
  NamedEdges numbered;
  std::vector<std::string> labels;
  for (std::size_t i = 0; i < chain.edges.size(); ++i) {
    numbered.emplace_back(chain.edges[i].first, std::to_string(i));
    labels.push_back(face_name("", "side", std::to_string(i)));
  }
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(plane).Face();
  const auto [outline, named] = offset_open(plane, base, chain.wire, numbered, distance, left, "", "side");
  // The offset's edges in order, each with its curve's place (a spline's
  // offset comes in pieces, cut where its curvature peaks or turns).
  std::vector<std::pair<TopoDS_Edge, std::size_t>> pieces;
  for (const TopoDS_Edge& edge : edges_of(outline)) {
    std::optional<std::size_t> place;
    for (const auto& [image, label] : named) {
      if (image.IsSame(edge)) {
        place = static_cast<std::size_t>(std::find(labels.begin(), labels.end(), label) - labels.begin());
        break;
      }
    }
    if (!place || *place >= labels.size()) {
      throw std::invalid_argument(folds);
    }
    pieces.emplace_back(edge, *place);
  }
  if (pieces.empty()) {
    throw std::invalid_argument(folds);
  }
  // Running as the chain does: as the curve of the first piece at its point
  // nearest to the piece's middle.
  {
    const TopoDS_Edge& piece = pieces.front().first;
    const TopoDS_Edge& own = chain.edges[pieces.front().second].first;
    const auto along = [](const TopoDS_Edge& edge, double fraction, gp_Pnt& at) {
      const BRepAdaptor_Curve curve(edge);
      gp_Vec tangent;
      curve.D1(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * fraction, at, tangent);
      return edge.Orientation() == TopAbs_REVERSED ? tangent.Reversed() : tangent;
    };
    gp_Pnt middle;
    const gp_Vec way = along(piece, 0.5, middle);
    constexpr int kSamples = 256;
    double nearest = std::numeric_limits<double>::infinity();
    gp_Vec own_way;
    for (int i = 0; i <= kSamples; ++i) {
      gp_Pnt at;
      const gp_Vec tangent = along(own, static_cast<double>(i) / kSamples, at);
      if (at.Distance(middle) < nearest) {
        nearest = at.Distance(middle);
        own_way = tangent;
      }
    }
    if (way.Dot(own_way) < 0.0) {
      std::reverse(pieces.begin(), pieces.end());
      for (auto& [edge, place] : pieces) {
        edge.Reverse();
      }
    }
  }
  // One edge per curve: the pieces of a spline's offset joined, so that every
  // copy of the chain has the chain's edges.
  const auto run_curve = [](const TopoDS_Edge& edge) {
    double first = 0.0;
    double last = 0.0;
    occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    if (curve.IsNull()) {
      BRepLib::BuildCurve3d(edge);
      curve = BRep_Tool::Curve(edge, first, last);
    }
    if (curve.IsNull()) {
      throw std::runtime_error("an offset curve has no geometry");
    }
    const occ::handle<Geom_TrimmedCurve> piece = new Geom_TrimmedCurve(curve, first, last);
    if (edge.Orientation() == TopAbs_REVERSED) {
      piece->Reverse();
    }
    return piece;
  };
  constexpr double kJoined = 1.0e-5; // how closely the offset's edges meet
  BRep_Builder builder;
  BRepBuilderAPI_MakeWire wire;
  SweptChain result;
  std::size_t next = 0;
  for (std::size_t i = 0; i < chain.edges.size(); ++i) {
    std::size_t end = next;
    while (end < pieces.size() && pieces[end].second == i) {
      ++end;
    }
    if (end == next) {
      throw std::invalid_argument(folds);
    }
    TopoDS_Edge edge;
    if (end == next + 1) {
      const occ::handle<Geom_Curve> curve = run_curve(pieces[next].first);
      edge = BRepBuilderAPI_MakeEdge(curve).Edge();
    } else {
      GeomConvert_CompCurveToBSplineCurve joined(run_curve(pieces[next].first));
      for (std::size_t k = next + 1; k < end; ++k) {
        if (!joined.Add(run_curve(pieces[k].first), kJoined, true, false)) {
          throw std::invalid_argument(folds);
        }
      }
      const occ::handle<Geom_Curve> curve = joined.BSplineCurve();
      edge = BRepBuilderAPI_MakeEdge(curve).Edge();
    }
    next = end;
    for (TopExp_Explorer v(edge, TopAbs_VERTEX); v.More(); v.Next()) {
      builder.UpdateVertex(TopoDS::Vertex(v.Current()), kJoined);
    }
    wire.Add(edge);
    if (!wire.IsDone()) {
      throw std::invalid_argument(folds);
    }
    result.edges.emplace_back(wire.Edge(), chain.edges[i].second);
  }
  if (next != pieces.size()) {
    throw std::invalid_argument(folds);
  }
  result.wire = wire.Wire();
  return result;
}

SweepFace transformed(const SweepFace& face, const gp_Trsf& trsf) {
  BRepBuilderAPI_Transform transform(face.face, trsf, true);
  SweepFace result{TopoDS::Face(transform.Shape()), {}, face.regions};
  // The copy keeps no 2D curves on a plane (BRepTools_TrsfModification
  // leaves them to be projected from the 3D curves again), and a
  // projected offset curve is only approximate: a thin wall's band along a
  // spline or an ellipse made an invalid prism (mitcad#2594). Its offset
  // edges get their exact 2D curves back.
  exact_offset_pcurves(result.face);
  for (const auto& [edge, name] : face.edges) {
    result.edges.emplace_back(TopoDS::Edge(transform.ModifiedShape(edge)), name);
  }
  return result;
}

ShapePtr named_prism(const SweepFace& face, const gp_Vec& vector, const NameList& near,
                     const NameList& far) {
  BRepPrimAPI_MakePrism maker(face.face, vector);
  maker.Build();
  if (!maker.IsDone()) {
    throw std::runtime_error("the extrusion of a profile failed");
  }
  FaceNamer namer(maker.Shape());
  for (const auto& [edge, name] : face.edges) {
    namer.generated(maker, edge, name);
  }
  for (const std::string& name : near) {
    namer.add(maker.FirstShape(), name);
  }
  for (const std::string& name : far) {
    namer.add(maker.LastShape(), name);
  }
  return namer.shape();
}

ShapePtr with_swept_names(const Shape& solid,
                          const std::vector<std::pair<TopoDS_Edge, std::string>>& edges,
                          const gp_Ax1& axis, double angle) {
  std::vector<Shape::NamedFace> faces;
  for (int i = 0; i < solid.face_count(); ++i) {
    faces.push_back({solid.face(i), solid.face_names(i)});
  }
  bool added = false;
  for (const auto& [edge, name] : edges) {
    if (name.empty() || !solid.find_faces(name).empty() || BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    gp_Pnt middle = curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0);
    // On the axis an edge sweeps nothing.
    if (gp_Lin(axis).Distance(middle) <= Precision::Confusion()) {
      continue;
    }
    gp_Trsf turn;
    turn.SetRotation(axis, angle / 2.0);
    middle.Transform(turn);
    const TopoDS_Vertex probe = BRepBuilderAPI_MakeVertex(middle).Vertex();
    for (int i = 0; i < solid.face_count(); ++i) {
      BRepExtrema_DistShapeShape distance(probe, solid.face(i));
      if (distance.IsDone() && distance.Value() <= 1.0e-6) {
        faces[static_cast<std::size_t>(i)].names.push_back(name);
        added = true;
        break;
      }
    }
  }
  return added ? std::make_shared<Shape>(solid.occt(), faces) : std::make_shared<Shape>(solid);
}

namespace {

// Throws when leaning a cylindrical side face by `angle` would take its
// cone through the apex before the face ends: an arc of the profile that
// the taper shrinks to nothing (the profile closes). OCCT's draft does not
// fail there but can loop forever intersecting the cones (T1b).
void check_cone_apexes(const Shape& solid, const std::vector<bool>& leaned, const gp_Pln& neutral,
                       const gp_Dir& pull, double angle) {
  const double slope = std::tan(angle);
  for (int i = 0; i < solid.face_count(); ++i) {
    if (!leaned[static_cast<std::size_t>(i)]) {
      continue;
    }
    const TopoDS_Face& face = solid.face(i);
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() != GeomAbs_Cylinder) {
      continue;
    }
    const gp_Cylinder cylinder = surface.Cylinder();
    // How far the face runs from the neutral plane along the pull.
    double height = 0.0;
    for (TopExp_Explorer v(face, TopAbs_VERTEX); v.More(); v.Next()) {
      const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
      height = std::max(height, std::abs(gp_Vec(neutral.Location(), p).Dot(gp_Vec(pull))));
    }
    // Convex (the material lies towards the axis): a taper away from the
    // material widens it; concave (a hole's wall): it narrows.
    const double u = (surface.FirstUParameter() + surface.LastUParameter()) / 2.0;
    const double v = (surface.FirstVParameter() + surface.LastVParameter()) / 2.0;
    const gp_Pnt point = surface.Value(u, v);
    const gp_Ax1& axis = cylinder.Axis();
    const gp_Vec along(axis.Direction());
    const gp_Pnt foot = axis.Location().Translated(along * gp_Vec(axis.Location(), point).Dot(along));
    if (foot.Distance(point) <= Precision::Confusion()) {
      continue;
    }
    const gp_Vec inward(point, foot);
    const double step = std::min(1.0e-3, 1.0e-3 * cylinder.Radius());
    BRepClass3d_SolidClassifier inside(solid.occt(), point.Translated(inward.Normalized() * step),
                                       Precision::Confusion());
    const double side = inside.State() == TopAbs_IN ? 1.0 : -1.0;
    const double far = cylinder.Radius() + side * height * slope;
    if (far <= std::max(Precision::Confusion(), 1.0e-6 * cylinder.Radius())) {
      throw std::invalid_argument(
          "the taper closes the profile: an arc shrinks to nothing before the end of the extrusion");
    }
  }
}

// The part of space where `n . x + d <= 0`.
struct HalfSpace {
  gp_XYZ n;
  double d = 0.0;
  double at(const gp_XYZ& p) const { return n.Dot(p) + d; }
};

using Polygon = std::vector<gp_XYZ>;

// The convex polygon cut down to a half-space (Sutherland-Hodgman).
Polygon clipped(const Polygon& polygon, const HalfSpace& half) {
  Polygon out;
  const std::size_t count = polygon.size();
  for (std::size_t i = 0; i < count; ++i) {
    const gp_XYZ& a = polygon[i];
    const gp_XYZ& b = polygon[(i + 1) % count];
    const double fa = half.at(a);
    const double fb = half.at(b);
    if (fa <= 0.0) {
      out.push_back(a);
    }
    if ((fa < 0.0 && fb > 0.0) || (fa > 0.0 && fb < 0.0)) {
      out.push_back(a + (b - a) * (fa / (fa - fb)));
    }
  }
  return out;
}

// A square of side 2 * `size` in the plane through `centre` with the unit
// normal `normal`.
Polygon square_in(const gp_XYZ& centre, const gp_XYZ& normal, double size) {
  const gp_Dir axis(normal);
  const gp_Ax3 frame(gp_Pnt(centre), axis);
  const gp_XYZ u = gp_XYZ(frame.XDirection().XYZ()) * size;
  const gp_XYZ v = gp_XYZ(frame.YDirection().XYZ()) * size;
  return {centre - u - v, centre + u - v, centre + u + v, centre - u + v};
}

double polygon_area(const Polygon& polygon) {
  gp_XYZ sum(0, 0, 0);
  for (std::size_t i = 0; i < polygon.size(); ++i) {
    sum += polygon[i].Crossed(polygon[(i + 1) % polygon.size()]);
  }
  return sum.Modulus() / 2.0;
}

// A taper that closes a circle: the cylinder, leaned in by `angle`, is a
// cone that ends in its apex before the far end of the extrusion. The solid
// then is the cone from the near cap to the apex. Null unless the solid is
// a cylinder along the pull between two caps whose side leans in and the
// apex lies before the far cap.
ShapePtr closing_cone(const Shape& solid, const std::vector<bool>& leaned, const gp_Pln& neutral,
                      const gp_Dir& pull, double angle) {
  if (!(angle < 0.0) || solid.face_count() != 3) {
    return nullptr;
  }
  int side = -1;
  int near_cap = -1;
  double near_height = std::numeric_limits<double>::infinity();
  for (int i = 0; i < solid.face_count(); ++i) {
    const BRepAdaptor_Surface surface(solid.face(i));
    if (leaned[static_cast<std::size_t>(i)]) {
      if (side >= 0 || surface.GetType() != GeomAbs_Cylinder) {
        return nullptr;
      }
      side = i;
    } else {
      if (surface.GetType() != GeomAbs_Plane ||
          !surface.Plane().Axis().Direction().IsParallel(pull, 1.0e-9)) {
        return nullptr;
      }
      const double height = std::abs(gp_Vec(neutral.Location(), surface.Plane().Location()).Dot(gp_Vec(pull)));
      if (height < near_height) {
        near_height = height;
        near_cap = i;
      }
    }
  }
  if (side < 0 || near_cap < 0) {
    return nullptr;
  }
  const BRepAdaptor_Surface surface(solid.face(side));
  const gp_Cylinder cylinder = surface.Cylinder();
  if (!cylinder.Axis().Direction().IsParallel(pull, 1.0e-9) || near_height > 1.0e-7) {
    return nullptr;
  }
  // The material lies inside the cylinder.
  const double u = (surface.FirstUParameter() + surface.LastUParameter()) / 2.0;
  const double v = (surface.FirstVParameter() + surface.LastVParameter()) / 2.0;
  const gp_Pnt point = surface.Value(u, v);
  const gp_Ax1& axis = cylinder.Axis();
  const gp_Vec along(axis.Direction());
  const gp_Pnt foot = axis.Location().Translated(along * gp_Vec(axis.Location(), point).Dot(along));
  if (foot.Distance(point) <= Precision::Confusion()) {
    return nullptr;
  }
  const double step = std::min(1.0e-3, 1.0e-3 * cylinder.Radius());
  BRepClass3d_SolidClassifier inside(
      solid.occt(), point.Translated(gp_Vec(point, foot).Normalized() * step), Precision::Confusion());
  if (inside.State() != TopAbs_IN) {
    return nullptr;
  }
  double height = 0.0;
  for (TopExp_Explorer vertex(solid.occt(), TopAbs_VERTEX); vertex.More(); vertex.Next()) {
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(vertex.Current()));
    height = std::max(height, gp_Vec(neutral.Location(), p).Dot(gp_Vec(pull)));
  }
  const double slope = std::tan(-angle);
  const double radius = cylinder.Radius();
  const double apex = radius / slope;
  if (!(apex < height - 1.0e-9 * std::max(1.0, height))) {
    return nullptr;
  }
  // The cone stands on the near cap, its axis the cylinder's.
  const gp_Pnt base = axis.Location().Translated(gp_Vec(pull) *
                                                 gp_Vec(axis.Location(), neutral.Location()).Dot(gp_Vec(pull)));
  BRepPrimAPI_MakeCone cone(gp_Ax2(base, pull), radius, 0.0, apex);
  cone.Build();
  if (!cone.IsDone()) {
    return nullptr;
  }
  FaceNamer namer(cone.Shape());
  for (TopExp_Explorer f(cone.Shape(), TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface made(TopoDS::Face(f.Current()));
    const int from = made.GetType() == GeomAbs_Plane ? near_cap : side;
    for (const std::string& name : solid.face_names(from)) {
      namer.add(f.Current(), name);
    }
  }
  return namer.shape();
}

// A taper that closes a convex profile: the sides of the prism, leaned in
// by `angle`, meet before the far end of the extrusion (a hexagon whose
// sides lean in by 85 degrees closes into a pyramid within a fraction of a
// millimetre). The solid then ends where the profile closes (an apex, or a
// ridge), as the extrusion does in the stored designs: the convex polyhedron
// the leaned sides and the near cap bound. OCCT's draft cannot build it (it
// fails, or loops when the faces run past their meeting). Null when the
// solid is not a convex prism with plane sides, when the taper widens, or
// when the profile does not close within the extrusion: the draft takes
// those.
ShapePtr closing_taper(const Shape& solid, const std::vector<bool>& leaned, const gp_Pln& neutral,
                       const gp_Dir& pull, double angle) {
  if (!(angle < 0.0)) {
    return nullptr;
  }
  const double slope = std::tan(-angle);
  const gp_XYZ origin = neutral.Location().XYZ();
  const gp_XYZ along = pull.XYZ();
  const Bnd_Box box = bounds_of(solid.occt());
  const double scale = std::max(1.0, diagonal(box));
  const double tolerance = 1.0e-9 * scale;

  struct Side {
    int face;
    gp_XYZ normal;  // outwards, unit
    gp_XYZ through; // a point of the face's plane
  };
  std::vector<Side> sides;
  int near_cap = -1;
  double near_height = std::numeric_limits<double>::infinity();
  for (int i = 0; i < solid.face_count(); ++i) {
    const TopoDS_Face& face = solid.face(i);
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() != GeomAbs_Plane) {
      return nullptr;
    }
    const gp_Pln plane = surface.Plane();
    gp_XYZ normal = plane.Axis().Direction().XYZ();
    if (face.Orientation() == TopAbs_REVERSED) {
      normal.Reverse();
    }
    const gp_XYZ through = plane.Location().XYZ();
    if (leaned[static_cast<std::size_t>(i)]) {
      if (std::abs(normal.Dot(along)) > 1.0e-6) {
        return nullptr;
      }
      sides.push_back({i, normal, through});
    } else {
      // A cap: across the pull; the one next to the neutral plane stays.
      if (std::abs(std::abs(normal.Dot(along)) - 1.0) > 1.0e-6) {
        return nullptr;
      }
      const double height = std::abs((through - origin).Dot(along));
      if (height < near_height) {
        near_height = height;
        near_cap = i;
      }
    }
  }
  if (sides.size() < 3 || near_cap < 0 || near_height > tolerance) {
    return nullptr;
  }
  // A convex prism: every vertex on the inner side of every side's plane,
  // no two sides in one plane. How far the extrusion runs along the pull.
  double height = 0.0;
  for (TopExp_Explorer v(solid.occt(), TopAbs_VERTEX); v.More(); v.Next()) {
    const gp_XYZ p = BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).XYZ();
    height = std::max(height, (p - origin).Dot(along));
    for (const Side& side : sides) {
      if (side.normal.Dot(p - side.through) > 1.0e-7 * scale) {
        return nullptr;
      }
    }
  }
  for (std::size_t i = 0; i < sides.size(); ++i) {
    for (std::size_t j = i + 1; j < sides.size(); ++j) {
      if (sides[i].normal.Dot(sides[j].normal) > 1.0 - 1.0e-9 &&
          std::abs(sides[i].normal.Dot(sides[j].through - sides[i].through)) < 1.0e-7 * scale) {
        return nullptr;
      }
    }
  }
  if (!(height > tolerance)) {
    return nullptr;
  }

  // The sides moved in by slope * (distance along the pull) are the
  // half-spaces the solid lies in.
  std::vector<HalfSpace> leans;
  for (const Side& side : sides) {
    const gp_XYZ n = side.normal + along * slope;
    leans.push_back({n, -side.normal.Dot(side.through) - slope * along.Dot(origin)});
  }
  const HalfSpace from_start{along.Reversed(), along.Dot(origin)};
  const HalfSpace to_end{along, -along.Dot(origin) - height};
  const double reach = 8.0 * scale;

  // Does the profile close before the far end?
  Polygon end = square_in(origin + along * height, along, reach);
  for (const HalfSpace& lean : leans) {
    end = clipped(end, lean);
  }
  if (end.size() >= 3 && polygon_area(end) > tolerance * scale) {
    return nullptr;
  }

  struct Piece {
    Polygon polygon;
    NameList names;
  };
  std::vector<Piece> pieces;
  Polygon start = square_in(origin, along, reach);
  for (const HalfSpace& lean : leans) {
    start = clipped(start, lean);
  }
  if (start.size() < 3 || !(polygon_area(start) > tolerance * scale)) {
    return nullptr;
  }
  pieces.push_back({start, solid.face_names(near_cap)});
  for (std::size_t i = 0; i < sides.size(); ++i) {
    Polygon polygon = square_in(sides[i].through, leans[i].n / leans[i].n.Modulus(), reach);
    polygon = clipped(clipped(polygon, from_start), to_end);
    for (std::size_t j = 0; j < sides.size(); ++j) {
      if (j != i) {
        polygon = clipped(polygon, leans[j]);
      }
    }
    if (polygon.size() >= 3 && polygon_area(polygon) > tolerance * scale) {
      pieces.push_back({polygon, solid.face_names(sides[i].face)});
    }
  }
  if (pieces.size() < 4) {
    return nullptr;
  }

  // Corners shared by several faces come out of different intersections
  // alike to rounding: make them one point, drop repeats.
  std::vector<gp_XYZ> corners;
  for (Piece& piece : pieces) {
    Polygon unique;
    for (const gp_XYZ& p : piece.polygon) {
      gp_XYZ chosen = p;
      for (const gp_XYZ& known : corners) {
        if ((known - p).Modulus() <= 100.0 * tolerance) {
          chosen = known;
          break;
        }
      }
      if (chosen.IsEqual(p, 0.0)) {
        corners.push_back(p);
      }
      if (unique.empty() || !unique.back().IsEqual(chosen, 0.0)) {
        unique.push_back(chosen);
      }
    }
    while (unique.size() > 1 && unique.front().IsEqual(unique.back(), 0.0)) {
      unique.pop_back();
    }
    piece.polygon = unique;
  }

  BRepBuilderAPI_Sewing sewing(Precision::Confusion());
  std::vector<TopoDS_Face> faces;
  for (const Piece& piece : pieces) {
    if (piece.polygon.size() < 3) {
      return nullptr;
    }
    BRepBuilderAPI_MakePolygon outline;
    for (const gp_XYZ& p : piece.polygon) {
      outline.Add(gp_Pnt(p));
    }
    outline.Close();
    BRepBuilderAPI_MakeFace face(outline.Wire(), true);
    if (!face.IsDone()) {
      return nullptr;
    }
    faces.push_back(face.Face());
    sewing.Add(face.Face());
  }
  sewing.Perform();
  TopoDS_Shell shell;
  int shells = 0;
  for (TopExp_Explorer it(sewing.SewedShape(), TopAbs_SHELL); it.More(); it.Next(), ++shells) {
    shell = TopoDS::Shell(it.Current());
  }
  if (shells != 1 || !BRep_Tool::IsClosed(shell)) {
    return nullptr;
  }
  BRepBuilderAPI_MakeSolid make(shell);
  TopoDS_Solid closed = make.Solid();
  BRepLib::OrientClosedSolid(closed);

  FaceNamer namer(closed);
  for (std::size_t i = 0; i < pieces.size(); ++i) {
    const TopoDS_Shape image = sewing.IsModified(faces[i]) ? sewing.Modified(faces[i]) : faces[i];
    for (const std::string& name : pieces[i].names) {
      namer.add(image, name);
    }
  }
  return namer.shape();
}

// A taper that closes a profile of lines and arcs that is the common part
// of its sides' half-planes and whole circles (mitcad#4080: a circle cut
// by a line, the arc's side the material, leaning in by 0.3 degrees over
// 50 mm, closes 47.75 mm from the start). Moving each side in by the same
// distance moves in that common part, so the section at a height is the
// common part of the sides moved in there: the solid is the common of the
// cones the leaned arcs make (from the near cap to their apex, or to the
// far end) and the half-spaces of the leaned planes. It ends where the
// profile closes (a point or a ridge), as the extrusion does in the stored
// designs; OCCT's draft cannot build it, and taken as the prism less bands
// it left nothing. Null when a side is no plane along the pull or no
// cylinder about an axis along it with the material inside, when the
// profile is not that common part (a slot's arcs: its straight part lies
// outside each arc's circle), for a widening taper, a polygon or a whole
// circle (closing_taper and closing_cone take them), and when the profile
// does not close within the extrusion: the draft takes those.
ShapePtr closing_round_taper(const Shape& solid, const std::vector<bool>& leaned, const gp_Pln& neutral,
                             const gp_Dir& pull, double angle) {
  if (!(angle < 0.0)) {
    return nullptr;
  }
  const double slope = std::tan(-angle);
  const gp_XYZ origin = neutral.Location().XYZ();
  const gp_XYZ along = pull.XYZ();
  const Bnd_Box box = bounds_of(solid.occt());
  const double scale = std::max(1.0, diagonal(box));
  const double tolerance = 1.0e-9 * scale;
  const double snug = 1.0e-7 * scale;
  // A point's foot on the neutral plane.
  const auto foot_of = [&](const gp_XYZ& p) { return p - along * (p - origin).Dot(along); };

  struct FlatSide {
    int face;
    gp_XYZ normal;  // outwards, unit
    gp_XYZ through; // a point of the face's plane on the neutral plane
  };
  struct RoundSide {
    int face;
    gp_XYZ centre; // the axis on the neutral plane
    double radius;
  };
  std::vector<FlatSide> flats;
  std::vector<RoundSide> rounds;
  int near_cap = -1;
  double near_height = std::numeric_limits<double>::infinity();
  try {
    OCC_CATCH_SIGNALS
    for (int i = 0; i < solid.face_count(); ++i) {
      const TopoDS_Face& face = solid.face(i);
      const BRepAdaptor_Surface surface(face);
      if (surface.GetType() == GeomAbs_Plane) {
        const gp_Pln plane = surface.Plane();
        gp_XYZ normal = plane.Axis().Direction().XYZ();
        if (face.Orientation() == TopAbs_REVERSED) {
          normal.Reverse();
        }
        const gp_XYZ through = plane.Location().XYZ();
        if (leaned[static_cast<std::size_t>(i)]) {
          if (std::abs(normal.Dot(along)) > 1.0e-6) {
            return nullptr;
          }
          flats.push_back({i, normal, foot_of(through)});
        } else {
          if (std::abs(std::abs(normal.Dot(along)) - 1.0) > 1.0e-6) {
            return nullptr;
          }
          const double height = std::abs((through - origin).Dot(along));
          if (height < near_height) {
            near_height = height;
            near_cap = i;
          }
        }
        continue;
      }
      if (surface.GetType() != GeomAbs_Cylinder || !leaned[static_cast<std::size_t>(i)]) {
        return nullptr;
      }
      const gp_Cylinder cylinder = surface.Cylinder();
      const gp_Ax1& axis = cylinder.Axis();
      if (!axis.Direction().IsParallel(pull, 1.0e-9)) {
        return nullptr;
      }
      // The material lies inside the cylinder (a hole's wall widens).
      const double u = (surface.FirstUParameter() + surface.LastUParameter()) / 2.0;
      const double v = (surface.FirstVParameter() + surface.LastVParameter()) / 2.0;
      const gp_Pnt point = surface.Value(u, v);
      const gp_Vec direction(axis.Direction());
      const gp_Pnt foot =
          axis.Location().Translated(direction * gp_Vec(axis.Location(), point).Dot(direction));
      if (foot.Distance(point) <= Precision::Confusion()) {
        return nullptr;
      }
      const double step = std::min(1.0e-3, 1.0e-3 * cylinder.Radius());
      BRepClass3d_SolidClassifier inside(solid.occt(),
                                         point.Translated(gp_Vec(point, foot).Normalized() * step),
                                         Precision::Confusion());
      if (inside.State() != TopAbs_IN) {
        return nullptr;
      }
      rounds.push_back({i, foot_of(axis.Location().XYZ()), cylinder.Radius()});
    }
  } catch (const Standard_Failure&) {
    return nullptr;
  }
  if (rounds.empty() || flats.size() + rounds.size() < 2 || near_cap < 0 || near_height > tolerance) {
    return nullptr;
  }
  // No two sides on one circle or in one plane (each side its own cone or
  // half-space, its faces named by it alone).
  for (std::size_t i = 0; i < rounds.size(); ++i) {
    for (std::size_t j = i + 1; j < rounds.size(); ++j) {
      if ((rounds[i].centre - rounds[j].centre).Modulus() < snug &&
          std::abs(rounds[i].radius - rounds[j].radius) < snug) {
        return nullptr;
      }
    }
  }
  for (std::size_t i = 0; i < flats.size(); ++i) {
    for (std::size_t j = i + 1; j < flats.size(); ++j) {
      if (flats[i].normal.Dot(flats[j].normal) > 1.0 - 1.0e-9 &&
          std::abs(flats[i].normal.Dot(flats[j].through - flats[i].through)) < snug) {
        return nullptr;
      }
    }
  }
  // The profile is the common part of the half-planes and circles: every
  // point of its outline (the near cap's edges, sampled) lies in each of
  // them (it lies on its own side's line or circle, so on the common
  // part's outline: a profile inside a convex region whose outline lies on
  // that region's outline is that region). How far the extrusion runs.
  double height = 0.0;
  gp_XYZ sum(0.0, 0.0, 0.0); // of the samples, for a point inside the profile
  int count = 0;
  try {
    OCC_CATCH_SIGNALS
    for (TopExp_Explorer v(solid.occt(), TopAbs_VERTEX); v.More(); v.Next()) {
      height = std::max(height, (BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).XYZ() - origin).Dot(along));
    }
    for (TopExp_Explorer e(solid.face(near_cap), TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const BRepAdaptor_Curve curve(edge);
      constexpr int samples = 16;
      for (int k = 0; k <= samples; ++k) {
        const double t = curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / samples;
        const gp_XYZ p = foot_of(curve.Value(t).XYZ());
        sum += p;
        ++count;
        for (const FlatSide& flat : flats) {
          if (flat.normal.Dot(p - flat.through) > snug) {
            return nullptr;
          }
        }
        for (const RoundSide& arc : rounds) {
          if ((p - arc.centre).Modulus() > arc.radius + snug) {
            return nullptr;
          }
        }
      }
    }
  } catch (const Standard_Failure&) {
    return nullptr;
  }
  if (!(height > tolerance) || count == 0) {
    return nullptr;
  }
  // (A point inside the profile, a convex one: each cone's seam is put on
  // the far side of its axis from it, where the other sides cut it away.)
  const gp_XYZ middle = sum / static_cast<double>(count);

  // The cones and half-spaces, in common.
  const double reach = 8.0 * scale;
  std::vector<gp_XYZ> leaned_normals;
  for (const FlatSide& flat : flats) {
    gp_XYZ n = flat.normal + along * slope;
    n.Normalize();
    leaned_normals.push_back(n);
  }
  TopoDS_Shape built;
  try {
    OCC_CATCH_SIGNALS
    const auto common = [](const TopoDS_Shape& a, const TopoDS_Shape& b) -> TopoDS_Shape {
      BRepAlgoAPI_Common operation(a, b);
      if (!operation.IsDone() || operation.HasErrors()) {
        return TopoDS_Shape();
      }
      return operation.Shape();
    };
    for (const RoundSide& arc : rounds) {
      // To the apex, or to the far end where the apex lies past it.
      const double apex = arc.radius / slope;
      const double top = std::min(apex, height);
      const double top_radius = apex <= height ? 0.0 : arc.radius - slope * height;
      const gp_XYZ away = arc.centre - middle;
      const gp_Ax2 frame = away.Modulus() > snug ? gp_Ax2(gp_Pnt(arc.centre), pull, gp_Dir(away))
                                                  : gp_Ax2(gp_Pnt(arc.centre), pull);
      BRepPrimAPI_MakeCone cone(frame, arc.radius, top_radius, top);
      cone.Build();
      if (!cone.IsDone()) {
        return nullptr;
      }
      built = built.IsNull() ? cone.Shape() : common(built, cone.Shape());
      if (built.IsNull()) {
        return nullptr;
      }
    }
    for (std::size_t i = 0; i < flats.size(); ++i) {
      // The half-space as a block behind the leaned plane, far larger than
      // the solid.
      const Polygon square = square_in(flats[i].through, leaned_normals[i], reach);
      BRepBuilderAPI_MakePolygon outline;
      for (const gp_XYZ& p : square) {
        outline.Add(gp_Pnt(p));
      }
      outline.Close();
      BRepBuilderAPI_MakeFace face(outline.Wire(), true);
      if (!face.IsDone()) {
        return nullptr;
      }
      BRepPrimAPI_MakePrism block(face.Face(), gp_Vec(leaned_normals[i] * (-2.0 * reach)));
      block.Build();
      if (!block.IsDone()) {
        return nullptr;
      }
      built = common(built, block.Shape());
      if (built.IsNull()) {
        return nullptr;
      }
    }
  } catch (const Standard_Failure&) {
    return nullptr;
  }

  // One valid solid that ends before the far end (else the draft, as
  // before).
  TopoDS_Shape closed;
  int solids = 0;
  for (TopExp_Explorer s(built, TopAbs_SOLID); s.More(); s.Next(), ++solids) {
    closed = s.Current();
  }
  if (solids != 1 || !is_valid(closed)) {
    return nullptr;
  }
  GProp_GProps volume;
  BRepGProp::VolumeProperties(closed, volume);
  double reached = -std::numeric_limits<double>::infinity();
  for (TopExp_Explorer v(closed, TopAbs_VERTEX); v.More(); v.Next()) {
    reached = std::max(reached, (BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).XYZ() - origin).Dot(along));
  }
  if (!(volume.Mass() > tolerance * scale * scale) || !(reached < height - std::max(1.0e-6, 1.0e-7 * scale))) {
    return nullptr;
  }

  // Each face named by the side whose leaned surface it lies on, the near
  // cap's by the near cap.
  FaceNamer namer(closed);
  try {
    OCC_CATCH_SIGNALS
    for (TopExp_Explorer f(closed, TopAbs_FACE); f.More(); f.Next()) {
      const TopoDS_Face& face = TopoDS::Face(f.Current());
      const BRepAdaptor_Surface surface(face);
      double u0 = 0.0;
      double u1 = 0.0;
      double v0 = 0.0;
      double v1 = 0.0;
      BRepTools::UVBounds(face, u0, u1, v0, v1);
      const gp_XYZ p = surface.Value((u0 + u1) / 2.0, (v0 + v1) / 2.0).XYZ();
      const double z = (p - origin).Dot(along);
      int from = -1;
      if (surface.GetType() == GeomAbs_Plane) {
        const gp_XYZ normal = surface.Plane().Axis().Direction().XYZ();
        if (std::abs(std::abs(normal.Dot(along)) - 1.0) < 1.0e-6 && std::abs(z) < snug) {
          from = near_cap;
        }
        for (std::size_t i = 0; i < flats.size() && from < 0; ++i) {
          if (std::abs(std::abs(normal.Dot(leaned_normals[i])) - 1.0) < 1.0e-6 &&
              std::abs((p - flats[i].through).Dot(leaned_normals[i])) < snug) {
            from = flats[i].face;
          }
        }
      } else if (surface.GetType() == GeomAbs_Cone) {
        for (std::size_t i = 0; i < rounds.size() && from < 0; ++i) {
          const gp_XYZ off = foot_of(p) - rounds[i].centre;
          if (std::abs(off.Modulus() - (rounds[i].radius - slope * z)) < snug) {
            from = rounds[i].face;
          }
        }
      }
      if (from < 0) {
        return nullptr;
      }
      for (const std::string& name : solid.face_names(from)) {
        namer.add(face, name);
      }
    }
  } catch (const Standard_Failure&) {
    return nullptr;
  }
  return namer.shape();
}

// The draft of the leaned faces (below; a closing cone or convex prism
// built as it closes).
ShapePtr tapered_draft(const Shape& solid, const std::vector<bool>& leaned, const gp_Pln& neutral,
                       const gp_Dir& pull, double angle);

// The near cap of a tapered prism: the face that is no side and lies on the
// neutral plane; -1 when there is none.
int near_cap_of(const Shape& solid, const std::vector<bool>& leaned, const gp_Pln& neutral,
                const gp_Dir& pull) {
  int near = -1;
  double near_height = std::numeric_limits<double>::infinity();
  for (int i = 0; i < solid.face_count(); ++i) {
    if (leaned[static_cast<std::size_t>(i)]) {
      continue;
    }
    const BRepAdaptor_Surface surface(solid.face(i));
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const double height = std::abs(gp_Vec(neutral.Location(), surface.Plane().Location()).Dot(gp_Vec(pull)));
    if (height < near_height) {
      near_height = height;
      near = i;
    }
  }
  const double scale = std::max(1.0, diagonal(bounds_of(solid.occt())));
  return near_height <= 1.0e-9 * scale ? near : -1;
}

// A taper of a profile with holes, as its outline's taper less its holes'
// (mitcad#235): every hole leans the other way, so that where the outline
// narrows the holes widen. The draft leans the walls of a ring into each
// other until they cross (a 50 degree taper closes a ring of 1 mm within
// half a millimetre) and gives an invalid solid; as the difference, the ring
// ends where its walls meet, a ridge, as the extrusion does in the stored
// designs. Null when the near cap has no holes.
ShapePtr holed_taper(const Shape& input, const std::vector<bool>& leaned, const gp_Pln& neutral,
                     const gp_Dir& pull, double angle, const NameList& caps) {
  // On a working copy with curves on surfaces of its own (the same face
  // numbers): the loops' prisms are built on the cap's own edges, and their
  // faces and tapers add p-curves on their surfaces to those edges, which
  // with the input's edges changed the input (mitcad#5043: the input check
  // found it once the resolved taper ran beside this one and the input
  // outlived the check of the operation that ran it).
  const ShapePtr own = working_copy(input, true);
  const Shape& solid = *own;
  const int near = near_cap_of(solid, leaned, neutral, pull);
  if (near < 0) {
    return nullptr;
  }
  const TopoDS_Face& cap = solid.face(near);
  const TopoDS_Wire outer = BRepTools::OuterWire(cap);
  std::vector<TopoDS_Wire> holes;
  for (TopExp_Explorer w(cap, TopAbs_WIRE); w.More(); w.Next()) {
    if (!w.Current().IsSame(outer)) {
      holes.push_back(TopoDS::Wire(w.Current()));
    }
  }
  if (outer.IsNull() || holes.empty()) {
    return nullptr;
  }
  double height = 0.0;
  for (TopExp_Explorer v(solid.occt(), TopAbs_VERTEX); v.More(); v.Next()) {
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
    height = std::max(height, gp_Vec(neutral.Location(), p).Dot(gp_Vec(pull)));
  }
  if (!(height > Precision::Confusion())) {
    return nullptr;
  }
  // The names of the side face each edge of the cap sweeps, and of the caps.
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>
      faces_of;
  TopExp::MapShapesAndAncestors(solid.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  const auto names_of = [&solid](const TopoDS_Shape& face) {
    const int index = solid.face_index(face);
    return index >= 0 ? solid.face_names(index) : NameList{};
  };
  NameList near_names = solid.face_names(near);
  NameList far_names;
  for (int i = 0; i < solid.face_count(); ++i) {
    if (i != near && !leaned[static_cast<std::size_t>(i)]) {
      const NameList& names = solid.face_names(i);
      far_names.insert(far_names.end(), names.begin(), names.end());
    }
  }
  const gp_Pln plane = BRepAdaptor_Surface(cap).Plane();
  // The prism of one loop as a region of its own, its sides named as the
  // solid's.
  const auto prism_of = [&](const TopoDS_Wire& loop) {
    TopoDS_Wire wire = loop;
    BRepBuilderAPI_MakeFace made(plane, wire, true);
    if (!made.IsDone()) {
      throw std::runtime_error("a loop of the tapered profile does not bound a region");
    }
    TopoDS_Face face = made.Face();
    if (BRepTopAdaptor_FClass2d(face, Precision::Confusion()).PerformInfinitePoint() == TopAbs_IN) {
      wire = TopoDS::Wire(loop.Reversed());
      face = BRepBuilderAPI_MakeFace(plane, wire, true).Face();
    }
    BRepPrimAPI_MakePrism maker(face, gp_Vec(pull) * height);
    maker.Build();
    if (!maker.IsDone()) {
      throw std::runtime_error("the extrusion of a profile failed");
    }
    FaceNamer namer(maker.Shape());
    for (TopExp_Explorer e(wire, TopAbs_EDGE); e.More(); e.Next()) {
      const int index = faces_of.FindIndex(e.Current());
      if (index == 0) {
        continue;
      }
      for (const TopoDS_Shape& side : faces_of.FindFromIndex(index)) {
        if (side.IsSame(cap)) {
          continue;
        }
        for (const std::string& name : names_of(side)) {
          namer.generated(maker, e.Current(), name);
        }
      }
    }
    for (const std::string& name : near_names) {
      namer.add(maker.FirstShape(), name);
    }
    for (const std::string& name : far_names) {
      namer.add(maker.LastShape(), name);
    }
    return namer.shape();
  };
  const ShapePtr outline = tapered(*prism_of(outer), neutral, pull, angle, caps);
  std::vector<ShapePtr> leaned_holes;
  for (const TopoDS_Wire& hole : holes) {
    leaned_holes.push_back(tapered(*prism_of(hole), neutral, pull, -angle, caps));
  }
  const ShapePtr result = with_holes(outline, leaned_holes, "the taper");
  GProp_GProps volume;
  BRepGProp::VolumeProperties(result->occt(), volume);
  if (!(volume.Mass() > Precision::Confusion())) {
    throw std::invalid_argument("the taper closes the profile at its start");
  }
  return result;
}

// A length or an angle in words: up to three decimals, no trailing zeros.
std::string number_text(const double value) {
  char text[64];
  std::snprintf(text, sizeof text, "%.3f", value);
  std::string out = text;
  while (!out.empty() && out.back() == '0') {
    out.pop_back();
  }
  if (!out.empty() && out.back() == '.') {
    out.pop_back();
  }
  return out == "-0" ? "0" : out;
}

// Where a taper closes or splits the profile it leans (mitcad#1186): the
// profile's walls move into the profile (out of it for a taper that
// widens) by t tan(angle) at height t above the near cap, as the profile
// offset in its plane by that distance (OCCT's offset of the cap face,
// joined as the draft's planes meet). Its first change of shape on the way
// up is where the taper cannot go on: two walls not next to each other
// meeting (the profile splits there, or a notch closes) or a wall shrinking
// to nothing. `height` is how far the extrusion runs above the near cap.
struct TaperClosure {
  double at = 0.0;                 // the height where it happens
  std::vector<std::string> walls;  // the walls that meet (in pairs) or vanish there
  double gap = 0.0;                // how far apart the meeting walls are on the cap
  bool meet = false;               // walls meet (else they vanish)
};

// The most offsets of the profile taper_closure makes side by side
// (mitcad#5043), each with a copy of the cap of its own.
constexpr int kOffsetWorkers = 16;

// (`beyond` > 1 looks a little past the far end, so that walls meeting
// right at it count.)
std::optional<TaperClosure> taper_closure(const Shape& solid, const std::vector<bool>& leaned,
                                          const gp_Pln& neutral, const gp_Dir& pull, double angle,
                                          double beyond = 1.0) {
  const int near = near_cap_of(solid, leaned, neutral, pull);
  if (near < 0 || std::abs(angle) < 1.0e-9) {
    return std::nullopt;
  }
  const TopoDS_Face cap = TopoDS::Face(solid.face(near).Oriented(TopAbs_FORWARD));
  double height = 0.0;
  for (TopExp_Explorer v(solid.occt(), TopAbs_VERTEX); v.More(); v.Next()) {
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
    height = std::max(height, gp_Vec(neutral.Location(), p).Dot(gp_Vec(pull)));
  }
  if (!(height > Precision::Confusion())) {
    return std::nullopt;
  }
  // The cap's edges and the wall each one leans.
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(solid.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  std::vector<TopoDS_Edge> edges;
  std::vector<std::string> walls;
  int wires = 0;
  for (TopExp_Explorer w(cap, TopAbs_WIRE); w.More(); w.Next()) {
    ++wires;
  }
  for (TopExp_Explorer e(cap, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    std::string wall;
    const int index = faces_of.FindIndex(edge);
    if (index > 0) {
      for (const TopoDS_Shape& face : faces_of.FindFromIndex(index)) {
        const int f = solid.face_index(face);
        if (f >= 0 && f != near && leaned[static_cast<std::size_t>(f)] && !solid.face_names(f).empty()) {
          wall = solid.face_names(f).front();
        }
      }
    }
    edges.push_back(edge);
    walls.push_back(wall.empty() ? "an unnamed wall" : wall);
  }
  // The profile `face` (the cap or a copy of it, `own` its `edges`) offset
  // by d (out of it where positive): whether it is the cap's shape still,
  // and the edges that vanished.
  const auto changed_on = [&](const TopoDS_Face& face, const std::vector<TopoDS_Edge>& own, const double d,
                              std::vector<std::size_t>* vanished) {
    BRepOffsetAPI_MakeOffset offset(face, GeomAbs_Intersection);
    try {
      OCC_CATCH_SIGNALS
      offset.Perform(d);
    } catch (const Standard_Failure&) {
      return true;
    }
    if (!offset.IsDone() || offset.Shape().IsNull()) {
      return true;
    }
    int count = 0;
    for (TopExp_Explorer w(offset.Shape(), TopAbs_WIRE); w.More(); w.Next()) {
      ++count;
    }
    bool gone = false;
    for (std::size_t i = 0; i < own.size(); ++i) {
      if (offset.Generated(own[i]).IsEmpty()) {
        gone = true;
        if (vanished != nullptr) {
          vanished->push_back(i);
        }
      }
    }
    return gone || count != wires;
  };
  const auto changed = [&](const double d, std::vector<std::size_t>* vanished) {
    return changed_on(cap, edges, d, vanished);
  };
  // The walls move out of the profile by t tan(angle) at height t.
  const double slope = std::tan(angle);
  const double end = height * slope * beyond;
  // (Its parts traced, mitcad#5043: a failed taper's explanation of a
  // profile of some 300 segments took 100 to 160 s, on one core.)
  taper_trace("closure: the profile's offset at the far end, " + std::to_string(edges.size()) + " edges");
  if (!changed(end, nullptr)) {
    return std::nullopt;
  }
  // The first change on the way up, sampled (the offset itself is unsteady
  // right at a change: it may fail there, or split the profile a moment).
  // The last sample is the far end, whose offset changed just above
  // (end * kSamples / kSamples is end: a power of two); below it the
  // samples' offsets are made side by side (mitcad#5043: a profile of some
  // 300 segments whose walls meet near the far end took about two seconds
  // an offset, over two minutes for the samples one after another, at each
  // failure's explanation), a batch of `workers` heights at a time, each
  // worker on a copy of the cap of its own (InputCopy: the cap's own data in
  // new sub-shapes, which no other thread's offset reads). The first sample
  // that changed in the order of the heights is the one taken, and an
  // error is thrown where it was, as the samples made one after another
  // took and threw them.
  constexpr int kSamples = 64;
  int first = kSamples;
  const int workers =
      std::clamp(static_cast<int>(std::thread::hardware_concurrency()), 1, kOffsetWorkers);
  if (workers < 2) {
    taper_trace("closure: the offsets below the far end, one after another");
    for (int k = 1; k < kSamples; ++k) {
      if (changed(end * k / kSamples, nullptr)) {
        first = k;
        break;
      }
    }
  } else {
    struct CapCopy {
      TopoDS_Face face;
      std::vector<TopoDS_Edge> edges;
    };
    std::vector<std::optional<CapCopy>> copies(static_cast<std::size_t>(workers));
    for (int from = 1; from < kSamples && first == kSamples; from += workers) {
      const int count = std::min(workers, kSamples - from);
      taper_trace("closure: the offsets " + std::to_string(from) + " to " + std::to_string(from + count - 1) +
                  " of " + std::to_string(kSamples) + ", side by side");
      std::vector<char> made(static_cast<std::size_t>(count), 0);
      std::vector<std::exception_ptr> errors(static_cast<std::size_t>(count));
      parallel_jobs(static_cast<std::size_t>(count), [&](std::size_t j) {
        try {
          std::optional<CapCopy>& copy = copies[j];
          if (!copy) {
            const InputCopy copied(cap);
            CapCopy own;
            own.face = TopoDS::Face(copied.shape());
            for (const TopoDS_Edge& edge : edges) {
              own.edges.push_back(TopoDS::Edge(copied.of(edge)));
            }
            copy = std::move(own);
          }
          made[j] = static_cast<char>(
              changed_on(copy->face, copy->edges, end * (from + static_cast<int>(j)) / kSamples, nullptr) ? 1 : 0);
        } catch (...) {
          errors[j] = std::current_exception();
        }
      });
      for (int j = 0; j < count; ++j) {
        if (errors[static_cast<std::size_t>(j)]) {
          std::rethrow_exception(errors[static_cast<std::size_t>(j)]);
        }
        if (made[static_cast<std::size_t>(j)] != 0) {
          first = from + j;
          break;
        }
      }
    }
  }
  taper_trace("closure: the walls' distances, the change between the offsets " + std::to_string(first - 1) +
              " and " + std::to_string(first));
  double above = end * first / kSamples;
  const double below = first > 1 ? end * (first - 1) / kSamples : 0.0;
  TaperClosure closure;
  // Walls that meet there: two edges of the cap facing each other across
  // the profile (out of it, for a taper that widens), their nearest points
  // inside both edges, half their distance between the offsets sampled on
  // either side of the change.
  // (A sample's width either way: the offset may split the profile a
  // moment before its walls' true meeting, or fail a moment after.)
  const double window = std::abs(end) / kSamples;
  double first_meet = std::numeric_limits<double>::infinity();
  std::vector<std::size_t> named;
  // Each edge's box (from its curve, not a mesh's polygon, so that it
  // holds the whole edge): two edges whose boxes lie farther apart than
  // twice the window's far side are farther apart themselves and cannot
  // meet in it, so their exact distance is not worked out (mitcad#4915: a
  // profile of some 300 segments asked it of every one of their 45000
  // pairs, at each failure's explanation).
  std::vector<Bnd_Box> boxes(edges.size());
  for (std::size_t i = 0; i < edges.size(); ++i) {
    BRepBndLib::Add(edges[i], boxes[i], false);
  }
  const double farthest = 2.0 * (std::abs(above) + window) + Precision::Confusion();
  for (std::size_t i = 0; i < edges.size(); ++i) {
    for (std::size_t j = i + 1; j < edges.size(); ++j) {
      if (!boxes[i].IsVoid() && !boxes[j].IsVoid() && boxes[i].Distance(boxes[j]) > farthest) {
        continue;
      }
      BRepExtrema_DistShapeShape distance(edges[i], edges[j]);
      if (!distance.IsDone() || distance.NbSolution() == 0) {
        continue;
      }
      const double gap = distance.Value();
      const double half = 0.5 * gap;
      if (half < std::abs(below) - window || half > std::abs(above) + window) {
        continue;
      }
      bool facing = false;
      for (int n = 1; n <= distance.NbSolution() && !facing; ++n) {
        // (Square to both edges where their nearest points are: walls that
        // face each other. Edges of a convex corner nearest at its vertices
        // do not.)
        const gp_Pnt p1 = distance.PointOnShape1(n), p2 = distance.PointOnShape2(n);
        const gp_Vec across(p1, p2);
        bool square = across.Magnitude() > Precision::Confusion();
        for (int k = 0; k < 2 && square; ++k) {
          const TopoDS_Edge& e = k == 0 ? edges[i] : edges[j];
          const BRepExtrema_SupportType type = k == 0 ? distance.SupportTypeShape1(n) : distance.SupportTypeShape2(n);
          double t = 0.0;
          if (type == BRepExtrema_IsOnEdge) {
            if (k == 0) {
              distance.ParOnEdgeS1(n, t);
            } else {
              distance.ParOnEdgeS2(n, t);
            }
          } else if (type == BRepExtrema_IsVertex) {
            t = BRep_Tool::Parameter(TopoDS::Vertex(k == 0 ? distance.SupportOnShape1(n) : distance.SupportOnShape2(n)), e);
          } else {
            square = false;
            break;
          }
          gp_Pnt at;
          gp_Vec tangent;
          BRepAdaptor_Curve(e).D1(t, at, tangent);
          square = tangent.Magnitude() > gp::Resolution() &&
                   std::abs(tangent.Normalized().Dot(across.Normalized())) < 1.0e-6;
        }
        if (!square) {
          continue;
        }
        const gp_Pnt middle((p1.XYZ() + p2.XYZ()) / 2.0);
        BRepClass_FaceClassifier inside(cap, middle, Precision::Confusion());
        facing = gap > Precision::Confusion() &&
                 (end < 0.0 ? inside.State() == TopAbs_IN : inside.State() == TopAbs_OUT);
      }
      if (!facing) {
        continue;
      }
      if (gap < first_meet - 1.0e-9 * height) {
        first_meet = gap;
        named.clear();
      }
      if (std::abs(gap - first_meet) <= 1.0e-9 * height) {
        named.push_back(i);
        named.push_back(j);
      }
    }
  }
  if (!named.empty()) {
    closure.meet = true;
    closure.gap = first_meet;
    closure.at = 0.5 * first_meet / std::abs(slope);
  } else {
    taper_trace("closure: no walls meet; where walls shrink to nothing");
    // Walls that shrink to nothing: gone on the change's far side; where
    // the first of them goes, halved down to a millionth of the height.
    std::vector<std::size_t> gone;
    for (double d = above; gone.empty() && std::abs(d) <= std::abs(end) * (1.0 + 1.0e-9); d += end / kSamples) {
      changed(d, &gone);
      above = d;
    }
    if (gone.empty()) {
      return std::nullopt;
    }
    named = gone;
    const auto vanished = [&](const double d) {
      std::vector<std::size_t> now;
      changed(d, &now);
      return std::any_of(gone.begin(), gone.end(), [&now](const std::size_t i) {
        return std::find(now.begin(), now.end(), i) != now.end();
      });
    };
    double lo = below;
    double hi = above;
    while (std::abs(hi - lo) > 1.0e-6 * std::abs(end)) {
      const double mid = 0.5 * (lo + hi);
      (vanished(mid) ? hi : lo) = mid;
    }
    closure.at = std::abs(hi / slope);
  }
  taper_trace("closure: worked out");
  if (closure.meet) {
    // Pairs, each once.
    for (std::size_t k = 0; k + 1 < named.size(); k += 2) {
      const std::string& a = walls[named[k]];
      const std::string& b = walls[named[k + 1]];
      bool known = false;
      for (std::size_t m = 0; m + 1 < closure.walls.size() && !known; m += 2) {
        known = (closure.walls[m] == a && closure.walls[m + 1] == b) || (closure.walls[m] == b && closure.walls[m + 1] == a);
      }
      if (!known && a != b) {
        closure.walls.push_back(a);
        closure.walls.push_back(b);
      }
    }
  } else {
    for (const std::size_t i : named) {
      if (std::find(closure.walls.begin(), closure.walls.end(), walls[i]) == closure.walls.end()) {
        closure.walls.push_back(walls[i]);
      }
    }
  }
  return closure;
}

// The places of a taper's error: the middles of the near cap's edges, of
// the walls named (all of them where none is).
std::vector<ErrorPlace> taper_places(const Shape& solid, const std::vector<bool>& leaned, const gp_Pln& neutral,
                                     const gp_Dir& pull, const std::vector<std::string>& walls) {
  std::vector<ErrorPlace> places;
  try {
    OCC_CATCH_SIGNALS
    const int near = near_cap_of(solid, leaned, neutral, pull);
    if (near < 0) {
      return places;
    }
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
    TopExp::MapShapesAndUniqueAncestors(solid.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
    for (TopExp_Explorer e(solid.face(near), TopAbs_EDGE); e.More() && places.size() < 32; e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      bool named = walls.empty();
      const int index = faces_of.FindIndex(edge);
      if (!named && index > 0) {
        for (const TopoDS_Shape& face : faces_of.FindFromIndex(index)) {
          const int f = solid.face_index(face);
          if (f >= 0 && f != near) {
            for (const std::string& name : solid.face_names(f)) {
              named = named || std::find(walls.begin(), walls.end(), name) != walls.end();
            }
          }
        }
      }
      if (named) {
        const BRepAdaptor_Curve curve(edge);
        places.push_back(point_place(curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()))));
      }
    }
  } catch (const Standard_Failure&) {
    // (The places found so far: an error's places never fail it.)
  }
  return places;
}

// The error of a taper the draft could not build (placed_error: mitcad#1851,
// no names in the words): where and how it closes the profile when it does
// within the extrusion, else the kernel's own failure with what was asked;
// the walls' names and the kernel's text in the detail only, the profile's
// edges as places. Both messages start "the taper failed", by which the
// .f3d import knows a kernel failure (core/import-replay kernel_failure),
// and are listed in core/model-base (KernelError::taper_not_leaned,
// taper_not_resolved) for the translations. `known`: taper_closure's
// answer for these walls when the caller has worked it out already
// (mitcad#4915: it costs up to some 70 offsets of the profile), else null.
std::string taper_failure(const Shape& solid, const std::vector<bool>& leaned, const gp_Pln& neutral,
                          const gp_Dir& pull, double angle, const std::string& kernel,
                          const std::optional<TaperClosure>* known = nullptr) {
  double height = 0.0;
  for (TopExp_Explorer v(solid.occt(), TopAbs_VERTEX); v.More(); v.Next()) {
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
    height = std::max(height, gp_Vec(neutral.Location(), p).Dot(gp_Vec(pull)));
  }
  const std::string degrees = number_text(std::abs(angle) * 180.0 / 3.14159265358979323846);
  std::optional<TaperClosure> closure;
  if (known != nullptr) {
    closure = *known;
  } else {
    try {
      OCC_CATCH_SIGNALS
      closure = taper_closure(solid, leaned, neutral, pull, angle);
    } catch (const Cancelled&) {
      throw;
    } catch (...) {
      closure.reset();
    }
  }
  taper_trace("explanation: its words and places");
  if (!closure || closure->walls.empty()) {
    const std::string said = "the taper failed: the geometry kernel could not lean the profile's walls by " +
                             degrees + " degrees over " + number_text(height) + " mm";
    return placed_error(said, said + " (" + kernel + ")", taper_places(solid, leaned, neutral, pull, {}));
  }
  std::string walls;
  if (closure->meet) {
    // "A and B", "A and B; C and D", up to three pairs.
    const std::size_t pairs = closure->walls.size() / 2;
    for (std::size_t k = 0; k < pairs && k < 3; ++k) {
      walls += (k == 0 ? "" : "; ") + closure->walls[2 * k] + " and " + closure->walls[2 * k + 1];
    }
    if (pairs > 3) {
      walls += "; and " + std::to_string(pairs - 3) + (pairs == 4 ? " more pair" : " more pairs");
    }
  } else {
    for (std::size_t i = 0; i < closure->walls.size() && i < 4; ++i) {
      walls += (i == 0 ? "" : i + 1 == closure->walls.size() ? " and " : ", ") + closure->walls[i];
    }
    if (closure->walls.size() > 4) {
      walls += " and " + std::to_string(closure->walls.size() - 4) + " more";
    }
  }
  const std::string where = number_text(closure->at) + " mm from the sketch plane, before the extrusion's end " +
                            number_text(height) + " mm from it";
  const std::string outcome =
      angle < 0.0 ? "the taper closes the profile there" : "the widening taper makes the profile overlap itself there";
  const std::string said = "the taper failed: leaning by " + degrees +
                           " degrees changes the profile's shape " + number_text(closure->at) +
                           " mm from the sketch plane, before the extrusion's end " + number_text(height) +
                           " mm from it, and the geometry kernel could not build that";
  std::string detail;
  if (closure->meet) {
    detail = "the taper failed: leaning by " + degrees + " degrees, the walls " + walls + ", " +
             number_text(closure->gap) + " mm apart in the profile, meet " + where + ": " + outcome;
  } else {
    detail = "the taper failed: leaning by " + degrees + " degrees, " +
             (closure->walls.size() == 1 ? "the wall " : "the walls ") + walls + " shrink" +
             (closure->walls.size() == 1 ? "s" : "") + " to nothing " + where + ": " + outcome;
  }
  return placed_error(said, detail + " (" + kernel + ")", taper_places(solid, leaned, neutral, pull, closure->walls));
}

// A point in the plane across the pull.
struct Flat {
  double x = 0.0;
  double y = 0.0;
};

double cross_of(const Flat& o, const Flat& a, const Flat& b) {
  return (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
}

double to_segment(const Flat& p, const Flat& a, const Flat& b) {
  const double dx = b.x - a.x;
  const double dy = b.y - a.y;
  const double square = dx * dx + dy * dy;
  const double t = square > 0.0 ? std::clamp(((p.x - a.x) * dx + (p.y - a.y) * dy) / square, 0.0, 1.0) : 0.0;
  return std::hypot(p.x - (a.x + t * dx), p.y - (a.y + t * dy));
}

// Whether the segments ab and cd neither cross nor come within `gap`.
bool segments_apart(const Flat& a, const Flat& b, const Flat& c, const Flat& d, double gap) {
  const double c1 = cross_of(a, b, c);
  const double c2 = cross_of(a, b, d);
  const double c3 = cross_of(c, d, a);
  const double c4 = cross_of(c, d, b);
  if (((c1 > 0.0 && c2 < 0.0) || (c1 < 0.0 && c2 > 0.0)) && ((c3 > 0.0 && c4 < 0.0) || (c3 < 0.0 && c4 > 0.0))) {
    return false;
  }
  return std::min({to_segment(a, c, d), to_segment(b, c, d), to_segment(c, a, b), to_segment(d, a, b)}) > gap;
}

// The taper of a prism of lines built from the leaned planes themselves
// (mitcad#1483): each corner of the near cap runs up the line where the
// leaned planes of its two sides meet, so the far cap is the near cap's
// loop offset by height * tan(angle) with mitred corners, and each side is
// the quadrilateral between a line of the one and of the other. OCCT's draft
// can build such a prism invalid although nothing closes: a band of 52 short
// lines, nearly in line at its corners, came out invalid from 5 degrees on.
// Null unless the solid is the prism of one loop of lines on the neutral
// plane between two caps across the pull, and the loop stays a simple
// polygon all the way up, no line shrinking to nothing or turning round: a
// taper that closes or folds the profile stays the draft's, and is
// explained by taper_failure.
ShapePtr planar_taper(const Shape& solid, const std::vector<bool>& leaned, const gp_Pln& neutral,
                      const gp_Dir& pull, double angle) {
  const int near = near_cap_of(solid, leaned, neutral, pull);
  if (near < 0) {
    return nullptr;
  }
  const TopoDS_Face& cap = solid.face(near);
  int loops = 0;
  for (TopExp_Explorer w(cap, TopAbs_WIRE); w.More(); w.Next()) {
    ++loops;
  }
  const TopoDS_Wire outer = BRepTools::OuterWire(cap);
  if (loops != 1 || outer.IsNull()) {
    return nullptr;
  }
  const gp_XYZ origin = neutral.Location().XYZ();
  const gp_XYZ along = pull.XYZ();
  const double scale = std::max(1.0, diagonal(bounds_of(solid.occt())));
  const double tolerance = 1.0e-7 * scale;
  // The far cap across the pull; every other face a plane along it.
  int far_cap = -1;
  int sides = 0;
  for (int i = 0; i < solid.face_count(); ++i) {
    if (i == near) {
      continue;
    }
    const BRepAdaptor_Surface surface(solid.face(i));
    if (surface.GetType() != GeomAbs_Plane) {
      return nullptr;
    }
    const double across = std::abs(surface.Plane().Axis().Direction().XYZ().Dot(along));
    if (leaned[static_cast<std::size_t>(i)]) {
      if (across > 1.0e-9) {
        return nullptr;
      }
      ++sides;
    } else {
      if (far_cap >= 0 || std::abs(across - 1.0) > 1.0e-9) {
        return nullptr;
      }
      far_cap = i;
    }
  }
  if (far_cap < 0 || sides < 3) {
    return nullptr;
  }
  const double height = (BRepAdaptor_Surface(solid.face(far_cap)).Plane().Location().XYZ() - origin).Dot(along);
  if (!(height > tolerance)) {
    return nullptr;
  }
  // The near cap's corners in the loop's order, and the side each line
  // from a corner to the next one bounds.
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(solid.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  std::vector<gp_XYZ> corners;
  std::vector<int> walls;
  for (BRepTools_WireExplorer e(outer, cap); e.More(); e.Next()) {
    const TopoDS_Edge& edge = e.Current();
    if (BRep_Tool::Degenerated(edge) || BRepAdaptor_Curve(edge).GetType() != GeomAbs_Line) {
      return nullptr;
    }
    int wall = -1;
    const int index = faces_of.FindIndex(edge);
    if (index > 0) {
      for (const TopoDS_Shape& face : faces_of.FindFromIndex(index)) {
        const int f = solid.face_index(face);
        if (f >= 0 && f != near && leaned[static_cast<std::size_t>(f)]) {
          wall = f;
        }
      }
    }
    if (wall < 0) {
      return nullptr;
    }
    corners.push_back(BRep_Tool::Pnt(e.CurrentVertex()).XYZ());
    walls.push_back(wall);
  }
  const std::size_t count = corners.size();
  std::vector<int> distinct = walls;
  std::sort(distinct.begin(), distinct.end());
  if (count < 3 || static_cast<int>(count) != sides ||
      std::adjacent_find(distinct.begin(), distinct.end()) != distinct.end()) {
    return nullptr;
  }
  const gp_Ax3 frame(neutral.Location(), pull);
  const gp_XYZ ex = frame.XDirection().XYZ();
  const gp_XYZ ey = frame.YDirection().XYZ();
  const auto flat = [&](const gp_XYZ& p) { return Flat{(p - origin).Dot(ex), (p - origin).Dot(ey)}; };
  std::vector<Flat> base(count);
  double twice = 0.0;
  for (std::size_t k = 0; k < count; ++k) {
    base[k] = flat(corners[k]);
  }
  for (std::size_t k = 0; k < count; ++k) {
    twice += cross_of(Flat{}, base[k], base[(k + 1) % count]);
  }
  if (!(std::abs(twice) > tolerance * scale)) {
    return nullptr;
  }
  // The loop counter-clockwise about the pull, or not: the outward normal
  // of each line, and the way each corner runs as its sides lean out by
  // one (along the sum of its sides' normals, (n1 + n2) / (1 + n1.n2)).
  const double sense = twice > 0.0 ? 1.0 : -1.0;
  std::vector<gp_XYZ> normals(count);
  for (std::size_t k = 0; k < count; ++k) {
    const gp_XYZ line = corners[(k + 1) % count] - corners[k];
    if (!(line.Modulus() > tolerance)) {
      return nullptr;
    }
    normals[k] = line.Crossed(along).Normalized() * sense;
  }
  std::vector<gp_XYZ> mitres(count);
  for (std::size_t k = 0; k < count; ++k) {
    const gp_XYZ& before = normals[(k + count - 1) % count];
    const gp_XYZ& after = normals[k];
    const double turn = 1.0 + before.Dot(after);
    if (!(turn > 1.0e-6)) {
      return nullptr;
    }
    mitres[k] = (before + after) / turn;
  }
  const double slope = std::tan(angle);
  const auto at = [&](const std::size_t k, const double s) {
    return corners[k] + along * s + mitres[k] * (s * slope);
  };
  // The loop at heights up the prism: every line keeping its way and some
  // length, lines not next to each other apart, the area on the same side.
  constexpr int kSteps = 16;
  std::vector<Flat> loop(count);
  for (int step = 1; step <= kSteps; ++step) {
    const double s = height * step / kSteps;
    for (std::size_t k = 0; k < count; ++k) {
      loop[k] = flat(at(k, s));
    }
    double area = 0.0;
    for (std::size_t k = 0; k < count; ++k) {
      const std::size_t next = (k + 1) % count;
      area += cross_of(Flat{}, loop[k], loop[next]);
      const double dx = base[next].x - base[k].x;
      const double dy = base[next].y - base[k].y;
      const double along_line = (loop[next].x - loop[k].x) * dx + (loop[next].y - loop[k].y) * dy;
      if (!(along_line > tolerance * std::hypot(dx, dy))) {
        return nullptr;
      }
    }
    if (!(area * sense > tolerance * scale)) {
      return nullptr;
    }
    for (std::size_t i = 0; i < count; ++i) {
      for (std::size_t j = i + 2; j < count; ++j) {
        // (The last line and the first meet at the first corner.)
        if (i == 0 && j + 1 == count) {
          continue;
        }
        if (!segments_apart(loop[i], loop[i + 1], loop[j], loop[(j + 1) % count], tolerance)) {
          return nullptr;
        }
      }
    }
  }
  // The caps and the sides as planar polygons on the shared corners, sewn.
  struct Piece {
    std::vector<gp_Pnt> outline;
    int from;
  };
  std::vector<gp_Pnt> low(count);
  std::vector<gp_Pnt> high(count);
  for (std::size_t k = 0; k < count; ++k) {
    low[k] = gp_Pnt(corners[k]);
    high[k] = gp_Pnt(at(k, height));
  }
  std::vector<Piece> pieces;
  pieces.push_back({low, near});
  pieces.push_back({high, far_cap});
  for (std::size_t k = 0; k < count; ++k) {
    const std::size_t next = (k + 1) % count;
    pieces.push_back({{low[k], low[next], high[next], high[k]}, walls[k]});
  }
  BRepBuilderAPI_Sewing sewing(Precision::Confusion());
  std::vector<TopoDS_Face> faces;
  for (const Piece& piece : pieces) {
    BRepBuilderAPI_MakePolygon outline;
    for (const gp_Pnt& p : piece.outline) {
      outline.Add(p);
    }
    outline.Close();
    if (!outline.IsDone()) {
      return nullptr;
    }
    BRepBuilderAPI_MakeFace face(outline.Wire(), true);
    if (!face.IsDone()) {
      return nullptr;
    }
    faces.push_back(face.Face());
    sewing.Add(face.Face());
  }
  sewing.Perform();
  TopoDS_Shell shell;
  int shells = 0;
  for (TopExp_Explorer it(sewing.SewedShape(), TopAbs_SHELL); it.More(); it.Next(), ++shells) {
    shell = TopoDS::Shell(it.Current());
  }
  if (shells != 1 || !BRep_Tool::IsClosed(shell)) {
    return nullptr;
  }
  BRepBuilderAPI_MakeSolid make(shell);
  if (!make.IsDone()) {
    return nullptr;
  }
  TopoDS_Solid made = make.Solid();
  if (!BRepLib::OrientClosedSolid(made)) {
    return nullptr;
  }
  FaceNamer namer(made);
  for (std::size_t i = 0; i < pieces.size(); ++i) {
    const TopoDS_Shape image = sewing.IsModified(faces[i]) ? sewing.Modified(faces[i]) : faces[i];
    for (const std::string& name : solid.face_names(pieces[i].from)) {
      namer.add(image, name);
    }
  }
  return namer.shape();
}

// planar_taper's solid where it builds one and the checker finds it valid.
ShapePtr valid_planar_taper(const Shape& solid, const std::vector<bool>& leaned, const gp_Pln& neutral,
                            const gp_Dir& pull, double angle) {
  ShapePtr built;
  try {
    OCC_CATCH_SIGNALS
    built = planar_taper(solid, leaned, neutral, pull, angle);
  } catch (const Standard_Failure&) {
    return nullptr;
  }
  return built && !built->occt().IsNull() && is_valid(built->occt()) ? built : nullptr;
}

// Whether the walls of a valid draft meet or vanish within the extrusion
// (up to its far end included; mitcad#1851): the draft then leans them
// through each other, which the checker does not see.
bool event_inside(const Shape& solid, const std::vector<bool>& leaned, const gp_Pln& neutral, const gp_Dir& pull,
                  double angle) {
  std::optional<TaperClosure> closure;
  try {
    OCC_CATCH_SIGNALS
    closure = taper_closure(solid, leaned, neutral, pull, angle, 1.0 + 1.0e-6);
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    return false;
  }
  return closure && !closure->walls.empty();
}

// A curve of the near cap moved in its plane (edge_vanishes_on_the_way): a
// line through `point` along the unit `along`, or a circle about `centre`.
struct MovedCurve {
  bool line = true;
  gp_XY point;
  gp_XY along;
  gp_XY centre;
  double radius = 0.0;
};

// Where two moved curves meet: none, one point or two.
std::vector<gp_XY> crossings_of(const MovedCurve& p, const MovedCurve& q) {
  if (p.line && q.line) {
    const double cross = p.along.Crossed(q.along);
    if (std::abs(cross) < 1.0e-12) {
      return {};
    }
    const double u = (q.point - p.point).Crossed(q.along) / cross;
    return {p.point + p.along * u};
  }
  if (!p.line && !q.line) {
    const gp_XY between = q.centre - p.centre;
    const double distance = between.Modulus();
    if (distance < 1.0e-12) {
      return {};
    }
    const double a = (p.radius * p.radius - q.radius * q.radius + distance * distance) / (2.0 * distance);
    const double h2 = p.radius * p.radius - a * a;
    if (h2 < 0.0) {
      return {};
    }
    const gp_XY axis = between / distance;
    const gp_XY across(-axis.Y(), axis.X());
    const gp_XY foot = p.centre + axis * a;
    const double h = std::sqrt(h2);
    return {foot + across * h, foot - across * h};
  }
  const MovedCurve& line = p.line ? p : q;
  const MovedCurve& circle = p.line ? q : p;
  const gp_XY relative = line.point - circle.centre;
  const double b = line.along.Dot(relative);
  const double c = relative.SquareModulus() - circle.radius * circle.radius;
  const double discriminant = b * b - c;
  if (discriminant < 0.0) {
    return {};
  }
  const double root = std::sqrt(discriminant);
  return {line.point + line.along * (-b + root), line.point + line.along * (-b - root)};
}

// Whether an edge of the near cap shrinks to nothing between its two
// neighbours as the walls lean by `angle` up to the far end (mitcad#4778):
// the cap's lines and circles moved out of the material by t tan(angle) at
// height t, in the cap's plane, each corner followed (64 steps) where the
// moved curves of its two edges meet; a line whose length or an arc whose
// angle runs through zero vanished. Looked at without the geometry
// kernel's offset (whose check, event_inside, runs where a draft's caps
// changed: on every taper it once crashed a run, mitcad#1851), so that a
// taper whose walls run past their meeting is resolved and not given to
// the draft, which may never return there (a 5 mm tapered Cut leaning
// 30 degrees in, of a region of a circle less two circles and a line: the
// circle's arc between the two cut-out circles, 0.98 mm long, vanishes
// 1.1 mm up, and the draft ran for over 40 minutes). True also where the
// moved curves of a corner stop meeting (a notch that closes); false for a
// cap with curves other than lines and circles, and where only walls not
// next to each other meet: those go to the draft as before.
bool edge_vanishes_on_the_way(const Shape& solid, int near, const gp_Pln& neutral, const gp_Dir& pull,
                              double angle) {
  if (near < 0 || near >= solid.face_count() || std::abs(angle) < 1.0e-12) {
    return false;
  }
  try {
    OCC_CATCH_SIGNALS
    const TopoDS_Face cap = TopoDS::Face(solid.face(near).Oriented(TopAbs_FORWARD));
    const BRepAdaptor_Surface plane(cap);
    if (plane.GetType() != GeomAbs_Plane) {
      return false;
    }
    const gp_Ax3 frame = plane.Plane().Position();
    const gp_XYZ origin = frame.Location().XYZ();
    const gp_XYZ x_axis = frame.XDirection().XYZ();
    const gp_XYZ y_axis = frame.YDirection().XYZ();
    const auto flat = [&](const gp_Pnt& p) {
      const gp_XYZ v = p.XYZ() - origin;
      return gp_XY(v.Dot(x_axis), v.Dot(y_axis));
    };
    double height = 0.0;
    for (TopExp_Explorer v(solid.occt(), TopAbs_VERTEX); v.More(); v.Next()) {
      const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
      height = std::max(height, gp_Vec(neutral.Location(), p).Dot(gp_Vec(pull)));
    }
    const double scale = std::max(1.0, diagonal(bounds_of(solid.occt())));
    const double tolerance = 1.0e-9 * scale;
    // How far the walls move out of the material at the far end (into it
    // where negative).
    const double far = height * std::tan(angle);
    if (!(height > tolerance) || !(std::abs(far) > tolerance)) {
      return false;
    }
    const double step = std::max(1.0e-6, 1.0e-6 * scale);

    // An edge of the cap as the loop runs, the material on one side.
    struct FlatEdge {
      bool line = true;
      gp_XY start;
      gp_XY end;
      gp_XY along;        // a line's unit direction
      gp_XY out;          // a line's unit normal out of the material
      gp_XY centre;       // a circle's
      double radius = 0.0;
      double grows = 1.0; // +1 where out of the material is away from the centre
      double sense = 1.0; // +1 where the loop runs anticlockwise about the centre
      double span = 0.0;  // an arc's angle
    };
    // The loop's direction at a point of the edge, and out of the material.
    const auto run_at = [](const FlatEdge& edge, const gp_XY& p) {
      if (edge.line) {
        return edge.along;
      }
      gp_XY radial = p - edge.centre;
      radial.Normalize();
      return gp_XY(-radial.Y(), radial.X()) * edge.sense;
    };
    const auto out_at = [](const FlatEdge& edge, const gp_XY& p) {
      if (edge.line) {
        return edge.out;
      }
      gp_XY radial = p - edge.centre;
      radial.Normalize();
      return radial * edge.grows;
    };

    for (TopExp_Explorer w(cap, TopAbs_WIRE); w.More(); w.Next()) {
      std::vector<FlatEdge> loop;
      for (BRepTools_WireExplorer e(TopoDS::Wire(w.Current()), cap); e.More(); e.Next()) {
        const TopoDS_Edge& edge = e.Current();
        if (BRep_Tool::Degenerated(edge)) {
          continue;
        }
        const BRepAdaptor_Curve curve(edge);
        const GeomAbs_CurveType type = curve.GetType();
        if (type != GeomAbs_Line && type != GeomAbs_Circle) {
          return false;
        }
        const bool forward = edge.Orientation() != TopAbs_REVERSED;
        const double first = curve.FirstParameter();
        const double last = curve.LastParameter();
        gp_Pnt middle;
        gp_Vec tangent;
        curve.D1(0.5 * (first + last), middle, tangent);
        gp_XY run(tangent.XYZ().Dot(x_axis), tangent.XYZ().Dot(y_axis));
        if (run.Modulus() < gp::Resolution()) {
          return false;
        }
        run.Normalize();
        if (!forward) {
          run.Reverse();
        }
        // Out of the material: the run's right (the material on its
        // left), else its left (checked with a point just across).
        gp_XY out(run.Y(), -run.X());
        const gp_Pnt probe = middle.Translated(gp_Vec(x_axis * out.X() + y_axis * out.Y()) * step);
        if (BRepClass_FaceClassifier(cap, probe, Precision::Confusion()).State() == TopAbs_IN) {
          out.Reverse();
        }
        FlatEdge item;
        item.start = flat(curve.Value(forward ? first : last));
        item.end = flat(curve.Value(forward ? last : first));
        if (type == GeomAbs_Line) {
          item.line = true;
          item.along = run;
          item.out = out;
        } else {
          const gp_Circ circle = curve.Circle();
          item.line = false;
          item.centre = flat(circle.Location());
          item.radius = circle.Radius();
          const gp_XY radial = flat(middle) - item.centre;
          item.grows = out.Dot(radial) > 0.0 ? 1.0 : -1.0;
          item.sense = radial.Crossed(run) > 0.0 ? 1.0 : -1.0;
          item.span = std::abs(last - first);
        }
        loop.push_back(item);
      }
      const std::size_t count = loop.size();
      if (count < 2) {
        continue;
      }
      // Corner k: where edge k ends and edge k + 1 starts. A tangent
      // corner moves along the edges' common normal.
      std::vector<gp_XY> start_corner(count);
      std::vector<gp_XY> corner(count);
      std::vector<bool> tangent_corner(count);
      std::vector<gp_XY> corner_out(count);
      std::vector<double> sizes(count);
      for (std::size_t k = 0; k < count; ++k) {
        const FlatEdge& before = loop[k];
        const FlatEdge& after = loop[(k + 1) % count];
        const gp_XY t1 = run_at(before, before.end);
        const gp_XY t2 = run_at(after, after.start);
        start_corner[k] = before.end;
        corner[k] = before.end;
        tangent_corner[k] = std::abs(t1.Crossed(t2)) < 1.0e-6 && t1.Dot(t2) > 0.0;
        corner_out[k] = out_at(before, before.end);
        sizes[k] = before.line ? (before.end - before.start).Dot(before.along) : before.span;
      }
      constexpr int kSteps = 64;
      std::vector<MovedCurve> moved(count);
      for (int s = 1; s <= kSteps; ++s) {
        const double d = far * s / kSteps;
        for (std::size_t k = 0; k < count; ++k) {
          const FlatEdge& edge = loop[k];
          MovedCurve& m = moved[k];
          m.line = edge.line;
          if (edge.line) {
            m.point = edge.start + edge.out * d;
            m.along = edge.along;
          } else {
            m.centre = edge.centre;
            m.radius = edge.radius + edge.grows * d;
            if (!(m.radius > tolerance)) {
              return true; // an arc shrinks to nothing
            }
          }
        }
        for (std::size_t k = 0; k < count; ++k) {
          if (tangent_corner[k]) {
            corner[k] = start_corner[k] + corner_out[k] * d;
            continue;
          }
          const std::vector<gp_XY> found = crossings_of(moved[k], moved[(k + 1) % count]);
          if (found.empty()) {
            return true; // the corner's curves part
          }
          const gp_XY* nearest = &found.front();
          for (const gp_XY& p : found) {
            if ((p - corner[k]).SquareModulus() < (*nearest - corner[k]).SquareModulus()) {
              nearest = &p;
            }
          }
          corner[k] = *nearest;
        }
        for (std::size_t i = 0; i < count; ++i) {
          const FlatEdge& edge = loop[i];
          const gp_XY& from = corner[(i + count - 1) % count];
          const gp_XY& to = corner[i];
          if (edge.line) {
            if (!((to - from).Dot(edge.along) > tolerance)) {
              return true;
            }
            continue;
          }
          // The arc's angle, followed from the step before.
          const gp_XY a = from - edge.centre;
          const gp_XY b = to - edge.centre;
          double turned = std::atan2(a.Crossed(b), a.Dot(b)) * edge.sense;
          constexpr double kTurn = 2.0 * 3.14159265358979323846;
          while (turned - sizes[i] > 0.5 * kTurn) {
            turned -= kTurn;
          }
          while (sizes[i] - turned > 0.5 * kTurn) {
            turned += kTurn;
          }
          if (!(turned * moved[i].radius > tolerance)) {
            return true;
          }
          sizes[i] = turned;
        }
      }
    }
  } catch (const Standard_Failure&) {
    return false;
  }
  return false;
}

// Whether walls not next to each other meet across the profile on the way
// up (mitcad#4825): a neck that a narrowing taper closes, a slot or a hole
// that a widening one closes, a hole's wall and the outline's (or another
// hole's) that a narrowing one brings together. Each edge of the near cap
// is sampled at most a quarter of the far end's offset apart; a sample
// moves with its wall, along the edge's normal out of the material (into
// it for a narrowing taper), by t tan(angle) at the height t. Two samples
// of walls that face each other (their ways of moving at least 120 degrees
// apart, each moving towards the other) have both passed the other's front
// at the offset max((q - p).m_p, (p - q).m_q) / (1 - m_p.m_q) (half their
// distance for walls straight across): the walls meet there where the two
// samples then lie within their spacings of each other, and the offset is
// at most the far end's (2 per cent to spare). Looked at without the
// geometry kernel's offset, as edge_vanishes_on_the_way, so that a taper
// whose walls meet is resolved and not given to the draft, which leans
// them through each other and may not return; the offset check
// (event_inside) then says whether they do meet. Walls next to each other
// are not paired (they meet at their corner, which moves), nor samples of
// one line; samples of one circle are (a hole that a widening taper
// closes).
//
// Walls that meet only at a corner's mitre (mitcad#5144: a neck between
// the tips of two notches, a notch's tip and the wall it points at) are
// seen from the corners where the walls open away from the way they move
// (a notch's tip under a narrowing taper, an outline's corner under a
// widening one): such a corner's mitre runs ahead of its walls, along
// the bisector by the offset over the sine of half the corner's angle
// (the sum of its walls' ways over 1 plus their dot), and its walls do
// not follow it sideways. Each is compared with every line of the cap not
// next to it, moved between its own moved corners: the mitre reaches the
// moved line at the offset (c - a).n / (1 - v.n) (c the corner, v its
// mitre's way, a a point of the line, n its way), and meets it where the
// mitre then lies between the line's moved ends (a facing notch's tip is
// one of them); with other curves, it meets a sample's moved tangent
// within the sample's spacing. The offset is at most the far end's (2 per
// cent to spare). A moved loop that runs through itself so has had an
// event at that offset or before, which the offset check then confirms.
// Mitres of corners with an arc follow the arc's tangent there (first
// order), so an arc's tip facing another arc's tip is seen as closely as
// the samples' spacing.
bool walls_meet_across(const Shape& solid, int near, const gp_Pln& neutral, const gp_Dir& pull, double angle) {
  if (near < 0 || near >= solid.face_count() || std::abs(angle) < 1.0e-12) {
    return false;
  }
  try {
    OCC_CATCH_SIGNALS
    const TopoDS_Face cap = TopoDS::Face(solid.face(near).Oriented(TopAbs_FORWARD));
    const BRepAdaptor_Surface plane(cap);
    if (plane.GetType() != GeomAbs_Plane) {
      return false;
    }
    const gp_Ax3 frame = plane.Plane().Position();
    const gp_XYZ origin = frame.Location().XYZ();
    const gp_XYZ x_axis = frame.XDirection().XYZ();
    const gp_XYZ y_axis = frame.YDirection().XYZ();
    const auto flat = [&](const gp_Pnt& p) {
      const gp_XYZ v = p.XYZ() - origin;
      return gp_XY(v.Dot(x_axis), v.Dot(y_axis));
    };
    double height = 0.0;
    for (TopExp_Explorer v(solid.occt(), TopAbs_VERTEX); v.More(); v.Next()) {
      const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
      height = std::max(height, gp_Vec(neutral.Location(), p).Dot(gp_Vec(pull)));
    }
    const double scale = std::max(1.0, diagonal(bounds_of(solid.occt())));
    const double tolerance = 1.0e-9 * scale;
    // How far the walls move at the far end: out of the material where
    // positive, into it where negative.
    const double far = height * std::tan(angle);
    const double reach = std::abs(far);
    if (!(height > tolerance) || !(reach > tolerance)) {
      return false;
    }
    const double way = far > 0.0 ? 1.0 : -1.0;
    const double step = std::max(1.0e-6, 1.0e-6 * scale);

    // The cap's edges: where each lies in its loop, and whether it is a
    // circle (whose samples may face each other).
    struct CapEdge {
      TopoDS_Edge edge;
      int loop = 0;
      int at = 0;   // its place in the loop
      int count = 0; // the loop's edges
      bool circle = false;
      double length = 0.0;
    };
    std::vector<CapEdge> edges;
    int loop_index = 0;
    for (TopExp_Explorer w(cap, TopAbs_WIRE); w.More(); w.Next(), ++loop_index) {
      std::vector<CapEdge> loop;
      for (BRepTools_WireExplorer e(TopoDS::Wire(w.Current()), cap); e.More(); e.Next()) {
        if (BRep_Tool::Degenerated(e.Current())) {
          continue;
        }
        CapEdge item;
        item.edge = e.Current();
        item.loop = loop_index;
        item.at = static_cast<int>(loop.size());
        const BRepAdaptor_Curve curve(item.edge);
        item.circle = curve.GetType() == GeomAbs_Circle;
        // Its length from 32 chords (the samples' spacing only).
        constexpr int kChords = 32;
        const double first = curve.FirstParameter();
        const double last = curve.LastParameter();
        gp_Pnt before = curve.Value(first);
        for (int i = 1; i <= kChords; ++i) {
          const gp_Pnt here = curve.Value(first + (last - first) * i / kChords);
          item.length += before.Distance(here);
          before = here;
        }
        loop.push_back(item);
      }
      for (CapEdge& item : loop) {
        item.count = static_cast<int>(loop.size());
      }
      edges.insert(edges.end(), loop.begin(), loop.end());
    }
    if (edges.empty()) {
      return false;
    }
    // The samples' spacing: a quarter of the far end's offset, wider where
    // that would make more than kMostSamples.
    constexpr double kMostSamples = 20000.0;
    double spacing = 0.25 * reach;
    double total = 0.0;
    for (const CapEdge& item : edges) {
      total += item.length / spacing + 2.0;
    }
    if (total > kMostSamples) {
      spacing *= total / kMostSamples;
    }

    struct Sample {
      gp_XY at;
      gp_XY move; // the unit way its wall moves
      double spacing = 0.0;
      int edge = 0;
    };
    std::vector<Sample> samples;
    // Each edge's ends as its loop runs (mitcad#5144): where it starts and
    // ends, its unit direction and the unit way it moves there (a line's
    // are the same all along). Not usable where its tangent vanishes at an
    // end.
    struct EdgeEnds {
      bool line = false;
      bool usable = true;
      gp_XY start;
      gp_XY end;
      gp_XY run_start;
      gp_XY run_end;
      gp_XY move_start;
      gp_XY move_end;
    };
    std::vector<EdgeEnds> ends(edges.size());
    double widest = 0.0;
    for (std::size_t index = 0; index < edges.size(); ++index) {
      const CapEdge& item = edges[index];
      const BRepAdaptor_Curve curve(item.edge);
      const bool forward = item.edge.Orientation() != TopAbs_REVERSED;
      const double first = curve.FirstParameter();
      const double last = curve.LastParameter();
      // The material's side of the edge, from a point just across its
      // middle: out of it on the run's right, else on its left.
      gp_Pnt middle;
      gp_Vec tangent;
      curve.D1(0.5 * (first + last), middle, tangent);
      gp_XY run(tangent.XYZ().Dot(x_axis), tangent.XYZ().Dot(y_axis));
      if (run.Modulus() < gp::Resolution()) {
        return false;
      }
      run.Normalize();
      if (!forward) {
        run.Reverse();
      }
      gp_XY out(run.Y(), -run.X());
      const gp_Pnt probe = middle.Translated(gp_Vec(x_axis * out.X() + y_axis * out.Y()) * step);
      const double right = BRepClass_FaceClassifier(cap, probe, Precision::Confusion()).State() == TopAbs_IN
                               ? -1.0
                               : 1.0;
      EdgeEnds& end_of = ends[index];
      end_of.line = curve.GetType() == GeomAbs_Line;
      for (int side = 0; side < 2; ++side) {
        gp_Pnt p;
        gp_Vec d1;
        curve.D1((side == 0) == forward ? first : last, p, d1);
        gp_XY along(d1.XYZ().Dot(x_axis), d1.XYZ().Dot(y_axis));
        if (along.Modulus() < gp::Resolution()) {
          end_of.usable = false;
          continue;
        }
        along.Normalize();
        if (!forward) {
          along.Reverse();
        }
        const gp_XY move = gp_XY(along.Y(), -along.X()) * (right * way);
        if (side == 0) {
          end_of.start = flat(p);
          end_of.run_start = along;
          end_of.move_start = move;
        } else {
          end_of.end = flat(p);
          end_of.run_end = along;
          end_of.move_end = move;
        }
      }
      const int pieces = std::max(1, static_cast<int>(std::ceil(item.length / spacing)));
      const double apart = item.length / pieces;
      widest = std::max(widest, apart);
      for (int i = 0; i <= pieces; ++i) {
        gp_Pnt p;
        gp_Vec d1;
        curve.D1(first + (last - first) * i / pieces, p, d1);
        gp_XY along(d1.XYZ().Dot(x_axis), d1.XYZ().Dot(y_axis));
        if (along.Modulus() < gp::Resolution()) {
          continue;
        }
        along.Normalize();
        if (!forward) {
          along.Reverse();
        }
        Sample sample;
        sample.at = flat(p);
        sample.move = gp_XY(along.Y(), -along.X()) * (right * way);
        sample.spacing = apart;
        sample.edge = static_cast<int>(index);
        samples.push_back(sample);
      }
    }
    // Two edges next to each other in their loop.
    const auto next_to = [&edges](int a, int b) {
      const CapEdge& p = edges[static_cast<std::size_t>(a)];
      const CapEdge& q = edges[static_cast<std::size_t>(b)];
      if (p.loop != q.loop || a == b || p.count < 2) {
        return false;
      }
      const int gap = std::abs(p.at - q.at);
      return gap == 1 || gap == p.count - 1;
    };
    // The pairs that can meet lie at most this far apart (the spacings
    // and both samples' way up to the far end's offset).
    const double window = 2.0 * 1.02 * reach + 2.0 * widest + tolerance;
    std::sort(samples.begin(), samples.end(),
              [](const Sample& a, const Sample& b) { return a.at.X() < b.at.X(); });
    for (std::size_t i = 0; i < samples.size(); ++i) {
      const Sample& p = samples[i];
      for (std::size_t j = i + 1; j < samples.size() && samples[j].at.X() - p.at.X() <= window; ++j) {
        const Sample& q = samples[j];
        if (std::abs(q.at.Y() - p.at.Y()) > window) {
          continue;
        }
        if (p.edge == q.edge ? !edges[static_cast<std::size_t>(p.edge)].circle : next_to(p.edge, q.edge)) {
          continue;
        }
        const double facing = p.move.Dot(q.move);
        if (facing > -0.5) {
          continue;
        }
        const gp_XY between = q.at - p.at;
        const double ahead_p = between.Dot(p.move);
        const double ahead_q = -between.Dot(q.move);
        if (!(ahead_p > tolerance) || !(ahead_q > tolerance)) {
          continue;
        }
        const double offset = std::max(ahead_p, ahead_q) / (1.0 - facing);
        if (offset > 1.02 * reach + tolerance) {
          continue;
        }
        const gp_XY met = (p.at + p.move * offset) - (q.at + q.move * offset);
        if (met.Modulus() <= p.spacing + q.spacing + tolerance) {
          return true;
        }
      }
    }

    // The corners (mitcad#5144, above): corner i where edge i ends and the
    // next edge of its loop starts, its mitre moving by `move` per unit of
    // offset (the sum of the two ways over 1 plus their dot; a tangent
    // corner's is the edges' common way). Not usable at a cusp, whose mitre
    // runs off (the ways nearly opposite), or where an end has no tangent.
    struct Corner {
      gp_XY at;
      gp_XY move;
      bool usable = false;
      bool opens = false; // the walls open away from the way they move
    };
    const auto next_of = [&edges](std::size_t i) {
      const CapEdge& item = edges[i];
      return i - static_cast<std::size_t>(item.at) + static_cast<std::size_t>((item.at + 1) % item.count);
    };
    const auto previous_of = [&edges](std::size_t i) {
      const CapEdge& item = edges[i];
      return i - static_cast<std::size_t>(item.at) +
             static_cast<std::size_t>((item.at + item.count - 1) % item.count);
    };
    std::vector<Corner> corners(edges.size());
    bool any_opens = false;
    for (std::size_t i = 0; i < edges.size(); ++i) {
      if (edges[i].count < 2) {
        continue;
      }
      const EdgeEnds& before = ends[i];
      const EdgeEnds& after = ends[next_of(i)];
      if (!before.usable || !after.usable) {
        continue;
      }
      const double turn = 1.0 + before.move_end.Dot(after.move_start);
      if (!(turn > 1.0e-6)) {
        continue;
      }
      Corner& corner = corners[i];
      corner.at = (before.end + after.start) * 0.5;
      corner.move = (before.move_end + after.move_start) / turn;
      corner.usable = true;
      // Running ahead along the edge before it and back against the one
      // after: a corner whose walls do not follow it.
      corner.opens = corner.move.Dot(before.run_end) > 1.0e-6 && corner.move.Dot(after.run_start) < -1.0e-6;
      any_opens = any_opens || corner.opens;
    }
    if (!any_opens) {
      return false;
    }
    const double slack = 1.0e-6 * scale;
    const double far_offset = 1.02 * reach + tolerance;
    for (std::size_t k = 0; k < corners.size(); ++k) {
      const Corner& tip = corners[k];
      if (!tip.usable || !tip.opens) {
        continue;
      }
      const std::size_t after = next_of(k);
      // How far from the corner what it can meet lies: its mitre's way and
      // a wall's up to the far end's offset, and a sample's spacing.
      const double range = (tip.move.Modulus() + 1.0) * far_offset + widest + slack;
      // Where the mitre reaches a wall moving along `move` through `at`.
      const auto reaches = [&](const gp_XY& at, const gp_XY& move) -> std::optional<double> {
        const double ahead = (tip.at - at).Dot(move);
        const double closing = 1.0 - tip.move.Dot(move);
        if (!(ahead > tolerance) || !(closing > 1.0e-9)) {
          return std::nullopt;
        }
        const double offset = ahead / closing;
        if (offset > far_offset) {
          return std::nullopt;
        }
        return offset;
      };
      // Lines, moved between their moved corners.
      for (std::size_t w = 0; w < edges.size(); ++w) {
        const EdgeEnds& wall = ends[w];
        if (w == k || w == after || !wall.line || !wall.usable) {
          continue;
        }
        if (tip.at.X() < std::min(wall.start.X(), wall.end.X()) - range ||
            tip.at.X() > std::max(wall.start.X(), wall.end.X()) + range ||
            tip.at.Y() < std::min(wall.start.Y(), wall.end.Y()) - range ||
            tip.at.Y() > std::max(wall.start.Y(), wall.end.Y()) + range) {
          continue;
        }
        const std::optional<double> offset = reaches(wall.start, wall.move_start);
        if (!offset) {
          continue;
        }
        const Corner& from = corners[previous_of(w)];
        const Corner& to = corners[w];
        const gp_XY at = tip.at + tip.move * *offset;
        const gp_XY start = from.usable ? from.at + from.move * *offset : wall.start + wall.move_start * *offset;
        const gp_XY end = to.usable ? to.at + to.move * *offset : wall.end + wall.move_start * *offset;
        const double length = (end - start).Dot(wall.run_start);
        const double along = (at - start).Dot(wall.run_start);
        if (length > tolerance && along >= -slack && along <= length + slack) {
          return true;
        }
      }
      // Other curves: a sample's moved tangent.
      const auto first = std::lower_bound(samples.begin(), samples.end(), tip.at.X() - range,
                                          [](const Sample& s, double x) { return s.at.X() < x; });
      for (auto it = first; it != samples.end() && it->at.X() <= tip.at.X() + range; ++it) {
        const Sample& sample = *it;
        const std::size_t w = static_cast<std::size_t>(sample.edge);
        if (w == k || w == after || ends[w].line || std::abs(sample.at.Y() - tip.at.Y()) > range) {
          continue;
        }
        const std::optional<double> offset = reaches(sample.at, sample.move);
        if (!offset) {
          continue;
        }
        const gp_XY met = (tip.at + tip.move * *offset) - (sample.at + sample.move * *offset);
        if (met.Modulus() <= sample.spacing + tolerance) {
          return true;
        }
      }
    }
  } catch (const Standard_Failure&) {
    return false;
  }
  return false;
}

// Whether the walls of two loops of the near cap meet as a narrowing taper
// leans them by `angle` up to the far end (mitcad#4778): each moves into
// the material by t tan(angle) at height t, so two loops meet where the
// offset reaches half the distance between them (the shortest segment
// between two loops crosses no boundary, so it runs through the material).
// The reported Cut's region was a ring 2.25 mm wide about a hole, less a
// notch and two bites: leaning 30 degrees in, the hole's wall met the
// notch's 0.98 mm up, and the draft of such a profile never returned.
// False for a widening taper (its loops move apart) and for one loop.
bool loops_meet_on_the_way(const Shape& solid, int near, const gp_Pln& neutral, const gp_Dir& pull,
                           double angle) {
  if (near < 0 || near >= solid.face_count() || !(angle < 0.0)) {
    return false;
  }
  try {
    OCC_CATCH_SIGNALS
    std::vector<TopoDS_Wire> wires;
    for (TopExp_Explorer w(solid.face(near), TopAbs_WIRE); w.More(); w.Next()) {
      wires.push_back(TopoDS::Wire(w.Current()));
    }
    if (wires.size() < 2) {
      return false;
    }
    double height = 0.0;
    for (TopExp_Explorer v(solid.occt(), TopAbs_VERTEX); v.More(); v.Next()) {
      const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
      height = std::max(height, gp_Vec(neutral.Location(), p).Dot(gp_Vec(pull)));
    }
    const double reach = 2.0 * height * std::tan(-angle);
    for (std::size_t i = 0; i < wires.size(); ++i) {
      for (std::size_t j = i + 1; j < wires.size(); ++j) {
        BRepExtrema_DistShapeShape distance(wires[i], wires[j]);
        if (distance.IsDone() && distance.Value() <= reach) {
          return true;
        }
      }
    }
  } catch (const Standard_Failure&) {
    return false;
  }
  return false;
}

// With MITCAD_TAPER_TRACE set, a line on stderr as a tapered extrusion
// enters each of its kernel steps, with the seconds since it began
// (mitcad#4778: which step a slow taper is in).
class TaperTrace {
public:
  TaperTrace() : m_on(asked()), m_start(std::chrono::steady_clock::now()) {}

  void step(const char* what) const {
    if (m_on) {
      const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - m_start).count();
      std::fprintf(stderr, "taper-trace: %.3f s: %s\n", seconds, what);
      std::fflush(stderr);
    }
  }

private:
  // Whether MITCAD_TAPER_TRACE is set.
  static bool asked() {
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_TAPER_TRACE") != 0 || value == nullptr) {
      return false;
    }
    std::free(value);
    return true;
#else
    return std::getenv("MITCAD_TAPER_TRACE") != nullptr;
#endif
  }

  bool m_on;
  std::chrono::steady_clock::time_point m_start;
};

// What stops work done beside another in case the other's result is not
// enough (mitcad#5043): the caller's cancel request, and stop() once the
// other's result makes this work's unneeded. Once it says yes it keeps
// saying so.
class StopBeside final : public CancelSource {
public:
  explicit StopBeside(const CancelSource* outer) : m_outer(outer) {}

  void stop() noexcept { m_stopped.store(true); }
  bool stopped() const noexcept { return m_stopped.load(); }
  bool cancel_requested() const noexcept override {
    return m_stopped.load() || (m_outer != nullptr && m_outer->cancel_requested());
  }
  void progressed() const noexcept override {
    if (m_outer != nullptr) {
      m_outer->progressed();
    }
  }

private:
  const CancelSource* m_outer;
  std::atomic<bool> m_stopped{false};
};

} // namespace

ShapePtr tapered(const Shape& solid, const gp_Pln& neutral, const gp_Dir& pull, double angle,
                 const NameList& caps) {
  std::vector<bool> leaned(static_cast<std::size_t>(solid.face_count()), false);
  for (int i = 0; i < solid.face_count(); ++i) {
    const NameList& names = solid.face_names(i);
    leaned[static_cast<std::size_t>(i)] =
        std::none_of(caps.begin(), caps.end(), [&names](const std::string& name) {
          return std::find(names.begin(), names.end(), name) != names.end();
        });
  }
  // A circle or a convex profile the taper closes ends where it closes,
  // as before (tapered_draft takes them first too); so does one of lines
  // and arcs that is the common part of their lines and circles
  // (mitcad#4080).
  const TaperTrace trace;
  trace.step("closing cone");
  if (ShapePtr closed = closing_cone(solid, leaned, neutral, pull, angle)) {
    return closed;
  }
  trace.step("closing taper");
  if (ShapePtr closed = closing_taper(solid, leaned, neutral, pull, angle)) {
    return closed;
  }
  trace.step("closing round taper");
  if (ShapePtr closed = closing_round_taper(solid, leaned, neutral, pull, angle)) {
    return closed;
  }
  // A profile with holes: the draft, else (where it fails, or its walls
  // cross) the outline's taper less the holes'.
  const int near = near_cap_of(solid, leaned, neutral, pull);
  int loops = 0;
  if (near >= 0) {
    for (TopExp_Explorer w(solid.face(near), TopAbs_WIRE); w.More(); w.Next()) {
      ++loops;
    }
  }
  if (near >= 0) {
    // The cap's edges by curve type (0 a line, 1 a circle, as
    // GeomAbs_CurveType) and length.
    std::string line = "near cap, " + std::to_string(loops) + " loop(s), edges:";
    for (TopExp_Explorer e(solid.face(near), TopAbs_EDGE); e.More(); e.Next()) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
      char one[48];
      std::snprintf(one, sizeof one, " %d/%.4f", static_cast<int>(curve.GetType()),
                    GCPnts_AbscissaPoint::Length(curve));
      line += one;
    }
    trace.step(line.c_str());
  }
  // Walls that meet or vanish within the extrusion (mitcad#1851): the
  // taper with its topology events resolved where the draft cannot build
  // it, or builds it only by leaning walls through each other. Null where
  // that fails too; throws when a narrowing taper closes the whole profile
  // before the end (a widening one never does: its failed fuse is null
  // here and explained by taper_failure, mitcad#3055). (Fails soft: any
  // failure but the whole profile closing, which is the person's to fix,
  // keeps today's result or failure.)
  // (Of `solid`, or of a working copy of it, whose faces have the same
  // numbers: the holed path's, beside the outline's taper, mitcad#5043.)
  const auto resolved_of = [&](const Shape& of) -> ShapePtr {
    if (near < 0) {
      return nullptr;
    }
    try {
      OCC_CATCH_SIGNALS
      return resolved_taper(of, leaned, near, neutral, pull, angle);
    } catch (const Cancelled&) {
      throw;
    } catch (const std::invalid_argument&) {
      throw;
    } catch (const std::exception& error) {
      if (std::string(error.what()).find("out of memory") != std::string::npos) {
        throw;
      }
      // (Why, in the trace: mitcad#5995.)
      taper_trace(std::string("resolved taper: rejected: it threw: ") + error.what());
      return nullptr;
    }
  };
  const auto resolved = [&]() -> ShapePtr { return resolved_of(solid); };
  // A valid draft, unless walls meet or vanish within it: then resolved.
  // Only for walls OCCT's draft leans (planes, cylinders, cones): the
  // walls ruled to a spline's or an ellipse's offset (ruled_taper) refuse
  // offsets that cross or vanish themselves, and OCCT's offset of such a
  // profile reports edges without history where nothing closes (a spline
  // arch over three lines kept its six faces only so, cli.f1_taper_curves).
  bool draftable = true;
  for (int i = 0; i < solid.face_count() && draftable; ++i) {
    if (leaned[static_cast<std::size_t>(i)]) {
      const GeomAbs_SurfaceType type = BRepAdaptor_Surface(solid.face(i)).GetType();
      draftable = type == GeomAbs_Plane || type == GeomAbs_Cylinder || type == GeomAbs_Cone;
    }
  }
  // A profile of lines whose walls meet or vanish within the extrusion is
  // built from its moving front, exactly and without a boolean
  // (mitcad#5995: the fuse of a reported outline of 300 lines, whose corner
  // reliefs close just before the far end, took two minutes and failed).
  // Null where nothing meets or vanishes, or the front does not give it:
  // then as below.
  if (draftable && near >= 0) {
    trace.step("front taper");
    if (ShapePtr front = front_taper(solid, leaned, near, neutral, pull, angle)) {
      trace.step("front taper: built");
      return front;
    }
  }
  // The loops and edges of a shape's caps: a draft whose caps keep the
  // prism's has no wall that vanished at the far end, and walls that
  // crossed there would have made its far cap invalid; only a draft whose
  // caps differ is checked with the profile's offset (which costs an
  // offset of the cap and, in OCCT, can fail hard on some profiles).
  const auto cap_counts = [&caps](const Shape& shape) {
    std::pair<int, int> counts{0, 0};
    for (int i = 0; i < shape.face_count(); ++i) {
      const NameList& names = shape.face_names(i);
      if (std::none_of(caps.begin(), caps.end(), [&names](const std::string& name) {
            return std::find(names.begin(), names.end(), name) != names.end();
          })) {
        continue;
      }
      for (TopExp_Explorer w(shape.face(i), TopAbs_WIRE); w.More(); w.Next()) {
        ++counts.first;
      }
      for (TopExp_Explorer e(shape.face(i), TopAbs_EDGE); e.More(); e.Next()) {
        ++counts.second;
      }
    }
    return counts;
  };
  // Whether walls meet or vanish within the extrusion (event_inside) and
  // the taper with its events resolved: each worked out once, before the
  // draft (mitcad#4778, below) or after it (checked).
  std::optional<bool> events_found;
  const auto events_inside = [&]() {
    if (!events_found) {
      trace.step("event check");
      events_found = event_inside(solid, leaned, neutral, pull, angle);
      trace.step(*events_found ? "event check: walls meet or vanish within" : "event check: none");
    }
    return *events_found;
  };
  bool resolved_tried = false;
  ShapePtr resolved_solid;
  const auto resolved_once = [&]() -> ShapePtr {
    if (!resolved_tried) {
      resolved_tried = true;
      trace.step("resolved taper");
      resolved_solid = resolved();
      trace.step(resolved_solid ? "resolved taper: built" : "resolved taper: none");
    }
    return resolved_solid;
  };
  const auto checked = [&](const ShapePtr& drafted) -> ShapePtr {
    if (!draftable || drafted->occt().IsNull() || cap_counts(*drafted) == cap_counts(solid)) {
      return drafted;
    }
    if (events_inside()) {
      if (ShapePtr events = resolved_once()) {
        return events;
      }
    }
    return drafted;
  };
  if (loops < 2) {
    // An edge that shrinks to nothing between its neighbours on the way up
    // (and the offset check agrees): resolved before the draft, which
    // leans the walls past their meeting and may never return there
    // (mitcad#4778: a tapered Cut's preview ran for over 40 minutes). The
    // draft's result in that case was resolved's already where the draft
    // returned (checked, and its failures below); where resolved builds
    // nothing, the draft as before. The same for walls that face each
    // other across the profile and meet on the way up (a neck a narrowing
    // taper closes, a slot a widening one closes, mitcad#4825; the tips of
    // two notches or a notch's tip and the wall it points at, mitcad#5144).
    trace.step(draftable ? "vanishing edge check" : "not draftable");
    const bool vanishes = draftable && near >= 0 && edge_vanishes_on_the_way(solid, near, neutral, pull, angle);
    trace.step(vanishes ? "an edge vanishes on the way" : "no edge vanishes on the way");
    bool across = false;
    if (!vanishes && draftable && near >= 0) {
      trace.step("walls across check");
      across = walls_meet_across(solid, near, neutral, pull, angle);
      trace.step(across ? "walls meet across on the way" : "no walls meet across on the way");
    }
    if ((vanishes || across) && events_inside()) {
      if (ShapePtr events = resolved_once()) {
        return events;
      }
    }
    // (A draft that fails, or whose walls cross into an invalid solid, is
    // resolved, or explained by where the taper closes the profile, when it
    // does; a draft valid or not explained so is as before. A prism of
    // lines that the taper neither closes nor folds is built from its
    // leaned planes where the draft fails or comes out invalid,
    // mitcad#1483.)
    ShapePtr drafted;
    try {
      trace.step("draft");
      drafted = tapered_draft(solid, leaned, neutral, pull, angle);
      trace.step("draft: returned");
    } catch (const Cancelled&) {
      throw;
    } catch (const std::invalid_argument&) {
      // (An arc the taper shrinks to nothing.)
      if (ShapePtr events = resolved_once()) {
        return events;
      }
      throw;
    } catch (const std::runtime_error& error) {
      if (std::string(error.what()).find("out of memory") != std::string::npos) {
        throw;
      }
      trace.step("draft failed: planar taper");
      if (ShapePtr planar = valid_planar_taper(solid, leaned, neutral, pull, angle)) {
        return planar;
      }
      if (ShapePtr events = resolved_once()) {
        return events;
      }
      trace.step("draft failed: the failure explained");
      const std::string why = taper_failure(solid, leaned, neutral, pull, angle, error.what());
      // (What follows the throw, up to the caller's next line, its own
      // step: mitcad#5043.)
      trace.step("draft failed: explained, thrown");
      throw std::runtime_error(why);
    }
    if (!drafted->occt().IsNull() && !is_valid(drafted->occt())) {
      trace.step("draft invalid: planar taper");
      if (ShapePtr planar = valid_planar_taper(solid, leaned, neutral, pull, angle)) {
        return planar;
      }
      if (ShapePtr events = resolved_once()) {
        return events;
      }
      trace.step("draft invalid: where the taper closes the profile");
      std::optional<TaperClosure> closure;
      try {
        OCC_CATCH_SIGNALS
        closure = taper_closure(solid, leaned, neutral, pull, angle);
      } catch (const Cancelled&) {
        throw;
      } catch (...) {
      }
      if (closure && !closure->walls.empty()) {
        // (Explained by the closure just worked out, not worked out again.)
        throw std::runtime_error(
            taper_failure(solid, leaned, neutral, pull, angle, "the taper produced an invalid shape", &closure));
      }
      return drafted;
    }
    return checked(drafted);
  }
  // A holed profile whose loops meet on the way up, or with an edge that
  // vanishes there (the offset check agreeing), skips the draft and goes
  // on as where the draft fails (mitcad#4778: the reported Cut's region was
  // a ring about a hole, whose wall met a notch's, and the draft of it never
  // returned): the outline's taper less the holes', a ring ending in its
  // ridge where its walls meet (mitcad#235), else resolved. The loops'
  // meeting is exact (their distance), so it needs no offset check. So do
  // walls facing each other across the profile or across a hole that meet
  // on the way up (a hole a widening taper closes, a neck within the
  // outline; mitcad#4825; a notch's tip meeting a facing tip or wall,
  // mitcad#5144), the offset check agreeing.
  bool skip_draft = false;
  if (draftable && near >= 0) {
    trace.step("loops and vanishing edge check");
    const bool meet = loops_meet_on_the_way(solid, near, neutral, pull, angle);
    const bool vanishes = !meet && (edge_vanishes_on_the_way(solid, near, neutral, pull, angle) ||
                                    walls_meet_across(solid, near, neutral, pull, angle));
    trace.step(meet       ? "loops meet on the way"
               : vanishes ? "an edge vanishes or walls meet across on the way"
                          : "nothing meets on the way");
    skip_draft = meet || (vanishes && events_inside());
  }
  if (!skip_draft) {
    try {
      trace.step("draft of a holed profile");
      ShapePtr drafted = tapered_draft(solid, leaned, neutral, pull, angle);
      trace.step("draft of a holed profile: returned");
      if (!drafted->occt().IsNull() && is_valid(drafted->occt())) {
        return checked(drafted);
      }
    } catch (const Cancelled&) {
      throw;
    } catch (const std::invalid_argument&) {
    } catch (const std::runtime_error& error) {
      if (std::string(error.what()).find("out of memory") != std::string::npos) {
        throw;
      }
    }
  }
  // The outline's taper less the holes', else resolved, else the outline's
  // failure. The resolved taper is made beside the outline's (mitcad#5043:
  // a reported outline of some 300 segments with 20 holes, whose walls
  // meet near the far end, took about 90 s in each, one after the other,
  // where the outline's own taper failed after its resolved taper failed
  // too), on a working copy of the solid that shares no edge with the
  // outline's prism, and stopped once the outline's taper is built: what
  // is taken is what the two one after the other took, and their errors
  // are thrown as they threw them.
  std::exception_ptr failure;
  ShapePtr holed;
  std::exception_ptr holed_error;
  ShapePtr events;
  std::exception_ptr events_error;
  bool events_made = false;
  {
    trace.step("outline's taper less the holes', the resolved taper beside it");
    ShapePtr copy;
    if (near >= 0) {
      copy = working_copy(solid, true);
    }
    StopBeside stop(cancel_source());
    parallel_jobs(copy ? 2 : 1, [&](const std::size_t k) {
      if (k == 0) {
        try {
          holed = holed_taper(solid, leaned, neutral, pull, angle, caps);
        } catch (...) {
          holed_error = std::current_exception();
        }
        if (holed) {
          stop.stop();
        }
        return;
      }
      if (stop.stopped()) {
        return;
      }
      try {
        const CancelScope scope(stop);
        events = resolved_of(*copy);
        events_made = true;
      } catch (...) {
        events_error = std::current_exception();
      }
    });
    trace.step("outline's taper less the holes' and the resolved taper: done");
  }
  if (holed_error) {
    try {
      std::rethrow_exception(holed_error);
    } catch (const Cancelled&) {
      throw;
    } catch (const std::exception&) {
      failure = holed_error;
    }
  }
  if (holed) {
    return holed;
  }
  if (events_error) {
    std::rethrow_exception(events_error);
  }
  if (!events_made) {
    events = resolved();
  }
  if (events) {
    return events;
  }
  if (failure) {
    std::rethrow_exception(failure);
  }
  throw std::runtime_error(
      taper_failure(solid, leaned, neutral, pull, angle, "the taper failed; the angle may close the profile"));
}

namespace {

// A curve of an edge over the edge's range, placed.
struct RangedCurve {
  occ::handle<Geom_Curve> curve;
  double first = 0.0;
  double last = 0.0;
};

// The edge's 3D curve over its range, with the edge's placement.
RangedCurve curve_of_edge(const TopoDS_Edge& edge) {
  RangedCurve result;
  result.curve = BRep_Tool::Curve(edge, result.first, result.last);
  if (result.curve.IsNull()) {
    throw std::runtime_error("the tapered walls could not be built: a curve of the profile has no geometry");
  }
  return result;
}

// The same curve running the other way.
RangedCurve reversed_curve(const RangedCurve& c) {
  RangedCurve result;
  result.curve = c.curve->Reversed();
  result.first = c.curve->ReversedParameter(c.last);
  result.last = c.curve->ReversedParameter(c.first);
  return result;
}

// The straight piece from `from` to `to` as a B-spline of degree 1 over a
// parameter range of `span`.
occ::handle<Geom_BSplineCurve> straight_piece(const gp_Pnt& from, const gp_Pnt& to, double span) {
  NCollection_Array1<gp_Pnt> poles(1, 2);
  poles.SetValue(1, from);
  poles.SetValue(2, to);
  NCollection_Array1<double> knots(1, 2);
  knots.SetValue(1, 0.0);
  knots.SetValue(2, span);
  NCollection_Array1<int> multiplicities(1, 2);
  multiplicities.SetValue(1, 2);
  multiplicities.SetValue(2, 2);
  return new Geom_BSplineCurve(poles, knots, multiplicities, 1);
}

// The curve as a B-spline over the same parameters: a B-spline or Bezier
// curve segmented, any other (an offset curve, a conic) approximated within
// 1e-7 mm. Null when the approximation does not reach 1e-6 mm.
occ::handle<Geom_BSplineCurve> spline_over(const RangedCurve& c) {
  const occ::handle<Geom_Curve> trimmed = new Geom_TrimmedCurve(c.curve, c.first, c.last);
  const GeomAbs_CurveType type = GeomAdaptor_Curve(c.curve).GetType();
  if (type == GeomAbs_BSplineCurve || type == GeomAbs_BezierCurve) {
    return GeomConvert::CurveToBSplineCurve(trimmed);
  }
  GeomConvert_ApproxCurve approximation(trimmed, Precision::Confusion(), GeomAbs_C1, 1000, 14);
  if (!approximation.HasResult() || approximation.MaxError() > 1.0e-6) {
    return occ::handle<Geom_BSplineCurve>();
  }
  return approximation.Curve();
}

// An edge on the curve between two vertices, whose tolerances grow to the
// curve's ends where these lie a little apart from them (an approximation's
// rounding). Throws when they lie far apart.
TopoDS_Edge edge_between(const RangedCurve& c, const TopoDS_Vertex& from, const TopoDS_Vertex& to,
                         double scale) {
  BRep_Builder builder;
  const std::pair<TopoDS_Vertex, double> ends[2] = {{from, c.first}, {to, c.last}};
  for (const auto& [vertex, at] : ends) {
    const double gap = c.curve->Value(at).Distance(BRep_Tool::Pnt(vertex));
    if (gap > 1.0e-4 * scale) {
      throw std::runtime_error("the tapered walls could not be built: the offset profile does not follow the profile");
    }
    if (gap > BRep_Tool::Tolerance(vertex)) {
      builder.UpdateVertex(vertex, 1.01 * gap + Precision::Confusion());
    }
  }
  BRepBuilderAPI_MakeEdge make(c.curve, from, to, c.first, c.last);
  if (!make.IsDone()) {
    throw std::runtime_error("the tapered walls could not be built: an edge of the offset profile failed");
  }
  return make.Edge();
}

// The taper of a prism whose walls OCCT's draft cannot lean (mitcad#1749):
// the walls of splines, ellipses and offset curves, which the draft
// refuses (it leans planes, cylinders and cones only). The far cap is the
// near cap's loop offset in its plane by d = height * tan(angle): each
// edge's exact offset (OCCT's offset curve, at the edge's own parameters),
// joined at the profile's corners as the leaned planes of a draft meet.
// Where the offsets of two edges cross (a corner the offset turns into the
// profile), both end where they cross (OCCT's extrema of the two curves);
// where they part (a corner it turns out of the profile), each runs on
// along its end tangent to the point where the two tangents meet, a mitre,
// as the offsets of two lines do. The far loop is moved up by the height;
// each wall is the ruled surface between its edge and its offset (OCCT's
// ruled loft through the two loops), point by point at the same curve
// parameter, so that the rulings run square to the profile; a mitre's
// straight piece takes a small part of the parameter, the wall fanning out
// from the corner to it. One wall per edge, named as the prism's wall, the
// caps as the prism's caps. Throws std::invalid_argument for a cap with
// holes (holed_taper tapers the outline and its holes on their own) and
// std::runtime_error where an edge's offset vanishes between its corners
// (the taper closes the profile), the far loop crosses itself (the walls
// come out invalid; the caller says where the profile closes), or the
// walls cannot be built.
ShapePtr ruled_taper(const Shape& solid, const std::vector<bool>& leaned, const gp_Pln& neutral,
                     const gp_Dir& pull, double angle) {
  const int near = near_cap_of(solid, leaned, neutral, pull);
  if (near < 0) {
    throw std::runtime_error("the tapered walls could not be built: the profile does not lie where the extrusion starts");
  }
  const TopoDS_Face cap = TopoDS::Face(solid.face(near).Oriented(TopAbs_FORWARD));
  int loops = 0;
  for (TopExp_Explorer w(cap, TopAbs_WIRE); w.More(); w.Next()) {
    ++loops;
  }
  const TopoDS_Wire outer = BRepTools::OuterWire(cap);
  if (loops != 1 || outer.IsNull()) {
    throw std::invalid_argument("a profile with holes tapers its outline and its holes one by one");
  }
  const gp_XYZ origin = neutral.Location().XYZ();
  double height = 0.0;
  for (TopExp_Explorer v(solid.occt(), TopAbs_VERTEX); v.More(); v.Next()) {
    height = std::max(height, (BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).XYZ() - origin).Dot(pull.XYZ()));
  }
  if (!(height > Precision::Confusion())) {
    throw std::runtime_error("the tapered walls could not be built: the extrusion has no length");
  }
  const gp_Vec rise = gp_Vec(pull) * height;
  const double scale = std::max(1.0, diagonal(bounds_of(solid.occt())));
  const double d = height * std::tan(angle);
  const std::string closes = angle < 0.0
                                 ? "the taper closes the profile before the end of the extrusion"
                                 : "the widening taper makes the profile overlap itself before the end of the extrusion";

  // The cap's edges as the loop runs, each with its curve along the loop.
  struct Wall {
    TopoDS_Edge edge;
    RangedCurve base;
    occ::handle<Geom_Curve> offset; // moved out of the profile by d
    double from = 0.0;              // the offset's range between its corners
    double to = 0.0;
    std::optional<gp_Pnt> mitre_before; // the mitres it runs on to
    std::optional<gp_Pnt> mitre_after;
  };
  std::vector<Wall> walls;
  for (BRepTools_WireExplorer e(outer, cap); e.More(); e.Next()) {
    if (BRep_Tool::Degenerated(e.Current())) {
      continue;
    }
    Wall wall;
    wall.edge = e.Current();
    wall.base = curve_of_edge(wall.edge);
    if (wall.edge.Orientation() == TopAbs_REVERSED) {
      wall.base = reversed_curve(wall.base);
    }
    walls.push_back(wall);
  }
  if (walls.empty()) {
    throw std::runtime_error("the tapered walls could not be built: the profile has no curves");
  }
  const std::size_t count = walls.size();

  // The plane's normal turned so that a tangent along the loop crossed with
  // it points out of the profile (the profile on the loop's left).
  gp_Dir normal = neutral.Axis().Direction();
  {
    const RangedCurve& probe_curve = walls.front().base;
    gp_Pnt middle;
    gp_Vec tangent;
    probe_curve.curve->D1(0.5 * (probe_curve.first + probe_curve.last), middle, tangent);
    const gp_Vec out = tangent.Crossed(gp_Vec(normal));
    if (out.Magnitude() > gp::Resolution()) {
      const gp_Pnt probe = middle.Translated(out.Normalized() * (1.0e-4 * scale));
      if (BRepClass_FaceClassifier(cap, probe, Precision::Confusion()).State() == TopAbs_IN) {
        normal.Reverse();
      }
    }
  }

  // Each edge's offset (OCCT's offset curve, at the edge's parameters).
  for (Wall& wall : walls) {
    try {
      OCC_CATCH_SIGNALS
      const occ::handle<Geom_Curve> trimmed = new Geom_TrimmedCurve(wall.base.curve, wall.base.first, wall.base.last);
      wall.offset = new Geom_OffsetCurve(trimmed, d, normal);
    } catch (const Standard_Failure&) {
      throw std::runtime_error("the tapered walls could not be built: a curve of the profile could not be offset");
    }
    wall.from = wall.base.first;
    wall.to = wall.base.last;
  }

  // The corners: where the offsets of an edge and the next one meet.
  std::vector<gp_Pnt> joints(count);
  for (std::size_t i = 0; i < count; ++i) {
    Wall& before = walls[i];
    Wall& after = walls[(i + 1) % count];
    gp_Pnt corner;
    gp_Vec end_tangent;
    before.base.curve->D1(before.base.last, corner, end_tangent);
    gp_Vec start_tangent;
    after.base.curve->D1(after.base.first, corner, start_tangent);
    if (end_tangent.Magnitude() <= gp::Resolution() || start_tangent.Magnitude() <= gp::Resolution()) {
      throw std::runtime_error("the tapered walls could not be built: a curve of the profile has no direction at its end");
    }
    const gp_Vec t1 = end_tangent.Normalized();
    const gp_Vec t2 = start_tangent.Normalized();
    const double turn = t1.Crossed(t2).Dot(gp_Vec(normal));
    const gp_Pnt p = before.offset->Value(before.base.last);
    const gp_Pnt q = after.offset->Value(after.base.first);
    if (std::abs(turn) < 1.0e-7) {
      if (t1.Dot(t2) < 0.0) {
        throw std::runtime_error("the tapered walls could not be built: the profile turns back on itself at a corner");
      }
      // Tangent: the offsets meet.
      joints[i] = gp_Pnt((p.XYZ() + q.XYZ()) / 2.0);
    } else if (turn * d > 0.0) {
      // The offsets part: each runs on along its end tangent to the mitre
      // where the tangents meet (p + s t1 = q - u t2).
      const double s = gp_Vec(p, q).Crossed(t2).Dot(gp_Vec(normal)) / turn;
      if (!(s > -Precision::Confusion())) {
        throw std::runtime_error("the tapered walls could not be built: the offset profile's corners do not meet");
      }
      const gp_Pnt mitre = p.Translated(t1 * std::max(0.0, s));
      before.mitre_after = mitre;
      after.mitre_before = mitre;
      joints[i] = mitre;
    } else {
      // The offsets cross near the corner: both end where they cross.
      GeomAPI_ExtremaCurveCurve crossing(before.offset, after.offset, 0.5 * (before.base.first + before.base.last),
                                         before.base.last, after.base.first,
                                         0.5 * (after.base.first + after.base.last));
      if (crossing.NbExtrema() == 0 || crossing.LowerDistance() > 1.0e-6 * scale) {
        throw std::runtime_error(closes);
      }
      double u = 0.0;
      double w = 0.0;
      crossing.LowerDistanceParameters(u, w);
      before.to = u;
      after.from = w;
      gp_Pnt on_before;
      gp_Pnt on_after;
      crossing.NearestPoints(on_before, on_after);
      joints[i] = gp_Pnt((on_before.XYZ() + on_after.XYZ()) / 2.0);
    }
  }
  for (const Wall& wall : walls) {
    if (!(wall.to - wall.from > 1.0e-9 * (wall.base.last - wall.base.first))) {
      // The edge's wall shrinks to nothing before the far end.
      throw std::runtime_error(closes);
    }
  }

  // The names of the wall each edge of the cap sweeps, and of the caps.
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(solid.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  const NameList near_names = solid.face_names(near);
  NameList far_names;
  for (int i = 0; i < solid.face_count(); ++i) {
    if (i != near && !leaned[static_cast<std::size_t>(i)]) {
      const NameList& names = solid.face_names(i);
      far_names.insert(far_names.end(), names.begin(), names.end());
    }
  }

  // New vertices for the near loop (the input stays as it is), one for
  // each vertex of the cap, and for the far loop, one at each joint.
  std::vector<std::pair<TopoDS_Shape, TopoDS_Vertex>> copies;
  const auto copy_of = [&copies](const TopoDS_Vertex& vertex) {
    for (const auto& [source, copy] : copies) {
      if (source.IsSame(vertex)) {
        return copy;
      }
    }
    TopoDS_Vertex made;
    BRep_Builder().MakeVertex(made, BRep_Tool::Pnt(vertex), std::max(BRep_Tool::Tolerance(vertex), Precision::Confusion()));
    copies.emplace_back(vertex, made);
    return made;
  };
  std::vector<TopoDS_Vertex> far_vertices(count);
  for (std::size_t i = 0; i < count; ++i) {
    BRep_Builder().MakeVertex(far_vertices[i], joints[i].Translated(rise), Precision::Confusion());
  }

  BRepBuilderAPI_MakeWire near_loop;
  BRepBuilderAPI_MakeWire far_loop;
  NamedWire named;
  for (std::size_t i = 0; i < count; ++i) {
    const Wall& wall = walls[i];
    // The offset between its corners, with its mitres' straight pieces,
    // as one curve; the edge's parameters kept.
    const occ::handle<Geom_BSplineCurve> body = spline_over({wall.offset, wall.from, wall.to});
    if (body.IsNull()) {
      throw std::runtime_error("the tapered walls could not be built: the offset of a curve could not be approximated");
    }
    const double span = 0.01 * (wall.to - wall.from);
    const gp_Pnt body_start = body->StartPoint();
    const gp_Pnt body_end = body->EndPoint();
    GeomConvert_CompCurveToBSplineCurve joined(body);
    if (wall.mitre_before && wall.mitre_before->Distance(body_start) > Precision::Confusion() &&
        !joined.Add(straight_piece(*wall.mitre_before, body_start, span), 1.0e-6 * scale, false, false)) {
      throw std::runtime_error("the tapered walls could not be built: a corner of the offset profile could not be joined");
    }
    if (wall.mitre_after && wall.mitre_after->Distance(body_end) > Precision::Confusion() &&
        !joined.Add(straight_piece(body_end, *wall.mitre_after, span), 1.0e-6 * scale, true, false)) {
      throw std::runtime_error("the tapered walls could not be built: a corner of the offset profile could not be joined");
    }
    const occ::handle<Geom_BSplineCurve> whole = joined.BSplineCurve();
    RangedCurve top{occ::down_cast<Geom_Curve>(whole->Translated(rise)), whole->FirstParameter(), whole->LastParameter()};
    if (top.curve.IsNull()) {
      throw std::runtime_error("the tapered walls could not be built: the offset profile could not be moved");
    }
    const TopoDS_Edge near_edge = edge_between(wall.base, copy_of(TopExp::FirstVertex(wall.edge, true)),
                                               copy_of(TopExp::LastVertex(wall.edge, true)), scale);
    const TopoDS_Edge far_edge = edge_between(top, far_vertices[(i + count - 1) % count], far_vertices[i], scale);
    near_loop.Add(near_edge);
    far_loop.Add(far_edge);
    if (!near_loop.IsDone() || !far_loop.IsDone()) {
      throw std::runtime_error("the tapered walls could not be built: the offset profile's corners do not meet");
    }
    const TopoDS_Edge& added = near_loop.Edge();
    const int index = faces_of.FindIndex(wall.edge);
    if (index > 0) {
      for (const TopoDS_Shape& face : faces_of.FindFromIndex(index)) {
        const int f = solid.face_index(face);
        if (f >= 0 && f != near && leaned[static_cast<std::size_t>(f)]) {
          for (const std::string& name : solid.face_names(f)) {
            named.edges.emplace_back(added, name);
          }
        }
      }
    }
  }
  if (!near_loop.IsDone() || !far_loop.IsDone() || !BRep_Tool::IsClosed(near_loop.Wire()) ||
      !BRep_Tool::IsClosed(far_loop.Wire())) {
    throw std::runtime_error("the tapered walls could not be built: the offset profile is not closed");
  }
  named.wire = near_loop.Wire();
  ShapePtr lofted;
  try {
    OCC_CATCH_SIGNALS
    lofted = through_sections({named.wire, far_loop.Wire()}, named, near_names, far_names, true, false, true);
  } catch (const Standard_Failure&) {
    throw std::runtime_error("the tapered walls could not be built as ruled surfaces");
  }
  if (lofted->occt().IsNull() || !is_valid(lofted->occt())) {
    throw std::runtime_error("the tapered walls came out invalid");
  }
  GProp_GProps volume;
  BRepGProp::VolumeProperties(lofted->occt(), volume);
  if (!(volume.Mass() > Precision::Confusion())) {
    throw std::runtime_error(closes);
  }
  return lofted;
}

ShapePtr tapered_draft(const Shape& solid, const std::vector<bool>& leaned, const gp_Pln& neutral,
                       const gp_Dir& pull, double angle) {
  if (ShapePtr closed = closing_cone(solid, leaned, neutral, pull, angle)) {
    return closed;
  }
  if (ShapePtr closed = closing_taper(solid, leaned, neutral, pull, angle)) {
    return closed;
  }
  if (ShapePtr closed = closing_round_taper(solid, leaned, neutral, pull, angle)) {
    return closed;
  }
  check_cone_apexes(solid, leaned, neutral, pull, angle);
  BRepOffsetAPI_DraftAngle draft(solid.occt());
  for (int i = 0; i < solid.face_count(); ++i) {
    if (!leaned[static_cast<std::size_t>(i)]) {
      continue;
    }
    // A wall that is no plane, cylinder or cone (a spline's, an ellipse's or
    // an offset curve's) is ruled with the rest as before, also now that
    // the geometry kernel's draft takes a side extruded along the pull
    // direction (port patch 2971, mitcad#2971): its draft of such a wall
    // beside the planes at sharp corners is not the ruled taper's.
    const GeomAbs_SurfaceType kind = BRepAdaptor_Surface(solid.face(i), false).GetType();
    if (kind != GeomAbs_Plane && kind != GeomAbs_Cylinder && kind != GeomAbs_Cone) {
      return ruled_taper(solid, leaned, neutral, pull, angle);
    }
    // OCCT leans a face into the material for a positive angle.
    draft.Add(solid.face(i), pull, -angle, neutral);
    if (!draft.AddDone()) {
      // A side the draft cannot lean (OCCT leans planes, cylinders and
      // cones only): the wall of a spline, an ellipse or an offset curve
      // (mitcad#1749). The whole taper is then ruled from the profile to
      // its offset.
      return ruled_taper(solid, leaned, neutral, pull, angle);
    }
  }
  detail::build(draft);
  if (!draft.IsDone()) {
    throw std::runtime_error("the taper failed; the angle may close the profile");
  }
  // The draft's Modified() does not list the leaned faces; ModifiedShape does.
  FaceNamer namer(draft.Shape());
  for (int i = 0; i < solid.face_count(); ++i) {
    const TopoDS_Shape image = draft.ModifiedShape(solid.face(i));
    for (const std::string& name : solid.face_names(i)) {
      namer.add(image, name);
    }
  }
  return namer.shape();
}

} // namespace

std::vector<TopoDS_Face> target_faces(const Target& target) {
  if (!target.body) {
    throw std::invalid_argument("the target has no body");
  }
  std::vector<TopoDS_Face> faces;
  for (const int i : target.body->find_faces(target.face)) {
    faces.push_back(target.body->face(i));
  }
  if (faces.empty()) {
    throw std::invalid_argument(no_face_error(target.face));
  }
  return faces;
}

gp_Pln target_plane(const Target& target, const gp_Dir& along) {
  gp_Pln plane = target.plane;
  if (target.kind == Target::Kind::Face) {
    const std::vector<TopoDS_Face> faces = target_faces(target);
    // A plane, or a flat spline face (a sheet body's wall, mitcad#1554).
    const std::optional<gp_Pln> found = reference_plane(faces.front());
    if (!found) {
      throw std::invalid_argument(face_error(target.face, "the face is not planar", "face " + target.face + " is not planar"));
    }
    plane = *found;
  } else if (target.kind == Target::Kind::Body) {
    throw std::invalid_argument("a body is not a plane");
  }
  gp_Dir normal = plane.Axis().Direction();
  if (normal.Dot(along) < 0.0) {
    normal.Reverse();
  }
  return gp_Pln(plane.Location().Translated(gp_Vec(normal) * target.offset), normal);
}

bool is_planar_target(const Target& target) {
  if (target.kind == Target::Kind::Plane) {
    return true;
  }
  if (target.kind != Target::Kind::Face || !target.extend) {
    return false;
  }
  return reference_plane(target_faces(target).front()).has_value();
}

namespace {

// How far the target lies ahead of the start (whose bounds are `start`)
// along `along`: a plane (or an extended planar face), its farthest
// distance along the sweep from the start's corners; a face or a body, its
// far side past the start's nearest corner. Not more than zero when the
// target lies behind the start; none when the sweep runs parallel to a
// target plane.
std::optional<double> ahead_of(const Target& target, const gp_Dir& along, const Bnd_Box& start) {
  const std::array<gp_Pnt, 8> starts = corners(start);
  if (is_planar_target(target)) {
    const gp_Pln plane = target_plane(target, along);
    const gp_Dir normal = plane.Axis().Direction();
    const double slope = normal.Dot(along);
    if (slope < 1.0e-9) {
      return std::nullopt;
    }
    double farthest = -std::numeric_limits<double>::infinity();
    for (const gp_Pnt& corner : starts) {
      farthest = std::max(farthest, gp_Vec(corner, plane.Location()).Dot(gp_Vec(normal)) / slope);
    }
    return farthest;
  }
  Bnd_Box box;
  if (target.kind == Target::Kind::Face) {
    for (const TopoDS_Face& face : target_faces(target)) {
      BRepBndLib::Add(face, box);
    }
  } else {
    BRepBndLib::Add(target.body->occt(), box);
  }
  double target_far = -std::numeric_limits<double>::infinity();
  for (const gp_Pnt& corner : corners(box)) {
    target_far = std::max(target_far, along_of(corner, along));
  }
  target_far += std::max(0.0, target.offset);
  double start_near = std::numeric_limits<double>::infinity();
  for (const gp_Pnt& corner : starts) {
    start_near = std::min(start_near, along_of(corner, along));
  }
  return target_far - start_near;
}

// How far ahead a target must lie to be reached (mm): the boxes are
// enlarged by their shapes' tolerances (1e-7 each), so a target in the
// start's own plane comes out a few 1e-7 mm ahead either way (mitcad#2118).
constexpr double kAhead = 1.0e-6;

} // namespace

bool lies_behind(const Target& target, const gp_Dir& along, const Bnd_Box& start) {
  if (target.kind != Target::Kind::Plane && !target.body) {
    return false;
  }
  const std::optional<double> ahead = ahead_of(target, along, start);
  return ahead && *ahead <= kAhead;
}

std::optional<double> even_reach(const Target& target, const gp_Dir& along, const TopoDS_Face& start) {
  if (!is_planar_target(target)) {
    return std::nullopt;
  }
  const BRepAdaptor_Surface surface(start, false);
  if (surface.GetType() != GeomAbs_Plane) {
    return std::nullopt;
  }
  const gp_Pln plane = target_plane(target, along);
  const gp_Vec normal(plane.Axis().Direction());
  const double slope = normal.Dot(gp_Vec(along));
  const double lean = normal.Crossed(gp_Vec(surface.Plane().Axis().Direction())).Magnitude();
  if (slope < 1.0e-9 || lean * diagonal(bounds_of(start)) > slope * Precision::Confusion()) {
    return std::nullopt;
  }
  // From the middle of the face's bounds, near all of it.
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRepTools::UVBounds(start, u0, u1, v0, v1);
  const gp_Pnt middle = surface.Value(0.5 * (u0 + u1), 0.5 * (v0 + v1));
  const double distance = gp_Vec(middle, plane.Location()).Dot(normal) / slope;
  // (Behind the face or in its plane: `reach` says so.)
  return distance > kAhead ? std::optional<double>(distance) : std::nullopt;
}

double reach(const Target& target, const gp_Dir& along, const Bnd_Box& start) {
  const std::optional<double> ahead = ahead_of(target, along, start);
  if (!ahead) {
    throw std::invalid_argument("the sweep runs parallel to the target plane");
  }
  if (*ahead <= kAhead) {
    // Reached neither way: in the plane the sweep starts from (mitcad#2118).
    const std::optional<double> back = ahead_of(target, along.Reversed(), start);
    if (back && *back <= kAhead) {
      throw std::invalid_argument("the target lies where the sweep starts, which leaves it no length");
    }
    throw std::invalid_argument("the target lies behind the start of the sweep");
  }
  if (is_planar_target(target)) {
    return *ahead * 1.05 + 1.0;
  }
  return *ahead + diagonal(start) + 1.0;
}

TopoDS_Face plane_tool(const gp_Pln& plane, const Bnd_Box& around) {
  return planar_face(plane, center_of(around), 4.0 * diagonal(around) + 100.0);
}

TopoDS_Shape target_tool(const Target& target, const gp_Dir& along, const Bnd_Box& around) {
  const gp_Vec shift = gp_Vec(along) * target.offset;
  switch (target.kind) {
  case Target::Kind::Plane:
    return plane_tool(target_plane(target, along), around);
  case Target::Kind::Face: {
    const std::vector<TopoDS_Face> faces = target_faces(target);
    if (target.extend) {
      if (is_planar_target(target)) {
        return plane_tool(target_plane(target, along), around);
      }
      Bnd_Box all = around;
      for (const TopoDS_Face& face : faces) {
        BRepBndLib::Add(face, all);
      }
      return translated(extended_face(faces.front(), 4.0 * diagonal(all) + 100.0), shift);
    }
    // The face, the faces next to it and the faces joined to them smoothly (the
    // chain of tangent faces).
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>
        ancestors;
    TopExp::MapShapesAndAncestors(target.body->occt(), TopAbs_EDGE, TopAbs_FACE, ancestors);
    ShapeMap chosen;
    for (const TopoDS_Face& face : faces) {
      chosen.Add(face);
      for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
        if (ancestors.Contains(e.Current())) {
          for (const TopoDS_Shape& next : ancestors.FindFromKey(e.Current())) {
            chosen.Add(next);
          }
        }
      }
    }
    std::vector<int> seeds;
    for (const TopoDS_Face& face : faces) {
      const int index = target.body->face_index(face);
      if (index >= 0) {
        seeds.push_back(index);
      }
    }
    for (const int index : tangent_closure(*target.body, seeds)) {
      chosen.Add(target.body->face(index));
    }
    BRep_Builder builder;
    TopoDS_Compound compound;
    builder.MakeCompound(compound);
    for (int i = 1; i <= chosen.Extent(); ++i) {
      builder.Add(compound, chosen(i));
    }
    return translated(compound, shift);
  }
  case Target::Kind::Body:
    return translated(target.body->occt(), shift);
  }
  throw std::invalid_argument("unknown target kind");
}

ShapePtr split_keep(const Shape& solid, const TopoDS_Shape& tool, const NameList& tool_names,
                    const std::function<bool(const Shape&)>& keep, const char* what) {
  std::vector<ShapePtr> kept;
  for (const ShapePtr& piece : split_pieces(solid, tool, tool_names, what)) {
    if (keep(*piece)) {
      kept.push_back(piece);
    }
  }
  if (kept.empty()) {
    throw std::invalid_argument(std::string(what) + ": nothing is left past the target");
  }
  return fused(kept, what);
}

namespace {

// Walls along a straight sweep through the lines where the tool crosses
// its start face (named `near`) inside it, from behind the start to past
// the end: they part the sweep into columns over the parts of the profile.
TopoDS_Compound start_walls(const Shape& sweep, const std::string& near, const TopoDS_Shape& tool,
                            const gp_Dir& along) {
  BRep_Builder builder;
  TopoDS_Compound walls;
  builder.MakeCompound(walls);
  const double size = diagonal(bounds_of(sweep.occt())) + 1.0;
  gp_Trsf back;
  back.SetTranslation(gp_Vec(along) * -size);
  for (int i = 0; i < sweep.face_count(); ++i) {
    const NameList& names = sweep.face_names(i);
    if (std::find(names.begin(), names.end(), near) == names.end()) {
      continue;
    }
    const TopoDS_Face& start = sweep.face(i);
    BRepAlgoAPI_Section section(start, tool, false);
    section.Approximation(true);
    detail::build(section);
    if (!section.IsDone() || section.HasErrors()) {
      throw std::runtime_error("the target's crossing with the profile could not be found");
    }
    for (TopExp_Explorer e(section.Shape(), TopAbs_EDGE); e.More(); e.Next()) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
      const gp_Pnt middle = curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0);
      // Not along the profile's own edges.
      const BRepClass_FaceClassifier inside(start, middle, Precision::Confusion());
      if (inside.State() != TopAbs_IN) {
        continue;
      }
      const TopoDS_Shape behind = BRepBuilderAPI_Transform(e.Current(), back, true).Shape();
      BRepPrimAPI_MakePrism wall(behind, gp_Vec(along) * (3.0 * size));
      wall.Build();
      if (!wall.IsDone()) {
        throw std::runtime_error("the sweep could not be parted where the target crosses the profile");
      }
      builder.Add(walls, wall.Shape());
    }
  }
  return walls;
}

// Walls along a straight sweep through the target's edges and through the
// outlines of its cylindrical faces seen along the sweep, from behind the
// sweep to past it (To Next, GitHub mitcad/Mitcad#674). They part the sweep
// into columns over each of which every face of the target that the column
// meets spans the whole column, so that each column's first piece ends at
// the first face ahead of all of it. Without them the outside of the target
// is one piece wherever it wraps round a body: under a body that lies
// higher than its neighbour it joins the space above the neighbour, and the
// sweep's far end with it. Edges along the sweep and walls that miss the
// sweep are left out; the outlines of other curved faces are not walls.
// These walls are long, through the target's own place: start_walls cuts
// them back to where they cross the profile inside it, so that one along
// the profile's own edge (a body's edge under the profile's outline) gives
// no wall.
TopoDS_Compound outline_walls(const Shape& sweep, const TopoDS_Shape& tool, const gp_Dir& along) {
  BRep_Builder builder;
  TopoDS_Compound walls;
  builder.MakeCompound(walls);
  const Bnd_Box around = bounds_of(sweep.occt());
  Bnd_Box all = around;
  BRepBndLib::Add(tool, all);
  const double size = diagonal(all) + 1.0;
  gp_Trsf back;
  back.SetTranslation(gp_Vec(along) * -size);
  const auto add_wall = [&](const TopoDS_Shape& edge) {
    const TopoDS_Shape behind = BRepBuilderAPI_Transform(edge, back, true).Shape();
    BRepPrimAPI_MakePrism wall(behind, gp_Vec(along) * (3.0 * size));
    wall.Build();
    if (!wall.IsDone()) {
      throw std::runtime_error("the sweep could not be parted along the target's outline");
    }
    if (!around.IsOut(bounds_of(wall.Shape()))) {
      builder.Add(walls, wall.Shape());
    }
  };
  ShapeMap edges;
  TopExp::MapShapes(tool, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() == GeomAbs_Line && curve.Line().Direction().IsParallel(along, 1.0e-9)) {
      continue;
    }
    add_wall(edge);
  }
  // A cylinder seen across its axis: its outline runs along the two lines
  // where its surface turns away from the sweep.
  for (TopExp_Explorer f(tool, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() != GeomAbs_Cylinder) {
      continue;
    }
    const gp_Cylinder cylinder = surface.Cylinder();
    const gp_Vec across = gp_Vec(cylinder.Axis().Direction()).Crossed(gp_Vec(along));
    if (across.Magnitude() < 1.0e-9) {
      continue; // along its axis its edges are its outline
    }
    double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    for (const double side : {1.0, -1.0}) {
      const gp_Pnt on = cylinder.Location().Translated(across.Normalized() * (side * cylinder.Radius()));
      double u = 0, v = 0;
      ElSLib::Parameters(cylinder, on, u, v);
      while (u < u0 - Precision::PConfusion()) {
        u += kTwoPi;
      }
      while (u > u0 + kTwoPi) {
        u -= kTwoPi;
      }
      if (u > u1 + Precision::PConfusion()) {
        continue;
      }
      const gp_Pnt from = ElSLib::Value(u, v0, cylinder);
      const gp_Pnt to = ElSLib::Value(u, v1, cylinder);
      if (from.Distance(to) <= Precision::Confusion()) {
        continue;
      }
      add_wall(BRepBuilderAPI_MakeEdge(from, to).Edge());
    }
  }
  return walls;
}

// The first pieces of each column along the sweep, up to the first crossing
// of the target: the pieces at the start (with faces named `near`) nearest
// to it, by their centres of mass along `along`. A closed surface (a
// cylinder the sweep enters from outside) crosses the sweep twice, and what
// lies beyond the first crossing is not the extrusion's.
std::vector<ShapePtr> first_pieces(const std::vector<ShapePtr>& pieces, const std::vector<std::size_t>& column_of,
                                   const std::string& near, const gp_Dir& along) {
  std::vector<double> position;
  for (const ShapePtr& piece : pieces) {
    GProp_GProps props;
    BRepGProp::VolumeProperties(piece->occt(), props);
    position.push_back(along_of(props.CentreOfMass(), along));
  }
  std::vector<double> first(column_of.empty() ? 1 : *std::max_element(column_of.begin(), column_of.end()) + 1,
                            std::numeric_limits<double>::infinity());
  for (std::size_t i = 0; i < pieces.size(); ++i) {
    if (count_named(*pieces[i], near) > 0) {
      first[column_of[i]] = std::min(first[column_of[i]], position[i]);
    }
  }
  std::vector<ShapePtr> kept;
  for (std::size_t i = 0; i < pieces.size(); ++i) {
    if (count_named(*pieces[i], near) > 0 && position[i] <= first[column_of[i]] + Precision::Confusion()) {
      kept.push_back(pieces[i]);
    }
  }
  return kept;
}

// The faces of `walls` with copies of the same face left out: two bodies'
// edges over one line, or a body's top and bottom edges one above the
// other, give the same wall twice (by its box and its centre).
TopoDS_Compound distinct_walls(const std::vector<TopoDS_Shape>& walls) {
  BRep_Builder builder;
  TopoDS_Compound distinct;
  builder.MakeCompound(distinct);
  std::vector<std::pair<Bnd_Box, gp_Pnt>> kept;
  for (const TopoDS_Shape& wall : walls) {
    for (TopExp_Explorer f(wall, TopAbs_FACE); f.More(); f.Next()) {
      const Bnd_Box box = bounds_of(f.Current());
      GProp_GProps props;
      BRepGProp::SurfaceProperties(f.Current(), props);
      const gp_Pnt centre = props.CentreOfMass();
      const double tolerance = 1.0e-6 * (1.0 + diagonal(box));
      const bool copy = std::any_of(kept.begin(), kept.end(), [&](const std::pair<Bnd_Box, gp_Pnt>& other) {
        return other.second.Distance(centre) <= tolerance &&
               other.first.CornerMin().Distance(box.CornerMin()) <= tolerance &&
               other.first.CornerMax().Distance(box.CornerMax()) <= tolerance;
      });
      if (!copy) {
        kept.emplace_back(box, centre);
        builder.Add(distinct, f.Current());
      }
    }
  }
  return distinct;
}

bool any_named(const std::vector<ShapePtr>& pieces, const std::string& name) {
  return std::any_of(pieces.begin(), pieces.end(),
                     [&name](const ShapePtr& piece) { return count_named(*piece, name) > 0; });
}

// The angle (0 to 2 pi) of a point about `axis` from `reference`, right
// handed about the axis direction (mitcad#539: the order of a
// revolution's pieces).
double angle_about(const gp_Ax1& axis, const gp_Pnt& reference, const gp_Pnt& point) {
  const gp_Vec a(axis.Direction());
  gp_Vec u(axis.Location(), reference);
  u -= a * u.Dot(a);
  gp_Vec v(axis.Location(), point);
  v -= a * v.Dot(a);
  if (u.Magnitude() <= Precision::Confusion() || v.Magnitude() <= Precision::Confusion()) {
    return 0.0;
  }
  const double angle = std::atan2(u.Crossed(v).Dot(a), u.Dot(v));
  return angle < 0.0 ? angle + kTwoPi : angle;
}

// The centre of the faces of the shape named `name`.
gp_Pnt centre_of_named(const Shape& shape, const std::string& name) {
  GProp_GProps all;
  for (int i = 0; i < shape.face_count(); ++i) {
    const NameList& names = shape.face_names(i);
    if (std::find(names.begin(), names.end(), name) != names.end()) {
      GProp_GProps props;
      BRepGProp::SurfaceProperties(shape.face(i), props);
      all.Add(props);
    }
  }
  return all.CentreOfMass();
}

// What trimmed() throws when the target leaves a part of the profile
// unreached.
constexpr const char* kNotAcross = "the target does not cut across the whole profile";

// A point inside a face: of a grid over its parameters, the cell centre
// inside it nearest to the parameters' middle, else that middle.
gp_Pnt point_in(const TopoDS_Face& face) {
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const BRepAdaptor_Surface surface(face);
  const double um = 0.5 * (u0 + u1);
  const double vm = 0.5 * (v0 + v1);
  if (!(u1 > u0) || !(v1 > v0)) {
    return surface.Value(um, vm);
  }
  BRepTopAdaptor_FClass2d inside(face, Precision::PConfusion());
  constexpr int kCells = 9;
  bool found = false;
  double best_u = um;
  double best_v = vm;
  double closest = std::numeric_limits<double>::infinity();
  for (int i = 0; i < kCells; ++i) {
    for (int j = 0; j < kCells; ++j) {
      const double u = u0 + (u1 - u0) * (i + 0.5) / kCells;
      const double v = v0 + (v1 - v0) * (j + 0.5) / kCells;
      const double off = (u - um) * (u - um) + (v - vm) * (v - vm);
      if (off < closest && inside.Perform(gp_Pnt2d(u, v)) == TopAbs_IN) {
        closest = off;
        best_u = u;
        best_v = v;
        found = true;
      }
    }
  }
  return found ? surface.Value(best_u, best_v) : surface.Value(um, vm);
}

// True when the piece of the sweep and the solid share some volume (not
// only a face): the piece runs into the solid.
bool runs_into(const TopoDS_Shape& piece, const TopoDS_Shape& solid) {
  BRepAlgoAPI_Common common;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(piece);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(solid);
  common.SetArguments(arguments);
  common.SetTools(tools);
  common.SetNonDestructive(true);
  detail::build(common);
  if (!common.IsDone() || common.HasErrors()) {
    return false;
  }
  return volume_of(common.Shape()) > 1.0e-6 * (1.0 + volume_of(piece));
}

// A point inside a face, with the direction from it into the solid.
struct FacePoint {
  gp_Pnt at;
  gp_Vec inward;
};

// The points of a grid of `steps` by `steps` over a face's parameters that
// lie inside its boundary (1: the parameters' middle alone) and have a
// normal.
std::vector<FacePoint> face_points(const TopoDS_Face& face, int steps) {
  std::vector<FacePoint> points;
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const BRepTopAdaptor_FClass2d in_face(face, Precision::Confusion());
  const BRepAdaptor_Surface surface(face);
  for (int i = 0; i < steps; ++i) {
    for (int j = 0; j < steps; ++j) {
      const gp_Pnt2d uv(u0 + (u1 - u0) * (i + 0.5) / steps, v0 + (v1 - v0) * (j + 0.5) / steps);
      if (in_face.Perform(uv) != TopAbs_IN) {
        continue;
      }
      gp_Pnt point;
      gp_Vec du;
      gp_Vec dv;
      surface.D1(uv.X(), uv.Y(), point, du, dv);
      gp_Vec normal = du.Crossed(dv);
      if (normal.Magnitude() <= Precision::Confusion()) {
        continue;
      }
      normal.Normalize();
      points.push_back({point, face.Orientation() == TopAbs_REVERSED ? normal : normal.Reversed()});
    }
  }
  return points;
}

// (mitcad#8038) The points halfway from a point of a solid's face to the next
// face behind it: inside the solid however thin it is there, where a point a
// fixed step behind the face lies beyond a thin wall. The solid's faces are
// loaded at the first point asked for.
class Halfway {
public:
  explicit Halfway(const TopoDS_Shape& solid) : m_solid(solid) {}

  // None where no face lies behind the point farther than the kernel's
  // confusion distance.
  std::optional<gp_Pnt> behind(const FacePoint& from) {
    if (!m_faces) {
      m_faces = std::make_unique<IntCurvesFace_ShapeIntersector>();
      m_faces->Load(m_solid, Precision::Confusion());
    }
    m_faces->Perform(gp_Lin(from.at, gp_Dir(from.inward)), Precision::Confusion(), Precision::Infinite());
    if (!m_faces->IsDone()) {
      return std::nullopt;
    }
    double nearest = Precision::Infinite();
    for (int i = 1; i <= m_faces->NbPnt(); ++i) {
      if (m_faces->WParameter(i) > Precision::Confusion()) {
        nearest = std::min(nearest, m_faces->WParameter(i));
      }
    }
    if (nearest >= Precision::Infinite()) {
      return std::nullopt;
    }
    return from.at.Translated(from.inward * (0.5 * nearest));
  }

private:
  TopoDS_Shape m_solid;
  std::unique_ptr<IntCurvesFace_ShapeIntersector> m_faces;
};

// True when some of the piece lies inside the solid `inside` classifies: a
// point inside the piece (its centre, or one just inside the middle of each
// of its faces, as interior_point() takes them) lies inside the solid.
// Where the split leaves the solid's material and the space beside it in
// one piece, the piece's faces bound both parts, so a point just inside one
// of the faces around the material finds it (mitcad#4068). Where the piece is
// thinner behind a face than that step, the point halfway through it is
// taken (mitcad#8038).
bool holds_any_of(const TopoDS_Shape& piece, BRepClass3d_SolidClassifier& inside) {
  const auto in_solid = [&inside](const gp_Pnt& point) {
    inside.Perform(point, Precision::Confusion());
    return inside.State() == TopAbs_IN;
  };
  GProp_GProps props;
  BRepGProp::VolumeProperties(piece, props);
  BRepClass3d_SolidClassifier own(piece, props.CentreOfMass(), Precision::Confusion());
  if (own.State() == TopAbs_IN && in_solid(props.CentreOfMass())) {
    return true;
  }
  const auto in_piece = [&own](const gp_Pnt& point) {
    own.Perform(point, Precision::Confusion());
    return own.State() == TopAbs_IN;
  };
  const double step = 1.0e-3 * std::max(1.0, diagonal(bounds_of(piece)));
  Halfway halfway(piece);
  for (TopExp_Explorer f(piece, TopAbs_FACE); f.More(); f.Next()) {
    for (const FacePoint& middle : face_points(TopoDS::Face(f.Current()), 1)) {
      std::optional<gp_Pnt> candidate = middle.at.Translated(middle.inward * step);
      if (!in_piece(*candidate)) {
        candidate = halfway.behind(middle);
        if (!candidate || !in_piece(*candidate)) {
          continue;
        }
      }
      if (in_solid(*candidate)) {
        return true;
      }
    }
  }
  return false;
}

// The error of a target that leaves parts of the profile without an end
// (GitHub mitcad/Mitcad#674, mitcad#2538), in words: a part that runs into
// the target's body without meeting the target (the body's faces it meets
// are not the target's: a face, or a face and the faces next to it, ends
// the sweep at those faces only; up to the body it would end at the body's
// first face), or one that passes beside the target. Each such part's
// start is painted; the points go to the detail. `kept` holds the pieces up
// to the first crossing, `near` names their start faces and `unreached`
// the far end of the pieces that met nothing.
std::string not_across_error(const std::vector<ShapePtr>& kept, const Target& target, const std::string& near,
                             const std::string& unreached) {
  try {
    std::vector<ErrorPlace> places;
    std::string starts;
    bool into_body = false;
    int parts = 0;
    for (const ShapePtr& piece : kept) {
      if (count_named(*piece, unreached) == 0) {
        continue;
      }
      ++parts;
      for (int i = 0; i < piece->face_count(); ++i) {
        const NameList& names = piece->face_names(i);
        if (std::find(names.begin(), names.end(), near) == names.end()) {
          continue;
        }
        const gp_Pnt at = point_in(piece->face(i));
        places.push_back(point_place(at));
        starts += std::string(starts.empty() ? "" : ", ") + "(" + number_text(at.X()) + ", " +
                  number_text(at.Y()) + ", " + number_text(at.Z()) + ")";
      }
      if (!into_body && target.kind != Target::Kind::Plane && target.body) {
        into_body = runs_into(piece->occt(), target.body->occt());
      }
    }
    if (parts == 0) {
      return kNotAcross;
    }
    const std::string said =
        std::string(kNotAcross) +
        (into_body ? ": a part of the profile meets the target's body only at faces that are not the target; "
                     "choose the body as the object, or leave that part out of the profile"
                   : ": a part of the profile passes beside the target; leave that part out of the profile or "
                     "choose another object");
    // The message, then what agents read besides (scripts' error_contains
    // and the log read the detail).
    const std::string detail = said + " (" + std::to_string(parts) + (parts == 1 ? " part" : " parts") +
                               " of the profile without an end, starting at " + starts + ")";
    return placed_error(said, detail, places);
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const std::bad_alloc&) {
    throw;
  } catch (const Standard_Failure&) {
    return kNotAcross;
  } catch (const std::exception&) {
    return kNotAcross;
  }
}

} // namespace

ShapePtr trimmed(const Shape& sweep, const Target& target, const TopoDS_Shape& tool,
                 const gp_Dir& along, const std::string& near, const NameList& far,
                 const std::string& unreached, bool straight, const gp_Ax1* turn) {
  std::vector<ShapePtr> pieces = split_pieces(sweep, tool, far, "the sweep to its target");
  // The column of each piece: all in one unless a profile that starts inside
  // the target is parted.
  std::vector<std::size_t> column_of(pieces.size(), 0);
  int near_faces = 0;
  for (const ShapePtr& piece : pieces) {
    near_faces += count_named(*piece, near);
  }
  // The walls over the parts of the profile, when it is parted.
  TopoDS_Compound part_walls;
  if (near_faces > count_named(sweep, near)) {
    // A plane that crosses the profile leaves its end undefined. Up to a
    // body (its first face) or a curved face that the profile starts
    // inside of or on, each part of a straight sweep ends at the first
    // face beyond the profile: the sweep is parted into columns over the
    // parts first, so that a column inside the body does not take the
    // body's inside next to another column.
    const bool each_part = straight && !is_planar_target(target);
    if (!each_part) {
      throw std::invalid_argument("the target crosses the profile where the sweep starts");
    }
    const TopoDS_Compound walls = start_walls(sweep, near, tool, along);
    part_walls = walls;
    if (TopExp_Explorer(walls, TopAbs_FACE).More()) {
      pieces.clear();
      column_of.clear();
      std::size_t next_column = 0;
      for (const ShapePtr& column : split_pieces(sweep, walls, far, "the sweep along the profile's parts")) {
        for (const ShapePtr& piece : split_pieces(*column, tool, far, "the sweep to its target")) {
          pieces.push_back(piece);
          column_of.push_back(next_column);
        }
        ++next_column;
      }
    }
  }
  std::vector<ShapePtr> kept;
  if (target.kind == Target::Kind::Body && target.through) {
    // Up to the last piece inside the body, in the order along the sweep;
    // where the profile starts inside the body and is parted into columns,
    // each column's own. A piece is inside where its one point is, or else
    // where any point just inside one of its faces is (mitcad#4068): the
    // split may leave the body's material and the space beside it in one
    // piece (a ring under a profile that spans a groove whose top edges the
    // column walls run along: the groove's faces did not part the column),
    // and such a ring's one point (its centre lies outside it, on the axis)
    // fell in the groove, so the column had no piece inside and was left
    // out. (OCCT's common of such a piece with the body is empty: their
    // faces coincide.) A piece that reaches the sweep's far end lies past
    // the body (the sweep runs a body's whole length past it) and is not
    // looked at again.
    BRepClass3d_SolidClassifier inside(tool);
    std::vector<double> last;
    std::vector<double> position;
    // A revolution's pieces by their angles from its start (mitcad#539).
    const gp_Pnt start = turn ? centre_of_named(sweep, near) : gp_Pnt();
    for (std::size_t i = 0; i < pieces.size(); ++i) {
      GProp_GProps props;
      BRepGProp::VolumeProperties(pieces[i]->occt(), props);
      position.push_back(turn ? angle_about(*turn, start, props.CentreOfMass())
                              : along_of(props.CentreOfMass(), along));
      if (last.size() <= column_of[i]) {
        last.resize(column_of[i] + 1, -std::numeric_limits<double>::infinity());
      }
      const std::optional<gp_Pnt> inner = interior_point(pieces[i]->occt());
      if (inner) {
        inside.Perform(*inner, Precision::Confusion());
      }
      const bool held = (inner && inside.State() == TopAbs_IN) ||
                        (count_named(*pieces[i], unreached) == 0 && holds_any_of(pieces[i]->occt(), inside));
      if (held) {
        last[column_of[i]] = std::max(last[column_of[i]], position.back());
      }
    }
    if (std::none_of(last.begin(), last.end(), [](double v) { return std::isfinite(v); })) {
      throw std::invalid_argument("the sweep does not reach the target body");
    }
    for (std::size_t i = 0; i < pieces.size(); ++i) {
      if (std::isfinite(last[column_of[i]]) && position[i] <= last[column_of[i]] + Precision::Confusion()) {
        kept.push_back(pieces[i]);
      }
    }
  } else {
    // Up to the first crossing of the target along the sweep: each column's
    // pieces are taken in order along the sweep up to the first that the
    // target bounds.
    kept = first_pieces(pieces, column_of, near, along);
    // Up to a body's first face, a piece that reaches the sweep's far end
    // may have wrapped round a body whose outside joins the space ahead of
    // another part of the profile (bodies at different heights, a body that
    // overhangs; To Next, GitHub mitcad/Mitcad#674): the sweep parted again
    // into columns along the body's outline, each column then ends at the
    // first face ahead of it. A column that still reaches the far end meets
    // no face at all.
    const auto along_outline = [&]() -> std::vector<ShapePtr> {
      std::vector<TopoDS_Shape> sets;
      if (!part_walls.IsNull()) {
        sets.push_back(part_walls);
      }
      const TopoDS_Compound through_target = outline_walls(sweep, tool, along);
      if (TopExp_Explorer(through_target, TopAbs_FACE).More()) {
        sets.push_back(start_walls(sweep, near, through_target, along));
      }
      const TopoDS_Compound walls = distinct_walls(sets);
      if (!TopExp_Explorer(walls, TopAbs_FACE).More()) {
        return kept;
      }
      std::vector<ShapePtr> finer;
      std::vector<std::size_t> finer_column;
      std::size_t next_column = 0;
      for (const ShapePtr& column : split_pieces(sweep, walls, far, "the sweep along the target's outline")) {
        for (const ShapePtr& piece : split_pieces(*column, tool, far, "the sweep to its target")) {
          finer.push_back(piece);
          finer_column.push_back(next_column);
        }
        ++next_column;
      }
      return first_pieces(finer, finer_column, near, along);
    };
    if (target.kind == Target::Kind::Body && straight && any_named(kept, unreached)) {
      kept = along_outline();
    } else if (target.kind == Target::Kind::Face && !target.extend && straight && any_named(kept, unreached)) {
      // Up to a face and the faces next to it (To Adjacent Faces) the same:
      // where those faces leave a gap beside a part of the profile (a wall
      // that continues a neighbour smoothly but is not next to the face
      // itself), the space under the faces joins the space past them, and
      // without the columns the whole profile, not only the part under the
      // gap, would reach the far end (GitHub mitcad/Mitcad#674,
      // mitcad#2538). Each column then ends at the first of those faces
      // ahead of it, and the error names only the columns they leave
      // without an end; where the columns cannot be made, the error names
      // the whole sweep's parts.
      try {
        std::vector<ShapePtr> finer = along_outline();
        if (!finer.empty()) {
          kept = std::move(finer);
        }
      } catch (const Cancelled&) {
        throw;
      } catch (const Standard_OutOfMemory&) {
        throw;
      } catch (const std::bad_alloc&) {
        throw;
      } catch (const Standard_Failure&) {
        // The columns could not be made: the whole sweep's parts stay.
      } catch (const std::exception&) {
        // As above.
      }
    }
  }
  if (kept.empty()) {
    throw std::invalid_argument("nothing of the sweep is left before the target");
  }
  if (any_named(kept, unreached)) {
    throw std::invalid_argument(not_across_error(kept, target, near, unreached));
  }
  return fused(kept, "the sweep to its target");
}

ShapePtr fused(const std::vector<ShapePtr>& parts, const char* what, bool merge, double fuzzy) {
  if (parts.empty()) {
    throw std::invalid_argument(std::string(what) + ": nothing to fuse");
  }
  if (parts.size() == 1) {
    return parts.front();
  }
  BRepAlgoAPI_Fuse fuse;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(parts.front()->occt());
  NCollection_List<TopoDS_Shape> tools;
  for (std::size_t i = 1; i < parts.size(); ++i) {
    tools.Append(parts[i]->occt());
  }
  fuse.SetArguments(arguments);
  fuse.SetTools(tools);
  fuse.SetNonDestructive(true);
  if (fuzzy > 0.0) {
    fuse.SetFuzzyValue(fuzzy);
  }
  detail::build(fuse);
  if (!fuse.IsDone() || fuse.HasErrors()) {
    throw std::runtime_error(std::string(what) + ": the parts could not be fused");
  }
  // Merge faces in one plane or surface.
  if (merge) {
    fuse.SimplifyResult();
  }
  FaceNamer namer(fuse.Shape());
  for (const ShapePtr& part : parts) {
    namer.carry(fuse, *part);
  }
  return namer.shape();
}

ShapePtr finished(const Shape& shape, const char* what) {
  // No name held by two faces (finish() would number nothing), no open
  // edge names or merge mark (the namer's shape has none): the shape as it
  // is, checked, without working out its edge and vertex names again
  // (mitcad#2719: a third of an extrusion's preview of detailed profiles).
  if (!shape.has_open_edge_names() && !shape.unified()) {
    std::set<std::string> held;
    bool shared = false;
    for (int i = 0; i < shape.face_count() && !shared; ++i) {
      for (const std::string& name : shape.face_names(i)) {
        if (!held.insert(name).second) {
          shared = true;
          break;
        }
      }
    }
    if (!shared) {
      require_valid(shape.occt(), what);
      std::vector<Shape::NamedFace> faces;
      for (int i = 0; i < shape.face_count(); ++i) {
        if (!shape.face_names(i).empty()) {
          faces.push_back({shape.face(i), shape.face_names(i)});
        }
      }
      auto same = std::make_shared<Shape>(shape.occt(), faces, shape.derived_names());
      same->set_checked_valid(true);
      return same;
    }
  }
  FaceNamer namer(shape.occt());
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& name : shape.face_names(i)) {
      namer.add(shape.face(i), name);
    }
  }
  namer.finish();
  require_valid(namer.result(), what);
  return namer.shape();
}

gp_Pnt point_inside_face(const TopoDS_Face& face) { return point_in(face); }

std::optional<gp_Pnt> interior_point(const TopoDS_Shape& solid) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(solid, props);
  const gp_Pnt centre = props.CentreOfMass();
  BRepClass3d_SolidClassifier classifier(solid, centre, Precision::Confusion());
  if (classifier.State() == TopAbs_IN) {
    return centre;
  }
  const auto inside = [&classifier](const gp_Pnt& point) {
    classifier.Perform(point, Precision::Confusion());
    return classifier.State() == TopAbs_IN;
  };
  // Just inside the middle of a face.
  const double step = 1.0e-3 * std::max(1.0, diagonal(bounds_of(solid)));
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    for (const FacePoint& middle : face_points(TopoDS::Face(f.Current()), 1)) {
      const gp_Pnt candidate = middle.at.Translated(middle.inward * step);
      if (inside(candidate)) {
        return candidate;
      }
    }
  }
  // (mitcad#8038) A solid thinner than that step behind each of them: halfway
  // through it. (The centre of mass of a thin ring lies on its axis, outside
  // it; it was given for a point inside.)
  constexpr int kSteps = 3;
  Halfway halfway(solid);
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    for (const FacePoint& from : face_points(TopoDS::Face(f.Current()), kSteps)) {
      if (const std::optional<gp_Pnt> candidate = halfway.behind(from); candidate && inside(*candidate)) {
        return candidate;
      }
    }
  }
  return std::nullopt;
}

Bnd_Box bounds_of(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::Add(shape, box);
  return box;
}

bool has_face_named(const Shape& shape, const std::string& name) { return count_named(shape, name) > 0; }

// An extrusion from a curved face (mitcad#1848).

bool is_curved_face(const Target& target) {
  return target.kind == Target::Kind::Face && !reference_plane(target_faces(target).front()).has_value();
}

namespace {

// The start face (all its pieces), or with `extend` its surface continued
// past its edges, wide enough to cross everything within `around`; moved
// by the start's offset along `normal`.
TopoDS_Shape start_surface(const Target& start, const gp_Dir& normal, const Bnd_Box& around) {
  const std::vector<TopoDS_Face> faces = target_faces(start);
  const gp_Vec shift = gp_Vec(normal) * start.offset;
  if (start.extend) {
    Bnd_Box all = around;
    for (const TopoDS_Face& face : faces) {
      BRepBndLib::Add(face, all);
    }
    return translated(extended_face(faces.front(), 4.0 * diagonal(all) + 100.0), shift);
  }
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  for (const TopoDS_Face& face : faces) {
    builder.Add(compound, face);
  }
  return translated(compound, shift);
}

// The lowest and the highest place of the box's corners along `along`.
std::pair<double, double> span_along(const Bnd_Box& box, const gp_Dir& along) {
  double low = std::numeric_limits<double>::infinity();
  double high = -std::numeric_limits<double>::infinity();
  for (const gp_Pnt& corner : corners(box)) {
    low = std::min(low, along_of(corner, along));
    high = std::max(high, along_of(corner, along));
  }
  return {low, high};
}

} // namespace

ShapePtr curved_start_side(const std::string& feature, const SweepFace& face, const Target& start,
                           const gp_Dir& normal, const gp_Dir& scan, const ExtrudeSide& side,
                           const gp_Dir& along, double from, const NameList& near, const NameList& far) {
  // +1 when the side runs along `scan` (away from the profile's side of the
  // face), -1 back towards it.
  const double sense = along.Dot(scan) > 0.0 ? 1.0 : -1.0;
  if (side.target && (sense < 0.0 || from != 0.0)) {
    throw std::invalid_argument(
        "unsupported: an extrusion from a curved face up to an object on the profile's side of the face");
  }
  const std::string behind = face_name(feature, "behind", face.regions.front());
  const std::string unreached = face_name(feature, "unreached", face.regions.front());
  const Bnd_Box profile = bounds_of(face.face);
  const TopoDS_Shape surface = start_surface(start, normal, profile);
  // The profile's prism along `scan` from behind the surface, moved back
  // as far as the side reaches, to past it moved forward as far.
  const double moved = (side.target ? 0.0 : std::abs(side.distance)) + std::abs(from) + 1.0;
  const auto [low, high] = span_along(bounds_of(surface), scan);
  const auto [profile_low, profile_high] = span_along(profile, scan);
  const double back = low - moved;
  gp_Trsf to_back;
  to_back.SetTranslation(gp_Vec(scan) * (back - profile_high));
  const SweepFace behind_face = transformed(face, to_back);
  double length = (high + moved) - (back - (profile_high - profile_low));
  if (side.target) {
    length = std::max(length, reach(*side.target, scan, bounds_of(behind_face.face)));
  }
  const ShapePtr prism = named_prism(behind_face, gp_Vec(scan) * length, {behind}, {unreached});
  // From behind up to the first crossing of the surface moved by `shift`
  // along `scan`, its faces there named `names`; a part of the profile that
  // the face does not lie under is not crossed.
  const auto up_to = [&](double shift, const NameList& names) {
    try {
      return trimmed(*prism, start, translated(surface, gp_Vec(scan) * shift), scan, behind, names, unreached,
                     true);
    } catch (const std::invalid_argument& error) {
      // trimmed()'s error of a part without an end, which names that part
      // after kNotAcross (mitcad#2538).
      if (error_message(error.what()).rfind(kNotAcross, 0) != 0) {
        throw;
      }
      throw std::invalid_argument(
          face_error(start.face, "the start face does not lie under the whole profile along the extrusion direction",
                     "start face " + start.face +
                         " does not lie under the whole profile along the extrusion direction"));
    }
  };
  const auto past_behind = [&behind](const Shape& piece) { return !has_face_named(piece, behind); };
  if (side.target) {
    // (The face under the whole profile, checked.)
    up_to(0.0, near);
    const ShapePtr head = trimmed(*prism, *side.target, target_tool(*side.target, scan, bounds_of(prism->occt())),
                                  scan, behind, far, unreached, true);
    return split_keep(*head, surface, near, past_behind, "the extrusion from its start face");
  }
  // The near and the far surface along `scan`: the solid is what lies past
  // the nearer of them up to the farther one.
  const double begin = sense * from;
  const double end = sense * side.distance;
  const bool forward = end > begin;
  const ShapePtr head = up_to(std::max(begin, end), forward ? far : near);
  return split_keep(*head, translated(surface, gp_Vec(scan) * std::min(begin, end)), forward ? near : far,
                    past_behind, "the extrusion from its start face");
}

namespace {

// The curve in the plane's coordinates, exactly: a B-spline or a Bezier
// curve by its poles (same knots, weights and parameters), a conic or a
// line by OCCT's projection onto the plane, which gives those exactly.
// Null for another curve.
occ::handle<Geom2d_Curve> flat_curve(const occ::handle<Geom_Curve>& curve, const gp_Pln& plane) {
  const auto flat = [&plane](const gp_Pnt& p) {
    double u = 0.0;
    double v = 0.0;
    ElSLib::Parameters(plane, p, u, v);
    return gp_Pnt2d(u, v);
  };
  if (const auto spline = occ::down_cast<Geom_BSplineCurve>(curve)) {
    NCollection_Array1<gp_Pnt2d> poles(1, spline->NbPoles());
    for (int i = 1; i <= spline->NbPoles(); ++i) {
      poles.SetValue(i, flat(spline->Pole(i)));
    }
    NCollection_Array1<double> knots(1, spline->NbKnots());
    NCollection_Array1<int> multiplicities(1, spline->NbKnots());
    for (int i = 1; i <= spline->NbKnots(); ++i) {
      knots.SetValue(i, spline->Knot(i));
      multiplicities.SetValue(i, spline->Multiplicity(i));
    }
    if (spline->IsRational()) {
      NCollection_Array1<double> weights(1, spline->NbPoles());
      for (int i = 1; i <= spline->NbPoles(); ++i) {
        weights.SetValue(i, spline->Weight(i));
      }
      return new Geom2d_BSplineCurve(poles, weights, knots, multiplicities, spline->Degree(), spline->IsPeriodic());
    }
    return new Geom2d_BSplineCurve(poles, knots, multiplicities, spline->Degree(), spline->IsPeriodic());
  }
  if (const auto bezier = occ::down_cast<Geom_BezierCurve>(curve)) {
    NCollection_Array1<gp_Pnt2d> poles(1, bezier->NbPoles());
    for (int i = 1; i <= bezier->NbPoles(); ++i) {
      poles.SetValue(i, flat(bezier->Pole(i)));
    }
    if (bezier->IsRational()) {
      NCollection_Array1<double> weights(1, bezier->NbPoles());
      for (int i = 1; i <= bezier->NbPoles(); ++i) {
        weights.SetValue(i, bezier->Weight(i));
      }
      return new Geom2d_BezierCurve(poles, weights);
    }
    return new Geom2d_BezierCurve(poles);
  }
  if (curve->IsKind(STANDARD_TYPE(Geom_Conic)) || curve->IsKind(STANDARD_TYPE(Geom_Line))) {
    return GeomAPI::To2d(curve, plane);
  }
  return {};
}

} // namespace

int exact_offset_pcurves(const TopoDS_Face& face) {
  TopLoc_Location face_location;
  const auto surface = occ::down_cast<Geom_Plane>(BRep_Tool::Surface(face, face_location));
  if (surface.IsNull() || !face_location.IsIdentity()) {
    return 0;
  }
  const gp_Pln plane = surface->Pln();
  const gp_Ax3& axes = plane.Position();
  // The plane's right-hand normal: a 2D offset curve lies to the right of
  // its curve for a positive offset, a 3D one along T x its direction.
  const gp_Dir normal = axes.XDirection().Crossed(axes.YDirection());
  BRep_Builder builder;
  int set = 0;
  for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    TopLoc_Location location;
    double first = 0.0;
    double last = 0.0;
    occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, location, first, last);
    if (curve.IsNull() || !location.IsIdentity()) {
      continue;
    }
    while (const auto trimmed = occ::down_cast<Geom_TrimmedCurve>(curve)) {
      curve = trimmed->BasisCurve();
    }
    const auto offset = occ::down_cast<Geom_OffsetCurve>(curve);
    if (offset.IsNull()) {
      continue;
    }
    const double along = offset->Direction().Dot(normal);
    if (std::abs(std::abs(along) - 1.0) > 1.0e-9) {
      continue;
    }
    occ::handle<Geom_Curve> basis = offset->BasisCurve();
    while (const auto trimmed = occ::down_cast<Geom_TrimmedCurve>(basis)) {
      basis = trimmed->BasisCurve();
    }
    const occ::handle<Geom2d_Curve> flat = flat_curve(basis, plane);
    if (flat.IsNull()) {
      continue;
    }
    const double distance = along > 0.0 ? offset->Offset() : -offset->Offset();
    const occ::handle<Geom2d_Curve> pcurve = new Geom2d_OffsetCurve(flat, distance);
    builder.UpdateEdge(edge, pcurve, face, BRep_Tool::Tolerance(edge));
    builder.Range(edge, face, first, last);
    ++set;
  }
  return set;
}

} // namespace mitcad::geometry::detail
