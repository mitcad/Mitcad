// SPDX-License-Identifier: MIT
#include "loft_skin.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdarg>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <functional>
#include <iterator>
#include <limits>
#include <memory>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>

#include <Adaptor3d_Curve.hxx>
#include <Approx_CurvilinearParameter.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFill_CompatibleWires.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepTools.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BSplCLib.hxx>
#include <Bnd_Box.hxx>
#include <Convert_ParameterisationType.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomAbs_Shape.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomConvert.hxx>
#include <GeomConvert_CompCurveToBSplineCurve.hxx>
#include <GeomFill_SectionGenerator.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Ellipse.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_Sequence.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_XY.hxx>

#include "face_select.hpp"
#include "history.hpp"
#include "loft_merge.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "skin.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

using Curve = occ::handle<Geom_BSplineCurve>;
using Surface = occ::handle<Geom_BSplineSurface>;
using Field = std::function<gp_Vec(double)>;

// The length of a direction takeoff of weight 1 per millimetre of the
// loft's parameter (the chord length between the sections' centres), as
// the bodies stored in the reference models measure it (loft_direction_*).
// Tangent and smooth takeoffs scale with the distance between the sections'
// corresponding vertices instead, point takeoffs with each part's distance
// from the axis (end_rows).
constexpr double kWeightScale = 1.0;

// Faces are sewn within this distance.
constexpr double kSewing = 1.0e-6;

constexpr double kHalfPi = 1.57079632679489661923;
constexpr double kTwoPi = 4.0 * kHalfPi;

// The most a rail may leave a Perpendicular end's section off the face's
// normal (mitcad#2377), radians: half the 1e-6 rad within which the loft
// meets the face, the rest left to the fit of the face's normals.
constexpr double kRailAngle = 5.0e-7;

// A face section's own face as the loft's cap, without its holes: the loft
// takes only its outer boundary (mitcad#1183). A face without holes is
// itself.
TopoDS_Face without_holes(const TopoDS_Face& face) {
  const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
  int wires = 0;
  for (TopExp_Explorer w(forward, TopAbs_WIRE); w.More(); w.Next()) {
    ++wires;
  }
  if (wires <= 1) {
    return face;
  }
  TopoDS_Face outer = TopoDS::Face(forward.EmptyCopied());
  BRep_Builder().Add(outer, BRepTools::OuterWire(forward));
  outer.Orientation(face.Orientation());
  return outer;
}

// (mitcad#5928) A side surface that is one curve: every row of its poles
// along the loft (V) lies at one point within kSewing, so that the face
// would have no area. Two sections that share an edge (faces turned about
// it), with no takeoff along it, loft such a side there.
bool collapsed(const Surface& surface) {
  for (int i = 1; i <= surface->NbUPoles(); ++i) {
    const gp_Pnt first = surface->Pole(i, 1);
    for (int j = 2; j <= surface->NbVPoles(); ++j) {
      if (surface->Pole(i, j).Distance(first) > kSewing) {
        return false;
      }
    }
  }
  return true;
}

gp_Pnt centre_of(const TopoDS_Shape& shape) {
  if (shape.ShapeType() == TopAbs_VERTEX) {
    return BRep_Tool::Pnt(TopoDS::Vertex(shape));
  }
  GProp_GProps props;
  BRepGProp::LinearProperties(shape, props);
  return props.CentreOfMass();
}

// (mitcad#2509) An edge's whole circle or ellipse (a section of one closed
// edge) as the kernel's exact rational form that is continuous in its
// first derivative (Convert_RationalC1: degree 4, each knot three times),
// from where the edge's curve starts, its way, over the edge's parameter
// range; null for other curves. The default form (TgtThetaOver2) is exact
// too, but its quadratic arcs meet at knots twice over, continuous only in
// position in the homogeneous coordinates the loft interpolates its rows
// in: a side lofted through such sections had a crease by its knots at
// every join of the arcs (Continuity C0), which the kernel's offset refuses
// (BRepOffset_C0Geometry: Offset Face on the side of a loft through three
// circles said "the neighboring faces cannot follow the moved faces"), and
// periodic_where_closed could not make it periodic where it closes. The
// rows of this form share its knots and weights, so a side through such
// sections is continuous in its first derivative all round.
Curve whole_conic(const occ::handle<Geom_Curve>& curve, double first, double last) {
  occ::handle<Geom_Curve> basis = curve;
  while (const occ::handle<Geom_TrimmedCurve> trimmed = occ::down_cast<Geom_TrimmedCurve>(basis)) {
    basis = trimmed->BasisCurve();
  }
  if ((!basis->IsKind(STANDARD_TYPE(Geom_Circle)) && !basis->IsKind(STANDARD_TYPE(Geom_Ellipse))) ||
      std::abs(last - first - basis->Period()) > Precision::PConfusion()) {
    return Curve();
  }
  try {
    Curve spline = GeomConvert::CurveToBSplineCurve(basis, Convert_RationalC1);
    if (spline.IsNull() || !spline->IsPeriodic()) {
      return Curve();
    }
    // Opened where the edge starts, once round.
    const gp_Pnt start = curve->Value(first);
    GeomAPI_ProjectPointOnCurve on(start, spline);
    if (on.NbPoints() == 0 || on.LowerDistance() > Precision::Confusion()) {
      return Curve();
    }
    const double from = on.LowerDistanceParameter();
    spline->Segment(from, from + spline->Period());
    if (spline->IsPeriodic() || spline->StartPoint().Distance(start) > Precision::Confusion() ||
        spline->EndPoint().Distance(start) > Precision::Confusion()) {
      return Curve();
    }
    gp_Pnt p;
    gp_Vec way;
    gp_Vec own;
    curve->D1(first, p, way);
    spline->D1(spline->FirstParameter(), p, own);
    if (way.Dot(own) < 0.0) {
      spline->Reverse();
    }
    // Over the edge's range, as the other forms are.
    NCollection_Array1<double> knots(spline->Knots());
    BSplCLib::Reparametrize(first, last, knots);
    spline->SetKnots(knots);
    return spline;
  } catch (const Standard_Failure&) {
    return Curve();
  }
}

// The curve of an edge as a non-periodic B-spline running along the edge
// as it is oriented in its wire.
Curve edge_curve(const TopoDS_Edge& edge) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  if (curve.IsNull()) {
    throw std::invalid_argument("a loft section has an edge without a curve");
  }
  Curve spline = whole_conic(curve, first, last);
  if (spline.IsNull()) {
    spline = GeomConvert::CurveToBSplineCurve(new Geom_TrimmedCurve(curve, first, last));
  }
  if (spline->IsPeriodic()) {
    spline->SetNotPeriodic();
  }
  if (edge.Orientation() == TopAbs_REVERSED) {
    spline->Reverse();
  }
  return spline;
}

std::vector<TopoDS_Edge> wire_edges(const TopoDS_Wire& wire) {
  std::vector<TopoDS_Edge> edges;
  for (BRepTools_WireExplorer it(wire); it.More(); it.Next()) {
    edges.push_back(it.Current());
  }
  return edges;
}

// A point section as the matching algorithm takes it: a wire of one
// degenerated edge.
TopoDS_Wire point_wire(const TopoDS_Vertex& vertex) {
  BRep_Builder builder;
  TopoDS_Edge edge;
  builder.MakeEdge(edge);
  builder.Add(edge, vertex.Oriented(TopAbs_FORWARD));
  builder.Add(edge, vertex.Oriented(TopAbs_REVERSED));
  builder.Degenerated(edge, true);
  TopoDS_Wire wire;
  builder.MakeWire(wire);
  builder.Add(wire, edge);
  wire.Closed(true);
  return wire;
}

// The unit tangent of a curve at u (the direction it runs in).
gp_Vec tangent(const Curve& curve, double u) {
  gp_Pnt p;
  gp_Vec d1;
  curve->D1(u, p, d1);
  if (d1.Magnitude() <= 1.0e-12) {
    // A stationary point: the direction towards a point a little further.
    const double first = curve->FirstParameter();
    const double last = curve->LastParameter();
    const double step = 1.0e-6 * (last - first);
    const double a = std::max(first, u - step);
    const double b = std::min(last, u + step);
    d1 = gp_Vec(curve->Value(a), curve->Value(b));
  }
  return d1.Magnitude() > 0.0 ? d1.Normalized() : gp_Vec(0, 0, 0);
}

// The coefficients (a, b) of v in the plane of x and y: v ~ a x + b y.
std::pair<double, double> decompose(const gp_Vec& v, const gp_Vec& x, const gp_Vec& y) {
  const double xx = x.Dot(x);
  const double xy = x.Dot(y);
  const double yy = y.Dot(y);
  const double det = xx * yy - xy * xy;
  if (std::abs(det) <= 1.0e-14 * std::max(1.0, xx * yy)) {
    return {xx > 0.0 ? v.Dot(x) / xx : 0.0, 0.0};
  }
  const double vx = v.Dot(x);
  const double vy = v.Dot(y);
  return {(vx * yy - vy * xy) / det, (vy * xx - vx * xy) / det};
}

// Whether MITCAD_TRACE_LOFT_BENDS is set (not empty): the fit of the bends
// towards a loft's rails then says on the standard error how near it came
// (a line `loft bends: …`), and when it fails what its breaks are and how
// near each refinement and each piece came (mitcad#2373); nothing else
// changes.
bool tracing_loft_bends() {
#ifdef _WIN32
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, "MITCAD_TRACE_LOFT_BENDS") != 0 || value == nullptr) {
    return false;
  }
  const bool on = value[0] != '\0';
  std::free(value);
  return on;
#else
  const char* value = std::getenv("MITCAD_TRACE_LOFT_BENDS");
  return value != nullptr && value[0] != '\0';
#endif
}

#if defined(__GNUC__) || defined(__clang__)
__attribute__((format(printf, 1, 2)))
#endif
std::string bends_line(const char* format, ...) {
  char line[512];
  va_list args;
  va_start(args, format);
  std::vsnprintf(line, sizeof line, format, args);
  va_end(args);
  return std::string("loft bends: ") + line;
}

// (mitcad#5672) The step of skinned_loft under way, which the trace names
// where the kernel raises an error in it: the kernel's message alone does
// not say which of the loft's curves it was building (the reported
// design's loft along two of its four rails failed with "BSpline curve:
// Knots interval values too close" before its first bend was fitted).
thread_local const char* t_loft_step = "";

// Whether MITCAD_TRACE_LOFT_SIDES is set (not empty): a closed loft along
// rails through three or more sections then says on the standard error
// (lines `loft sides: …`) which of its vertex lines its sections run on
// smoothly through and how each section's pieces were eased there, each
// side face's surface before the faces are joined, why a chain of faces
// did not join into one surface or did not close on itself, and the
// surfaces the faces get (mitcad#5670); nothing else changes.
bool tracing_loft_sides() {
#ifdef _WIN32
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, "MITCAD_TRACE_LOFT_SIDES") != 0 || value == nullptr) {
    return false;
  }
  const bool on = value[0] != '\0';
  std::free(value);
  return on;
#else
  const char* value = std::getenv("MITCAD_TRACE_LOFT_SIDES");
  return value != nullptr && value[0] != '\0';
#endif
}

#if defined(__GNUC__) || defined(__clang__)
__attribute__((format(printf, 1, 2)))
#endif
void sides_trace(const char* format, ...) {
  if (!tracing_loft_sides()) {
    return;
  }
  char line[4096];
  va_list args;
  va_start(args, format);
  std::vsnprintf(line, sizeof line, format, args);
  va_end(args);
  std::fprintf(stderr, "loft sides: %s\n", line);
}

// --- Rails

// A rail and where it meets the sections: the points on the sections and
// the arc lengths along the rail.
struct Rail {
  Spine spine;
  std::vector<gp_Pnt> hits;
  std::vector<double> lengths;
  int vertex = -1; // the sections' vertex it runs through
};

// The i-th of `count` sections or rails in words: "the first profile",
// "the last rail" (of three or more), "profile 12".
std::string place_words(std::size_t i, std::size_t count, const std::string& noun) {
  static const char* const ordinals[] = {"first", "second",  "third",  "fourth", "fifth",
                                         "sixth", "seventh", "eighth", "ninth",  "tenth"};
  if (count > 2 && i + 1 == count) {
    return "the last " + noun;
  }
  if (i < 10) {
    return std::string("the ") + ordinals[i] + " " + noun;
  }
  return noun + " " + std::to_string(i + 1);
}

// A section in words: "the first profile", "the last profile" (of three or
// more), "profile 12".
std::string profile_words(std::size_t i, std::size_t count) { return place_words(i, count, "profile"); }

// A rail in words (mitcad#2373): "the rail" (the only one), "the second
// rail", "the last rail" (of three or more), "rail 12".
std::string rail_words(std::size_t r, std::size_t count) {
  return count == 1 ? std::string("the rail") : place_words(r, count, "rail");
}

// Where the loft's parameter x is along the loft, in words, by the
// profiles at v on either side of it (mitcad#2373): "near the second
// profile", "about halfway from the first profile to the second profile",
// "about a quarter of the way …", "about three quarters of the way …".
std::string along_words(double x, const std::vector<double>& v) {
  const std::size_t n = v.size();
  std::size_t i = 0;
  while (i + 2 < n && x > v[i + 1]) {
    ++i;
  }
  const double share = std::clamp((x - v[i]) / std::max(v[i + 1] - v[i], 1.0e-12), 0.0, 1.0);
  const std::string from = profile_words(i, n);
  const std::string to = profile_words(i + 1, n);
  if (share < 0.125) {
    return "near " + from;
  }
  if (share > 0.875) {
    return "near " + to;
  }
  const std::string way = share < 0.375    ? "about a quarter of the way"
                          : share <= 0.625 ? "about halfway"
                                           : "about three quarters of the way";
  return way + " from " + from + " to " + to;
}

// A distance in millimetres in words: three significant digits.
std::string distance_words(double value) {
  char text[32];
  std::snprintf(text, sizeof text, "%.3g", value);
  return text;
}

std::string point_words(const gp_Pnt& p) {
  char text[96];
  std::snprintf(text, sizeof text, "(%.6g, %.6g, %.6g)", p.X(), p.Y(), p.Z());
  return text;
}

// The error of a rail the loft could not be bent to follow (mitcad#2373):
// for the person the rail by its place among the rails and where along the
// loft, in words; for agents its number, how far along it (`along`, mm),
// the point there (also painted) and `why`. x is the loft's parameter
// there, v the sections'.
std::string not_followed(const std::vector<Rail>& rails, std::size_t r, double along, double x,
                         const std::vector<double>& v, const std::string& why) {
  const gp_Pnt point = rails[r].spine.point(along);
  const std::string where = along_words(x, v);
  return placed_error("the loft could not be bent to follow " + rail_words(r, rails.size()) + " " + where,
                      "rail " + std::to_string(r + 1) + " at " + distance_words(along) + " mm of its " +
                          distance_words(rails[r].spine.length()) + " mm " + point_words(point) + ", " + where +
                          ": " + why,
                      {point_place(point)});
}

// The sections are named as the panel lists them: a solid's Profiles, a
// surface's Sections (`noun`, mitcad#3822: "rail 2 misses the first
// section by 0.5 mm" names the Surface Loft's Rail 2 row and its first
// section).
std::vector<Rail> meet_rails(const std::vector<Path>& paths, const std::vector<SkinSection>& sections,
                             double tolerance, const std::string& noun = "profile") {
  std::vector<Rail> rails;
  for (std::size_t r = 0; r < paths.size(); ++r) {
    const std::string which = "rail " + std::to_string(r + 1);
    Rail rail{Spine(path_wire(paths[r])), {}, {}};
    for (std::size_t i = 0; i < sections.size(); ++i) {
      BRepExtrema_DistShapeShape distance(rail.spine.wire(), sections[i].shape);
      if (!distance.IsDone() || distance.NbSolution() == 0) {
        throw std::invalid_argument(placed_error(which + " does not reach " + place_words(i, sections.size(), noun),
                                                 which + " does not reach section " + std::to_string(i + 1)));
      }
      if (distance.Value() > tolerance) {
        // How far it misses, in words; the nearest points on the rail and
        // the section painted on hover (mitcad#1944).
        const gp_Pnt on_rail = distance.PointOnShape1(1);
        const gp_Pnt on_section = distance.PointOnShape2(1);
        throw std::invalid_argument(placed_error(
            which + " misses " + place_words(i, sections.size(), noun) + " by " + distance_words(distance.Value()) +
                " mm",
            which + " misses section " + std::to_string(i + 1) + " by " + distance_words(distance.Value()) +
                " mm (the most allowed is " + distance_words(tolerance) + " mm): nearest points " +
                point_words(on_rail) + " on the rail and " + point_words(on_section) + " on the section",
            {point_place(on_rail), point_place(on_section)}));
      }
      rail.hits.push_back(distance.PointOnShape2(1));
      rail.lengths.push_back(rail.spine.nearest(distance.PointOnShape1(1)));
    }
    bool up = true;
    bool down = true;
    for (std::size_t i = 1; i < rail.lengths.size(); ++i) {
      up = up && rail.lengths[i] > rail.lengths[i - 1] + tolerance;
      down = down && rail.lengths[i] < rail.lengths[i - 1] - tolerance;
    }
    if (!up && !down) {
      throw std::invalid_argument(which + " does not run through the profiles in order");
    }
    rails.push_back(std::move(rail));
  }
  return rails;
}

// The wire with its edges split at the points that lie inside them;
// `origin` gets every edge of the result with the edge it came from. Closed,
// but for an `open` chain of curves (mitcad#2345), which OCCT's matching of
// the sections must take as open.
TopoDS_Wire split_at(const TopoDS_Wire& wire, const std::vector<gp_Pnt>& points, double tolerance,
                     std::vector<std::pair<TopoDS_Edge, TopoDS_Edge>>& origin, bool open = false) {
  BRep_Builder builder;
  TopoDS_Wire result;
  builder.MakeWire(result);
  for (const TopoDS_Edge& edge : wire_edges(wire)) {
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    TopoDS_Vertex v1;
    TopoDS_Vertex v2;
    TopExp::Vertices(edge, v1, v2);
    std::vector<double> cuts;
    for (const gp_Pnt& point : points) {
      if (curve.IsNull() || BRep_Tool::Pnt(v1).Distance(point) <= tolerance ||
          BRep_Tool::Pnt(v2).Distance(point) <= tolerance) {
        continue;
      }
      GeomAPI_ProjectPointOnCurve projection(point, curve, first, last);
      if (projection.NbPoints() > 0 && projection.LowerDistance() <= tolerance) {
        cuts.push_back(projection.LowerDistanceParameter());
      }
    }
    if (cuts.empty()) {
      builder.Add(result, edge);
      origin.emplace_back(edge, edge);
      continue;
    }
    std::sort(cuts.begin(), cuts.end());
    std::vector<TopoDS_Vertex> vertices{v1};
    std::vector<double> bounds{first};
    for (const double cut : cuts) {
      vertices.push_back(BRepBuilderAPI_MakeVertex(curve->Value(cut)).Vertex());
      bounds.push_back(cut);
    }
    vertices.push_back(v2);
    bounds.push_back(last);
    std::vector<TopoDS_Edge> pieces;
    for (std::size_t k = 0; k + 1 < bounds.size(); ++k) {
      pieces.push_back(BRepBuilderAPI_MakeEdge(curve, vertices[k], vertices[k + 1], bounds[k], bounds[k + 1]).Edge());
    }
    if (edge.Orientation() == TopAbs_REVERSED) {
      std::reverse(pieces.begin(), pieces.end());
    }
    for (const TopoDS_Edge& piece : pieces) {
      const TopoDS_Edge oriented = TopoDS::Edge(piece.Oriented(edge.Orientation()));
      builder.Add(result, oriented);
      origin.emplace_back(oriented, edge);
    }
  }
  result.Closed(!open);
  return result;
}

// A section of one closed edge (a circle, a ring of tangent edges merged
// into one, mitcad#2162) has no vertex of its own: its seam is only where
// its curve happens to start. Split at the rails (`split`, from
// `original`), the two pieces on either side of the seam are joined into
// one, so that the section's vertices are the rails' hits alone and every
// section runs from rail to rail alike (mitcad#2320: a seam on one side of
// rounded rectangles, matched to its own point on the other sections, made
// that side's faces differ from the other side's). `origin` gets the
// joined edge with the closed edge it came from. The split wire as it is
// where the seam is at a rail, or the section has several edges.
TopoDS_Wire without_seam(const TopoDS_Wire& original, const TopoDS_Wire& split, const std::vector<gp_Pnt>& hits,
                         double tolerance, std::vector<std::pair<TopoDS_Edge, TopoDS_Edge>>& origin) {
  const std::vector<TopoDS_Edge> before = wire_edges(original);
  if (before.size() != 1) {
    return split;
  }
  TopoDS_Vertex first;
  TopoDS_Vertex last;
  TopExp::Vertices(before.front(), first, last);
  if (first.IsNull() || !first.IsSame(last)) {
    return split;
  }
  const gp_Pnt seam = BRep_Tool::Pnt(first);
  for (const gp_Pnt& hit : hits) {
    if (seam.Distance(hit) <= tolerance) {
      return split;
    }
  }
  std::vector<TopoDS_Edge> pieces = wire_edges(split);
  if (pieces.size() < 2) {
    return split;
  }
  // From the piece that leaves the seam: the last one then arrives there.
  const auto leaving = std::find_if(pieces.begin(), pieces.end(), [&](const TopoDS_Edge& piece) {
    return TopExp::FirstVertex(piece, true).IsSame(first);
  });
  if (leaving == pieces.end()) {
    return split;
  }
  std::rotate(pieces.begin(), leaving, pieces.end());
  if (!TopExp::LastVertex(pieces.back(), true).IsSame(first)) {
    return split;
  }
  const TopoDS_Edge& arriving = pieces.back();
  const TopoDS_Edge& departing = pieces.front();
  const Curve head = edge_curve(arriving);
  const Curve tail = edge_curve(departing);
  if (head->Degree() != tail->Degree()) {
    return split;
  }
  // Two pieces of one curve: the second goes on where the first ends, its
  // parameter carried on (not rescaled), the knot between them kept once
  // less than the degree where the curve is smooth across its seam (within
  // the kernel's confusion, so that the joined piece stays the curve).
  GeomConvert_CompCurveToBSplineCurve joining(head);
  if (!joining.Add(tail, Precision::Confusion(), true, false, head->Degree() - 1)) {
    return split;
  }
  const Curve joined = joining.BSplineCurve();
  BRepBuilderAPI_MakeEdge edge(joined, TopExp::FirstVertex(arriving, true), TopExp::LastVertex(departing, true),
                               joined->FirstParameter(), joined->LastParameter());
  if (!edge.IsDone()) {
    return split;
  }
  BRep_Builder builder;
  TopoDS_Wire result;
  builder.MakeWire(result);
  for (std::size_t k = 1; k + 1 < pieces.size(); ++k) {
    builder.Add(result, pieces[k]);
  }
  builder.Add(result, edge.Edge());
  result.Closed(true);
  origin.emplace_back(edge.Edge(), before.front());
  return result;
}

// The arc length along a rail at the loft's parameter: a monotone cubic
// through the sections' (v_i, s_i) (Fritsch and Carlson), so that the rail
// is followed smoothly through the middle sections.
class Monotone {
public:
  Monotone(std::vector<double> x, std::vector<double> y) : m_x(std::move(x)), m_y(std::move(y)) {
    const std::size_t n = m_x.size();
    std::vector<double> h(n - 1);
    std::vector<double> d(n - 1);
    for (std::size_t i = 0; i + 1 < n; ++i) {
      h[i] = m_x[i + 1] - m_x[i];
      d[i] = (m_y[i + 1] - m_y[i]) / h[i];
    }
    m_m.assign(n, 0.0);
    m_m.front() = d.front();
    m_m.back() = d.back();
    for (std::size_t i = 1; i + 1 < n; ++i) {
      if (d[i - 1] * d[i] > 0.0) {
        m_m[i] = 3.0 * (h[i - 1] + h[i]) / ((2.0 * h[i] + h[i - 1]) / d[i - 1] + (h[i] + 2.0 * h[i - 1]) / d[i]);
      }
    }
  }

  double operator()(double x) const {
    std::size_t i = 0;
    while (i + 2 < m_x.size() && x > m_x[i + 1]) {
      ++i;
    }
    const double h = m_x[i + 1] - m_x[i];
    const double t = (x - m_x[i]) / h;
    const double t2 = t * t;
    const double t3 = t2 * t;
    return (2 * t3 - 3 * t2 + 1) * m_y[i] + (t3 - 2 * t2 + t) * h * m_m[i] + (-2 * t3 + 3 * t2) * m_y[i + 1] +
           (t3 - t2) * h * m_m[i + 1];
  }

  // The derivative at the first and at the last x (mitcad#2377).
  double start_slope() const { return m_m.front(); }
  double end_slope() const { return m_m.back(); }
  // The derivative at the i-th x (mitcad#7066).
  double slope(std::size_t i) const { return m_m.at(i); }

private:
  std::vector<double> m_x;
  std::vector<double> m_y;
  std::vector<double> m_m;
};

// How far along the line from rail a's point `a` to rail b's point `b` the
// point p lies, as a share of the way from a to b (mitcad#2374): 0 at a and
// on the plane through a at right angles to the line, 1 at b. A loft's
// section is stretched between neighbouring rails by these shares.
double stretch_share(const gp_Pnt& p, const gp_Pnt& a, const gp_Pnt& b) {
  const gp_Vec chord(a, b);
  const double square = chord.SquareMagnitude();
  if (!(square > 0.0)) {
    throw std::runtime_error("the loft could not be stretched between two rails that meet");
  }
  return gp_Vec(a, p).Dot(chord) / square;
}

// The sum of two polynomial B-spline surfaces over the same parameter
// ranges, brought to common degrees and knots.
Surface added(const Surface& a0, const Surface& b0) {
  Surface a = Handle(Geom_BSplineSurface)::DownCast(a0->Copy());
  Surface b = Handle(Geom_BSplineSurface)::DownCast(b0->Copy());
  const int ud = std::max(a->UDegree(), b->UDegree());
  const int vd = std::max(a->VDegree(), b->VDegree());
  a->IncreaseDegree(ud, vd);
  b->IncreaseDegree(ud, vd);
  const double tolerance = Precision::PConfusion();
  a->InsertUKnots(b->UKnots(), b->UMultiplicities(), tolerance, false);
  b->InsertUKnots(a->UKnots(), a->UMultiplicities(), tolerance, false);
  a->InsertVKnots(b->VKnots(), b->VMultiplicities(), tolerance, false);
  b->InsertVKnots(a->VKnots(), a->VMultiplicities(), tolerance, false);
  if (a->NbUPoles() != b->NbUPoles() || a->NbVPoles() != b->NbVPoles()) {
    throw std::runtime_error("the bend towards a rail could not be added to the loft's surface");
  }
  for (int k = 1; k <= a->NbUPoles(); ++k) {
    for (int l = 1; l <= a->NbVPoles(); ++l) {
      a->SetPole(k, l, gp_Pnt(a->Pole(k, l).XYZ() + b->Pole(k, l).XYZ()));
    }
  }
  return a;
}

// A place along the loft's parameter where the bends towards the rails may
// turn less smoothly (mitcad#2373): a section, or where a rail goes on from
// one of its edges to the next; `corner` where a rail turns a corner there.
struct BendBreak {
  double x = 0.0;
  bool section = false;
  bool corner = false;
};

// Edges of a rail meeting at an angle above this (radians) make a corner;
// below it they go on with one tangent (as a sketch's tangency leaves them).
constexpr double kRailCorner = 1.0e-6;

// The arc lengths along the wire where the knots inside its B-spline
// edges are (where their third derivatives may jump).
std::vector<double> knot_lengths(const Spine& spine) {
  std::vector<double> found;
  for (int e = 0; e < spine.edge_count(); ++e) {
    const Spine::EdgeCurve edge = spine.edge_curve(e);
    occ::handle<Geom_Curve> basis = edge.curve;
    while (!Handle(Geom_TrimmedCurve)::DownCast(basis).IsNull()) {
      basis = Handle(Geom_TrimmedCurve)::DownCast(basis)->BasisCurve();
    }
    const Curve spline = Handle(Geom_BSplineCurve)::DownCast(basis);
    if (spline.IsNull()) {
      continue;
    }
    const GeomAdaptor_Curve adaptor(edge.curve, edge.first, edge.last);
    const double margin = Precision::PConfusion() * std::max(1.0, edge.last - edge.first);
    for (int k = 1; k <= spline->NbKnots(); ++k) {
      const double knot = spline->Knot(k);
      if (knot <= edge.first + margin || knot >= edge.last - margin) {
        continue;
      }
      const double local = edge.forward ? GCPnts_AbscissaPoint::Length(adaptor, edge.first, knot)
                                        : GCPnts_AbscissaPoint::Length(adaptor, knot, edge.last);
      found.push_back(spine.edge_start(e) + local);
    }
  }
  return found;
}

// The breaks of the bends in order: the sections at v, and between them
// where each rail's edges meet and where the knots inside its spline
// edges are, at the loft's parameter where the arc length along the rail
// (`lengths`, a monotone cubic per span) reaches them, and `smooth` (the
// knots of the loft's surfaces along it). Between the breaks every bend
// is a smooth function, which the pieces fitted to it reach within the
// fit's tolerance with few samples (one cubic across a knot of a fitted
// spline rail converged slowly, mitcad#2373). Breaks closer than 1e-7 of
// the loft's parameter range are one (a section's place kept): a corner
// that near a section bends the loft by less than the bends are fitted
// to.
std::vector<BendBreak> bend_breaks(const std::vector<Rail>& rails, const std::vector<Monotone>& lengths,
                                   const std::vector<double>& v, const std::vector<double>& smooth) {
  std::vector<BendBreak> breaks;
  for (const double x : v) {
    breaks.push_back({x, true, false});
  }
  for (const double x : smooth) {
    if (x > v.front() && x < v.back()) {
      breaks.push_back({x, false, false});
    }
  }
  for (std::size_t r = 0; r < rails.size(); ++r) {
    const Spine& spine = rails[r].spine;
    const std::vector<double>& s = rails[r].lengths;
    // The loft's parameter where the arc length along the rail is `at`,
    // when that is between two sections.
    const auto parameter_at = [&](double at) -> std::optional<double> {
      for (std::size_t i = 0; i + 1 < v.size(); ++i) {
        const bool up = s[i + 1] > s[i];
        if (at <= std::min(s[i], s[i + 1]) || at >= std::max(s[i], s[i + 1])) {
          continue;
        }
        // The arc length grows (or falls) monotonically over the span.
        double a = v[i];
        double b = v[i + 1];
        for (int k = 0; k < 200; ++k) {
          const double middle = (a + b) / 2;
          if (middle <= a || middle >= b) {
            break;
          }
          if ((lengths[r](middle) < at) == up) {
            a = middle;
          } else {
            b = middle;
          }
        }
        return (a + b) / 2;
      }
      return std::nullopt;
    };
    for (int e = 1; e < spine.edge_count(); ++e) {
      const double joint = spine.edge_start(e);
      const bool corner =
          spine.edge_tangent(e - 1, spine.edge_length(e - 1)).Angle(spine.edge_tangent(e, 0.0)) > kRailCorner;
      if (const std::optional<double> x = parameter_at(joint)) {
        breaks.push_back({*x, false, corner});
      }
      // A joint at a section: its corner is that section's (a joint past
      // the end sections does not bend the loft).
      for (std::size_t i = 0; i < v.size(); ++i) {
        if (std::abs(joint - s[i]) <= 1.0e-9 * std::max(1.0, spine.length())) {
          breaks[i].corner = breaks[i].corner || corner;
        }
      }
    }
    for (const double knot : knot_lengths(spine)) {
      if (const std::optional<double> x = parameter_at(knot)) {
        breaks.push_back({*x, false, false});
      }
    }
  }
  std::stable_sort(breaks.begin(), breaks.end(),
                   [](const BendBreak& a, const BendBreak& b) { return a.x < b.x; });
  const double close = 1.0e-7 * (v.back() - v.front());
  std::vector<BendBreak> merged;
  for (const BendBreak& at : breaks) {
    if (!merged.empty() && at.x - merged.back().x <= close) {
      BendBreak& kept = merged.back();
      if (at.section) {
        kept.x = at.x;
        kept.section = true;
      }
      kept.corner = kept.corner || at.corner;
      continue;
    }
    merged.push_back(at);
  }
  return merged;
}

// Polynomial B-spline curves of one degree over consecutive parameter
// ranges, each starting where the one before ends and at its end point,
// joined into one curve; `joints` gets the index of each joint's knot,
// whose multiplicity is the degree (the curves meet there, nothing more).
Curve joined_pieces(const std::vector<Curve>& pieces, std::vector<int>& joints) {
  const int degree = pieces.front()->Degree();
  std::vector<gp_Pnt> poles;
  std::vector<double> knots;
  std::vector<int> mults;
  joints.clear();
  for (std::size_t p = 0; p < pieces.size(); ++p) {
    const Curve& piece = pieces[p];
    if (piece->Degree() != degree || piece->IsRational()) {
      throw std::runtime_error("the bends towards the rails could not be joined");
    }
    for (int k = p == 0 ? 1 : 2; k <= piece->NbPoles(); ++k) {
      poles.push_back(piece->Pole(k));
    }
    for (int k = 1; k <= piece->NbKnots(); ++k) {
      if (p > 0 && k == 1) {
        // The joint: the knot ending the curve before, once less.
        mults.back() = degree;
        joints.push_back(static_cast<int>(knots.size()));
        continue;
      }
      knots.push_back(piece->Knot(k));
      mults.push_back(piece->Multiplicity(k));
    }
  }
  NCollection_Array1<gp_Pnt> pole_array(1, static_cast<int>(poles.size()));
  for (std::size_t k = 0; k < poles.size(); ++k) {
    pole_array(static_cast<int>(k) + 1) = poles[k];
  }
  NCollection_Array1<double> knot_array(1, static_cast<int>(knots.size()));
  NCollection_Array1<int> mult_array(1, static_cast<int>(mults.size()));
  for (std::size_t k = 0; k < knots.size(); ++k) {
    knot_array(static_cast<int>(k) + 1) = knots[k];
    mult_array(static_cast<int>(k) + 1) = mults[k];
  }
  return new Geom_BSplineCurve(pole_array, knot_array, mult_array, degree);
}

// The bends' pieces (per rail one per span between neighbouring breaks)
// joined into one curve per rail, all in one basis. At a break where no
// rail turns a corner the joint's knot is lowered so that the curves' first
// derivatives are continuous there, and once more, their second ones,
// where every rail's bend allows that within `tolerance` (each piece was
// fitted with its own derivatives at its ends, so they meet with one
// tangent where the bend has one); at a corner the curves keep a corner.
std::vector<Curve> joined_bends(const std::vector<std::vector<Curve>>& fitted, const std::vector<BendBreak>& breaks,
                                double tolerance) {
  std::vector<Curve> bends;
  std::vector<int> joints;
  for (const std::vector<Curve>& pieces : fitted) {
    bends.push_back(joined_pieces(pieces, joints));
  }
  // Every curve's knot lowered to the multiplicity, or none.
  const auto lowered = [&](int index, int multiplicity) {
    std::vector<Curve> copies;
    for (const Curve& bend : bends) {
      Curve copy = Handle(Geom_BSplineCurve)::DownCast(bend->Copy());
      if (!copy->RemoveKnot(index, multiplicity, tolerance)) {
        return false;
      }
      copies.push_back(copy);
    }
    bends = copies;
    return true;
  };
  const int degree = bends.front()->Degree();
  for (std::size_t j = 0; j < joints.size() && j + 1 < breaks.size(); ++j) {
    if (breaks[j + 1].corner || degree < 2) {
      continue;
    }
    if (lowered(joints[j], degree - 1) && degree > 2) {
      lowered(joints[j], degree - 2);
    }
  }
  return bends;
}

// --- End conditions

// A face next to a face section, across one of its edges; across a joined
// edge of merged tangent edges (mitcad#2162) the faces next to the edges it
// joins, each where its edge is nearest.
class Neighbour {
public:
  Neighbour(const TopoDS_Face& face, const TopoDS_Edge& edge) { add(face, edge); }

  void add(const TopoDS_Face& face, const TopoDS_Edge& edge) {
    Piece piece;
    piece.surface = BRep_Tool::Surface(face);
    piece.reversed = face.Orientation() == TopAbs_REVERSED;
    BRepTools::UVBounds(face, piece.u0, piece.u1, piece.v0, piece.v1);
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      if (e.Current().IsSame(edge)) {
        piece.edge = TopoDS::Edge(e.Current());
        break;
      }
    }
    piece.curve = BRep_Tool::Curve(piece.edge, piece.first, piece.last);
    if (piece.curve.IsNull()) {
      throw std::invalid_argument("an edge of a face section has no curve");
    }
    m_pieces.push_back(piece);
  }

  // The geometry of the face at a point of the edge: its normal out of the
  // material, the direction across the edge out of the face (its tangent
  // plane continued), and its derivatives for curvatures.
  struct Local {
    gp_Vec normal;
    gp_Vec across;
    gp_Vec su, sv, suu, suv, svv;
  };

  Local at(const gp_Pnt& p) const {
    // The piece whose edge is nearest.
    const Piece* nearest = &m_pieces.front();
    if (m_pieces.size() > 1) {
      double least = std::numeric_limits<double>::max();
      for (const Piece& piece : m_pieces) {
        GeomAPI_ProjectPointOnCurve on(p, piece.curve, piece.first, piece.last);
        const double d = on.NbPoints() > 0 ? on.LowerDistance()
                                           : std::min(p.Distance(piece.curve->Value(piece.first)),
                                                      p.Distance(piece.curve->Value(piece.last)));
        if (d < least) {
          least = d;
          nearest = &piece;
        }
      }
    }
    const Piece& m = *nearest;
    GeomAPI_ProjectPointOnSurf projection(p, m.surface, m.u0, m.u1, m.v0, m.v1);
    if (projection.NbPoints() == 0) {
      throw std::runtime_error("a section's edge could not be found on the face next to it");
    }
    double u = 0.0;
    double v = 0.0;
    projection.LowerDistanceParameters(u, v);
    Local local;
    gp_Pnt q;
    m.surface->D2(u, v, q, local.su, local.sv, local.suu, local.svv, local.suv);
    gp_Vec n = local.su.Crossed(local.sv);
    if (n.Magnitude() <= 1.0e-12) {
      throw std::runtime_error("the face next to a section has no normal at its edge");
    }
    n.Normalize();
    local.normal = m.reversed ? -n : n;
    GeomAPI_ProjectPointOnCurve on_edge(p, m.curve, m.first, m.last);
    const double t = on_edge.NbPoints() > 0 ? on_edge.LowerDistanceParameter() : m.first;
    gp_Pnt e;
    gp_Vec d1;
    m.curve->D1(t, e, d1);
    if (m.edge.Orientation() == TopAbs_REVERSED) {
      d1.Reverse();
    }
    // The face lies to the left of its edges about its normal.
    gp_Vec across = d1.Crossed(local.normal);
    across -= local.normal * across.Dot(local.normal);
    if (across.Magnitude() <= 1.0e-12) {
      throw std::runtime_error("the face next to a section has no direction across its edge");
    }
    local.across = across.Normalized();
    return local;
  }

  // The second fundamental form at the point in direction d: the normal
  // component of the second derivative of a curve on the face with first
  // derivative d.
  static double second(const Local& local, const gp_Vec& d) {
    const auto [a, b] = decompose(d, local.su, local.sv);
    return a * a * local.suu.Dot(local.normal) + 2 * a * b * local.suv.Dot(local.normal) +
           b * b * local.svv.Dot(local.normal);
  }

private:
  struct Piece {
    occ::handle<Geom_Surface> surface;
    bool reversed = false;
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    TopoDS_Edge edge;
    occ::handle<Geom_Curve> curve;
    double first = 0.0, last = 0.0;
  };
  std::vector<Piece> m_pieces;
};

// Tangent to Face at a chain of curves (mitcad#4438): for each of the
// section's curves the face to continue across the boundary edges of it
// that the curve runs along, as a face section's neighbour across its edge
// (so `across` points out of the face). Every one of nine points along each
// curve must lie on such an edge within kOnEdge (the import's geometric
// tolerance, mitcad#224); else the section is refused in words. Seams and
// degenerate edges are no boundary.
std::vector<std::shared_ptr<const Neighbour>> boundary_neighbours(const TopoDS_Face& face,
                                                                  const std::vector<Curve>& curves,
                                                                  const char* which) {
  constexpr double kOnEdge = 0.01;
  constexpr int kSamples = 9;
  std::vector<TopoDS_Edge> edges;
  for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    if (BRep_Tool::Degenerated(edge) || BRep_Tool::IsClosed(edge, face)) {
      continue;
    }
    edges.push_back(edge);
  }
  const std::string off = std::string("the ") + which +
                          " section does not run along the edges of the face it is to continue tangentially: pick "
                          "a face beside the section's edges";
  std::vector<std::shared_ptr<const Neighbour>> neighbours;
  for (const Curve& curve : curves) {
    std::vector<bool> on(edges.size(), false);
    for (int k = 0; k < kSamples; ++k) {
      const double u =
          curve->FirstParameter() + (curve->LastParameter() - curve->FirstParameter()) * (k + 0.5) / kSamples;
      const TopoDS_Vertex point = BRepBuilderAPI_MakeVertex(curve->Value(u)).Vertex();
      bool found = false;
      for (std::size_t e = 0; e < edges.size(); ++e) {
        BRepExtrema_DistShapeShape distance(point, edges[e]);
        if (distance.IsDone() && distance.NbSolution() > 0 && distance.Value() <= kOnEdge) {
          on[e] = true;
          found = true;
        }
      }
      if (!found) {
        throw std::invalid_argument(off);
      }
    }
    std::shared_ptr<Neighbour> neighbour;
    for (std::size_t e = 0; e < edges.size(); ++e) {
      if (!on[e]) {
        continue;
      }
      if (neighbour) {
        neighbour->add(face, edges[e]);
      } else {
        neighbour = std::make_shared<Neighbour>(face, edges[e]);
      }
    }
    neighbours.push_back(neighbour);
  }
  return neighbours;
}

// The vector two edges meeting at a vertex both leave it with: the line
// where the planes of the edges' takeoffs (each with its edge's tangent)
// meet, its component along `axis` the mean of theirs; in one plane the
// point where the takeoffs, slid along their edges, meet.
gp_Vec corner_vector(const gp_Vec& d_prev, const gp_Vec& t_prev, const gp_Vec& d_next, const gp_Vec& t_next,
                     const gp_Vec& axis) {
  const gp_Vec mean = (d_prev + d_next) / 2;
  gp_Vec n1 = t_prev.Crossed(d_prev);
  gp_Vec n2 = t_next.Crossed(d_next);
  if (n1.Magnitude() <= 1.0e-12 || n2.Magnitude() <= 1.0e-12) {
    return mean;
  }
  n1.Normalize();
  n2.Normalize();
  gp_Vec line = n1.Crossed(n2);
  if (line.Magnitude() <= 1.0e-6) {
    // One plane: d_next + l t_next = d_prev + m t_prev.
    if (t_prev.Crossed(t_next).Magnitude() <= 1.0e-6) {
      return mean;
    }
    const auto [l, m] = decompose(d_prev - d_next, t_next, -t_prev);
    return ((d_next + t_next * l) + (d_prev + t_prev * m)) / 2;
  }
  line.Normalize();
  if (line.Dot(mean) < 0.0) {
    line.Reverse();
  }
  const double along = line.Dot(axis);
  const double target = mean.Dot(axis);
  if (std::abs(along) <= 1.0e-6 || target <= 0.0) {
    return line * ((d_prev.Magnitude() + d_next.Magnitude()) / 2);
  }
  return line * (target / along);
}

// The first and second derivatives an end condition asks for along every
// edge of its section (from the section into the loft), as fields over the
// edges' parameters, shared at the vertices.
struct Takeoffs {
  std::vector<Field> first;
  std::vector<Field> second; // Smooth
};

// The takeoff fields along the section's edges, adjusted at the vertices
// so that neighbouring edges leave each vertex with one vector: each
// edge's takeoff scaled and slid along the edge, blended linearly between
// its ends.
// An open section (a chain of curves, mitcad#2345) has no corner at its
// ends: there each end edge keeps its own takeoff.
// `walls` (Keep Opening, mitcad#5928; a Perpendicular end along rails,
// mitcad#7061): a takeoff that vanishes at an end of its edge (where the
// sections meet) has nothing to adjust there, and the edge keeps its own
// takeoff towards that end (scaled as at its other end), so that the takeoff
// grows from that end as the distance between the sections' points does.
std::vector<Field> with_corners(const std::vector<Curve>& curves, const std::vector<Field>& takeoff,
                                const gp_Vec& axis, bool open = false, bool walls = false) {
  const std::size_t count = curves.size();
  std::vector<gp_Vec> corners(count + 1);
  corners[count] = takeoff[count - 1](curves[count - 1]->LastParameter());
  for (std::size_t a = 0; a < count; ++a) {
    if (open && a == 0) {
      corners[a] = takeoff[a](curves[a]->FirstParameter());
      continue;
    }
    const std::size_t prev = (a + count - 1) % count;
    const double ue = curves[prev]->LastParameter();
    const double us = curves[a]->FirstParameter();
    corners[a] = corner_vector(takeoff[prev](ue), tangent(curves[prev], ue), takeoff[a](us), tangent(curves[a], us), axis);
  }
  std::vector<Field> fields;
  for (std::size_t j = 0; j < count; ++j) {
    const Curve curve = curves[j];
    const Field d = takeoff[j];
    const double u0 = curve->FirstParameter();
    const double u1 = curve->LastParameter();
    const gp_Vec ca = corners[j];
    const gp_Vec cb = open && j + 1 == count ? corners[count] : corners[(j + 1) % count];
    // Plain variables, not structured bindings: a lambda may capture those
    // only from C++20 on.
    std::pair<double, double> start = decompose(ca, d(u0), tangent(curve, u0));
    std::pair<double, double> end = decompose(cb, d(u1), tangent(curve, u1));
    if (walls) {
      // (mitcad#5928) Within 1e-9 of the edge's larger takeoff (or 1e-12
      // mm over the span all along): none.
      const double a = d(u0).Magnitude();
      const double b = d(u1).Magnitude();
      const double most = std::max(a, b);
      const bool none_a = most <= 1.0e-12 || a <= 1.0e-9 * most;
      const bool none_b = most <= 1.0e-12 || b <= 1.0e-9 * most;
      if (none_a && none_b) {
        start = {1.0, 0.0};
        end = {1.0, 0.0};
      } else if (none_a) {
        start = end;
      } else if (none_b) {
        end = start;
      }
    }
    const double ka = start.first;
    const double la = start.second;
    const double kb = end.first;
    const double lb = end.second;
    fields.push_back([=](double u) {
      if (u <= u0) {
        return ca;
      }
      if (u >= u1) {
        return cb;
      }
      const double s = (u - u0) / (u1 - u0);
      return d(u) * ((1 - s) * ka + s * kb) + tangent(curve, u) * ((1 - s) * la + s * lb);
    });
  }
  return fields;
}

// The second derivatives of a Smooth end: along each edge the normal
// component the neighbouring face's curvature asks for, the rest blended
// between the vertices, where both faces' conditions hold.
std::vector<Field> curvature_fields(const std::vector<Curve>& curves, const std::vector<Field>& first,
                                    const std::vector<Neighbour>& neighbours) {
  const std::size_t count = curves.size();
  const auto local = [&](std::size_t j, double u) { return neighbours[j].at(curves[j]->Value(u)); };
  std::vector<gp_Vec> corners(count);
  for (std::size_t a = 0; a < count; ++a) {
    const std::size_t prev = (a + count - 1) % count;
    const double ue = curves[prev]->LastParameter();
    const double us = curves[a]->FirstParameter();
    const gp_Vec c = first[a](us);
    const Neighbour::Local lp = local(prev, ue);
    const Neighbour::Local ln = local(a, us);
    const double sp = Neighbour::second(lp, c);
    const double sn = Neighbour::second(ln, c);
    const double g = lp.normal.Dot(ln.normal);
    if (std::abs(g) >= 1.0 - 1.0e-9) {
      corners[a] = ln.normal * ((sp * (g > 0 ? 1.0 : -1.0) + sn) / 2);
    } else {
      // c2 = x n_prev + y n_next with c2.n_prev = sp, c2.n_next = sn.
      const double det = 1.0 - g * g;
      const double x = (sp - g * sn) / det;
      const double y = (sn - g * sp) / det;
      corners[a] = lp.normal * x + ln.normal * y;
    }
  }
  std::vector<Field> fields;
  for (std::size_t j = 0; j < count; ++j) {
    const Curve curve = curves[j];
    const Field f = first[j];
    const Neighbour& neighbour = neighbours[j];
    const double u0 = curve->FirstParameter();
    const double u1 = curve->LastParameter();
    const gp_Vec ca = corners[j];
    const gp_Vec cb = corners[(j + 1) % count];
    const Neighbour::Local l0 = neighbour.at(curve->Value(u0));
    const Neighbour::Local l1 = neighbour.at(curve->Value(u1));
    const gp_Vec ra = ca - l0.normal * ca.Dot(l0.normal);
    const gp_Vec rb = cb - l1.normal * cb.Dot(l1.normal);
    fields.push_back([=, &neighbour](double u) {
      if (u <= u0) {
        return ca;
      }
      if (u >= u1) {
        return cb;
      }
      const double s = (u - u0) / (u1 - u0);
      const Neighbour::Local l = neighbour.at(curve->Value(u));
      const gp_Vec rest = ra * (1 - s) + rb * s;
      return l.normal * Neighbour::second(l, f(u)) + (rest - l.normal * rest.Dot(l.normal));
    });
  }
  return fields;
}

// One section after matching: a point, or its edges' curves in order.
struct Matched {
  bool point = false;
  bool open = false; // a chain of curves that does not close (mitcad#2345)
  gp_Pnt tip;
  gp_Pnt centre;
  std::vector<TopoDS_Edge> edges;
  std::vector<TopoDS_Edge> origins; // the section's own edge each came from
  std::vector<Curve> curves;
};

// The curves of one edge index across the sections, made compatible.
struct Strip {
  int degree = 0;
  NCollection_Array1<double> knots;
  NCollection_Array1<int> mults;
  std::vector<NCollection_Array1<gp_Pnt>> poles; // per section
  std::vector<NCollection_Array1<double>> weights;
  std::vector<Curve> curves; // per section; null for a point
  int pole_count() const { return poles.front().Length(); }
};

// The mean distance between the corresponding vertices of sections a and b
// (each strip's first point; a point section's tip).
double vertex_reach(const std::vector<Strip>& strips, std::size_t a, std::size_t b) {
  double sum = 0.0;
  for (const Strip& strip : strips) {
    sum += strip.poles[a](1).Distance(strip.poles[b](1));
  }
  return sum / static_cast<double>(strips.size());
}

// The plane normal of a section pointing towards its neighbour section.
gp_Vec towards(const gp_Dir& normal, const gp_Pnt& centre, const gp_Pnt& neighbour) {
  gp_Vec n(normal);
  return n.Dot(gp_Vec(centre, neighbour)) < 0.0 ? -n : n;
}

// Twice the area the section's curves go round, along the normal they run
// counter-clockwise about.
gp_Vec area_round(const std::vector<Curve>& curves, const gp_Pnt& centre) {
  gp_Vec area;
  gp_Vec previous;
  bool started = false;
  gp_Vec first;
  for (const Curve& curve : curves) {
    for (int k = 0; k < 16; ++k) {
      const double u = curve->FirstParameter() + (curve->LastParameter() - curve->FirstParameter()) * k / 16;
      const gp_Vec p(centre, curve->Value(u));
      if (started) {
        area += previous.Crossed(p);
      } else {
        first = p;
        started = true;
      }
      previous = p;
    }
  }
  area += previous.Crossed(first);
  return area;
}

// +1 when the section's curves run counter-clockwise about the normal.
double turning(const std::vector<Curve>& curves, const gp_Vec& normal, const gp_Pnt& centre) {
  return area_round(curves, centre).Dot(normal) >= 0.0 ? 1.0 : -1.0;
}

// (mitcad#6357) Whether a closed section runs the same way round as the one
// before it, both seen along the way from that one's centre to its own. A
// loft whose sections go round a ring turns away from any one axis, so the
// sections are compared pair by pair. Where that way lies in the plane of
// either (sections beside or round one another in one plane) it does not
// tell the sides of the plane apart: the sections' own normals do.
bool same_way_round(const std::vector<Curve>& before, const gp_Pnt& before_centre, const std::vector<Curve>& here,
                    const gp_Pnt& here_centre, double tolerance) {
  constexpr double kInPlane = 1.0e-6;
  const gp_Vec area_before = area_round(before, before_centre);
  const gp_Vec area_here = area_round(here, here_centre);
  const gp_Vec way(before_centre, here_centre);
  const double along_before = area_before.Dot(way);
  const double along_here = area_here.Dot(way);
  const double length = way.Magnitude();
  if (length <= tolerance || std::abs(along_before) <= kInPlane * length * area_before.Magnitude() ||
      std::abs(along_here) <= kInPlane * length * area_here.Magnitude()) {
    return area_before.Dot(area_here) >= 0.0;
  }
  return (along_before > 0.0) == (along_here > 0.0);
}

// (mitcad#2794) A section that is one whole circle, by the angle round it:
// 0 where its curve starts, growing the way the curve runs, 2 pi at its
// end; the curve's parameter at an angle and back.
class CircleAngles {
public:
  // The section's angles along `curve` (its curve in a strip); none when
  // the section is not one closed edge on a circle. The curve itself is
  // measured, whatever its edge's kind: Tangent Edges: Merge (mitcad#2162,
  // which the `.f3d` dumps ask for) makes a circle one B-spline edge by arc
  // length, within 1e-8 mm of it.
  static std::shared_ptr<const CircleAngles> of(const Matched& section, const Curve& curve) {
    if (section.point || section.open || section.edges.size() != 1 || curve.IsNull()) {
      return nullptr;
    }
    const double u0 = curve->FirstParameter();
    const double u1 = curve->LastParameter();
    if (!(u1 > u0)) {
      return nullptr;
    }
    const gp_Pnt start = curve->Value(u0);
    if (start.Distance(curve->Value(u1)) > Precision::Confusion()) {
      return nullptr;
    }
    // The circle through three points a third of the way round apart.
    const gp_Vec a(start, curve->Value(u0 + (u1 - u0) / 3));
    const gp_Vec b(start, curve->Value(u0 + 2 * (u1 - u0) / 3));
    const gp_Vec normal = a.Crossed(b);
    const double square = normal.SquareMagnitude();
    if (!(square > 1.0e-24)) {
      return nullptr;
    }
    const gp_Vec offset = (b.Crossed(normal) * a.SquareMagnitude() + normal.Crossed(a) * b.SquareMagnitude()) /
                          (2.0 * square);
    const gp_Pnt centre = start.Translated(offset);
    const double radius = offset.Magnitude();
    const gp_Dir n(normal);
    // Every point of the curve on it, within 1e-6 of its size.
    const double tolerance = 1.0e-6 * std::max(1.0, radius);
    for (int k = 0; k < 64; ++k) {
      const gp_Vec v(centre, curve->Value(u0 + (u1 - u0) * (k + 0.5) / 64));
      if (std::abs(v.Magnitude() - radius) > tolerance || std::abs(v.Dot(gp_Vec(n))) > tolerance) {
        return nullptr;
      }
    }
    const gp_Vec x(centre, start);
    gp_Vec axis(n);
    gp_Pnt p;
    gp_Vec d1;
    curve->D1(u0, p, d1);
    if (axis.Crossed(x).Dot(d1) < 0.0) {
      axis.Reverse();
    }
    return std::shared_ptr<const CircleAngles>(new CircleAngles(curve, centre, gp_Dir(axis), gp_Dir(x), u0, u1));
  }

  double first() const { return m_u0; }
  double last() const { return m_u1; }

  // The angle of the curve's point at u, between 0 and 2 pi.
  double angle(double u) const {
    const gp_Vec v(m_centre, m_curve->Value(u));
    double a = std::atan2(v.Dot(m_y), v.Dot(m_x));
    // The turn nearest to the parameter's share of the way round.
    const double guide = kTwoPi * (u - m_u0) / (m_u1 - m_u0);
    a += kTwoPi * std::round((guide - a) / kTwoPi);
    return std::clamp(a, 0.0, kTwoPi);
  }

  // The parameter of the curve's point at the angle `target` (0 to 2 pi).
  double parameter(double target) const {
    if (target <= 0.0) {
      return m_u0;
    }
    if (target >= kTwoPi) {
      return m_u1;
    }
    double u = m_u0 + (m_u1 - m_u0) * target / kTwoPi;
    for (int k = 0; k < 50; ++k) {
      gp_Pnt p;
      gp_Vec d1;
      m_curve->D1(u, p, d1);
      const gp_Vec v(m_centre, p);
      const double rate = gp_Vec(m_axis).Crossed(v).Dot(d1) / v.SquareMagnitude();
      const double off = angle(u) - target;
      if (std::abs(off) <= 1.0e-15 || !(std::abs(rate) > 1.0e-300)) {
        break;
      }
      u = std::clamp(u - off / rate, m_u0, m_u1);
    }
    return u;
  }

private:
  CircleAngles(Curve curve, const gp_Pnt& centre, const gp_Dir& axis, const gp_Dir& x, double u0, double u1)
      : m_curve(std::move(curve)), m_centre(centre), m_axis(axis), m_x(x), m_y(gp_Vec(axis).Crossed(gp_Vec(x))),
        m_u0(u0), m_u1(u1) {}

  Curve m_curve;
  gp_Pnt m_centre;
  gp_Dir m_axis;
  gp_Dir m_x;
  gp_Dir m_y;
  double m_u0 = 0.0;
  double m_u1 = 0.0;
};

// (mitcad#2794) A field along a whole circle as the `.f3d` files' lofts
// store their end conditions' fields there: cubic in the angle between each
// two neighbouring quarter points of the circle from its start, the cubic
// Hermite one through the field's values there. `exact` takes its own
// derivative there (by the angle, over the quarter: times pi / 2); `rest`,
// added to it, its derivative by the angle as the derivative over the
// quarter (not times pi / 2). The stored lofts between two circles with a
// Direction end have exactly these fields: the takeoff all `exact`; the
// free far end's derivative 2 c - (c.d) d split into the chord c, `exact`,
// and the rest c - (c.d) d (and a weight's part along d), `rest`
// (loft_direction_0, _20, _w05, _w15, _w2, _w3, and with the condition at
// the end, diff_loft_condition_end: their volumes within 1e-8). Each
// quarter's ends hold the field's value, so the field is continuous in its
// first derivative all round.
Field by_quarters(const std::shared_ptr<const CircleAngles>& circle, const Field& exact, const Field& rest) {
  const double step = 1.0e-4; // radians, for the derivatives by the angle
  const auto at = [&circle](double angle) {
    // Round the closed circle.
    const double a = angle < 0.0 ? angle + kTwoPi : angle > kTwoPi ? angle - kTwoPi : angle;
    return circle->parameter(a);
  };
  const auto total = [&](double u) { return rest ? exact(u) + rest(u) : exact(u); };
  std::array<gp_Vec, 5> values;
  std::array<gp_Vec, 5> slopes;
  for (std::size_t k = 0; k < 5; ++k) {
    const double angle = kHalfPi * static_cast<double>(k);
    values[k] = total(at(angle));
    const double before = at(angle - step);
    const double after = at(angle + step);
    slopes[k] = (exact(after) - exact(before)) * (kHalfPi / (2.0 * step));
    if (rest) {
      slopes[k] += (rest(after) - rest(before)) / (2.0 * step);
    }
  }
  return [circle, values, slopes](double u) {
    const double angle = circle->angle(u);
    const std::size_t k = std::min<std::size_t>(3, static_cast<std::size_t>(std::max(0.0, angle / kHalfPi)));
    const double t = std::clamp(angle / kHalfPi - static_cast<double>(k), 0.0, 1.0);
    const double t2 = t * t;
    const double t3 = t2 * t;
    return values[k] * (2 * t3 - 3 * t2 + 1) + slopes[k] * (t3 - 2 * t2 + t) + values[k + 1] * (3 * t2 - 2 * t3) +
           slopes[k + 1] * (t3 - t2);
  };
}

// What an end asks of every pole row of every face: first derivatives (S_v
// along the loft) and second ones, per face and pole.
struct EndRows {
  int order = 0;
  std::vector<std::vector<gp_Vec>> first;
  std::vector<std::vector<gp_Vec>> second;
  // A Perpendicular end on a face (mitcad#2345), a Direction end by
  // quarters (mitcad#2794) and the far end of one: the first derivatives
  // the rows are fitted to, per face, which skin_surfaces holds them to.
  std::vector<Field> wanted;
  // (mitcad#2794) A Direction end by quarters at a whole circle: the
  // takeoffs themselves (per face, the derivative by the loft's parameter,
  // without the sign into the loft), the circle's angles, and whether the
  // far section is a whole circle too (far_end then fits it by quarters).
  std::vector<Field> exact;
  std::shared_ptr<const CircleAngles> circle;
  bool far_circle = false;
};

// The normals of the face a Perpendicular end leaves at right angles
// (mitcad#2345) at points of the section, which must lie on it within
// kOnFace: the unit normal of its surface where the point projects onto
// it, in the face's orientation.
class FaceNormals {
public:
  FaceNormals(const TopoDS_Face& face, const char* which) : m_which(which) {
    m_surface = BRep_Tool::Surface(face);
    if (m_surface.IsNull()) {
      throw std::invalid_argument(std::string("the face of the ") + which + " condition has no surface");
    }
    m_reversed = face.Orientation() == TopAbs_REVERSED;
    BRepTools::UVBounds(face, m_u0, m_u1, m_v0, m_v1);
  }

  gp_Vec at(const gp_Pnt& p) const {
    GeomAPI_ProjectPointOnSurf projection(p, m_surface, m_u0, m_u1, m_v0, m_v1);
    if (projection.NbPoints() == 0 || projection.LowerDistance() > kOnFace) {
      const std::string off =
          projection.NbPoints() == 0 ? std::string() : distance_words(projection.LowerDistance()) + " mm ";
      throw std::invalid_argument("the " + m_which + " section lies " + off +
                                  "off the face it is to leave at right angles; it must lie on the face");
    }
    double u = 0.0;
    double v = 0.0;
    projection.LowerDistanceParameters(u, v);
    gp_Pnt q;
    gp_Vec su;
    gp_Vec sv;
    m_surface->D1(u, v, q, su, sv);
    gp_Vec n = su.Crossed(sv);
    if (n.Magnitude() <= 1.0e-12) {
      throw std::invalid_argument("the face the " + m_which + " section is to leave at right angles has no normal " +
                                  "where the section lies on it");
    }
    n.Normalize();
    return m_reversed ? -n : n;
  }

  // The import's geometric tolerance (mitcad#224).
  static constexpr double kOnFace = 0.01;

private:
  std::string m_which;
  occ::handle<Geom_Surface> m_surface;
  bool m_reversed = false;
  double m_u0 = 0.0, m_u1 = 0.0, m_v0 = 0.0, m_v1 = 0.0;
};

// How fast a Perpendicular end leaves its section along rails
// (mitcad#2377): for face `j` of the section, a point of the section on it
// and the point of the section next to it that goes with that one, the length
// of the takeoff (the derivative across the section by the loft's parameter;
// negative: away from the next section, HeldSpeed). Empty: the condition's
// weight.
using Speeds = std::function<double(std::size_t, const gp_Pnt&, const gp_Pnt&)>;

// `length` is the loft's parameter over the span from the section to the
// adjacent one: a takeoff L long over the span is a derivative of
// L / length per millimetre. `speeds` (a Perpendicular end with rails,
// mitcad#2377) replace the weight's constant length.
EndRows end_rows(const LoftEnd& condition, const SkinSection& section, const std::vector<Matched>& matched,
                 const std::vector<Strip>& strips, std::size_t index, std::size_t adjacent, double length,
                 const char* which, const Speeds& speeds = Speeds()) {
  EndRows rows;
  double weight = condition.weight * kWeightScale;
  const double into = index == 0 ? 1.0 : -1.0; // S_v is the takeoff at the start, its opposite at the end
  const Matched& here = matched[index];
  const Matched& next = matched[adjacent];
  switch (condition.kind) {
  case LoftEnd::Kind::Free:
  case LoftEnd::Kind::PointSharp:
    return rows;
  case LoftEnd::Kind::PointTangent: {
    // Radially out from the axis through the tip and the next section's
    // centre, each part of the section by its distance from the axis per
    // the span: a rounded tip whose tangent plane is at right angles to
    // the axis (with the far end of the parabola, a paraboloid from a
    // circle).
    const gp_Vec axis(here.tip, next.centre);
    if (axis.Magnitude() <= Precision::Confusion()) {
      throw std::invalid_argument(std::string("the ") + which +
                                  " point lies at the center of the section next to it");
    }
    const gp_Dir a(axis);
    const auto radial = [&](const gp_Pnt& p) {
      const gp_Vec v(here.tip, p);
      return v - gp_Vec(a) * v.Dot(gp_Vec(a));
    };
    double sum = 0.0;
    int samples = 0;
    for (const Curve& curve : next.curves) {
      for (int k = 0; k < 16; ++k) {
        const double u = curve->FirstParameter() + (curve->LastParameter() - curve->FirstParameter()) * k / 16;
        sum += radial(curve->Value(u)).Magnitude();
        ++samples;
      }
    }
    const double reach = sum / samples;
    if (reach <= Precision::Confusion()) {
      throw std::invalid_argument(std::string("the ") + which + " point lies on the section next to it");
    }
    rows.order = 1;
    for (const Strip& strip : strips) {
      std::vector<gp_Vec> row;
      const NCollection_Array1<gp_Pnt>& poles = strip.poles[adjacent];
      for (int k = poles.Lower(); k <= poles.Upper(); ++k) {
        row.push_back(radial(poles(k)) * (into * weight / length));
      }
      rows.first.push_back(row);
    }
    return rows;
  }
  case LoftEnd::Kind::Direction:
  case LoftEnd::Kind::Tangent:
  case LoftEnd::Kind::Smooth:
  case LoftEnd::Kind::Perpendicular:
    break;
  }
  std::vector<Curve> curves;
  for (const Strip& strip : strips) {
    curves.push_back(strip.curves[index]);
  }
  std::vector<Field> takeoff;
  std::vector<Neighbour> neighbours;
  gp_Vec axis;
  // Perpendicular (mitcad#2345) to a face: the picked one, else the face
  // section's own; without either, to the section's plane as Direction at
  // angle 0.
  const TopoDS_Face reference = condition.kind != LoftEnd::Kind::Perpendicular ? TopoDS_Face()
                                : !section.end_face.IsNull()                    ? section.end_face
                                                                                : section.face;
  const bool on_plane = condition.kind == LoftEnd::Kind::Perpendicular && reference.IsNull();
  // Tangent to Face at a chain of curves (mitcad#4438): a section that is
  // no face of a body but is given the end's face, continued across its
  // edges. Without that face (a sketch region) Tangent is refused below as
  // before: it needs a face of a body as the section.
  const bool tangent_to_face = condition.kind == LoftEnd::Kind::Tangent && section.face.IsNull() &&
                               !section.point && !section.end_face.IsNull();
  // A Perpendicular takeoff's length along face j's curve: `constant`, or
  // with rails (mitcad#2377) the speeds at the curve's point.
  const auto length_along = [&speeds, &strips, &next, adjacent](std::size_t j, const Curve& curve,
                                                                double constant) -> std::function<double(double)> {
    if (!speeds) {
      return [constant](double) { return constant; };
    }
    const Speeds along = speeds;
    const Curve other = strips[j].curves[adjacent];
    const gp_Pnt tip = next.tip;
    return [along, j, curve, other, tip](double u) {
      return along(j, curve->Value(u), other.IsNull() ? tip : other->Value(u));
    };
  };
  if (condition.kind == LoftEnd::Kind::Perpendicular && !reference.IsNull()) {
    const FaceNormals normals(reference, which);
    // One side for the whole section: the one the next section lies on,
    // seen from corresponding points.
    double side = 0.0;
    gp_Vec mean;
    for (const Strip& strip : strips) {
      const Curve& here_curve = strip.curves[index];
      const Curve& next_curve = strip.curves[adjacent];
      for (int k = 0; k < 8; ++k) {
        const double u =
            here_curve->FirstParameter() + (here_curve->LastParameter() - here_curve->FirstParameter()) * (k + 0.5) / 8;
        const gp_Pnt p = here_curve->Value(u);
        const gp_Pnt q = next_curve.IsNull() ? next.tip : next_curve->Value(u);
        const gp_Vec n = normals.at(p);
        side += n.Dot(gp_Vec(p, q));
        mean += n;
      }
    }
    const double sign = side < 0.0 ? -1.0 : 1.0;
    axis = mean * sign;
    if (axis.Magnitude() > 1.0e-12) {
      axis.Normalize();
    }
    // As long as the sections' corresponding vertices are apart, as a
    // tangent end's.
    weight *= vertex_reach(strips, index, adjacent) / length;
    const std::shared_ptr<const FaceNormals> shared = std::make_shared<const FaceNormals>(normals);
    for (std::size_t j = 0; j < curves.size(); ++j) {
      const Curve curve = curves[j];
      const std::function<double(double)> reach = length_along(j, curve, weight);
      takeoff.push_back([=](double u) { return shared->at(curve->Value(u)) * (sign * reach(u)); });
    }
  } else if (condition.kind == LoftEnd::Kind::Direction || on_plane) {
    std::optional<gp_Dir> normal = section.normal;
    if (!normal && !section.face.IsNull()) {
      if (const std::optional<gp_Pln> plane = face_plane(section.face)) {
        normal = plane->Axis().Direction();
      }
    }
    if (!normal && on_plane) {
      throw std::invalid_argument(std::string("the ") + which +
                                  " section lies in no plane: leaving it at right angles needs the face it lies on");
    }
    if (!normal) {
      throw std::invalid_argument(std::string("the ") + which + " direction condition needs a planar section");
    }
    const gp_Vec n = towards(*normal, here.centre, next.centre);
    axis = n;
    const double out = turning(curves, n, here.centre);
    // Perpendicular to the section's plane is Direction at angle 0.
    const double angle = on_plane ? 0.0 : condition.angle;
    const double c = std::cos(angle);
    // The angle is measured along the loft: positive leaves the first section
    // outward and arrives at the last one moving outward, so the takeoff into
    // the loft from the last section tilts inward.
    const double s = std::sin(angle) * (index == 0 ? 1.0 : -1.0);
    for (std::size_t j = 0; j < curves.size(); ++j) {
      const Curve curve = curves[j];
      // Along rails, a Perpendicular end as fast as they leave (mitcad#2377).
      const std::function<double(double)> reach =
          on_plane ? length_along(j, curve, weight)
                   : std::function<double(double)>([weight](double) { return weight; });
      takeoff.push_back([=](double u) {
        const gp_Vec outward = tangent(curve, u).Crossed(n) * out;
        return (n * c + outward * s) * reach(u);
      });
    }
  } else if (tangent_to_face) {
    // (mitcad#4438) In the face's tangent plane at right angles to its
    // edge, out of the face, as a face section's takeoff continues the face
    // next to it; as long as the sections' corresponding vertices are
    // apart. Held to these takeoffs all along the section below.
    const std::vector<std::shared_ptr<const Neighbour>> beside = boundary_neighbours(section.end_face, curves, which);
    axis = gp_Vec(here.centre, next.centre);
    if (axis.Magnitude() > 0.0) {
      axis.Normalize();
    }
    weight *= vertex_reach(strips, index, adjacent) / length;
    for (std::size_t j = 0; j < curves.size(); ++j) {
      const Curve curve = curves[j];
      const std::shared_ptr<const Neighbour> neighbour = beside[j];
      takeoff.push_back([=](double u) { return neighbour->at(curve->Value(u)).across * weight; });
    }
  } else {
    if (section.face.IsNull() || !section.body) {
      throw std::invalid_argument(std::string("the ") + which +
                                  " tangent and smooth conditions need a face of a body as the section");
    }
    const Shape& body = *section.body;
    const int self = body.face_index(section.face);
    for (const TopoDS_Edge& origin : here.origins) {
      // A joined edge of merged tangent edges (mitcad#2162): the faces next
      // to the edges it joins.
      std::optional<Neighbour> neighbour;
      for (const TopoDS_Edge& source : source_edges(section.sources, origin)) {
        const int edge = body.edge_index(source);
        int other = -1;
        if (edge >= 0) {
          for (const int f : faces_at_edge(body, edge)) {
            if (f != self) {
              other = f;
            }
          }
        }
        if (other < 0) {
          throw std::invalid_argument(std::string("the ") + which +
                                      " condition needs a face next to every edge of the section");
        }
        if (neighbour) {
          neighbour->add(body.face(other), source);
        } else {
          neighbour.emplace(body.face(other), source);
        }
      }
      neighbours.push_back(*neighbour);
    }
    std::optional<gp_Pln> plane = face_plane(section.face);
    axis = plane ? towards(plane->Axis().Direction(), here.centre, next.centre) : gp_Vec(here.centre, next.centre);
    if (axis.Magnitude() > 0.0) {
      axis.Normalize();
    }
    if (section.walls) {
      // Keep Opening (mitcad#5928): as long as each point is from its
      // corresponding point on the next section, so that the takeoff
      // vanishes where the sections meet (an edge two faces turned about it
      // share) and grows with the distance from there, the inner walls'
      // and the outer walls' alike.
      const double scale = weight / length;
      for (std::size_t j = 0; j < curves.size(); ++j) {
        const Curve curve = curves[j];
        const Curve other = strips[j].curves[adjacent];
        const gp_Pnt tip = next.tip;
        const Neighbour* neighbour = &neighbours[j];
        takeoff.push_back([=](double u) {
          const gp_Pnt p = curve->Value(u);
          const double reach = p.Distance(other.IsNull() ? tip : other->Value(u));
          return neighbour->at(p).across * (scale * reach);
        });
      }
    } else {
      // These takeoffs scale with the distance between the sections'
      // corresponding vertices (a square face's corners to the next
      // square's), not between their centres.
      weight *= vertex_reach(strips, index, adjacent) / length;
      for (std::size_t j = 0; j < curves.size(); ++j) {
        const Curve curve = curves[j];
        const Neighbour* neighbour = &neighbours[j];
        takeoff.push_back([=](double u) { return neighbour->at(curve->Value(u)).across * weight; });
      }
    }
  }
  // (Along rails a Perpendicular end's takeoff vanishes at a point the
  // sections share, mitcad#7061, as Keep Opening's do.)
  std::vector<Field> first =
      with_corners(curves, takeoff, axis, here.open, section.walls || static_cast<bool>(speeds));
  // (mitcad#2794) By quarters round a whole circle, as the `.f3d` files'
  // lofts store a Direction end there; the takeoff itself kept for the far
  // end's rule.
  const bool quarters = condition.kind == LoftEnd::Kind::Direction && condition.quarters && curves.size() == 1;
  if (quarters) {
    if (std::shared_ptr<const CircleAngles> circle = CircleAngles::of(here, curves.front())) {
      rows.exact = first;
      rows.circle = circle;
      rows.far_circle = CircleAngles::of(next, strips.front().curves[adjacent]) != nullptr;
      first.front() = by_quarters(circle, first.front(), Field());
    }
  }
  std::vector<Field> second;
  if (condition.kind == LoftEnd::Kind::Smooth) {
    second = curvature_fields(curves, first, neighbours);
  }
  rows.order = second.empty() ? 1 : 2;
  for (std::size_t j = 0; j < curves.size(); ++j) {
    std::vector<gp_Vec> row = fit_field(*curves[j], first[j]);
    for (gp_Vec& d : row) {
      d *= into;
    }
    rows.first.push_back(row);
    if (!second.empty()) {
      rows.second.push_back(fit_field(*curves[j], second[j]));
    }
  }
  // A face's normals are no image of the section's curve, nor are fields by
  // quarters: skin_surfaces holds the fitted rows to them (mitcad#2345,
  // mitcad#2794). So the directions across a face's edges at a chain
  // (mitcad#4438).
  if ((condition.kind == LoftEnd::Kind::Perpendicular && !reference.IsNull()) || rows.circle || tangent_to_face) {
    for (const Field& field : first) {
      rows.wanted.push_back([field, into](double u) { return field(u) * into; });
    }
  }
  return rows;
}

// How far the rows of a Perpendicular end on a face (mitcad#2345) are
// from the takeoffs they are fitted to, at four points inside every knot
// span of every face: the largest distance relative to the takeoff's
// length (an angle in radians, near enough). 0 for other ends.
double fit_error(const EndRows& rows, const std::vector<Strip>& strips, std::size_t index) {
  double worst = 0.0;
  for (std::size_t j = 0; j < rows.wanted.size() && j < strips.size(); ++j) {
    const Strip& strip = strips[j];
    NCollection_Array1<gp_Pnt> poles(1, strip.pole_count());
    for (int k = 1; k <= strip.pole_count(); ++k) {
      poles(k) = gp_Pnt(rows.first[j][static_cast<std::size_t>(k) - 1].XYZ());
    }
    const Curve fitted =
        new Geom_BSplineCurve(poles, strip.weights[index], strip.knots, strip.mults, strip.degree);
    for (int s = strip.knots.Lower(); s < strip.knots.Upper(); ++s) {
      const double a = strip.knots(s);
      const double b = strip.knots(s + 1);
      for (int k = 1; k <= 4; ++k) {
        const double u = a + (b - a) * k / 5.0;
        const gp_Vec want = rows.wanted[j](u);
        const double length = want.Magnitude();
        if (length <= 1.0e-12) {
          continue;
        }
        const gp_Vec got(fitted->Value(u).XYZ());
        worst = std::max(worst, (got - want).Magnitude() / length);
      }
    }
  }
  return worst;
}

// `from` copied into `to`, whatever its length was.
template <typename T>
void copy_into(NCollection_Array1<T>& to, const NCollection_Array1<T>& from) {
  to.Resize(from.Lower(), from.Upper(), false);
  for (int k = from.Lower(); k <= from.Upper(); ++k) {
    to(k) = from(k);
  }
}

// Knots inserted into the strip's curves at `at` (the curves themselves
// unchanged, still compatible), a point section's row grown to match:
// `multiplicity` more each with `add`, else raised to it where lower.
void insert_knots(Strip& strip, const std::vector<double>& at, int multiplicity, bool add) {
  std::size_t reference = strip.curves.size();
  for (std::size_t i = 0; i < strip.curves.size(); ++i) {
    if (strip.curves[i].IsNull()) {
      continue;
    }
    const Curve curve = Handle(Geom_BSplineCurve)::DownCast(strip.curves[i]->Copy());
    const double tolerance = 1.0e-12 * std::max(1.0, curve->LastParameter() - curve->FirstParameter());
    for (const double u : at) {
      curve->InsertKnot(u, multiplicity, add ? 0.0 : tolerance, add);
    }
    strip.curves[i] = curve;
    copy_into(strip.poles[i], curve->Poles());
    if (const NCollection_Array1<double>* weights = curve->Weights()) {
      copy_into(strip.weights[i], *weights);
    } else {
      strip.weights[i].Resize(1, curve->NbPoles(), false);
      strip.weights[i].Init(1.0);
    }
    if (reference == strip.curves.size()) {
      reference = i;
      strip.degree = curve->Degree();
      copy_into(strip.knots, curve->Knots());
      copy_into(strip.mults, curve->Multiplicities());
    }
  }
  // A point is a section of its neighbour's weights, all at the point.
  for (std::size_t i = 0; i < strip.curves.size(); ++i) {
    if (!strip.curves[i].IsNull() || reference == strip.curves.size()) {
      continue;
    }
    const gp_Pnt tip = strip.poles[i](strip.poles[i].Lower());
    const std::size_t neighbour = i == 0 ? 1 : strip.curves.size() - 2;
    strip.poles[i].Resize(1, strip.poles[reference].Length(), false);
    strip.poles[i].Init(tip);
    copy_into(strip.weights[i], strip.weights[neighbour]);
  }
}

// Every knot span of the strip's curves halved (the curves themselves
// unchanged, still compatible), a point section's row grown to match.
void split_spans(Strip& strip) {
  std::vector<double> middles;
  for (int s = strip.knots.Lower(); s < strip.knots.Upper(); ++s) {
    middles.push_back((strip.knots(s) + strip.knots(s + 1)) / 2);
  }
  insert_knots(strip, middles, 1, true);
}

// The far end of a two-section loft whose other end alone has a
// condition: each pole row leaves the conditioned end with its takeoff d
// and reaches the far end as the parabola would that leaves along d by the
// chord's projection on it (the cubic is that parabola for a takeoff of
// that length): the derivative 2 c - (c.d) d over the span, c the chord
// from the row's pole at the conditioned end to its pole at the far end,
// d its unit takeoff. A smooth end's second derivative keeps the cubic's
// part along the takeoff (the rest is the neighbouring faces'), and the
// far end the cubic's, so the curve is quintic. Settled by the reference
// models loft_direction_*, loft_tangent_face, loft_smooth_face and
// loft_point_tangent. Above weight w = 1 the far end's part along d is
// c.d - (w - 1) max(0, c.d - r / w), r the mean distance between the
// sections' corresponding vertices: r / 2 at weight 2, below 0 at 3 (the
// curves rise beyond the far section and come back to it). Straight across
// (a takeoff w c.d long) the curve is then, at every weight, the parabola
// that leaves with the takeoff plus (w - 1) min(c.d, r / w) (t^3 - t^2) d.
// The stored lofts of weights 1.5, 2 and 3 straight across between circles
// and between squares have exactly these poles (loft_direction_w15, _w2,
// _w3, _squares_w2); a square's faces take their corners' r at every pole
// row, hence one r per section. Tilted takeoffs above weight 1 are
// Mitcad's reading.
//
// The rule is applied along the sections' curves and fitted to pole rows
// (as the takeoffs are), so that round sections stay round. A Direction
// end by quarters (LoftEnd::quarters, mitcad#2794) between two whole
// circles takes the rule by quarters of the conditioned circle instead
// (by_quarters), as the stored lofts of circles do.
//
// `local_reach` (Keep Opening, mitcad#5928, SkinSection::walls): r is each
// row's own chord length |c| instead, as the takeoffs are measured there.
EndRows far_end(EndRows& near, const LoftEnd& condition, const std::vector<Strip>& strips, std::size_t index,
                std::size_t far, double length, bool local_reach = false) {
  // Along the loft's parameter from the conditioned end to the far one.
  const double along = index < far ? 1.0 : -1.0;
  const double weight = condition.weight;
  const double reach = vertex_reach(strips, index, far);
  EndRows rows;
  rows.order = near.order;
  for (std::size_t j = 0; j < strips.size(); ++j) {
    const Strip& strip = strips[j];
    // The strip's curves share their knots and weights: one of them
    // carries the fields, the other end may be a point.
    const Curve& basis = strip.curves[index].IsNull() ? strip.curves[far] : strip.curves[index];
    const auto at = [&](std::size_t i, double u) {
      return strip.curves[i].IsNull() ? strip.poles[i](1) : strip.curves[i]->Value(u);
    };
    // The near end's takeoff over the span, towards the far end: its pole
    // row as a curve in the strip's basis.
    NCollection_Array1<gp_Pnt> takeoff_poles(1, strip.pole_count());
    for (int k = 1; k <= strip.pole_count(); ++k) {
      takeoff_poles(k) = gp_Pnt(near.first[j][static_cast<std::size_t>(k) - 1].XYZ() * (along * length));
    }
    const Curve takeoff = new Geom_BSplineCurve(takeoff_poles, strip.weights[index], strip.knots, strip.mults,
                                                strip.degree);
    // (mitcad#2794) A Direction end by quarters between two whole circles:
    // the rule on the takeoff itself, its fit is by quarters.
    const bool quarters = near.circle && near.far_circle && strips.size() == 1 && j < near.exact.size();
    const Field direct = quarters ? near.exact[j] : Field();
    // The chord, the takeoff, its unit and the far end's derivative at u,
    // all over the span.
    struct Local {
      gp_Vec c, d0, unit, d1;
    };
    const auto local = [&](double u) {
      Local l;
      l.c = gp_Vec(at(index, u), at(far, u));
      l.d0 = direct ? direct(u) * length : gp_Vec(takeoff->Value(u).XYZ());
      l.d1 = l.c * 2;
      if (l.d0.Magnitude() > Precision::Confusion()) {
        l.unit = l.d0.Normalized();
        const double on = l.c.Dot(l.unit);
        const double r = local_reach ? l.c.Magnitude() : reach;
        const double part = weight > 1.0 ? on - (weight - 1.0) * std::max(0.0, on - r / weight) : on;
        l.d1 = (l.c - l.unit * on) * 2 + l.unit * part;
      }
      return l;
    };
    Field field;
    if (quarters) {
      // The chord c with its own derivative at the quarter points, the
      // rest of 2 c - (c.d) d as by_quarters takes it (loft_direction_*);
      // skin_surfaces holds the fitted row to the field.
      const double scale = along / length;
      field = by_quarters(
          near.circle, [&](double u) { return local(u).c * scale; },
          [&](double u) {
            const Local l = local(u);
            return (l.d1 - l.c) * scale;
          });
      rows.wanted.push_back(field);
    } else {
      field = [&](double u) { return local(u).d1 * (along / length); };
    }
    std::vector<gp_Vec> first = fit_field(*basis, field);
    rows.first.push_back(first);
    if (near.order >= 2) {
      const double square = length * length;
      const std::vector<gp_Vec> kept = fit_field(*basis, [&](double u) {
        const Local l = local(u);
        return l.unit * ((l.c * 6 - l.d0 * 4 - l.d1 * 2).Dot(l.unit) / square);
      });
      for (std::size_t k = 0; k < kept.size(); ++k) {
        near.second[j][k] += kept[k];
      }
      rows.second.push_back(fit_field(*basis, [&](double u) {
        const Local l = local(u);
        return (l.d0 * 2 + l.d1 * 4 - l.c * 6) / square;
      }));
    }
  }
  return rows;
}

void check_end(const LoftEnd& condition, const SkinSection& section, const char* which) {
  const bool for_points =
      condition.kind == LoftEnd::Kind::PointSharp || condition.kind == LoftEnd::Kind::PointTangent;
  if (condition.kind != LoftEnd::Kind::Free && for_points != section.point) {
    throw std::invalid_argument(std::string("the ") + which + " condition does not fit a " +
                                (section.point ? "point" : "curve") + " section");
  }
  if (condition.kind == LoftEnd::Kind::Free || condition.kind == LoftEnd::Kind::PointSharp) {
    return;
  }
  if (!std::isfinite(condition.weight) || condition.weight <= 0.0) {
    throw std::invalid_argument(std::string("the ") + which + " condition's weight must be positive");
  }
  if (!std::isfinite(condition.angle) || std::abs(condition.angle) >= kHalfPi) {
    throw std::invalid_argument(std::string("the ") + which + " condition's angle must lie between -90 and 90 degrees");
  }
}

// Sections of several edges each, as many as the first has, turned (and
// reversed) so that every vertex lies as near as possible to the one of the
// section before it: the matching of OCCT takes a section turned a quarter
// round the loft's axis (a square ring) a corner off. Sections of one edge
// (circles) and points are left as they are.
void align_to_previous(std::vector<Matched>& matched) {
  const auto sample = [](const Curve& curve) {
    std::array<gp_Pnt, 3> points;
    const double a = curve->FirstParameter();
    const double b = curve->LastParameter();
    for (int k = 0; k < 3; ++k) {
      points[static_cast<std::size_t>(k)] = curve->Value(a + (b - a) * k / 3.0);
    }
    return points;
  };
  for (std::size_t i = 1; i < matched.size(); ++i) {
    Matched& m = matched[i];
    const Matched& before = matched[i - 1];
    const std::size_t n = m.curves.size();
    // An open chain (mitcad#2345) has ends where it is: not turned round.
    if (m.point || before.point || m.open || before.open || n < 2 || before.curves.size() != n) {
      continue;
    }
    std::vector<Curve> forward = m.curves;
    std::vector<Curve> backward;
    for (std::size_t j = n; j-- > 0;) {
      backward.push_back(Handle(Geom_BSplineCurve)::DownCast(m.curves[j]->Copy()));
      backward.back()->Reverse();
    }
    double best = std::numeric_limits<double>::max();
    double current = 0.0;
    std::size_t best_turn = 0;
    bool best_reversed = false;
    for (const bool reversed : {false, true}) {
      const std::vector<Curve>& curves = reversed ? backward : forward;
      for (std::size_t turn = 0; turn < n; ++turn) {
        double cost = 0.0;
        for (std::size_t j = 0; j < n; ++j) {
          const auto here = sample(curves[(j + turn) % n]);
          const auto there = sample(before.curves[j]);
          for (std::size_t k = 0; k < here.size(); ++k) {
            cost += here[k].Distance(there[k]);
          }
        }
        if (!reversed && turn == 0) {
          current = cost;
        }
        if (cost < best) {
          best = cost;
          best_turn = turn;
          best_reversed = reversed;
        }
      }
    }
    // Only a clear improvement moves what the matching chose.
    if (best >= current * 0.999 || (!best_reversed && best_turn == 0)) {
      continue;
    }
    std::vector<Curve> curves;
    std::vector<TopoDS_Edge> edges;
    std::vector<TopoDS_Edge> origins;
    for (std::size_t j = 0; j < n; ++j) {
      const std::size_t from = (j + best_turn) % n;
      curves.push_back((best_reversed ? backward : forward)[from]);
      const std::size_t source = best_reversed ? n - 1 - from : from;
      edges.push_back(best_reversed ? TopoDS::Edge(m.edges[source].Reversed()) : m.edges[source]);
      origins.push_back(m.origins[source]);
    }
    m.curves = std::move(curves);
    m.edges = std::move(edges);
    m.origins = std::move(origins);
  }
}

// --- Smooth seams of lofts through two sections (mitcad#2141, mitcad#2143)
//
// Between two sections OCCT's through-sections rules a face across each
// pair of matched edges, each edge at its own parameter: along the line
// between two matched vertices a face's tangent plane is spanned by that
// line and (1 - v) A' + v B', A' and B' the derivatives of its two edges
// at the vertices. Where both sections run on smoothly through their
// vertices (a circle cut where a slot's arcs meet its straight sides), the
// two faces beside the line share it and their tangent planes at its ends;
// between the ends they are tangent only where their A' and B' stand in
// the same ratio. A circle's long piece matched to a slot's straight side
// and the next, short piece to the slot's half circle stand in ratios
// about twice apart: the faces meet at a crease that grows from nothing at
// the sections to some ten degrees between them. An offset of the faces (a
// shell, a thickened surface loft) has to intersect the two offset faces
// along it, a curve that runs out tangentially at both ends, and the wall
// did not close ("the offset faces do not close up", "the thickened
// surface does not close").
//
// Here each face's two curves are eased (their parameters run faster or
// slower towards an end, the curves themselves unchanged) so that on both
// sides of such a line A' and B' stand in the same ratio: the faces are
// tangent all along it. The faces of a chain joined so are pieces of one
// surface, periodic where the chain runs round the whole section
// (match_seams, skinned_loft).

// Below this angle between the derivatives of two edges at their common
// vertex a section runs on smoothly through it (radians).
constexpr double kSmoothSection = 1.0e-4;

// Below this crease two faces count as tangent along their common line
// (radians).
constexpr double kTangentSeam = 1.0e-6;

// The faces' curves lie within this distance of the sections' edges (mm),
// as OCCT's own polynomial forms of arcs in a loft do (GeomFill_Profiler).
constexpr double kSeamFit = 1.0e-7;

// Below this angle between the derivatives of two edges at their common
// vertex the faces beside the line there are pieces of one surface
// (radians; match_seams).
constexpr double kChainAngle = 1.0e-8;

// The point and the first two derivatives at x of [0, 1] of an edge as it
// runs in its wire: its curve's parameter range scaled to [0, 1].
void edge_d2(const BRepAdaptor_Curve& curve, bool reversed, double x, gp_Pnt& p, gp_Vec& d1, gp_Vec& d2) {
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  const double span = last - first;
  curve.D2(reversed ? last - x * span : first + x * span, p, d1, d2);
  d1 *= reversed ? -span : span;
  d2 *= span * span;
}

// The cubic taking [0, 1] onto itself that leaves 0 with the slope `start`
// and arrives at 1 with `end`; increasing for slopes up to 3 (Fritsch and
// Carlson). Slopes of 1 leave the parameter as it is.
struct Easing {
  double start = 1.0;
  double end = 1.0;

  // Its value and first two derivatives at s.
  std::array<double, 3> at(double s) const {
    const double a = start + end - 2.0;
    const double b = 3.0 - 2.0 * start - end;
    return {((a * s + b) * s + start) * s, (3.0 * a * s + 2.0 * b) * s + start, 6.0 * a * s + 2.0 * b};
  }
};

// The edge at the eased parameter, with the first two derivatives.
void eased_d2(const BRepAdaptor_Curve& curve, bool reversed, const Easing& easing, double s, gp_Pnt& p, gp_Vec& d1,
              gp_Vec& d2) {
  const std::array<double, 3> h = easing.at(s);
  gp_Vec c1;
  gp_Vec c2;
  edge_d2(curve, reversed, std::clamp(h[0], 0.0, 1.0), p, c1, c2);
  d1 = c1 * h[1];
  d2 = c2 * (h[1] * h[1]) + c1 * h[2];
}

// A face's two edges, each at its eased parameter, as polynomial B-splines
// over [0, 1] in one basis: interpolated at evenly spaced parameters with
// their exact first and second derivatives at the ends, the spacing halved
// until each lies within kSeamFit of its edge between them. Empty when 512
// spans do not reach that.
std::optional<std::array<Curve, 2>> eased_curves(const std::array<TopoDS_Edge, 2>& edges,
                                                 const std::array<Easing, 2>& easings) {
  const BRepAdaptor_Curve curve0(edges[0]);
  const BRepAdaptor_Curve curve1(edges[1]);
  const std::array<const BRepAdaptor_Curve*, 2> curves{&curve0, &curve1};
  for (int spans = 8; spans <= 512; spans *= 2) {
    std::vector<double> parameters;
    for (int k = 0; k <= spans; ++k) {
      parameters.push_back(static_cast<double>(k) / spans);
    }
    std::array<Curve, 2> fitted;
    bool close = true;
    for (std::size_t i = 0; i < 2 && close; ++i) {
      const bool reversed = edges[i].Orientation() == TopAbs_REVERSED;
      const auto at = [&](double s, gp_Pnt& p, gp_Vec& d1, gp_Vec& d2) {
        eased_d2(*curves[i], reversed, easings[i], s, p, d1, d2);
      };
      gp_Pnt p;
      gp_Vec d1;
      gp_Vec d2;
      std::vector<gp_Pnt> points;
      for (const double s : parameters) {
        at(s, p, d1, d2);
        points.push_back(p);
      }
      EndDerivatives leaving;
      EndDerivatives arriving;
      at(0.0, p, d1, d2);
      leaving.first = d1;
      leaving.second = d2;
      at(1.0, p, d1, d2);
      arriving.first = d1;
      arriving.second = d2;
      fitted[i] = interpolate_with_ends(points, parameters, leaving, arriving);
      for (int k = 0; k < spans && close; ++k) {
        for (const double part : {0.25, 0.5, 0.75}) {
          const double s = (k + part) / spans;
          at(s, p, d1, d2);
          close = close && fitted[i]->Value(s).Distance(p) <= kSeamFit;
        }
      }
    }
    if (close) {
      return fitted;
    }
  }
  return std::nullopt;
}

// The side faces of a loft through two sections as pieces of surfaces
// that each run through a chain of them (match_seams): per chain the two
// sections' curves over one parameter, per face its chain and its range
// of that parameter.
struct SeamChains {
  std::vector<Curve> first;
  std::vector<Curve> second;
  std::vector<std::size_t> chain_of;
  std::vector<std::pair<double, double>> range;
  bool round = false; // one chain round the whole section, closing smoothly
};

// The B-spline's parameter moved and scaled onto [from, from + span].
Curve spanned(const Curve& curve, double from, double span) {
  Curve moved = Handle(Geom_BSplineCurve)::DownCast(curve->Copy());
  NCollection_Array1<double> knots(moved->Knots());
  const double a = knots(knots.Lower());
  const double b = knots(knots.Upper());
  for (int i = knots.Lower(); i <= knots.Upper(); ++i) {
    knots(i) = from + (knots(i) - a) / (b - a) * span;
  }
  moved->SetKnots(knots);
  return moved;
}

// Two sections' faces made tangent along every line between matched
// vertices through which both sections run on smoothly (above), as pieces
// of one surface for each chain of faces joined so. Each face gets a span
// of the chain's parameter, the geometric mean of its two edges' lengths,
// and its edges are eased so that each section's curve runs on with the
// same derivative (by that parameter) across every such line: the chain's
// curves, and the ruled surface between them, are continuous in their
// first derivative there, the faces tangent. (Faces on surfaces of their
// own, only tangent, were not enough before port patch 7330 (mitcad#7330):
// the geometry kernel's offset extended each face's surface by the length
// of its own first ruling, the shared edge's curves on the two extended
// offsets then covered different ranges, and the curve it projected again
// for one of them came out short of the edge's range, an edge of an invalid
// range on an unorientable face, at every thickness. On one surface the
// faces' extensions are the same.)
// The faces of a chain are made on copies of its surface, so that their
// common edges are not taken for seams of one face. A chain runs round
// the whole section where every line is joined so; a corner of a section
// (where the faces meet at an angle anyway), or a line whose easings
// would turn back (slopes beyond 3), ends one. Empty, the loft left to
// OCCT's through-sections as before: no line between faces meeting at a
// crease is joined, or the curves could not be fitted or joined.
std::optional<SeamChains> match_seams(const std::vector<Matched>& matched, double tolerance) {
  if (matched.size() != 2 || matched[0].point || matched[1].point) {
    return std::nullopt;
  }
  const std::size_t n = matched[0].edges.size();
  if (n == 0 || matched[1].edges.size() != n) {
    return std::nullopt;
  }
  constexpr double kTiny = 1.0e-12;
  // Each edge's ends: the points, the derivative leaving its start and the
  // one arriving at its end; its length.
  struct Ends {
    gp_Pnt start;
    gp_Pnt end;
    gp_Vec leaving;
    gp_Vec arriving;
    double length = 0.0;
  };
  std::array<std::vector<Ends>, 2> ends;
  for (std::size_t i = 0; i < 2; ++i) {
    for (const TopoDS_Edge& edge : matched[i].edges) {
      const BRepAdaptor_Curve curve(edge);
      const bool reversed = edge.Orientation() == TopAbs_REVERSED;
      Ends e;
      gp_Vec second;
      edge_d2(curve, reversed, 0.0, e.start, e.leaving, second);
      edge_d2(curve, reversed, 1.0, e.end, e.arriving, second);
      e.length = GCPnts_AbscissaPoint::Length(curve);
      ends[i].push_back(e);
    }
  }
  // Each face's span of its chain's parameter.
  std::vector<double> spans(n);
  for (std::size_t j = 0; j < n; ++j) {
    spans[j] = std::sqrt(ends[0][j].length * ends[1][j].length);
    if (!(spans[j] > kTiny)) {
      return std::nullopt;
    }
  }
  // Per face, the first section's easing and the second's; per line (the
  // one where face k starts), whether the faces beside it are joined.
  std::vector<std::array<Easing, 2>> easings(n);
  std::vector<bool> joined(n, false);
  bool needed = false;
  for (std::size_t k = 0; k < n; ++k) {
    // The line where face k starts and the face before it round the
    // sections ends.
    const std::size_t before = (k + n - 1) % n;
    const Ends& a0 = ends[0][before];
    const Ends& a1 = ends[0][k];
    const Ends& b0 = ends[1][before];
    const Ends& b1 = ends[1][k];
    if (a0.end.Distance(a1.start) > tolerance || b0.end.Distance(b1.start) > tolerance) {
      continue; // open sections: no face before the first
    }
    const gp_Vec& a_in = a0.arriving;
    const gp_Vec& a_out = a1.leaving;
    const gp_Vec& b_in = b0.arriving;
    const gp_Vec& b_out = b1.leaving;
    if (a_in.Magnitude() <= kTiny || a_out.Magnitude() <= kTiny || b_in.Magnitude() <= kTiny ||
        b_out.Magnitude() <= kTiny) {
      continue;
    }
    if (a_in.Angle(a_out) > kSmoothSection || b_in.Angle(b_out) > kSmoothSection) {
      continue; // a corner: the faces meet at an angle there anyway
    }
    const gp_Vec line(a1.start, b1.start);
    if (line.Magnitude() <= tolerance) {
      continue;
    }
    double crease = 0.0;
    for (const double v : {0.25, 0.5, 0.75}) {
      const gp_Vec normal_before = line.Crossed(a_in * (1.0 - v) + b_in * v);
      const gp_Vec normal_after = line.Crossed(a_out * (1.0 - v) + b_out * v);
      if (normal_before.Magnitude() > kTiny && normal_after.Magnitude() > kTiny) {
        crease = std::max(crease, normal_before.Angle(normal_after));
      }
    }
    // Each section's derivative by the chain's parameter, arriving with
    // the slope g and leaving with 1 / g: the same on both sides when g^2
    // is the ratio of the two without easing.
    const double g_first = std::sqrt((a_out.Magnitude() / spans[k]) / (a_in.Magnitude() / spans[before]));
    const double g_second = std::sqrt((b_out.Magnitude() / spans[k]) / (b_in.Magnitude() / spans[before]));
    const auto increasing = [](double g) { return g >= 1.0 / 3.0 && g <= 3.0; };
    if (!increasing(g_first) || !increasing(g_second)) {
      continue;
    }
    easings[before][0].end = g_first;
    easings[k][0].start = 1.0 / g_first;
    easings[before][1].end = g_second;
    easings[k][1].start = 1.0 / g_second;
    // One surface across the line only where both sections run on through
    // it within kChainAngle (the joined curves' knot there is removed
    // within kJoin); elsewhere the faces stay tangent on surfaces of their
    // own.
    joined[k] = a_in.Angle(a_out) <= kChainAngle && b_in.Angle(b_out) <= kChainAngle;
    needed = needed || crease > kTangentSeam;
  }
  if (!needed) {
    return std::nullopt;
  }
  std::vector<std::array<Curve, 2>> pieces;
  for (std::size_t j = 0; j < n; ++j) {
    const std::optional<std::array<Curve, 2>> fitted =
        eased_curves({matched[0].edges[j], matched[1].edges[j]}, easings[j]);
    if (!fitted) {
      return std::nullopt;
    }
    pieces.push_back(*fitted);
  }
  // The chains: from a line that is not joined, or round the whole
  // section from face 0.
  std::size_t first_face = 0;
  bool round = true;
  for (std::size_t k = 0; k < n; ++k) {
    if (!joined[k]) {
      first_face = k;
      round = false;
      break;
    }
  }
  // The pieces' ends meet within this distance (mm).
  constexpr double kJoin = 1.0e-6;
  SeamChains chains;
  chains.round = round;
  chains.chain_of.assign(n, 0);
  chains.range.assign(n, {0.0, 0.0});
  std::optional<GeomConvert_CompCurveToBSplineCurve> joining[2];
  std::size_t chain_faces = 0;
  const auto finish = [&]() {
    if (!joining[0]) {
      return true;
    }
    const Curve a = joining[0]->BSplineCurve();
    const Curve b = joining[1]->BSplineCurve();
    // Joined pieces keep the knot between them only once less than the
    // degree: continuous in the first derivative.
    if (chain_faces > 1 && (a->Continuity() < GeomAbs_C1 || b->Continuity() < GeomAbs_C1)) {
      return false;
    }
    chains.first.push_back(a);
    chains.second.push_back(b);
    joining[0].reset();
    joining[1].reset();
    return true;
  };
  double at = 0.0;
  for (std::size_t step = 0; step < n; ++step) {
    const std::size_t j = (first_face + step) % n;
    if (step > 0 && !joined[j] && !finish()) {
      return std::nullopt;
    }
    if (!joining[0]) {
      at = 0.0;
      chain_faces = 0;
      joining[0].emplace(spanned(pieces[j][0], at, spans[j]));
      joining[1].emplace(spanned(pieces[j][1], at, spans[j]));
    } else if (!joining[0]->Add(spanned(pieces[j][0], at, spans[j]), kJoin, true, false, 4) ||
               !joining[1]->Add(spanned(pieces[j][1], at, spans[j]), kJoin, true, false, 4)) {
      return std::nullopt;
    }
    chains.chain_of[j] = chains.first.size();
    chains.range[j] = {at, at + spans[j]};
    at += spans[j];
    ++chain_faces;
  }
  if (!finish()) {
    return std::nullopt;
  }
  return chains;
}

// --- Smooth lines of a loft along rails (mitcad#5670, GitHub #1776)
//
// Along rails the sections are split where the rails meet them, and each
// face between two vertex lines has a surface of its own. Where the
// sections run on smoothly through a line (closed fitted splines cut at
// four rails), the two faces beside it met at a crease that grows from
// nothing at the sections to its largest between them, for two reasons:
// the surfaces take every section's piece of a face over one range (the
// widest piece's, GeomFill_Profiler), so the pieces' derivatives across
// the line stand in a different ratio in each section (as between two
// sections, above); and
// with three rails or more the stretch between neighbouring rails (an
// affine map per pair of rails, mitcad#2374) turns the section one way on
// one side of a rail and another way on the other. The geometry kernel's
// offset of such faces has to intersect them along a curve that runs out
// tangentially at the sections; a Shell Inside 1 mm of a loft through
// three closed splines along four rails did not close, and the cavity
// steps after it ran into the time limit. Now each section's pieces are
// eased across every line through which all the sections run on smoothly
// (as match_seams eases two sections' faces), the stretch leaves a rail
// at such a line with the rail's own bend on both sides (its share of the
// neighbouring rails' bends without slope there), and the faces so
// tangent along their lines are joined into pieces of one surface
// (joined_sides), periodic where the chain runs round the whole section.

// A section's piece by the share of the way along it, exactly: its point
// and first two derivatives at x of [0, 1], x the share of its length
// from its start (the unit tangent times the length, the curvature vector
// times the length squared), from the section's own curve. The pieces by
// arc length the faces are made of (by_arc_length) are approximations,
// C2 polynomial pieces whose third derivatives jump at their many knots:
// such a piece eased was not fitted within kSeamFit by 512 spans (the
// first section's third piece of the loft through three closed splines
// along four rails, mitcad#5670), where the section's own curve, smooth
// along the piece, is fitted by a few. Throws where the point at a length
// cannot be found.
struct ArcPiece {
  static constexpr double kArcTolerance = 1.0e-9;

  Curve curve;
  double length = 0.0;

  explicit ArcPiece(const Curve& of) : curve(of) {
    const GeomAdaptor_Curve adaptor(curve);
    length = GCPnts_AbscissaPoint::Length(adaptor, curve->FirstParameter(), curve->LastParameter(), kArcTolerance);
  }

  void d2(double x, gp_Pnt& p, gp_Vec& d1, gp_Vec& d2) const {
    const double first = curve->FirstParameter();
    const double last = curve->LastParameter();
    const double share = std::clamp(x, 0.0, 1.0);
    double t = share <= 0.0 ? first : last;
    if (share > 0.0 && share < 1.0) {
      const GeomAdaptor_Curve adaptor(curve);
      const GCPnts_AbscissaPoint point(adaptor, share * length, first, first + share * (last - first), kArcTolerance);
      if (!point.IsDone()) {
        throw std::runtime_error("a point along a section could not be found");
      }
      t = std::clamp(point.Parameter(), first, last);
    }
    gp_Vec c1;
    gp_Vec c2;
    curve->D2(t, p, c1, c2);
    const double speed = c1.Magnitude();
    if (!(speed > 0.0)) {
      throw std::runtime_error("a section stands still at a point");
    }
    const gp_Vec tangent = c1 / speed;
    d1 = tangent * length;
    d2 = (c2 - tangent * c2.Dot(tangent)) * (length * length / (speed * speed));
  }
};

// The piece at its eased share of the way along it as a polynomial
// B-spline over [0, 1]: interpolated at `parameters` (increasing, from 0
// to 1) with the eased piece's first and second derivatives at its ends,
// the first one turned onto `leaving` and `arriving` where they are given
// (the common tangent of the two pieces meeting there). Every piece so
// fitted at the same parameters has the same knots (EndInterpolation
// averages them from the parameters alone). `misses`: per span between
// two parameters, how far the fit lies off the eased piece inside it.
Curve eased_piece(const ArcPiece& piece, const Easing& easing, const std::optional<gp_Dir>& leaving,
                  const std::optional<gp_Dir>& arriving, const std::vector<double>& parameters,
                  std::vector<double>& misses) {
  const auto at = [&](double s, gp_Pnt& p, gp_Vec& d1, gp_Vec& d2) {
    const std::array<double, 3> h = easing.at(s);
    gp_Vec c1;
    gp_Vec c2;
    piece.d2(h[0], p, c1, c2);
    d1 = c1 * h[1];
    d2 = c2 * (h[1] * h[1]) + c1 * h[2];
  };
  gp_Pnt p;
  gp_Vec d1;
  gp_Vec d2;
  EndDerivatives start;
  EndDerivatives end;
  at(0.0, p, d1, d2);
  start.first = leaving ? gp_Vec(*leaving) * d1.Magnitude() : d1;
  start.second = d2;
  at(1.0, p, d1, d2);
  end.first = arriving ? gp_Vec(*arriving) * d1.Magnitude() : d1;
  end.second = d2;
  std::vector<gp_Pnt> points;
  for (const double s : parameters) {
    at(s, p, d1, d2);
    points.push_back(p);
  }
  const Curve fitted = interpolate_with_ends(points, parameters, start, end);
  misses.assign(parameters.size() - 1, 0.0);
  for (std::size_t k = 0; k + 1 < parameters.size(); ++k) {
    for (const double part : {0.25, 0.5, 0.75}) {
      const double s = parameters[k] + part * (parameters[k + 1] - parameters[k]);
      at(s, p, d1, d2);
      misses[k] = std::max(misses[k], fitted->Value(s).Distance(p));
    }
  }
  return fitted;
}

// Whether the curve runs on with one curvature vector through every knot
// inside it (within kCurvatureJump, per mm): at a knot that leaves it less
// than C2 by its multiplicity, its curvature vectors on either side
// compared. The eased pieces (eased_piece) are fitted as polynomials
// continuous in their higher derivatives too, by evenly spaced parameters:
// a piece that turns from a line into an arc (a rounded rectangle's merged
// edges) is fitted within kSeamFit only by hundreds of spans next to the
// jump in curvature, or not at all, after costly attempts. A bottle lofted
// through two rounded rectangles and two circles along two rails, then
// shelled, took some 45 s longer to rebuild with such lofts eased
// (mitcad#5670); such a loft is now not eased and stays as it was.
constexpr double kCurvatureJump = 1.0e-6;

bool curvature_continuous(const Curve& curve) {
  const int degree = curve->Degree();
  const auto curvature = [](const gp_Vec& d1, const gp_Vec& d2, bool& ok) {
    const double square = d1.SquareMagnitude();
    ok = square > 0.0;
    return ok ? (d2 - d1 * (d2.Dot(d1) / square)) / square : gp_Vec();
  };
  for (int k = curve->FirstUKnotIndex() + 1; k < curve->LastUKnotIndex(); ++k) {
    if (curve->Multiplicity(k) <= degree - 2) {
      continue;
    }
    const double u = curve->Knot(k);
    gp_Pnt p;
    gp_Vec left1;
    gp_Vec left2;
    gp_Vec right1;
    gp_Vec right2;
    curve->LocalD2(u, k - 1, k, p, left1, left2);
    curve->LocalD2(u, k, k + 1, p, right1, right2);
    bool left_ok = false;
    bool right_ok = false;
    const gp_Vec left = curvature(left1, left2, left_ok);
    const gp_Vec right = curvature(right1, right2, right_ok);
    if (!left_ok || !right_ok || (left - right).Magnitude() > kCurvatureJump) {
      return false;
    }
  }
  return true;
}

// The sections' pieces of a closed loft along rails eased across every
// vertex line through which all of them run on smoothly (within
// kSmoothSection), so that the faces beside such a line are tangent all
// along it: per section, the derivative arriving at the line by the face's
// own parameter (each face's pieces put over its first section's range,
// which the surfaces then take) and the one leaving it then stand in one
// ratio for every section, and point along the pieces' common tangent
// there. A piece is fitted again only where that changes it (by more than
// kEased), from the section's own curve (`sections`, the pieces before
// they were taken by arc length; ArcPiece). Per line (the one where face k
// starts), whether it is so; none where the easings would turn back
// (slopes beyond 3), a piece could not be fitted or a piece's curvature
// jumps inside it (curvature_continuous), the pieces then left as they
// were.
std::vector<bool> ease_rail_seams(std::vector<Matched>& matched, const std::vector<std::vector<Curve>>& sections,
                                  double tolerance) {
  const std::size_t count = matched.size();
  const std::size_t n = count == 0 ? 0 : matched.front().curves.size();
  std::vector<bool> smooth(n, false);
  if (n < 2 || sections.size() != count) {
    return smooth;
  }
  for (std::size_t i = 0; i < count; ++i) {
    const Matched& m = matched[i];
    if (m.point || m.open || m.curves.size() != n || sections[i].size() != n) {
      return smooth;
    }
  }
  try {
    for (std::size_t i = 0; i < count; ++i) {
      for (std::size_t j = 0; j < n; ++j) {
        if (!curvature_continuous(sections[i][j])) {
          sides_trace("section %zu, piece %zu: its curvature jumps inside it; not eased", i, j);
          return smooth;
        }
      }
    }
  } catch (const Standard_Failure&) {
    return smooth;
  }
  constexpr double kTiny = 1.0e-12;
  // A piece whose easing changes its slope at an end by less than this
  // share and turns it by less than this angle (radians) is not fitted
  // again: the first section's pieces by arc length meet with slope 1
  // within rounding.
  constexpr double kEased = 1.0e-9;
  std::vector<std::vector<ArcPiece>> pieces(count);
  try {
    for (std::size_t i = 0; i < count; ++i) {
      for (std::size_t j = 0; j < n; ++j) {
        pieces[i].emplace_back(sections[i][j]);
      }
    }
  } catch (const Standard_Failure&) {
    return smooth;
  }
  // Each face's span: its first section's piece's length.
  std::vector<double> spans(n);
  for (std::size_t j = 0; j < n; ++j) {
    spans[j] = pieces.front()[j].length;
    if (!(spans[j] > kTiny)) {
      return smooth;
    }
  }
  std::vector<std::vector<Easing>> easings(count, std::vector<Easing>(n));
  std::vector<std::vector<std::optional<gp_Dir>>> leaving(count, std::vector<std::optional<gp_Dir>>(n));
  std::vector<std::vector<std::optional<gp_Dir>>> arriving(count, std::vector<std::optional<gp_Dir>>(n));
  std::vector<std::vector<bool>> refit(count, std::vector<bool>(n, false));
  for (std::size_t k = 0; k < n; ++k) {
    const std::size_t before = (k + n - 1) % n;
    std::vector<double> slopes(count);
    std::vector<gp_Vec> ins(count);
    std::vector<gp_Vec> outs(count);
    bool ok = true;
    for (std::size_t i = 0; i < count && ok; ++i) {
      gp_Pnt end_point;
      gp_Pnt start_point;
      gp_Vec second;
      try {
        pieces[i][before].d2(1.0, end_point, ins[i], second);
        pieces[i][k].d2(0.0, start_point, outs[i], second);
      } catch (const std::exception&) {
        return std::vector<bool>(n, false);
      }
      ok = end_point.Distance(start_point) <= tolerance && ins[i].Magnitude() > kTiny &&
           outs[i].Magnitude() > kTiny && ins[i].Angle(outs[i]) <= kSmoothSection;
      if (ok) {
        slopes[i] = std::sqrt((outs[i].Magnitude() / spans[k]) / (ins[i].Magnitude() / spans[before]));
        ok = slopes[i] >= 1.0 / 3.0 && slopes[i] <= 3.0;
      }
      if (!ok) {
        sides_trace("line %zu, section %zu: not smooth (pieces %.3g mm apart, %.3g rad, slope %.6g)", k, i,
                    end_point.Distance(start_point),
                    ins[i].Magnitude() > kTiny && outs[i].Magnitude() > kTiny ? ins[i].Angle(outs[i]) : -1.0,
                    slopes[i]);
      }
    }
    if (!ok) {
      continue;
    }
    for (std::size_t i = 0; i < count; ++i) {
      sides_trace("line %zu, section %zu: smooth, %.3g rad, slope %.9g", k, i, ins[i].Angle(outs[i]), slopes[i]);
    }
    smooth[k] = true;
    for (std::size_t i = 0; i < count; ++i) {
      easings[i][before].end = slopes[i];
      easings[i][k].start = 1.0 / slopes[i];
      if (std::abs(slopes[i] - 1.0) > kEased || ins[i].Angle(outs[i]) > kEased) {
        const gp_Dir common(ins[i].Normalized() + outs[i].Normalized());
        arriving[i][before] = common;
        leaving[i][k] = common;
        refit[i][before] = true;
        refit[i][k] = true;
      }
    }
  }
  // The pieces fitted again, all or none; every piece of a face over its
  // span (the first section's range), those not fitted again too: the
  // surfaces take each face's pieces over the widest range among them
  // (GeomFill_Profiler::Perform), and the easings above give the faces
  // beside a line one derivative there by these spans. Where one piece of
  // a face is fitted again, every section's piece of it is, at one set of
  // parameters that holds all of them within kSeamFit (below; a piece not
  // eased by its easing of slope 1, which leaves it as it runs), so that
  // they have the same knots: the surfaces take the union of their
  // curves' knots, and
  // pieces each fitted by their own spans next to the first section's
  // pieces by arc length (degree 9, knots of their own) gave the joined
  // side of the loft through three sections along four rails 1399 poles
  // round it, against some 300 of its four faces before they were eased,
  // and Shell took three to seven times as long (mitcad#5670).
  if (std::none_of(smooth.begin(), smooth.end(), [](bool s) { return s; })) {
    return smooth;
  }
  std::vector<std::vector<Curve>> curves(count);
  for (std::size_t i = 0; i < count; ++i) {
    curves[i] = matched[i].curves;
  }
  for (std::size_t j = 0; j < n; ++j) {
    const double from = matched.front().curves[j]->FirstParameter();
    if (std::none_of(refit.begin(), refit.end(), [j](const std::vector<bool>& row) { return row[j]; })) {
      for (std::size_t i = 0; i < count; ++i) {
        curves[i][j] = spanned(matched[i].curves[j], from, spans[j]);
      }
      continue;
    }
    // The parameters, shared by every section's piece of the face: 16 even
    // spans, then each span in which any piece misses kSeamFit halved (and
    // a span beside one so halved that would be more than twice as wide
    // as it), until none misses. A cubic spline section's third
    // derivative jumps at its knots, where an even fit closes in slowly:
    // the first section's third piece of the loft through three closed
    // splines along four rails lay 4.5e-7 mm off by 512 even spans.
    constexpr std::size_t kMostSpans = 1024;
    constexpr int kMostRounds = 40;
    std::vector<double> parameters;
    for (int k = 0; k <= 16; ++k) {
      parameters.push_back(k / 16.0);
    }
    bool fitted = false;
    for (int round = 0; round < kMostRounds && !fitted; ++round) {
      std::vector<Curve> face(count);
      std::vector<double> misses(parameters.size() - 1, 0.0);
      try {
        for (std::size_t i = 0; i < count; ++i) {
          std::vector<double> off;
          face[i] = eased_piece(pieces[i][j], easings[i][j], leaving[i][j], arriving[i][j], parameters, off);
          for (std::size_t k = 0; k < misses.size(); ++k) {
            misses[k] = std::max(misses[k], off[k]);
          }
        }
      } catch (const std::exception& error) {
        sides_trace("face %zu: a piece could not be eased (%s)", j, error.what());
        return std::vector<bool>(n, false);
      }
      const double worst = *std::max_element(misses.begin(), misses.end());
      if (worst <= kSeamFit) {
        for (std::size_t i = 0; i < count; ++i) {
          sides_trace("section %zu, piece %zu: eased (slopes %.9g, %.9g), %zu spans, %d poles", i, j,
                      easings[i][j].start, easings[i][j].end, misses.size(), face[i]->NbPoles());
          curves[i][j] = spanned(face[i], from, spans[j]);
        }
        fitted = true;
        break;
      }
      const std::size_t count_spans = misses.size();
      std::vector<bool> split(count_spans, false);
      std::vector<double> widths(count_spans);
      for (std::size_t k = 0; k < count_spans; ++k) {
        split[k] = misses[k] > kSeamFit;
        widths[k] = (parameters[k + 1] - parameters[k]) * (split[k] ? 0.5 : 1.0);
      }
      for (std::size_t k = 0; k < count_spans; ++k) {
        const double own = parameters[k + 1] - parameters[k];
        const bool wide = (k > 0 && own > 2.0 * widths[k - 1] * 1.000001) ||
                          (k + 1 < count_spans && own > 2.0 * widths[k + 1] * 1.000001);
        split[k] = split[k] || wide;
      }
      std::vector<double> refined{parameters.front()};
      for (std::size_t k = 0; k < count_spans; ++k) {
        if (split[k]) {
          refined.push_back(0.5 * (parameters[k] + parameters[k + 1]));
        }
        refined.push_back(parameters[k + 1]);
      }
      if (refined.size() - 1 > kMostSpans) {
        sides_trace("face %zu: its pieces eased by %zu spans lie up to %.3g mm off", j, count_spans, worst);
        break;
      }
      parameters = refined;
    }
    if (!fitted) {
      return std::vector<bool>(n, false);
    }
  }
  for (std::size_t i = 0; i < count; ++i) {
    matched[i].curves = curves[i];
  }
  return smooth;
}

// The pieces of one chain of faces joined within this distance (mm).
constexpr double kSideJoin = 1.0e-6;

// Polynomial surfaces side by side across their first parameter (each
// one's last row of poles the next one's first, within kSideJoin) as one
// surface over their ranges laid end to end, from the first one's start;
// each joint's knot once less than the degree (continuous in the first
// derivative) where that moves the surface by no more than kSideJoin.
// Empty where they do not join so.
std::optional<Surface> side_by_side(const std::vector<Surface>& pieces) {
  if (pieces.size() == 1) {
    return pieces.front();
  }
  int udegree = 0;
  int vdegree = 0;
  for (const Surface& piece : pieces) {
    if (piece->IsURational() || piece->IsVRational() || piece->IsUPeriodic() || piece->IsVPeriodic()) {
      sides_trace("not joined: a face's surface is rational or periodic");
      return std::nullopt;
    }
    udegree = std::max(udegree, piece->UDegree());
    vdegree = std::max(vdegree, piece->VDegree());
  }
  if (udegree < 2) {
    sides_trace("not joined: U degree %d", udegree);
    return std::nullopt;
  }
  std::vector<Surface> copies;
  for (const Surface& piece : pieces) {
    copies.push_back(Handle(Geom_BSplineSurface)::DownCast(piece->Copy()));
    copies.back()->IncreaseDegree(udegree, vdegree);
  }
  // Common knots along the loft.
  for (const Surface& a : copies) {
    for (const Surface& b : copies) {
      if (a != b) {
        a->InsertVKnots(b->VKnots(), b->VMultiplicities(), Precision::PConfusion(), false);
      }
    }
  }
  const int vpoles = copies.front()->NbVPoles();
  for (const Surface& copy : copies) {
    if (copy->NbVPoles() != vpoles) {
      sides_trace("not joined: %d and %d poles along the loft", copy->NbVPoles(), vpoles);
      return std::nullopt;
    }
  }
  // (Traced) how far apart the pieces' derivatives across each joint are,
  // by the joined surface's parameter.
  for (std::size_t p = 1; tracing_loft_sides() && p < copies.size(); ++p) {
    const Surface& a = copies[p - 1];
    const Surface& b = copies[p];
    double apart = 0.0;
    double angle = 0.0;
    double ratio = 1.0;
    for (int k = 0; k <= 16; ++k) {
      const double v = a->VKnot(1) + (a->VKnot(a->NbVKnots()) - a->VKnot(1)) * k / 16;
      gp_Pnt pa;
      gp_Pnt pb;
      gp_Vec ua;
      gp_Vec va;
      gp_Vec ub;
      gp_Vec vb;
      a->D1(a->UKnot(a->NbUKnots()), v, pa, ua, va);
      b->D1(b->UKnot(1), v, pb, ub, vb);
      if ((ua - ub).Magnitude() > apart) {
        apart = (ua - ub).Magnitude();
        ratio = ua.Magnitude() > 0.0 ? ub.Magnitude() / ua.Magnitude() : 0.0;
      }
      if (ua.Magnitude() > 0.0 && ub.Magnitude() > 0.0) {
        angle = std::max(angle, ua.Angle(ub));
      }
    }
    sides_trace("joint %zu: U ranges %.9g and %.9g, derivatives across it up to %.3g apart (%.3g rad, lengths "
                "%.9g to 1)",
                p, a->UKnot(a->NbUKnots()) - a->UKnot(1), b->UKnot(b->NbUKnots()) - b->UKnot(1), apart, angle,
                ratio);
  }
  std::vector<std::vector<gp_Pnt>> rows;
  std::vector<double> uknots;
  std::vector<int> umults;
  std::vector<int> joints;
  double at = copies.front()->UKnot(1);
  for (std::size_t p = 0; p < copies.size(); ++p) {
    const Surface& s = copies[p];
    const double offset = at - s->UKnot(1);
    if (p > 0) {
      for (int l = 1; l <= vpoles; ++l) {
        if (s->Pole(1, l).Distance(rows.back()[static_cast<std::size_t>(l) - 1]) > kSideJoin) {
          sides_trace("not joined: at joint %zu the rows of poles are %.3g mm apart", p,
                      s->Pole(1, l).Distance(rows.back()[static_cast<std::size_t>(l) - 1]));
          return std::nullopt;
        }
      }
      // The joint: the last knot of the one before, once less.
      umults.back() -= 1;
      joints.push_back(static_cast<int>(uknots.size()));
    }
    for (int k = p == 0 ? 1 : 2; k <= s->NbUPoles(); ++k) {
      std::vector<gp_Pnt> row;
      for (int l = 1; l <= vpoles; ++l) {
        row.push_back(s->Pole(k, l));
      }
      rows.push_back(row);
    }
    for (int i = p == 0 ? 1 : 2; i <= s->NbUKnots(); ++i) {
      uknots.push_back(s->UKnot(i) + offset);
      umults.push_back(s->UMultiplicity(i));
    }
    at = s->UKnot(s->NbUKnots()) + offset;
  }
  NCollection_Array2<gp_Pnt> net(1, static_cast<int>(rows.size()), 1, vpoles);
  for (std::size_t k = 0; k < rows.size(); ++k) {
    for (int l = 1; l <= vpoles; ++l) {
      net(static_cast<int>(k) + 1, l) = rows[k][static_cast<std::size_t>(l) - 1];
    }
  }
  NCollection_Array1<double> knots(1, static_cast<int>(uknots.size()));
  NCollection_Array1<int> mults(1, static_cast<int>(umults.size()));
  for (std::size_t i = 0; i < uknots.size(); ++i) {
    knots(static_cast<int>(i) + 1) = uknots[i];
    mults(static_cast<int>(i) + 1) = umults[i];
  }
  const Surface& first = copies.front();
  Surface joined;
  try {
    joined = new Geom_BSplineSurface(net, knots, first->VKnots(), mults, first->VMultiplicities(), udegree,
                                     vdegree);
  } catch (const Standard_Failure& failure) {
    sides_trace("not joined: the joined surface could not be built (%s)", failure.what());
    return std::nullopt;
  }
  for (std::size_t j = 0; j < joints.size(); ++j) {
    const int joint = joints[j];
    if (!joined->RemoveUKnot(joint, udegree - 1, kSideJoin)) {
      sides_trace("not joined: joint %zu not once less than the degree %d within %.3g mm", j + 1, udegree,
                  kSideJoin);
      return std::nullopt;
    }
  }
  return joined;
}

// The side faces of a loft along rails joined across the vertex lines
// marked `smooth` (each face's surface tangent to the next one's there,
// ease_rail_seams) as pieces of one surface per chain of them
// (side_by_side): per face its chain and its range of that surface's first
// parameter; `surfaces` become the chains' surfaces. A chain whose faces do
// not join keeps each face on its own surface. A chain runs round the
// whole section where every line is smooth; a line that is not ends one.
// Empty, `surfaces` left as they are, where no faces were joined.
std::optional<SeamChains> joined_sides(std::vector<Surface>& surfaces, const std::vector<bool>& smooth) {
  const std::size_t n = surfaces.size();
  if (n < 2 || smooth.size() != n || std::none_of(smooth.begin(), smooth.end(), [](bool s) { return s; })) {
    return std::nullopt;
  }
  std::size_t first_face = 0;
  bool round = true;
  for (std::size_t k = 0; k < n; ++k) {
    if (!smooth[k]) {
      first_face = k;
      round = false;
      break;
    }
  }
  SeamChains chains;
  chains.chain_of.assign(n, 0);
  chains.range.assign(n, {0.0, 0.0});
  std::vector<Surface> joined;
  bool any = false;
  // Each face on its own surface, over its own range.
  const auto alone = [&](std::size_t j) {
    const Surface& s = surfaces[j];
    chains.chain_of[j] = joined.size();
    chains.range[j] = {s->UKnot(1), s->UKnot(s->NbUKnots())};
    joined.push_back(s);
  };
  std::vector<std::size_t> faces;
  const auto finish = [&]() {
    if (faces.empty()) {
      return;
    }
    std::vector<Surface> pieces;
    for (const std::size_t j : faces) {
      pieces.push_back(surfaces[j]);
    }
    const std::optional<Surface> one = faces.size() > 1 ? side_by_side(pieces) : std::optional<Surface>();
    sides_trace("the chain of %zu faces from face %zu: %s", faces.size(), faces.front(),
                one ? "one surface" : "each face on its own");
    if (!one) {
      round = false;
      for (const std::size_t j : faces) {
        alone(j);
      }
      faces.clear();
      return;
    }
    any = true;
    double at = surfaces[faces.front()]->UKnot(1);
    for (const std::size_t j : faces) {
      const Surface& s = surfaces[j];
      const double span = s->UKnot(s->NbUKnots()) - s->UKnot(1);
      chains.chain_of[j] = joined.size();
      chains.range[j] = {at, at + span};
      at += span;
    }
    joined.push_back(*one);
    faces.clear();
  };
  for (std::size_t step = 0; step < n; ++step) {
    const std::size_t j = (first_face + step) % n;
    if (step > 0 && !smooth[j]) {
      finish();
    }
    faces.push_back(j);
  }
  finish();
  if (!any) {
    return std::nullopt;
  }
  chains.round = round && joined.size() == 1;
  surfaces = joined;
  return chains;
}

// --- Matching from the rails (mitcad#1944)

double curve_length(const Curve& curve) { return GCPnts_AbscissaPoint::Length(GeomAdaptor_Curve(curve)); }

// The curve running at one speed along it: as it is where it does (a
// line, a ring of merged tangent edges, loft_merge), else a polynomial
// B-spline within kJoinTolerance of it by arc length over [0, its length],
// its ends exactly the curve's. With rails every section's piece of a face
// runs so (mitcad#2320): the face relates the sections' points by the
// share of the way along their pieces, and the rails' bends by arc length
// round the first section, whatever the curves' own parameters (a whole
// circle's rational form runs unevenly round it from wherever it starts,
// so that mirrored sections met each other at points that were not
// mirrored). A curve that cannot be so approximated within the tolerance
// is left as it is.
Curve by_arc_length(const Curve& curve) {
  const double first = curve->FirstParameter();
  const double last = curve->LastParameter();
  double slowest = std::numeric_limits<double>::max();
  double fastest = 0.0;
  for (int k = 0; k <= 32; ++k) {
    const double speed = curve->DN(first + (last - first) * k / 32, 1).Magnitude();
    slowest = std::min(slowest, speed);
    fastest = std::max(fastest, speed);
  }
  if (!(slowest > 0.0) || fastest - slowest <= 1.0e-4 * fastest) {
    return curve;
  }
  const occ::handle<Adaptor3d_Curve> along = new GeomAdaptor_Curve(curve);
  const double length = GCPnts_AbscissaPoint::Length(*along);
  if (!(length > Precision::Confusion())) {
    return curve;
  }
  const Approx_CurvilinearParameter approximation(along, kJoinTolerance, GeomAbs_C2, 9, 1000);
  if (!approximation.HasResult() || approximation.MaxError3d() > 10 * kJoinTolerance) {
    return curve;
  }
  Curve result = approximation.Curve3d();
  NCollection_Array1<double> knots(result->Knots());
  const double from = knots(knots.Lower());
  const double to = knots(knots.Upper());
  for (int i = knots.Lower(); i <= knots.Upper(); ++i) {
    knots(i) = (knots(i) - from) / (to - from) * length;
  }
  result->SetKnots(knots);
  result->SetPole(1, curve->Value(first));
  result->SetPole(result->NbPoles(), curve->Value(last));
  return result;
}

// The parameter `length` along the curve from its start.
double at_length(const Curve& curve, double length) {
  const GeomAdaptor_Curve adaptor(curve);
  GCPnts_AbscissaPoint point(adaptor, length, curve->FirstParameter());
  if (!point.IsDone()) {
    throw std::runtime_error("the sections could not be matched along their rails");
  }
  return std::clamp(point.Parameter(), curve->FirstParameter(), curve->LastParameter());
}

// The sections matched from their rails, where OCCT's matching does not
// keep the rails at corresponding vertices (a circle to a circle cut by a
// chord, a circle to a rectangle with rails meeting its edges' middles):
// every section runs the same way round as the one before it
// (same_way_round) and starts at rail 1's hit point; between each pair of
// neighbouring rails the sections' edges are cut by arc length until they
// have as many edges, each over the same share of the way from one rail to
// the next. So the rails run through corresponding vertices whatever the
// sections' own edges. `split` are the sections' wires split at the rails'
// hits, `origins` their edges' source edges; `wires` gets each section's wire of the matched edges (for
// its cap), and each rail its vertex. `hits`: per rail, its hit on each
// section; `vertices` gets per rail the vertex it runs through.
//
// (mitcad#4669) Matching points (`points`): the same with each match's
// points as a rail's hits, without a rail; the refusals name the points.
//
// (mitcad#6198) Matching points of open sections (`points->open`): nothing
// goes round. The points say which end of a section meets which end of the
// first: two matches or more by their order along it, one match at an end
// of the sections by that end; one match between the ends leaves it to the
// kernel's own matching of open wires (kernel_starts), as without matching
// points, turned round by Reverse Edge Pairing. The stretches before the
// first point and after the last one are matched by arc length as those
// between two points, and a point at an end meets ends only.
//
// (mitcad#7061) `by_order`: the hits go on, after the rails', with points
// the sections share (shared_points), three hits or more then telling which
// way round a section runs: one that meets them in the reverse order is
// turned round.
struct PointMatching {
  std::vector<std::size_t> numbers; // the matches' numbers in words; empty: 1, 2, ...
  bool open = false;
  bool reverse_pairing = false; // one match between the ends of open sections
  // The sections matched, by their places among all the loft's (its point
  // sections are not matched), and how many it has.
  std::vector<std::size_t> places;
  std::size_t sections = 0;
  std::string words(std::size_t i) const {
    return place_words(places.at(i), sections, open ? "section" : "profile");
  }
  std::string section(std::size_t i) const { return "section " + std::to_string(places.at(i) + 1); }
  std::string number(std::size_t m) const { return std::to_string(numbers.empty() ? m + 1 : numbers.at(m)); }
};

// Where each open section starts once OCCT's matching of open wires has
// turned it to its previous one (BRepFill_CompatibleWires::SearchOrigin).
std::vector<gp_Pnt> kernel_starts(const std::vector<SkinSection>& sections) {
  const char* const failed = "the sections could not be matched at their matching points";
  NCollection_Sequence<TopoDS_Shape> wires;
  for (const SkinSection& section : sections) {
    wires.Append(section.shape);
  }
  BRepFill_CompatibleWires compatible(wires);
  compatible.Perform();
  if (!compatible.IsDone()) {
    throw std::runtime_error(failed);
  }
  std::vector<gp_Pnt> starts;
  for (std::size_t i = 0; i < sections.size(); ++i) {
    const std::vector<TopoDS_Edge> edges =
        wire_edges(TopoDS::Wire(compatible.Shape().Value(static_cast<int>(i) + 1)));
    if (edges.empty()) {
      throw std::runtime_error(failed);
    }
    const Curve curve = edge_curve(edges.front());
    starts.push_back(curve->Value(curve->FirstParameter()));
  }
  return starts;
}

std::vector<Matched> match_along_rails(const std::vector<SkinSection>& sections,
                                       const NCollection_Sequence<TopoDS_Shape>& split,
                                       const std::vector<std::vector<std::pair<TopoDS_Edge, TopoDS_Edge>>>& origins,
                                       const std::vector<std::vector<gp_Pnt>>& hits, std::vector<int>& vertices,
                                       double tolerance, std::vector<TopoDS_Wire>& wires,
                                       const PointMatching* points = nullptr, bool by_order = false) {
  const std::size_t count = sections.size();
  const bool open = points != nullptr && points->open;
  const std::size_t rail_count = hits.size();
  vertices.assign(rail_count, -1);
  const char* const failed = points ? "the sections could not be matched at their matching points"
                                    : "the sections could not be matched along their rails";
  struct Ring {
    std::vector<Curve> curves;
    std::vector<TopoDS_Edge> sources;
    // Per rail, the curve it starts; on an open section's far end the
    // number of its curves (mitcad#6198).
    std::vector<std::size_t> at;
  };
  const auto reverse_ring = [](Ring& ring) {
    std::reverse(ring.curves.begin(), ring.curves.end());
    std::reverse(ring.sources.begin(), ring.sources.end());
    for (Curve& curve : ring.curves) {
      curve->Reverse();
    }
  };
  std::vector<Ring> rings(count);
  std::vector<std::size_t> order; // the rails in their order round the first section
  std::vector<gp_Pnt> starts; // of open sections, asked once (kernel_starts)
  for (std::size_t i = 0; i < count; ++i) {
    Ring& ring = rings[i];
    for (const TopoDS_Edge& edge : wire_edges(TopoDS::Wire(split.Value(static_cast<int>(i) + 1)))) {
      ring.curves.push_back(edge_curve(edge));
      TopoDS_Edge source = edge;
      for (const auto& [piece, before] : origins[i]) {
        if (piece.IsSame(edge)) {
          source = before;
          break;
        }
      }
      ring.sources.push_back(source);
    }
    if (!open && i > 0 &&
        !same_way_round(rings[i - 1].curves, centre_of(sections[i - 1].shape), ring.curves,
                        centre_of(sections[i].shape), tolerance)) {
      reverse_ring(ring);
    }
    const auto find = [&](const gp_Pnt& hit) {
      const std::size_t none = ring.curves.size() + 1;
      std::size_t found = none;
      double nearest = 2 * tolerance;
      for (std::size_t j = 0; j < ring.curves.size(); ++j) {
        const Curve& curve = ring.curves[j];
        const double d = curve->Value(curve->FirstParameter()).Distance(hit);
        if (d <= nearest) {
          nearest = d;
          found = j;
        }
      }
      if (open && !ring.curves.empty()) {
        const Curve& curve = ring.curves.back();
        if (curve->Value(curve->LastParameter()).Distance(hit) <= nearest) {
          found = ring.curves.size();
        }
      }
      if (found == none) {
        throw std::runtime_error(failed);
      }
      return found;
    };
    // From rail 1's hit.
    if (!open) {
      const std::size_t start = find(hits.front()[i]);
      std::rotate(ring.curves.begin(), ring.curves.begin() + static_cast<std::ptrdiff_t>(start), ring.curves.end());
      std::rotate(ring.sources.begin(), ring.sources.begin() + static_cast<std::ptrdiff_t>(start),
                  ring.sources.end());
    }
    for (const std::vector<gp_Pnt>& rail : hits) {
      ring.at.push_back(find(rail[i]));
    }
    for (std::size_t r = 0; r < rail_count; ++r) {
      for (std::size_t s = 0; s < r; ++s) {
        if (ring.at[s] == ring.at[r]) {
          if (points) {
            throw std::invalid_argument(placed_error(
                "matching points " + points->number(s) + " and " + points->number(r) +
                    " are at the same place on " + points->words(i),
                "matching points " + points->number(s) + " and " + points->number(r) +
                    " are at the same place on " + points->section(i),
                {point_place(hits[r][i])}));
          }
          throw std::invalid_argument("rails " + std::to_string(s + 1) + " and " + std::to_string(r + 1) +
                                      " meet the sections at the same points");
        }
      }
    }
    std::vector<std::size_t> here(rail_count);
    for (std::size_t r = 0; r < rail_count; ++r) {
      here[r] = r;
    }
    std::sort(here.begin(), here.end(), [&](std::size_t a, std::size_t b) { return ring.at[a] < ring.at[b]; });
    if (open && i > 0) {
      // Which end meets the first section's start (mitcad#6198).
      const Ring& front = rings.front();
      const auto at_an_end = [](const Ring& of) {
        return of.at.front() == 0 || of.at.front() == of.curves.size();
      };
      bool turn = false;
      if (rail_count > 1) {
        turn = std::equal(here.rbegin(), here.rend(), order.begin());
      } else if (at_an_end(front) || at_an_end(ring)) {
        turn = at_an_end(front) && at_an_end(ring) && (front.at.front() == 0) != (ring.at.front() == 0);
      } else {
        if (starts.empty()) {
          starts = kernel_starts(sections);
        }
        const auto from_its_start = [&](const Ring& of, std::size_t k) {
          const Curve& head = of.curves.front();
          const Curve& tail = of.curves.back();
          return starts[k].Distance(head->Value(head->FirstParameter())) <=
                 starts[k].Distance(tail->Value(tail->LastParameter()));
        };
        turn = (from_its_start(front, 0) != from_its_start(ring, i)) != points->reverse_pairing;
      }
      if (turn) {
        reverse_ring(ring);
        for (std::size_t& at : ring.at) {
          at = ring.curves.size() - at;
        }
        std::reverse(here.begin(), here.end());
      }
    }
    if (by_order && !open && i > 0 && here != order) {
      // The same hits the other way round from rail 1 (mitcad#7061).
      std::vector<std::size_t> back = here;
      std::reverse(back.begin() + 1, back.end());
      if (back == order) {
        reverse_ring(ring);
        const std::size_t n = ring.curves.size();
        for (std::size_t& at : ring.at) {
          at = (n - at) % n;
        }
        here = std::move(back);
      }
    }
    if (i == 0) {
      order = here;
    } else if (here != order) {
      if (open) {
        throw std::invalid_argument(placed_error(
            "the matching points lie in another order along " + points->words(i) + " than along " +
                points->words(0),
            "the matching points lie in another order along " + points->section(i) + " than along " +
                points->section(0)));
      }
      if (points) {
        throw std::invalid_argument(placed_error(
            "the matching points lie in another order round " + points->words(i) + " than round " +
                points->words(0),
            "the matching points lie in another order round " + points->section(i) + " than round " +
                points->section(0)));
      }
      throw std::invalid_argument(placed_error(
          "the rails meet " + profile_words(i, count) + " in another order round it than the first profile",
          "the rails meet section " + std::to_string(i + 1) + " in another order round it than section 1"));
    }
    if (open && i > 0) {
      // A point at an end meets ends: before the first point and after the
      // last one every section runs on, or none does (mitcad#6198).
      for (const bool at_start : {true, false}) {
        const std::size_t m = at_start ? order.front() : order.back();
        const auto ends = [&](const Ring& of) { return of.at[m] == (at_start ? 0 : of.curves.size()); };
        if (ends(ring) == ends(rings.front())) {
          continue;
        }
        const std::size_t ended = ends(ring) ? i : 0;
        const std::size_t inside = ends(ring) ? 0 : i;
        throw std::invalid_argument(placed_error(
            "matching point " + points->number(m) + " is at an end of " + points->words(ended) +
                " and between the ends of " + points->words(inside) +
                "; an end of a section meets an end of the next",
            "matching point " + points->number(m) + " is at an end of " + points->section(ended) +
                " and between the ends of " + points->section(inside),
            {point_place(hits[m][ended]), point_place(hits[m][inside])}));
      }
    }
  }

  std::vector<Matched> matched(count);
  for (std::size_t i = 0; i < count; ++i) {
    matched[i].centre = centre_of(sections[i].shape);
    matched[i].open = open;
  }
  // The stretches of the sections: between each pair of neighbouring rails
  // (one rail: all the way round), on open sections also from their start to
  // the first point and from the last one to their end. Per section the
  // curves [first, second) of its ring; the rail it starts at, if any.
  struct Stretch {
    std::optional<std::size_t> rail;
    std::vector<std::pair<std::size_t, std::size_t>> curves;
  };
  std::vector<Stretch> stretches;
  if (open && rings.front().at[order.front()] > 0) {
    Stretch leading;
    for (const Ring& ring : rings) {
      leading.curves.emplace_back(0, ring.at[order.front()]);
    }
    stretches.push_back(std::move(leading));
  }
  for (std::size_t s = 0; s < rail_count; ++s) {
    if (rings.front().at[order[s]] == rings.front().curves.size()) {
      continue; // at the open sections' far ends: nothing runs on
    }
    Stretch stretch;
    stretch.rail = order[s];
    for (const Ring& ring : rings) {
      stretch.curves.emplace_back(ring.at[order[s]],
                                  s + 1 < rail_count ? ring.at[order[s + 1]] : ring.curves.size());
    }
    stretches.push_back(std::move(stretch));
  }
  for (const Stretch& stretch : stretches) {
    if (stretch.rail) {
      vertices[*stretch.rail] = static_cast<int>(matched.front().curves.size());
    }
    // Each section's edges there, their lengths, and where they end as
    // shares of the way.
    struct Break {
      double share;
      std::size_t section;
      double length; // from the rail, along the section
    };
    std::vector<std::vector<double>> lengths(count);
    std::vector<double> totals(count, 0.0);
    std::vector<Break> breaks;
    for (std::size_t i = 0; i < count; ++i) {
      const Ring& ring = rings[i];
      const auto [begin, end] = stretch.curves[i];
      for (std::size_t j = begin; j < end; ++j) {
        lengths[i].push_back(curve_length(ring.curves[j]));
        totals[i] += lengths[i].back();
        if (j + 1 < end) {
          breaks.push_back({0.0, i, totals[i]});
        }
      }
      if (totals[i] <= 0.0) {
        throw std::runtime_error(failed);
      }
    }
    for (Break& b : breaks) {
      b.share = b.length / totals[b.section];
    }
    std::sort(breaks.begin(), breaks.end(), [](const Break& a, const Break& b) { return a.share < b.share; });
    // Breaks of different sections at nearly the same share are one vertex
    // of the matched sections (no sliver faces between them).
    std::vector<std::vector<Break>> clusters;
    for (const Break& b : breaks) {
      const bool joins = !clusters.empty() && b.share - clusters.back().front().share <= 1.0e-3 &&
                         std::none_of(clusters.back().begin(), clusters.back().end(),
                                      [&](const Break& c) { return c.section == b.section; });
      if (joins) {
        clusters.back().push_back(b);
      } else {
        clusters.push_back({b});
      }
    }
    for (std::size_t i = 0; i < count; ++i) {
      const Ring& ring = rings[i];
      const std::size_t begin = stretch.curves[i].first;
      // The cuts along this section: its own vertices, and the other
      // sections' at their mean share.
      std::vector<double> cuts;
      for (const std::vector<Break>& cluster : clusters) {
        const auto own =
            std::find_if(cluster.begin(), cluster.end(), [&](const Break& b) { return b.section == i; });
        if (own != cluster.end()) {
          cuts.push_back(own->length);
        } else {
          double share = 0.0;
          for (const Break& b : cluster) {
            share += b.share;
          }
          cuts.push_back(share / static_cast<double>(cluster.size()) * totals[i]);
        }
      }
      cuts.push_back(totals[i]);
      const double slack = 1.0e-9 * totals[i];
      double from = 0.0;
      for (const double to : cuts) {
        // The piece lies within one edge: every edge's end is a cut.
        double edge_start = 0.0;
        bool done = false;
        for (std::size_t k = 0; k < lengths[i].size() && !done; ++k) {
          const double edge_end = edge_start + lengths[i][k];
          if (from >= edge_start - slack && to <= edge_end + slack) {
            const Curve& curve = ring.curves[begin + k];
            const double u0 =
                from - edge_start <= slack ? curve->FirstParameter() : at_length(curve, from - edge_start);
            const double u1 = edge_end - to <= slack ? curve->LastParameter() : at_length(curve, to - edge_start);
            Curve piece = Handle(Geom_BSplineCurve)::DownCast(curve->Copy());
            if (u0 > curve->FirstParameter() || u1 < curve->LastParameter()) {
              if (u1 - u0 <= Precision::PConfusion()) {
                throw std::runtime_error(failed);
              }
              piece->Segment(u0, u1);
            }
            matched[i].curves.push_back(piece);
            matched[i].origins.push_back(ring.sources[begin + k]);
            done = true;
          }
          edge_start = edge_end;
        }
        if (!done) {
          throw std::runtime_error(failed);
        }
        from = to;
      }
    }
    for (std::size_t i = 1; i < count; ++i) {
      if (matched[i].curves.size() != matched.front().curves.size()) {
        throw std::runtime_error("the sections could not be matched edge for edge");
      }
    }
  }

  for (int& vertex : vertices) {
    if (vertex < 0) { // at the open sections' far ends
      vertex = static_cast<int>(matched.front().curves.size());
    }
  }

  // Each section's edges, joined at shared vertices into its wire.
  wires.assign(count, TopoDS_Wire());
  BRep_Builder builder;
  for (std::size_t i = 0; i < count; ++i) {
    Matched& m = matched[i];
    const std::size_t n = m.curves.size();
    // (An open section has a vertex at each end, mitcad#6198.)
    const std::size_t corners = open ? n + 1 : n;
    std::vector<TopoDS_Vertex> ends(corners);
    for (std::size_t k = 0; k < corners; ++k) {
      const gp_Pnt p = k < n ? m.curves[k]->Value(m.curves[k]->FirstParameter())
                             : m.curves.back()->Value(m.curves.back()->LastParameter());
      double gap = 0.0;
      if (!open || (k > 0 && k < n)) {
        const Curve& before = m.curves[(k + n - 1) % n];
        gap = before->Value(before->LastParameter()).Distance(p);
      }
      if (open && gap > 2 * tolerance) {
        throw std::runtime_error(failed);
      }
      builder.MakeVertex(ends[k], p, std::max(Precision::Confusion(), 2 * gap));
    }
    builder.MakeWire(wires[i]);
    for (std::size_t k = 0; k < n; ++k) {
      const Curve& curve = m.curves[k];
      BRepBuilderAPI_MakeEdge edge(curve, ends[k], ends[(k + 1) % corners], curve->FirstParameter(),
                                   curve->LastParameter());
      if (!edge.IsDone()) {
        throw std::runtime_error(failed);
      }
      m.edges.push_back(edge.Edge());
      builder.Add(wires[i], edge.Edge());
    }
    wires[i].Closed(!open);
  }
  return matched;
}

// Whether the loft's sections are open chains of curves (mitcad#2345), all
// of them but points; a solid's are closed, whatever their wires say.
bool open_sections(const std::vector<SkinSection>& sections, bool solid) {
  const auto is_open = [](const SkinSection& section) {
    return section.point ||
           (section.shape.ShapeType() == TopAbs_WIRE && !BRep_Tool::IsClosed(section.shape));
  };
  return !solid && std::all_of(sections.begin(), sections.end(), is_open) &&
         std::any_of(sections.begin(), sections.end(), [](const SkinSection& s) { return !s.point; });
}

// The sections' size and how near a point is on one of their vertices.
double sections_size(const std::vector<SkinSection>& sections) {
  Bnd_Box box;
  for (const SkinSection& section : sections) {
    BRepBndLib::Add(section.shape, box);
  }
  return box.IsVoid() ? 1.0 : std::sqrt(box.SquareExtent());
}

double sections_tolerance(double size) { return std::max(1.0e-4, 1.0e-6 * size); }

// The sections matched at matching points (mitcad#4669; open ones
// mitcad#6198), each match's points on the sections as rails' hits
// (match_along_rails), and each section's wire of the matched edges (none
// for a point section, which stays as it is).
struct AtPoints {
  std::vector<Matched> matched;
  std::vector<TopoDS_Wire> wires;
};

AtPoints match_at_points(const std::vector<SkinSection>& sections, const SkinExtra& extra, bool solid,
                         bool reverse_pairing) {
  const std::size_t count = sections.size();
  const double tolerance = sections_tolerance(sections_size(sections));
  PointMatching points;
  points.numbers = extra.numbers;
  points.open = open_sections(sections, solid);
  points.reverse_pairing = reverse_pairing;
  std::vector<std::size_t> kept; // the sections that are not points
  for (std::size_t i = 0; i < count; ++i) {
    if (!sections[i].point) {
      kept.push_back(i);
    }
  }
  points.places = kept;
  points.sections = count;
  // Each match's points on the sections (per match a point per section
  // kept), within the model's geometric tolerance (mitcad#224); on an open
  // section a point that near one of its ends is the end.
  t_loft_step = "finding the matching points on the sections";
  constexpr double kOnSection = 0.01;
  const std::string noun = solid ? "profile" : "section";
  std::vector<std::vector<gp_Pnt>> hits;
  for (std::size_t m = 0; m < extra.matches.size(); ++m) {
    const std::vector<gp_Pnt>& given = extra.matches[m];
    const std::string which = "matching point " + points.number(m);
    if (given.size() != count) {
      throw std::invalid_argument(which + " has no point on every " + noun);
    }
    std::vector<gp_Pnt> on;
    for (const std::size_t i : kept) {
      // The vertex first: as an argument here it reads as a parameter's declaration.
      const TopoDS_Shape at = BRepBuilderAPI_MakeVertex(given[i]).Shape();
      BRepExtrema_DistShapeShape distance(at, sections[i].shape);
      if (!distance.IsDone() || distance.NbSolution() == 0 || distance.Value() > kOnSection) {
        const double off = distance.IsDone() && distance.NbSolution() > 0 ? distance.Value() : -1.0;
        throw std::invalid_argument(placed_error(
            which + " does not lie on " + place_words(i, count, noun),
            which + " does not lie on section " + std::to_string(i + 1) +
                (off >= 0.0 ? " (it is " + distance_words(off) + " mm off it)" : std::string()),
            {point_place(given[i])}));
      }
      gp_Pnt hit = distance.PointOnShape2(1);
      if (points.open) {
        const std::vector<TopoDS_Edge> edges = wire_edges(TopoDS::Wire(sections[i].shape));
        if (!edges.empty()) {
          const Curve head = edge_curve(edges.front());
          const Curve tail = edge_curve(edges.back());
          const gp_Pnt start = head->Value(head->FirstParameter());
          const gp_Pnt end = tail->Value(tail->LastParameter());
          const gp_Pnt& nearer = given[i].Distance(start) <= given[i].Distance(end) ? start : end;
          if (given[i].Distance(nearer) <= kOnSection) {
            hit = nearer;
          }
        }
      }
      on.push_back(hit);
    }
    hits.push_back(std::move(on));
  }
  // The sections split at the points, then matched.
  t_loft_step = "matching the sections at their matching points";
  std::vector<SkinSection> some;
  NCollection_Sequence<TopoDS_Shape> split;
  std::vector<std::vector<std::pair<TopoDS_Edge, TopoDS_Edge>>> origins(kept.size());
  for (std::size_t s = 0; s < kept.size(); ++s) {
    const SkinSection& section = sections[kept[s]];
    some.push_back(section);
    std::vector<gp_Pnt> here;
    for (const std::vector<gp_Pnt>& match : hits) {
      here.push_back(match[s]);
    }
    const TopoDS_Wire wire = TopoDS::Wire(section.shape);
    split.Append(without_seam(wire, split_at(wire, here, tolerance, origins[s], points.open), here, tolerance,
                              origins[s]));
  }
  std::vector<int> vertices;
  std::vector<TopoDS_Wire> wires;
  const std::vector<Matched> some_matched =
      match_along_rails(some, split, origins, hits, vertices, tolerance, wires, &points);
  AtPoints result;
  result.matched.assign(count, Matched{});
  result.wires.assign(count, TopoDS_Wire());
  for (std::size_t s = 0; s < kept.size(); ++s) {
    result.matched[kept[s]] = some_matched[s];
    result.wires[kept[s]] = wires[s];
  }
  for (std::size_t i = 0; i < count; ++i) {
    if (sections[i].point) {
      Matched& m = result.matched[i];
      m.point = true;
      m.open = points.open;
      m.tip = BRep_Tool::Pnt(TopoDS::Vertex(sections[i].shape));
      m.centre = m.tip;
    }
  }
  return result;
}

// A side surface that closes on itself round the sections, continuous in
// its first derivative where it closes (within 1e-6 mm), made periodic
// there, its knot where it closes kept once less than its degree (twice
// less where it is continuous in its second derivative there too); as it
// was where it does not close, or closes with a crease. The kernel's
// offset takes a closed surface so: a clamped one that only closes on
// itself was intersected wrongly where it closes (mitcad#2141: a rim's
// wire crossing itself, Round, the other end open, and the closed surface
// not offset at all; mitcad#2271: a merged circle-to-slot loft not shelled
// Inside). Whatever the sections, as long as the side is one surface all
// round them.
Surface periodic_where_closed(const Surface& surface) {
  constexpr double kClosing = 1.0e-6;
  if (surface->IsUPeriodic() || surface->UDegree() < 2) {
    return surface;
  }
  // Its first and last rows of poles (and weights) the same within
  // kClosing: the pieces of a chain round the section meet within that.
  const int last = surface->NbUPoles();
  for (int l = 1; l <= surface->NbVPoles(); ++l) {
    if (surface->Pole(1, l).Distance(surface->Pole(last, l)) > kClosing ||
        std::abs(surface->Weight(1, l) - surface->Weight(last, l)) > 1.0e-12 * std::abs(surface->Weight(1, l))) {
      return surface;
    }
  }
  const Surface periodic = Handle(Geom_BSplineSurface)::DownCast(surface->Copy());
  periodic->SetUPeriodic();
  const int closing = periodic->FirstUKnotIndex();
  const int smooth = periodic->UDegree() - 1;
  if (periodic->UMultiplicity(closing) > smooth) {
    periodic->RemoveUKnot(closing, smooth, kClosing);
  }
  if (periodic->UMultiplicity(closing) > smooth) {
    return surface;
  }
  // (mitcad#2308) Continuous in its second derivative where it closes too
  // (a ring smooth all round, as a merged circle or spline outline is: by
  // arc length, C2 along each former edge): the knot there once less
  // again, where that moves the surface by no more than the kernel's
  // confusion distance. Kept C1 there, the side's offset (a symmetric
  // Thicken's half wall) was C0 along its seam alone, which the kernel's
  // offset refuses (BRepOffset_C0Geometry) and which can neither be split
  // at nor cut out of the face's own range: the merged circle to spline
  // outline, its knot there 8 times at degree 9, came out once more within
  // 1e-7 mm.
  if (smooth >= 2) {
    periodic->RemoveUKnot(closing, smooth - 1, Precision::Confusion());
  }
  return periodic;
}

// (mitcad#2308) The surface with each knot inside its U range at which it
// is continuous in its first derivative only by its knot (once less than
// its degree) kept once less again where it is continuous in its second
// derivative there too: where that moves the surface by no more than the
// kernel's confusion distance. A merged ring (mitcad#2162) is cut where it
// is to start and joined again C1 there (joined_curve keeps every join
// once less than the degree), though a smooth edge cut in two is as smooth
// there as anywhere: the merged circle to spline outline's side, degree 9,
// had such a knot 8 times, C1, so its offset (a symmetric Thicken's half
// wall) was C0, which the kernel's offset refuses (BRepOffset_C0Geometry);
// that knot came out once more within 1e-7 mm, and the side so smoothed
// was offset by half the thickness and that again with thickening. A join
// of a line and an arc (a slot's), where the curvature jumps, does not
// come out and stays C1.
Surface smooth_where_c2(const Surface& surface) {
  const int degree = surface->UDegree();
  if (degree < 3) {
    return surface;
  }
  Surface smoothed;
  for (int k = surface->FirstUKnotIndex() + 1; k < surface->LastUKnotIndex(); ++k) {
    const Surface& current = smoothed.IsNull() ? surface : smoothed;
    if (current->UMultiplicity(k) != degree - 1) {
      continue;
    }
    const Surface trial = Handle(Geom_BSplineSurface)::DownCast(current->Copy());
    if (trial->RemoveUKnot(k, degree - 2, Precision::Confusion())) {
      smoothed = trial;
    }
  }
  return smoothed.IsNull() ? surface : smoothed;
}

// (mitcad#5672) The sections' pieces of one face along rails on one basis,
// exactly: raised to the highest degree, over the widest piece's range (as
// the kernel's section generator lays them), and every knot of any piece
// inserted into every other, so that they share their knots and
// multiplicities to the last bit. Knots of different pieces within the
// generator's own tolerance (Precision::PConfusion) of the first of their
// run are one knot there, each piece's own moved onto it (as the generator
// takes them). Empty where a piece is rational, periodic or not clamped at
// its ends, or the knots do not come out the same. The pieces by arc
// length (by_arc_length) have their knots at nearly the same shares of the
// way on every section; the kernel's generator merges such knots one curve
// at a time, each with whichever knot it meets first, and on the reported
// design's loft along two of its rails it left one face's pieces with
// different knots (its own fallback then failed: "BSpline curve: Knots
// interval values too close"; on the face before, two knots 1.6e-9 apart).
std::optional<std::vector<Curve>> on_one_basis(const std::vector<Curve>& pieces) {
  if (pieces.empty()) {
    return std::nullopt;
  }
  int degree = 0;
  double u0 = 0.0;
  double u1 = 0.0;
  double widest = -1.0;
  for (const Curve& piece : pieces) {
    if (piece.IsNull() || piece->IsRational() || piece->IsPeriodic() ||
        piece->Multiplicity(1) != piece->Degree() + 1 ||
        piece->Multiplicity(piece->NbKnots()) != piece->Degree() + 1) {
      return std::nullopt;
    }
    degree = std::max(degree, piece->Degree());
    const double from = piece->Knot(1);
    const double to = piece->Knot(piece->NbKnots());
    if (to - from > widest) {
      widest = to - from;
      u0 = from;
      u1 = to;
    }
  }
  if (!(widest > 0.0)) {
    return std::nullopt;
  }
  try {
    std::vector<Curve> curves;
    for (const Curve& piece : pieces) {
      Curve curve = Handle(Geom_BSplineCurve)::DownCast(piece->Copy());
      curve->IncreaseDegree(degree);
      NCollection_Array1<double> knots(curve->Knots());
      BSplCLib::Reparametrize(u0, u1, knots);
      curve->SetKnots(knots);
      curves.push_back(curve);
    }
    // Every piece's knots in order, those within the tolerance of the
    // first of their run one knot, with the highest multiplicity among
    // them.
    std::vector<std::pair<double, int>> all;
    for (const Curve& curve : curves) {
      for (int k = 1; k <= curve->NbKnots(); ++k) {
        all.emplace_back(curve->Knot(k), curve->Multiplicity(k));
      }
    }
    std::sort(all.begin(), all.end());
    const double noise = Precision::PConfusion();
    std::vector<double> knots;
    std::vector<int> mults;
    for (const auto& [knot, mult] : all) {
      if (!knots.empty() && knot - knots.back() <= noise) {
        mults.back() = std::max(mults.back(), mult);
      } else {
        knots.push_back(knot);
        mults.push_back(mult);
      }
    }
    if (knots.size() < 2) {
      return std::nullopt;
    }
    // Each piece's own knots moved onto their run's knot (by the tolerance
    // at most), then the others inserted (inside the range; the ends are
    // the first and the last knot of every piece already).
    for (Curve& curve : curves) {
      NCollection_Array1<double> own(1, curve->NbKnots());
      for (int k = 1; k <= curve->NbKnots(); ++k) {
        const double knot = curve->Knot(k);
        // The run's first knot: the last one not beyond this knot.
        const auto at = std::upper_bound(knots.begin(), knots.end(), knot);
        if (at == knots.begin()) {
          return std::nullopt;
        }
        const double shared = *std::prev(at);
        if (std::abs(knot - shared) > noise) {
          return std::nullopt;
        }
        own(k) = shared;
      }
      curve->SetKnots(own);
      const int inner = static_cast<int>(knots.size()) - 2;
      if (inner > 0) {
        NCollection_Array1<double> add(1, inner);
        NCollection_Array1<int> times(1, inner);
        for (int k = 1; k <= inner; ++k) {
          add(k) = knots[static_cast<std::size_t>(k)];
          times(k) = mults[static_cast<std::size_t>(k)];
        }
        curve->InsertKnots(add, times, 0.0, false);
      }
    }
    // The same knots and multiplicities, to the last bit.
    const Curve& reference = curves.front();
    for (const Curve& curve : curves) {
      if (curve->Degree() != reference->Degree() || curve->NbKnots() != reference->NbKnots() ||
          curve->NbPoles() != reference->NbPoles()) {
        return std::nullopt;
      }
      for (int k = 1; k <= curve->NbKnots(); ++k) {
        if (curve->Knot(k) != reference->Knot(k) || curve->Multiplicity(k) != reference->Multiplicity(k)) {
          return std::nullopt;
        }
      }
    }
    return curves;
  } catch (const Standard_Failure&) {
    return std::nullopt;
  }
}

// The side faces' surfaces at the loft's parameters `v`: each edge
// index's curves made compatible (polynomial ones when `plain`), its pole
// rows interpolated in homogeneous coordinates with the derivatives the
// ends ask for. At a conditioned end the weights stay still, so the
// derivatives carry over to the rational surface. `railed`: a loft along
// rails (blended between neighbouring sections, mitcad#2533). `start_speeds`
// and `end_speeds`: how fast Perpendicular ends leave along rails
// (mitcad#2377).
std::vector<Surface> skin_surfaces(const std::vector<Matched>& matched, const std::vector<SkinSection>& sections,
                                   const LoftEnd& start, const LoftEnd& end, const std::vector<double>& v,
                                   bool plain, bool closed, bool railed, const Speeds& start_speeds = Speeds(),
                                   const Speeds& end_speeds = Speeds(),
                                   const std::vector<std::optional<gp_Dir>>& crossing = {}) {
  const std::size_t count = matched.size();
  const auto first = std::find_if(matched.begin(), matched.end(), [](const Matched& m) { return !m.point; });
  const std::size_t edge_count = first->curves.size();
  std::vector<Strip> strips(edge_count);
  for (std::size_t j = 0; j < edge_count; ++j) {
    Strip& strip = strips[j];
    t_loft_step = "making the sections' pieces compatible";
    std::vector<Curve> pieces;
    for (const Matched& m : matched) {
      if (!m.point) {
        pieces.push_back(plain ? polynomial(m.curves[j]) : m.curves[j]);
      }
    }
    // (mitcad#5672) Along rails the pieces on one basis exactly
    // (on_one_basis), where they are polynomial and clamped.
    const std::optional<std::vector<Curve>> shared = railed ? on_one_basis(pieces) : std::nullopt;
    GeomFill_SectionGenerator generator;
    if (shared) {
      const Curve& reference = shared->front();
      strip.degree = reference->Degree();
      strip.knots.Resize(1, reference->NbKnots(), false);
      strip.mults.Resize(1, reference->NbKnots(), false);
      for (int k = 1; k <= reference->NbKnots(); ++k) {
        strip.knots(k) = reference->Knot(k);
        strip.mults(k) = reference->Multiplicity(k);
      }
    } else {
      for (const Curve& piece : pieces) {
        generator.AddCurve(piece);
      }
      generator.Perform(Precision::PConfusion());
      strip.degree = generator.Degree();
      strip.knots.Resize(1, generator.NbKnots(), false);
      strip.mults.Resize(1, generator.NbKnots(), false);
      generator.KnotsAndMults(strip.knots, strip.mults);
    }
    const int poles = shared ? shared->front()->NbPoles() : generator.NbPoles();
    if (railed && tracing_loft_bends()) {
      // (mitcad#5672) The pieces' common knots, as the curves below take
      // them.
      double smallest = std::numeric_limits<double>::max();
      for (int k = strip.knots.Lower() + 1; k <= strip.knots.Upper(); ++k) {
        smallest = std::min(smallest, strip.knots(k) - strip.knots(k - 1));
      }
      std::fprintf(stderr, "%s\n",
                   bends_line("pieces %zu made compatible%s: degree %d, %d knots, smallest span %.3g, %d poles",
                              j + 1, shared ? " on one basis" : "", strip.degree, strip.knots.Length(), smallest,
                              poles)
                       .c_str());
    }
    t_loft_step = "building the compatible pieces' curves";
    int index = 1;
    for (const Matched& m : matched) {
      strip.poles.emplace_back(1, poles);
      strip.weights.emplace_back(1, poles);
      if (m.point) {
        strip.curves.emplace_back();
        continue;
      }
      if (shared) {
        const Curve& curve = (*shared)[static_cast<std::size_t>(index) - 1];
        for (int k = 1; k <= poles; ++k) {
          strip.poles.back()(k) = curve->Pole(k);
        }
        strip.weights.back().Init(1.0);
        strip.curves.push_back(curve);
        ++index;
        continue;
      }
      generator.Poles(index, strip.poles.back());
      generator.Weights(index, strip.weights.back());
      ++index;
      strip.curves.push_back(new Geom_BSplineCurve(strip.poles.back(), strip.weights.back(), strip.knots,
                                                   strip.mults, strip.degree));
    }
    // A point is a section of its neighbour's weights, all at the point.
    for (std::size_t i = 0; i < count; ++i) {
      if (matched[i].point) {
        const std::size_t neighbour = i == 0 ? 1 : count - 2;
        strip.poles[i].Init(matched[i].tip);
        strip.weights[i] = strip.weights[neighbour];
      }
    }
  }

  // Sections of different kinds of curves (a square and a circle) have
  // weights that differ from section to section, and the matching may cut
  // rational curves where their weights are not those of the neighbouring
  // pieces: the rows at a vertex would then differ between its two faces.
  // Polynomial forms share their weights of 1.
  if (!plain) {
    for (const Strip& strip : strips) {
      const std::size_t reference = static_cast<std::size_t>(first - matched.begin());
      for (std::size_t i = 0; i < count; ++i) {
        for (int k = 1; k <= strip.pole_count(); ++k) {
          const double a = strip.weights[i](k);
          const double b = strip.weights[reference](k);
          if (std::abs(a - b) > 1.0e-12 * std::max(1.0, std::abs(b))) {
            return skin_surfaces(matched, sections, start, end, v, true, closed, railed, start_speeds, end_speeds,
                                 crossing);
          }
        }
      }
    }
  }

  // (mitcad#2794) A Direction end by quarters at a whole circle: knots at
  // the circle's quarter points, where its fields are cubic pieces joined
  // with one tangent (by_quarters), so that the rows can hold them.
  const auto quarter_knots = [&](const LoftEnd& condition, std::size_t index) {
    if (edge_count != 1 || condition.kind != LoftEnd::Kind::Direction || !condition.quarters) {
      return;
    }
    Strip& strip = strips.front();
    if (const std::shared_ptr<const CircleAngles> circle = CircleAngles::of(matched[index], strip.curves[index])) {
      const std::vector<double> at{circle->parameter(kHalfPi), circle->parameter(2 * kHalfPi),
                                   circle->parameter(3 * kHalfPi)};
      insert_knots(strip, at, std::max(1, strip.degree - 1), false);
    }
  };
  t_loft_step = "holding the loft's end conditions";
  quarter_knots(start, 0);
  quarter_knots(end, count - 1);
  EndRows starts;
  EndRows ends;
  const auto rows_of_ends = [&]() {
    starts = end_rows(start, sections.front(), matched, strips, 0, 1, v[1] - v[0], "start", start_speeds);
    ends = end_rows(end, sections.back(), matched, strips, count - 1, count - 2, v[count - 1] - v[count - 2], "end",
                    end_speeds);
    if (count == 2 && starts.order > 0 && ends.order == 0) {
      ends = far_end(starts, start, strips, 0, 1, v[1] - v[0], sections.front().walls);
    } else if (count == 2 && ends.order > 0 && starts.order == 0) {
      starts = far_end(ends, end, strips, 1, 0, v[1] - v[0], sections.front().walls);
    }
  };
  rows_of_ends();
  // A Perpendicular end on a face (mitcad#2345): the rows hold the face's
  // normals, which are no image of the section's curves, only at their
  // fitting points; the curves' knot spans halved until they hold them
  // within kPerpendicularFit everywhere, so that the surface meets the face
  // at right angles within 1e-6 rad all along the section. So with a
  // Direction end by quarters and its far end (mitcad#2794).
  constexpr double kPerpendicularFit = 1.0e-7;
  for (int round = 0;
       fit_error(starts, strips, 0) > kPerpendicularFit || fit_error(ends, strips, count - 1) > kPerpendicularFit;
       ++round) {
    if (round == 8) {
      const bool perpendicular = start.kind == LoftEnd::Kind::Perpendicular || end.kind == LoftEnd::Kind::Perpendicular;
      throw std::runtime_error(perpendicular
                                   ? "the loft could not be made to leave the face at right angles all along the section"
                                   : "the loft's end conditions could not be held all along the section");
    }
    for (Strip& strip : strips) {
      split_spans(strip);
    }
    rows_of_ends();
  }
  // Free ends (no end conditions, no rails) through three or more sections
  // and closed lofts: the stored lofts' piecewise cubic Hermite form. Along
  // rails through three or more sections (mitcad#2533): the blend between
  // neighbouring sections (BlendInterpolation), each place along the loft a
  // blend of the two sections on either side of it with weights that are
  // never negative, the ends' derivatives at the ends. One interpolation
  // through all the sections gave the far sections negative weights
  // between the near ones: through three sections one quadratic, whose
  // weight of the circle of GitHub mitcad/Mitcad#607's design is -0.125
  // halfway between its rectangles, so beside a rail, where the circle
  // curves in and the rectangles run straight, the side stood out beyond
  // the rail by up to 0.108 mm. Blended, each section's outermost point at
  // a rail keeps the rail's vertex line outermost between the sections
  // too. The blend stays still at the inner sections (no blend through
  // three sections that keeps every weight from going negative can move
  // there and stay smooth); the rails' bends carry the loft on through
  // them, so the bent surface runs on smoothly (as each rail does).
  // Otherwise the interpolation with the ends' derivatives.
  t_loft_step = "interpolating the surfaces along the loft";
  const bool hermite = closed || (!railed && count >= 3 && starts.order == 0 && ends.order == 0);
  const bool blended = !hermite && railed && count >= 3;
  // (mitcad#4669) Inner sections crossed at right angles: at every pole row
  // the derivative across the section is the one the Hermite form takes
  // there (the parabola's through the neighbouring sections' poles), turned
  // onto the section's normal towards the next section, its part along the
  // normal kept; the weights stay still there, so the derivative carries
  // over to the rational surface.
  std::vector<bool> crossed(count, false);
  for (std::size_t i = 1; i + 1 < count; ++i) {
    crossed[i] = i < crossing.size() && crossing[i].has_value();
  }
  const bool any_crossed = std::find(crossed.begin(), crossed.end(), true) != crossed.end();
  const auto crossing_derivative = [&](const Strip& strip, int k, std::size_t i) {
    const double a = v[i] - v[i - 1];
    const double b = v[i + 1] - v[i];
    const gp_Vec left = gp_Vec(strip.poles[i - 1](k), strip.poles[i](k)) / a;
    const gp_Vec right = gp_Vec(strip.poles[i](k), strip.poles[i + 1](k)) / b;
    const gp_Vec natural = (left * b + right * a) / (a + b);
    gp_Vec normal(*crossing[i]);
    if (normal.Dot(gp_Vec(matched[i - 1].centre, matched[i + 1].centre)) < 0.0) {
      normal.Reverse();
    }
    const double along = natural.Dot(normal);
    if (!(along > 1.0e-9)) {
      throw std::invalid_argument(placed_error(
          "the loft runs back through " + profile_words(i, count) + ", so it cannot cross it at right angles",
          "the loft runs back through section " + std::to_string(i + 1) +
              ", so it cannot cross it at right angles",
          {point_place(strip.poles[i](k))}));
    }
    return normal * along;
  };
  std::optional<EndInterpolation> derived;
  std::optional<HermiteInterpolation> piecewise;
  std::optional<BlendInterpolation> blend;
  if (hermite) {
    piecewise.emplace(v, closed, any_crossed);
  } else if (blended) {
    blend.emplace(v, starts.order, ends.order);
  } else {
    derived.emplace(v, starts.order, ends.order, crossed);
  }
  const int v_degree = hermite ? piecewise->degree() : blended ? blend->degree() : derived->degree();
  const int columns = hermite ? piecewise->pole_count() : blended ? blend->pole_count() : derived->pole_count();
  const NCollection_Array1<double>& v_knots =
      hermite ? piecewise->knots() : blended ? blend->knots() : derived->knots();
  const NCollection_Array1<int>& v_mults =
      hermite ? piecewise->multiplicities() : blended ? blend->multiplicities() : derived->multiplicities();
  std::vector<Surface> surfaces;
  for (std::size_t j = 0; j < edge_count; ++j) {
    const Strip& strip = strips[j];
    const int rows = strip.pole_count();
    NCollection_Array2<gp_Pnt> net(1, rows, 1, columns);
    NCollection_Array2<double> weights(1, rows, 1, columns);
    bool rational = false;
    for (int k = 1; k <= rows; ++k) {
      std::array<std::vector<double>, 4> solved;
      // The derivatives across the sections crossed at right angles
      // (mitcad#4669).
      std::vector<std::optional<gp_Vec>> across(count);
      for (std::size_t i = 0; i < count; ++i) {
        if (crossed[i]) {
          across[i] = crossing_derivative(strip, k, i);
        }
      }
      for (int c = 0; c < 4; ++c) {
        std::vector<double> values;
        for (std::size_t i = 0; i < count; ++i) {
          const double w = strip.weights[i](k);
          values.push_back(c < 3 ? strip.poles[i](k).Coord(c + 1) * w : w);
        }
        // In homogeneous coordinates: the weight's derivative 0.
        std::vector<std::optional<double>> given;
        std::vector<double> inner;
        if (any_crossed) {
          given.assign(count, std::nullopt);
          for (std::size_t i = 0; i < count; ++i) {
            if (across[i]) {
              const double d = c < 3 ? across[i]->Coord(c + 1) * strip.weights[i](k) : 0.0;
              given[i] = d;
              inner.push_back(d);
            }
          }
        }
        const auto derivatives = [&](const EndRows& rows_of, std::size_t i) {
          std::vector<double> d;
          const double w = strip.weights[i](k);
          const std::size_t pole = static_cast<std::size_t>(k) - 1;
          if (rows_of.order >= 1) {
            d.push_back(c < 3 ? rows_of.first[j][pole].Coord(c + 1) * w : 0.0);
          }
          if (rows_of.order >= 2) {
            d.push_back(c < 3 ? rows_of.second[j][pole].Coord(c + 1) * w : 0.0);
          }
          return d;
        };
        if (hermite) {
          solved[static_cast<std::size_t>(c)] = piecewise->solve(values, given);
        } else if (blended) {
          solved[static_cast<std::size_t>(c)] =
              blend->solve(values, derivatives(starts, 0), derivatives(ends, count - 1));
        } else {
          solved[static_cast<std::size_t>(c)] =
              derived->solve(values, derivatives(starts, 0), derivatives(ends, count - 1), inner);
        }
      }
      for (int l = 1; l <= columns; ++l) {
        const std::size_t at = static_cast<std::size_t>(l) - 1;
        const double w = solved[3][at];
        if (!(w > 1.0e-9)) {
          throw std::runtime_error("the loft's surface could not be built through its sections");
        }
        net(k, l) = gp_Pnt(solved[0][at] / w, solved[1][at] / w, solved[2][at] / w);
        weights(k, l) = w;
        rational = rational || std::abs(w - 1.0) > 1.0e-12;
      }
    }
    if (rational) {
      surfaces.push_back(new Geom_BSplineSurface(net, weights, strip.knots, v_knots, strip.mults, v_mults,
                                                 strip.degree, v_degree, false, closed));
    } else {
      surfaces.push_back(new Geom_BSplineSurface(net, strip.knots, v_knots, strip.mults, v_mults, strip.degree,
                                                 v_degree, false, closed));
    }
  }
  return surfaces;
}

// --- Tangent across smooth rails (mitcad#5697)
//
// Along rails each face is a surface of its own between two neighbouring
// rails, and two faces share each rail's vertex line. Where the sections
// run on smoothly through a rail's point (a closed spline cut at its rails)
// the two faces are tangent at every section, both leaving the line along
// the section's tangent there; between the sections nothing kept them so:
// - Before the bends, each face's derivative across the line is the blend
//   along the loft of the sections' derivatives there, each section's as
//   long as the section's piece of the face (its pieces run by arc length
//   over the face's one parameter). Where the rails cut the sections in
//   different shares (a rail at the side of a section that is wider at one
//   end and taller at the other), the two faces' derivatives stand in a
//   different ratio at each section, and their blends turn away from each
//   other between the sections.
// - The stretch's bends (three or more rails, mitcad#2374) move each face
//   by its own affine map between its two rails, which turn the faces'
//   tangents across the line apart wherever the neighbouring rails lie in
//   different directions from it.
// The four-rail surface loft of GitHub mitcad/Mitcad#1778 met so at up to
// 24 degrees between its sections (mitcad#5672: its Thicken ran into the
// kernel's time limit), where with two of its rails, one map all round
// and mirrored pieces, it was tangent.
//
// Here each such line is made tangent after the bends: both faces' tangent
// planes along it are turned into their mean, each face by a correction
// h(u) D(v) added to it, h the cubic across the face that is nothing at
// both of its rails with a slope of 1 at this one and none at the other,
// and D the change of the face's derivative across the line (towards the
// mean normal), fitted in the face's own basis along the loft. The faces'
// rails stay where they are (h is nothing there), and so do the sections
// (D is nothing at each of them, where the faces were tangent already),
// and the face's other rail keeps its tangent plane. A rail where a
// section turns a corner keeps its crease, and so does a line whose faces
// are tangent within kTangentSeam already (two rails of a mirrored loft).
//
// Where a side ends at a section and goes on from it as another face
// (mitcad#7066), its velocity along the loft may be another before the
// section than after it, in the same tangent planes: beside a held point a
// share of the rail's, then all of it. Where the rail's crease grows from
// nothing at the section, D has a slope there, which turned the planes of the
// two faces by different angles: a crease along the cut (0.0024 rad on two
// rails that cross the section in different directions). So such a side
// (`changing`) stays as it is, and the face on the rail's other side, whose
// velocity is the same before the section and after it, is turned all the way
// into its tangent plane. (Sections in planes that share points share them on
// one line, so both sides of a rail change only where one map stretches both,
// and there no crease grows from the section.)

// The unit normal of a surface at (u, v); a null vector where it has none.
gp_Vec unit_normal(const Surface& surface, double u, double v) {
  gp_Pnt p;
  gp_Vec su;
  gp_Vec sv;
  surface->D1(u, v, p, su, sv);
  const gp_Vec n = su.Crossed(sv);
  const double length = n.Magnitude();
  return length > 1.0e-12 ? n / length : gp_Vec(0, 0, 0);
}

// The first and the last parameter of a B-spline surface across (U).
std::pair<double, double> u_range(const Surface& surface) {
  return {surface->UKnot(1), surface->UKnot(surface->NbUKnots())};
}

// A shared vertex line: face `before` ends on it, face `after` starts there.
struct RailLine {
  std::size_t rail = 0;
  std::size_t before = 0;
  std::size_t after = 0;
};

// The rails' vertex lines that two faces share (`faces` faces round the
// section, `open` along an open one, whose first and last vertex lines
// have one face each); none where one face meets itself.
std::vector<RailLine> rail_lines(const std::vector<Rail>& rails, std::size_t faces, bool open) {
  std::vector<RailLine> lines;
  for (std::size_t r = 0; r < rails.size(); ++r) {
    if (rails[r].vertex < 0) {
      continue;
    }
    const std::size_t vertex = static_cast<std::size_t>(rails[r].vertex);
    if (open ? vertex == 0 || vertex >= faces : faces < 2 || vertex >= faces) {
      continue;
    }
    lines.push_back({r, (vertex + faces - 1) % faces, vertex});
  }
  return lines;
}

// Where along the loft the crease of a line is sampled: four places inside
// each knot span of either face along the loft.
std::vector<double> crease_places(const Surface& before, const Surface& after) {
  std::vector<double> knots;
  for (const Surface& surface : {before, after}) {
    for (int k = 1; k <= surface->NbVKnots(); ++k) {
      knots.push_back(surface->VKnot(k));
    }
  }
  std::sort(knots.begin(), knots.end());
  std::vector<double> places;
  for (std::size_t k = 0; k + 1 < knots.size(); ++k) {
    const double span = knots[k + 1] - knots[k];
    if (span <= Precision::PConfusion()) {
      continue;
    }
    for (const double share : {0.125, 0.375, 0.625, 0.875}) {
      places.push_back(knots[k] + share * span);
    }
  }
  return places;
}

// The angle between the normals of faces `before` (at its last U) and
// `after` (at its first U) where their common line is at x along the loft;
// pi where a face has no normal.
double crease_at(const Surface& before, const Surface& after, double x) {
  const gp_Vec a = unit_normal(before, u_range(before).second, x);
  const gp_Vec b = unit_normal(after, u_range(after).first, x);
  return a.Magnitude() > 0.5 && b.Magnitude() > 0.5 ? a.Angle(b) : kHalfPi * 2;
}

// The largest crease_at of the two faces at `places`.
double line_crease(const Surface& before, const Surface& after, const std::vector<double>& places) {
  double worst = 0.0;
  for (const double x : places) {
    worst = std::max(worst, crease_at(before, after, x));
  }
  return worst;
}

// Whether every section runs on smoothly from face `before` into face
// `after` (within kSmoothSection) where they meet.
bool smooth_at_line(const std::vector<Matched>& matched, std::size_t before, std::size_t after) {
  for (const Matched& m : matched) {
    if (m.point) {
      continue;
    }
    if (before >= m.curves.size() || after >= m.curves.size()) {
      return false;
    }
    const Curve& a = m.curves[before];
    const Curve& b = m.curves[after];
    const gp_Vec arriving = a->DN(a->LastParameter(), 1);
    const gp_Vec leaving = b->DN(b->FirstParameter(), 1);
    if (arriving.Magnitude() <= 1.0e-12 || leaving.Magnitude() <= 1.0e-12 ||
        arriving.Angle(leaving) > kSmoothSection) {
      return false;
    }
  }
  return true;
}

// The change of `face`'s derivative across its line with `other` (at its
// last U when `at_end`, else its first) that turns its tangent plane there
// into the mean of the two faces' (towards the mean normal m, the change
// -(S_u . m) m), as a curve's poles in the face's own basis along the loft:
// interpolated at the basis's Schoenberg points, the one nearest each
// section (`sections`, the loft's parameters there) moved onto it with no
// change there. At an end with a condition (`held_start`, `held_end`) its
// first two derivatives along the loft are held at nothing too, so that
// the loft leaves that section as the condition asks. With `whole` all the
// way into the other face's tangent plane (m its normal). Empty where a face
// has no normal or the interpolation fails.
std::optional<NCollection_Array1<gp_Pnt>> line_turn(const Surface& face, bool at_end, const Surface& other,
                                                    const std::vector<double>& sections, bool held_start,
                                                    bool held_end, bool whole) {
  const int degree = face->VDegree();
  const int count = face->NbVPoles();
  if (count < 7) {
    return std::nullopt;
  }
  const NCollection_Array1<double>& flat = face->VKnotSequence();
  NCollection_Array1<double> at(1, count);
  BSplCLib::BuildSchoenbergPoints(degree, flat, at);
  NCollection_Array1<int> contact(1, count);
  contact.Init(0);
  std::vector<bool> pinned(static_cast<std::size_t>(count) + 1, false);
  // A held end's derivatives: the second and third conditions at the first
  // parameter (the last two but one at the last).
  for (const auto& [held, first] : {std::pair<bool, bool>{held_start, true}, {held_end, false}}) {
    if (!held) {
      continue;
    }
    for (int order = 1; order <= 2; ++order) {
      const int k = first ? 1 + order : count - order;
      at(k) = first ? at(1) : at(count);
      contact(k) = order;
      pinned[static_cast<std::size_t>(k)] = true;
    }
  }
  for (const double section : sections) {
    // The end sections: the first and the last parameter (the basis is
    // clamped there).
    if (std::abs(section - at(1)) <= Precision::PConfusion()) {
      pinned[1] = true;
      continue;
    }
    if (std::abs(section - at(count)) <= Precision::PConfusion()) {
      pinned[static_cast<std::size_t>(count)] = true;
      continue;
    }
    int nearest = 1;
    for (int k = 2; k <= count; ++k) {
      if (std::abs(at(k) - section) < std::abs(at(nearest) - section)) {
        nearest = k;
      }
    }
    // Inside the support of its basis function and between its neighbours
    // (the interpolation stays solvable); a section that cannot be so has
    // no line to turn.
    const std::size_t index = static_cast<std::size_t>(nearest);
    const bool inside = nearest > 1 && nearest < count && section >= flat(nearest) &&
                        section <= flat(nearest + degree + 1) && section > at(nearest - 1) &&
                        section < at(nearest + 1);
    if (pinned[index] || !inside) {
      return std::nullopt;
    }
    at(nearest) = section;
    pinned[index] = true;
  }
  const double u_face = at_end ? u_range(face).second : u_range(face).first;
  const double u_other = at_end ? u_range(other).first : u_range(other).second;
  NCollection_Array1<gp_Pnt> values(1, count);
  for (int k = 1; k <= count; ++k) {
    values(k) = gp_Pnt(0, 0, 0);
    if (pinned[static_cast<std::size_t>(k)]) {
      continue;
    }
    gp_Pnt p;
    gp_Vec su;
    gp_Vec sv;
    face->D1(u_face, at(k), p, su, sv);
    const gp_Vec own = unit_normal(face, u_face, at(k));
    const gp_Vec theirs = unit_normal(other, u_other, at(k));
    gp_Vec mean = whole ? theirs : own + theirs;
    if (own.Magnitude() < 0.5 || theirs.Magnitude() < 0.5 || mean.Magnitude() < 1.0e-6) {
      return std::nullopt;
    }
    mean.Normalize();
    values(k) = gp_Pnt((mean * -su.Dot(mean)).XYZ());
  }
  int problem = 0;
  BSplCLib::Interpolate(degree, flat, at, contact, values, problem);
  if (problem != 0) {
    return std::nullopt;
  }
  return values;
}

// The correction h(u) D(v) of `face` (see above): D the curve of poles
// `turn` in the face's basis along the loft, h the cubic across the face
// that is nothing at both ends with a slope of 1 at its last U (`at_end`)
// or its first, and none at the other.
Surface line_correction(const Surface& face, const NCollection_Array1<gp_Pnt>& turn, bool at_end) {
  const auto [u0, u1] = u_range(face);
  const double third = (u1 - u0) / 3.0;
  const int count = face->NbVPoles();
  NCollection_Array2<gp_Pnt> net(1, 4, 1, count);
  net.Init(gp_Pnt(0, 0, 0));
  for (int l = 1; l <= count; ++l) {
    // A cubic Bezier's slope at its ends is three times its last (first)
    // leg over the range.
    net(at_end ? 3 : 2, l) = gp_Pnt(turn(l).XYZ() * (at_end ? -third : third));
  }
  NCollection_Array1<double> uknots(1, 2);
  NCollection_Array1<int> umults(1, 2);
  uknots(1) = u0;
  uknots(2) = u1;
  umults(1) = 4;
  umults(2) = 4;
  return new Geom_BSplineSurface(net, uknots, face->VKnots(), umults, face->VMultiplicities(), 3, face->VDegree());
}

// Every knot span along the loft of both surfaces `before` and `after`
// halved where the faces `judged_before` and `judged_after` (the line's
// trial, in the same basis along the loft) meet at more than `limit` at
// `places` (the surfaces themselves unchanged). Whether any was.
bool refine_line(Surface& before, Surface& after, const Surface& judged_before, const Surface& judged_after,
                 const std::vector<double>& places, double limit) {
  std::vector<double> knots;
  for (const Surface& surface : {before, after}) {
    for (int k = 1; k <= surface->NbVKnots(); ++k) {
      knots.push_back(surface->VKnot(k));
    }
  }
  std::sort(knots.begin(), knots.end());
  std::vector<double> added;
  for (std::size_t k = 0; k + 1 < knots.size(); ++k) {
    if (knots[k + 1] - knots[k] <= 2 * Precision::PConfusion()) {
      continue;
    }
    const bool creased = std::any_of(places.begin(), places.end(), [&](double x) {
      return x > knots[k] && x < knots[k + 1] && crease_at(judged_before, judged_after, x) > limit;
    });
    if (creased) {
      added.push_back((knots[k] + knots[k + 1]) / 2);
    }
  }
  if (added.empty()) {
    return false;
  }
  NCollection_Array1<double> at(1, static_cast<int>(added.size()));
  NCollection_Array1<int> ones(1, static_cast<int>(added.size()));
  for (std::size_t k = 0; k < added.size(); ++k) {
    at(static_cast<int>(k) + 1) = added[k];
    ones(static_cast<int>(k) + 1) = 1;
  }
  for (Surface* surface : {&before, &after}) {
    Surface copy = Handle(Geom_BSplineSurface)::DownCast((*surface)->Copy());
    copy->InsertVKnots(at, ones, Precision::PConfusion(), false);
    *surface = copy;
  }
  return true;
}

// The crease of each line before and after it was made tangent, for the
// trace (MITCAD_TRACE_LOFT_BENDS).
struct LineCrease {
  RailLine line;
  double before = 0.0;
  double after = 0.0;
  bool smooth = false; // the sections run on smoothly through the rail
};

// The faces made tangent across every rail's line where the sections run
// on smoothly through the rail (above): polynomial faces, not periodic,
// `v` the loft's parameters at the sections, `held_start` and `held_end`
// whether an end condition sets how the loft leaves that end, `changing` per
// face whether its velocity changes at a section it is cut at. Each line is
// turned, its faces' spans along the loft halved where it stays creased,
// until it is tangent within kTangentSeam (at most four rounds; the most
// tangent kept, when better than before). Whether any line was turned;
// `creases` gets each line's crease.
bool tangent_across_rails(std::vector<Surface>& surfaces, const std::vector<Matched>& matched,
                          const std::vector<Rail>& rails, const std::vector<double>& v, bool open, bool held_start,
                          bool held_end, const std::vector<bool>& changing, std::vector<LineCrease>& creases) {
  bool turned = false;
  for (const RailLine& line : rail_lines(rails, surfaces.size(), open)) {
    LineCrease crease{line, 0.0, 0.0, smooth_at_line(matched, line.before, line.after)};
    Surface before = surfaces[line.before];
    Surface after = surfaces[line.after];
    crease.before = line_crease(before, after, crease_places(before, after));
    crease.after = crease.before;
    const auto plain = [](const Surface& s) {
      return !s->IsURational() && !s->IsVRational() && !s->IsUPeriodic() && !s->IsVPeriodic();
    };
    if (!crease.smooth || crease.before <= kTangentSeam || !plain(before) || !plain(after)) {
      creases.push_back(crease);
      continue;
    }
    // One changing side: only the other one is turned, all the way.
    const bool before_stays = changing[line.before] && !changing[line.after];
    const bool after_stays = changing[line.after] && !changing[line.before];
    Surface best_before;
    Surface best_after;
    // A round the kernel refuses leaves the line as the rounds before it
    // left it.
    const auto round_of = [&]() -> bool {
      Surface trial_before = before;
      Surface trial_after = after;
      if (!before_stays) {
        const std::optional<NCollection_Array1<gp_Pnt>> turn =
            line_turn(before, true, after, v, held_start, held_end, after_stays);
        if (!turn) {
          return false;
        }
        trial_before = added(before, line_correction(before, *turn, true));
      }
      if (!after_stays) {
        const std::optional<NCollection_Array1<gp_Pnt>> turn =
            line_turn(after, false, before, v, held_start, held_end, before_stays);
        if (!turn) {
          return false;
        }
        trial_after = added(after, line_correction(after, *turn, false));
      }
      const std::vector<double> places = crease_places(trial_before, trial_after);
      const double reached = line_crease(trial_before, trial_after, places);
      if (reached < crease.after) {
        crease.after = reached;
        best_before = trial_before;
        best_after = trial_after;
      }
      // Finer along the loft where the turned faces stay creased.
      return reached > kTangentSeam && refine_line(before, after, trial_before, trial_after, places, kTangentSeam);
    };
    for (int round = 0; round < 4; ++round) {
      bool again = false;
      try {
        again = round_of();
      } catch (const Cancelled&) {
        throw;
      } catch (const Standard_Failure&) {
        again = false;
      } catch (const std::runtime_error&) {
        again = false;
      }
      if (!again) {
        break;
      }
    }
    if (!best_before.IsNull()) {
      surfaces[line.before] = best_before;
      surfaces[line.after] = best_after;
      turned = true;
    }
    creases.push_back(crease);
  }
  return turned;
}

// --- Where a loft along rails failed (mitcad#5672)

// The trace's lines of the sections' pieces as the surfaces take them
// (along rails, by arc length): per piece its degree, its knots, the
// smallest span between two of them and its range.
void trace_pieces(const std::vector<Matched>& matched) {
  for (std::size_t i = 0; i < matched.size(); ++i) {
    const Matched& m = matched[i];
    for (std::size_t j = 0; j < m.curves.size(); ++j) {
      const Curve& curve = m.curves[j];
      double smallest = std::numeric_limits<double>::max();
      for (int k = 2; k <= curve->NbKnots(); ++k) {
        smallest = std::min(smallest, curve->Knot(k) - curve->Knot(k - 1));
      }
      std::fprintf(stderr, "%s\n",
                   bends_line("section %zu piece %zu: degree %d, %d knots, smallest span %.3g of [%.9g, %.9g]%s",
                              i + 1, j + 1, curve->Degree(), curve->NbKnots(), smallest, curve->FirstParameter(),
                              curve->LastParameter(), curve->IsRational() ? ", rational" : "")
                       .c_str());
    }
  }
}

// --- Inner sections crossed at right angles along rails (mitcad#6198)

// How far the loft may lean from the normal of a section crossed at right
// angles (radians), as a Perpendicular end's.
constexpr double kCrossingAngle = 1.0e-6;

// The normal of crossed section i, towards the next section.
gp_Vec crossing_normal(const gp_Dir& plane, const std::vector<Matched>& matched, std::size_t i) {
  return towards(plane, matched[i - 1].centre, matched[i + 1].centre);
}

// The unit directions of a rail at section i, towards the next section: one,
// or where two of its edges meet there one of each.
std::vector<gp_Vec> rail_directions(const Rail& rail, std::size_t i) {
  const double s = rail.lengths[i];
  const bool ahead = rail.lengths.back() > rail.lengths.front();
  std::vector<gp_Vec> directions;
  for (int e = 0; e < rail.spine.edge_count(); ++e) {
    const double local = s - rail.spine.edge_start(e);
    const double length = rail.spine.edge_length(e);
    if (local < -Precision::Confusion() || local > length + Precision::Confusion()) {
      continue;
    }
    const gp_Vec along(rail.spine.edge_tangent(e, std::clamp(local, 0.0, length)));
    directions.push_back(ahead ? along : along.Reversed());
  }
  return directions;
}

// The largest angle by which the surfaces lean from `plane` at their
// parameter v (0: they cross the plane of that normal at right angles).
double crossing_lean(const std::vector<Surface>& surfaces, double v, const gp_Dir& plane) {
  constexpr int kSteps = 32;
  double worst = 0.0;
  for (const Surface& surface : surfaces) {
    const auto [from, to] = u_range(surface);
    for (int k = 0; k <= kSteps; ++k) {
      const gp_Vec normal = unit_normal(surface, from + (to - from) * k / kSteps, v);
      if (normal.Magnitude() > 0.5) {
        worst = std::max(worst, std::abs(std::asin(std::clamp(normal.Dot(gp_Vec(plane)), -1.0, 1.0))));
      }
    }
  }
  return worst;
}

// --- Points the sections share, along rails (mitcad#7061)
//
// Sections turned about an edge or a corner they share (a wingtip's airfoil
// and its tip profile standing at right angles on the airfoil's trailing
// edge) stay where they are there: the vertex line of a shared point is that
// point all along the loft. The rails' bends moved it all the same: a single
// rail moved the whole section with it, so the shared edge swung out into the
// body and back, a slit there with the sides beside it folded over (the
// reported wingtip). So along rails each shared point holds the loft as a
// rail that stays at that point would: the sections are matched at the shared
// points as at the rails, and between a rail and a shared point the rail's
// bend fades out towards the shared point. How much of it a point of a
// section takes is measured on the sections themselves (its share of the way
// from the rail's point to the shared one, as between two rails; to the line
// through the shared points where there are several, so that a straight run
// through the rail along a shared edge moves as the rail does) and runs
// linearly from section to section: between two sections turned far about the
// shared point the loft without the bend shrinks towards it, and the share
// measured there would not be defined once they are turned half round. Points
// alike on both sections then run along the rail's own curve scaled from the
// shared point. A side along an edge the sections share has no area and is
// left out, the caps sewn along that edge (as Keep Opening's, mitcad#5928).

// The section's corners.
std::vector<gp_Pnt> corners_of(const SkinSection& section) {
  std::vector<gp_Pnt> corners;
  for (TopExp_Explorer it(section.shape, TopAbs_VERTEX); it.More(); it.Next()) {
    corners.push_back(BRep_Tool::Pnt(TopoDS::Vertex(it.Current())));
  }
  return corners;
}

// Where p lies on the section within `tolerance`: the section's own corner
// (`corners`) where it has one there; none off it.
std::optional<gp_Pnt> place_on(const SkinSection& section, const std::vector<gp_Pnt>& corners, const gp_Pnt& p,
                               double tolerance) {
  BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(p).Vertex(), section.shape);
  if (!distance.IsDone() || distance.NbSolution() == 0 || distance.Value() > tolerance) {
    return std::nullopt;
  }
  gp_Pnt place = distance.PointOnShape2(1);
  double nearest = 2 * tolerance;
  for (const gp_Pnt& corner : corners) {
    const double d = corner.Distance(p);
    if (d <= nearest) {
      nearest = d;
      place = corner;
    }
  }
  return place;
}

// Where two sections touch between their corners: at a few points; none
// where they run along each other, as they have a corner there.
std::vector<gp_Pnt> touches_of(const SkinSection& a, const SkinSection& b, double tolerance) {
  constexpr int kMostTouches = 8;
  std::vector<gp_Pnt> touches;
  BRepExtrema_DistShapeShape touching(a.shape, b.shape);
  if (touching.IsDone() && touching.Value() <= tolerance && touching.NbSolution() <= kMostTouches) {
    for (int k = 1; k <= touching.NbSolution(); ++k) {
      touches.push_back(touching.PointOnShape1(k));
    }
  }
  return touches;
}

// The points all the sections share within `tolerance`, each with its place
// on every section: a corner of a section that lies on all the others, or,
// where there is none, where the first two touch between their corners (two
// circles turned about a tangent they share). Not a rail's own points. None
// for sections apart.
std::vector<std::vector<gp_Pnt>> shared_points(const std::vector<SkinSection>& sections,
                                               const std::vector<Rail>& rails, double tolerance) {
  std::vector<std::vector<gp_Pnt>> shared;
  std::vector<Bnd_Box> boxes;
  for (const SkinSection& section : sections) {
    Bnd_Box box;
    BRepBndLib::Add(section.shape, box);
    box.Enlarge(tolerance);
    if (section.point || (!boxes.empty() && box.IsOut(boxes.back()))) {
      return shared;
    }
    boxes.push_back(box);
  }
  std::vector<std::vector<gp_Pnt>> corners;
  for (const SkinSection& section : sections) {
    corners.push_back(corners_of(section));
  }
  const auto take = [&](const gp_Pnt& p) {
    if (std::any_of(boxes.begin(), boxes.end(), [&p](const Bnd_Box& box) { return box.IsOut(p); })) {
      return;
    }
    std::vector<gp_Pnt> places;
    for (std::size_t i = 0; i < sections.size(); ++i) {
      const std::optional<gp_Pnt> place = place_on(sections[i], corners[i], p, tolerance);
      if (!place) {
        return;
      }
      places.push_back(*place);
    }
    const auto known = [&](const std::vector<gp_Pnt>& others) {
      for (std::size_t i = 0; i < places.size(); ++i) {
        if (places[i].Distance(others[i]) <= 4 * tolerance) {
          return true;
        }
      }
      return false;
    };
    if (std::any_of(rails.begin(), rails.end(), [&known](const Rail& rail) { return known(rail.hits); }) ||
        std::any_of(shared.begin(), shared.end(), known)) {
      return;
    }
    shared.push_back(std::move(places));
  };
  for (const std::vector<gp_Pnt>& own : corners) {
    for (const gp_Pnt& corner : own) {
      take(corner);
    }
  }
  if (shared.empty()) {
    for (const gp_Pnt& touch : touches_of(sections[0], sections[1], tolerance)) {
      take(touch);
    }
  }
  return shared;
}

// --- Points only some neighbouring sections share (mitcad#7066)
//
// Through three or more sections a point or an edge that only neighbouring
// ones share (a base profile, a second one turned about the base's edge, a
// third one moved on from there) holds the loft over their spans and lets it
// go at the last of them. So the guides of the bends are taken span by span
// (Between): the rails and the points shared by all the sections over every
// span, a point only some share over the spans between those. Where a point
// is let go, the loft goes on from the section along the tangent planes it
// arrived with: beside a held point its rows of poles moved a share of the
// way their rail does, and go on the rail's way. Rails that cross the section
// in different directions would leave a crease there: the bends' slopes at
// the section then come from the points held on either side of it, eased out
// over the span (released_slopes, Target::turns). A side along an edge that
// only two neighbours share has no area over their span: the side faces are
// cut at the sections where a point or an edge is let go or taken up, all
// round (so that the faces meet edge for edge), and the side starts at the
// second section, its edge there sewn to the cap or the side that ends on it.
// Where the sections' edges between two held points differ, the side between
// them has an area no rail bends, and the loft without the bends stays still
// at an inner section: each of its points ran straight from section to
// section and turned a corner there. Its rows of poles get slopes of their
// own at the sections (side_slopes, mitcad#7072).

// A closed section's curves and how far along it each starts.
struct SectionRound {
  std::vector<Curve> curves;
  std::vector<double> starts;
  double length = 0.0;
  double origin = 0.0;   // rail 1's place along the curves
  bool reversed = false; // measured against the way the curves run

  explicit SectionRound(const TopoDS_Shape& wire) {
    for (const TopoDS_Edge& edge : wire_edges(TopoDS::Wire(wire))) {
      curves.push_back(edge_curve(edge));
      starts.push_back(length);
      length += curve_length(curves.back());
    }
  }

  // How far from rail 1, the way round the sections are matched, a point
  // `run` along the curves is.
  double from_rail(double run) const {
    const double way = reversed ? origin - run : run - origin;
    return std::fmod(way + 2 * length, length);
  }

  // How far along the curves the section's nearest point to p is.
  double run_to(const gp_Pnt& p) const {
    double nearest = std::numeric_limits<double>::max();
    double found = 0.0;
    const auto offer = [&](double d, double at) {
      if (d < nearest) {
        nearest = d;
        found = at;
      }
    };
    for (std::size_t k = 0; k < curves.size(); ++k) {
      const Curve& curve = curves[k];
      const double first = curve->FirstParameter();
      offer(curve->Value(first).Distance(p), starts[k]);
      GeomAPI_ProjectPointOnCurve on(p, curve, first, curve->LastParameter());
      if (on.NbPoints() > 0 && on.LowerDistance() < nearest) {
        const double u = on.LowerDistanceParameter();
        offer(on.LowerDistance(),
              starts[k] + (u > first ? GCPnts_AbscissaPoint::Length(GeomAdaptor_Curve(curve), first, u) : 0.0));
      }
    }
    return found;
  }

  // The place of the section's nearest point to p, from rail 1; the point at
  // a place.
  double place(const gp_Pnt& p) const { return from_rail(run_to(p)); }
  gp_Pnt point(double way) const {
    const double at = std::fmod((reversed ? origin - way : origin + way) + 2 * length, length);
    std::size_t k = curves.size() - 1;
    while (k > 0 && starts[k] > at) {
      --k;
    }
    const double run = at - starts[k];
    return curves[k]->Value(run > 1.0e-9 * length ? at_length(curves[k], run) : curves[k]->FirstParameter());
  }

  // The places of its corners inside (from, to), in order; a section of one
  // curve has none (its seam is only where its curve starts).
  std::vector<double> corners(double from, double to, double tolerance) const {
    std::vector<double> places;
    for (std::size_t k = 0; curves.size() > 1 && k < curves.size(); ++k) {
      const double at = from_rail(starts[k]);
      if (at > from + tolerance && at < to - tolerance) {
        places.push_back(at);
      }
    }
    std::sort(places.begin(), places.end());
    return places;
  }
};

// The points that two neighbouring closed sections or more share, but not
// all of them, with a place on every section: where they are shared the
// point, elsewhere the point that corresponds to it, taken from section to
// section: the corner in the same order between the hits on either side of
// it (`hits`: the rails' and the points all the sections share), or where
// they have a different number of corners there the same share of the way
// between them. A point that lies between other hits on the sections that
// share it does not correspond to itself and is left out.
std::vector<std::vector<gp_Pnt>> partly_shared_points(const std::vector<SkinSection>& sections,
                                                      const std::vector<Rail>& rails,
                                                      const std::vector<std::vector<gp_Pnt>>& shared,
                                                      double tolerance) {
  const std::size_t count = sections.size();
  std::vector<std::vector<gp_Pnt>> found;
  if (rails.empty() || count < 3 ||
      std::any_of(sections.begin(), sections.end(), [](const SkinSection& s) { return s.point; })) {
    return found;
  }
  std::vector<Bnd_Box> boxes;
  std::vector<std::vector<gp_Pnt>> corners;
  for (const SkinSection& section : sections) {
    Bnd_Box box;
    BRepBndLib::Add(section.shape, box);
    box.Enlarge(tolerance);
    boxes.push_back(box);
    corners.push_back(corners_of(section));
  }
  // The candidates: a point, the sections [from, to] that share it, and its
  // places on those.
  struct Candidate {
    std::size_t from = 0;
    std::size_t to = 0;
    std::vector<gp_Pnt> places; // per section; elsewhere to be found
  };
  std::vector<Candidate> candidates;
  const auto near_places = [&](const std::vector<gp_Pnt>& places, const Candidate& c) {
    for (std::size_t i = c.from; i <= c.to; ++i) {
      if (places[i].Distance(c.places[i]) <= 4 * tolerance) {
        return true;
      }
    }
    return false;
  };
  const auto take = [&](const gp_Pnt& p, std::size_t i) {
    Candidate c;
    c.places.resize(count);
    const auto lies_on = [&](std::size_t s) {
      if (boxes[s].IsOut(p)) {
        return false;
      }
      const std::optional<gp_Pnt> place = place_on(sections[s], corners[s], p, tolerance);
      if (place) {
        c.places[s] = *place;
      }
      return place.has_value();
    };
    if (!lies_on(i) || !lies_on(i + 1)) {
      return;
    }
    c.from = i;
    c.to = i + 1;
    while (c.from > 0 && lies_on(c.from - 1)) {
      --c.from;
    }
    while (c.to + 1 < count && lies_on(c.to + 1)) {
      ++c.to;
    }
    if ((c.from == 0 && c.to + 1 == count) ||
        std::any_of(rails.begin(), rails.end(), [&](const Rail& rail) { return near_places(rail.hits, c); }) ||
        std::any_of(shared.begin(), shared.end(), [&](const auto& places) { return near_places(places, c); }) ||
        std::any_of(candidates.begin(), candidates.end(), [&](const Candidate& other) {
          return other.from == c.from && other.to == c.to &&
                 other.places[c.from].Distance(c.places[c.from]) <= 4 * tolerance;
        })) {
      return;
    }
    candidates.push_back(std::move(c));
  };
  for (std::size_t i = 0; i + 1 < count; ++i) {
    if (boxes[i].IsOut(boxes[i + 1])) {
      continue;
    }
    for (const std::size_t s : {i, i + 1}) {
      for (const gp_Pnt& corner : corners[s]) {
        take(corner, i);
      }
    }
    // Touching between corners only where they share no corner (as
    // shared_points): along an edge they share the nearest points may lie
    // anywhere on it, and a vertex there would split its side.
    const bool held = !shared.empty() ||
                      std::any_of(candidates.begin(), candidates.end(),
                                  [i](const Candidate& c) { return c.from <= i && i < c.to; });
    if (!held) {
      for (const gp_Pnt& touch : touches_of(sections[i], sections[i + 1], tolerance)) {
        take(touch, i);
      }
    }
  }
  if (candidates.empty()) {
    return found;
  }

  // The hits so far on every section, and which way round each section is
  // matched: as the hits it has in common with the one before tell, three or
  // more of them, else as match_along_rails tells it.
  std::vector<std::vector<gp_Pnt>> hits;
  for (const Rail& rail : rails) {
    hits.push_back(rail.hits);
  }
  hits.insert(hits.end(), shared.begin(), shared.end());
  std::vector<SectionRound> rounds;
  for (std::size_t i = 0; i < count; ++i) {
    rounds.emplace_back(sections[i].shape);
    SectionRound& here = rounds.back();
    here.origin = here.run_to(hits.front()[i]);
    if (i == 0) {
      continue;
    }
    std::vector<const std::vector<gp_Pnt>*> common;
    for (const std::vector<gp_Pnt>& places : hits) {
      common.push_back(&places);
    }
    for (const Candidate& c : candidates) {
      if (c.from < i && i <= c.to) {
        common.push_back(&c.places);
      }
    }
    const auto order_on = [&](std::size_t s) {
      std::vector<std::size_t> order(common.size());
      std::vector<double> places(common.size(), 0.0);
      for (std::size_t k = 0; k < common.size(); ++k) {
        order[k] = k;
        if (k > 0) {
          places[k] = rounds[s].place((*common[k])[s]);
        }
      }
      std::sort(order.begin(), order.end(), [&](std::size_t a, std::size_t b) { return places[a] < places[b]; });
      return order;
    };
    const std::vector<std::size_t> before = order_on(i - 1);
    const std::vector<std::size_t> same = order_on(i);
    here.reversed = true;
    const std::vector<std::size_t> other = order_on(i);
    if (common.size() >= 3 && (same == before) != (other == before)) {
      here.reversed = other == before;
    } else {
      const bool alike = same_way_round(rounds[i - 1].curves, centre_of(sections[i - 1].shape), here.curves,
                                        centre_of(sections[i].shape), tolerance);
      here.reversed = alike == rounds[i - 1].reversed;
    }
  }

  for (Candidate& c : candidates) {
    // The hits on either side of it on section i; `hits.size()`: back at
    // rail 1. None where it lies at a hit.
    struct Beside {
      std::size_t before = 0;
      std::size_t after = 0;
      double from = 0.0;
      double to = 0.0;
      double at = 0.0;
    };
    const auto beside = [&](std::size_t i) -> std::optional<Beside> {
      const SectionRound& round = rounds[i];
      Beside b;
      b.at = round.place(c.places[i]);
      b.after = hits.size();
      b.to = round.length;
      for (std::size_t h = 1; h < hits.size(); ++h) {
        const double at = round.place(hits[h][i]);
        if (at <= b.at && at > b.from) {
          b.before = h;
          b.from = at;
        } else if (at > b.at && at < b.to) {
          b.after = h;
          b.to = at;
        }
      }
      if (b.at - b.from <= 4 * tolerance || b.to - b.at <= 4 * tolerance) {
        return std::nullopt;
      }
      return b;
    };
    const std::optional<Beside> first = beside(c.from);
    bool corresponds = first.has_value();
    for (std::size_t i = c.from + 1; corresponds && i <= c.to; ++i) {
      const std::optional<Beside> here = beside(i);
      corresponds = here && here->before == first->before && here->after == first->after;
    }
    // Its place on section i from its place on the neighbouring section
    // `from`, between the same hits.
    const auto carry = [&](std::size_t from, std::size_t i) {
      const std::optional<Beside> there = beside(from);
      const SectionRound& round = rounds[i];
      const double low = first->before == 0 ? 0.0 : round.place(hits[first->before][i]);
      const double high = first->after == hits.size() ? round.length : round.place(hits[first->after][i]);
      if (!there || there->before != first->before || there->after != first->after || high - low <= 8 * tolerance) {
        return false;
      }
      const std::vector<double> theirs = rounds[from].corners(there->from, there->to, 4 * tolerance);
      const std::vector<double> own = round.corners(low, high, 4 * tolerance);
      const auto corner = std::find_if(theirs.begin(), theirs.end(),
                                       [&](double at) { return std::abs(at - there->at) <= 4 * tolerance; });
      double at = low + (high - low) * (there->at - there->from) / (there->to - there->from);
      if (corner != theirs.end() && theirs.size() == own.size()) {
        at = own[static_cast<std::size_t>(corner - theirs.begin())];
      } else {
        // A corner at nearly that share is it (match_along_rails joins such
        // corners).
        for (const double place : own) {
          if (std::abs(place - at) <= 1.0e-3 * (high - low)) {
            at = place;
            break;
          }
        }
      }
      c.places[i] = round.point(at);
      return true;
    };
    for (std::size_t i = c.to + 1; corresponds && i < count; ++i) {
      corresponds = carry(i - 1, i);
    }
    for (std::size_t i = c.from; corresponds && i > 0; --i) {
      corresponds = carry(i, i - 1);
    }
    if (corresponds) {
      hits.push_back(c.places);
      found.push_back(c.places);
    }
  }
  return found;
}

// Whether every closed section (`split`, its wire with a vertex at each hit)
// meets the hits in the first section's order from the first hit, either way
// round.
bool same_order(const NCollection_Sequence<TopoDS_Shape>& split, const std::vector<std::vector<gp_Pnt>>& hits,
                double tolerance) {
  std::vector<std::size_t> order;
  for (int i = 1; i <= split.Length(); ++i) {
    const std::vector<TopoDS_Edge> edges = wire_edges(TopoDS::Wire(split.Value(i)));
    const std::size_t n = edges.size();
    std::vector<std::pair<std::size_t, std::size_t>> places; // the edge a hit starts, the hit
    for (std::size_t r = 0; r < hits.size(); ++r) {
      std::size_t found = n;
      double nearest = 2 * tolerance;
      for (std::size_t j = 0; j < n; ++j) {
        const double d =
            BRep_Tool::Pnt(TopExp::FirstVertex(edges[j], true)).Distance(hits[r][static_cast<std::size_t>(i) - 1]);
        if (d <= nearest) {
          nearest = d;
          found = j;
        }
      }
      if (found == n) {
        return false;
      }
      places.emplace_back(found, r);
    }
    const std::size_t from = places.front().first;
    for (auto& [place, hit] : places) {
      place = (place + n - from) % n;
    }
    std::sort(places.begin(), places.end());
    std::vector<std::size_t> here;
    for (std::size_t k = 0; k < places.size(); ++k) {
      if (k > 0 && places[k].first == places[k - 1].first) {
        return false;
      }
      here.push_back(places[k].second);
    }
    if (i == 1) {
      order = here;
    } else if (here != order) {
      std::reverse(here.begin() + 1, here.end());
      if (here != order) {
        return false;
      }
    }
  }
  return true;
}

// The point of the matched section where its curve j starts, or on an open
// section (j the number of its curves) where its last one ends.
gp_Pnt line_point(const Matched& section, std::size_t j) {
  if (j < section.curves.size()) {
    const Curve& curve = section.curves[j];
    return curve->Value(curve->FirstParameter());
  }
  const Curve& curve = section.curves.back();
  return curve->Value(curve->LastParameter());
}

// Whether the matched sections have every shared point at corresponding
// vertices.
bool meet_at_vertices(const std::vector<Matched>& matched, const std::vector<std::vector<gp_Pnt>>& shared,
                      double tolerance) {
  return std::all_of(shared.begin(), shared.end(), [&](const std::vector<gp_Pnt>& places) {
    for (std::size_t j = 0; j < matched.front().curves.size(); ++j) {
      bool all = true;
      for (std::size_t i = 0; i < matched.size() && all; ++i) {
        all = line_point(matched[i], j).Distance(places[i]) <= 2 * tolerance;
      }
      if (all) {
        return true;
      }
    }
    return false;
  });
}

// The vertex lines, but the rails', that all the sections have at one point
// within `tolerance`.
std::vector<std::size_t> shared_vertex_lines(const std::vector<Matched>& matched, const std::vector<Rail>& rails,
                                             bool open, double tolerance) {
  std::vector<std::size_t> lines;
  const std::size_t count = matched.front().curves.size() + (open ? 1 : 0);
  for (std::size_t j = 0; j < count; ++j) {
    const bool on_rail = std::any_of(rails.begin(), rails.end(), [j](const Rail& rail) {
      return rail.vertex >= 0 && static_cast<std::size_t>(rail.vertex) == j;
    });
    const gp_Pnt place = line_point(matched.front(), j);
    if (!on_rail && std::all_of(matched.begin(), matched.end(), [&](const Matched& m) {
          return line_point(m, j).Distance(place) <= tolerance;
        })) {
      lines.push_back(j);
    }
  }
  return lines;
}

// A vertex line that some neighbouring sections have at one point, but not
// all of them (mitcad#7066): per span between two sections whether it stays
// there.
struct PartLine {
  std::size_t line = 0;
  std::vector<bool> held;
};

// Those vertex lines, but the rails' and `shared` (those all the sections
// have at one point).
std::vector<PartLine> partly_shared_lines(const std::vector<Matched>& matched, const std::vector<Rail>& rails,
                                          const std::vector<std::size_t>& shared, bool open, double tolerance) {
  std::vector<PartLine> lines;
  const std::size_t count = matched.front().curves.size() + (open ? 1 : 0);
  for (std::size_t j = 0; j < count; ++j) {
    if (std::find(shared.begin(), shared.end(), j) != shared.end() ||
        std::any_of(rails.begin(), rails.end(), [j](const Rail& rail) {
          return rail.vertex >= 0 && static_cast<std::size_t>(rail.vertex) == j;
        })) {
      continue;
    }
    PartLine line;
    line.line = j;
    for (std::size_t s = 0; s + 1 < matched.size(); ++s) {
      line.held.push_back(line_point(matched[s], j).Distance(line_point(matched[s + 1], j)) <= tolerance);
    }
    if (std::find(line.held.begin(), line.held.end(), true) != line.held.end()) {
      lines.push_back(std::move(line));
    }
  }
  return lines;
}

// The guides of the bends over one span between two sections, or on both
// sides of a section (mitcad#7066): the rails and the points held there.
struct Between {
  std::vector<bool> has;          // per guide: whether it is one of them
  std::vector<std::size_t> order; // they, in order round (or along) the section
  // Per face the guides before and after it along the section (around its
  // middle; the faces are split at the guides, so the whole face lies
  // between them); of one guide: that one twice.
  std::vector<std::pair<std::size_t, std::size_t>> pairs;
  std::vector<bool> smooth; // per guide: at a smooth line that keeps its slope (rail_share)
  // The vertex lines the held points' axis runs through (shared_axis).
  std::optional<std::pair<std::size_t, std::size_t>> axis;
};

// Whether a is along b, the same way (nothing is along nothing).
bool same_direction(const gp_Vec& a, const gp_Vec& b) {
  return a.Magnitude() > 1.0e-12 && b.Magnitude() > 1.0e-12 && a.Angle(b) <= kRailAngle;
}

// The slopes of the bends at a section, per guide, on a side of it where the
// guides are `own` (`slopes`: the rails' set, the others nothing), with those
// of the points let go there: guides of `both`, the guides on either side of
// the section, that are not `own`. A run of held points between two rails
// takes the one rail's slope at its first point, the other's at its last and
// shares them out between, so that each side beside it goes on as it came; a
// single point between rails that run in different directions stays still at
// the section.
void released_slopes(const Between& both, const Between& own, std::size_t rail_count, bool open,
                     std::vector<gp_Vec>& slopes) {
  const std::size_t n = both.order.size();
  const std::vector<gp_Vec> rails = slopes;
  for (std::size_t k = 0; k < n; ++k) {
    const std::size_t guide = both.order[k];
    if (guide < rail_count || own.has[guide]) {
      continue;
    }
    // The nearest rail each way, and how many places off.
    const auto rail_from = [&](bool ahead) -> std::pair<std::optional<std::size_t>, std::size_t> {
      for (std::size_t step = 1; step < n; ++step) {
        if (open && (ahead ? k + step >= n : step > k)) {
          break;
        }
        const std::size_t other = both.order[ahead ? (k + step) % n : (k + n - step) % n];
        if (other < rail_count) {
          return {other, step};
        }
      }
      return {std::nullopt, 0};
    };
    const auto [before, back] = rail_from(false);
    const auto [after, on] = rail_from(true);
    if (!before && !after) {
      continue;
    }
    if (!before || !after) {
      slopes[guide] = rails[before ? *before : *after];
      continue;
    }
    const gp_Vec& a = rails[*before];
    const gp_Vec& b = rails[*after];
    if (back + on == 2) {
      slopes[guide] = same_direction(a, b) ? (a + b) * 0.5 : gp_Vec(0, 0, 0);
    } else {
      slopes[guide] = a + (b - a) * (static_cast<double>(back - 1) / static_cast<double>(back + on - 2));
    }
  }
}

// Whether two curves that start and end at the same points run along each
// other within the sewing distance.
bool same_run(const Curve& a, const Curve& b) {
  constexpr int kSteps = 16;
  for (int k = 0; k <= kSteps; ++k) {
    const double share = static_cast<double>(k) / kSteps;
    const gp_Pnt p = a->Value(a->FirstParameter() + (a->LastParameter() - a->FirstParameter()) * share);
    const gp_Pnt q = b->Value(b->FirstParameter() + (b->LastParameter() - b->FirstParameter()) * share);
    if (p.Distance(q) <= kSewing) {
      continue;
    }
    GeomAPI_ProjectPointOnCurve on(p, b);
    if (on.NbPoints() == 0 || on.LowerDistance() > kSewing) {
      return false;
    }
  }
  return true;
}

// The line the shared vertex lines lie on, two of them the farthest apart
// (the axis sections in planes are turned about); none for one line, or where
// the others lie off it by more than `tolerance` (an edge that bends).
std::optional<std::pair<std::size_t, std::size_t>> shared_axis(const Matched& section,
                                                               const std::vector<std::size_t>& lines,
                                                               double tolerance) {
  std::pair<std::size_t, std::size_t> ends;
  double most = 0.0;
  for (const std::size_t a : lines) {
    for (const std::size_t b : lines) {
      const double d = line_point(section, a).Distance(line_point(section, b));
      if (d > most) {
        most = d;
        ends = {a, b};
      }
    }
  }
  if (most <= tolerance) {
    return std::nullopt;
  }
  const gp_Pnt from = line_point(section, ends.first);
  const gp_Vec along = gp_Vec(from, line_point(section, ends.second)) / most;
  for (const std::size_t j : lines) {
    if (gp_Vec(from, line_point(section, j)).Crossed(along).Magnitude() > tolerance) {
      return std::nullopt;
    }
  }
  return ends;
}

// How fast a side between two held points leaves a Perpendicular section
// (mitcad#7078). The points themselves stay still, and speeds shared out
// between them would be nothing all along the side, which then left the
// section at any angle. Sections in different planes share points only on the
// line the planes meet in, so the next section is this one turned about that
// line: a point leaves as fast as the rails turn it, by its distance from the
// line. Of the side's corresponding points either may lie on the line (a
// straight edge on the one section, an arc on the other), so the speed takes
// the distances of both, P on the section and Q on the next one, signed
// towards the rails: P and Q each times a factor of its own, the same all
// along the side. That is linear in both points, so the section's curves
// carry it exactly, and nothing at the held points.
struct HeldSpeed {
  gp_Pnt here; // on the line, on the section and on the next one
  gp_Pnt next;
  gp_Vec by_here; // the speed per millimetre off the line
  gp_Vec by_next;

  double at(const gp_Pnt& p, const gp_Pnt& q) const {
    return gp_Vec(here, p).Dot(by_here) + gp_Vec(next, q).Dot(by_next);
  }
};

// The factors of P and Q in HeldSpeed, from the pairs (P, Q) along the side:
// (1/2, 1/2) where P and Q are alike, the speed then the rails' turn times
// their distance. The pairs of a side lie in one half plane (unless both
// sections' edges cross the line), and the factors follow the middle of the
// directions they take, so that the speed vanishes nowhere between the held
// points. The speed runs towards the next section; away from it only where
// that one's edge lies beyond the line, as seen from the rails, and this one's
// not as far on this side of it: an edge that stands out turns backwards.
gp_XY held_factors(const std::vector<gp_XY>& pairs) {
  const gp_XY alike(0.5, 0.5);
  gp_XY middle(0.0, 0.0);
  for (const gp_XY& pair : pairs) {
    middle += pair.Normalized();
  }
  if (middle.Modulus() <= 1.0e-3) {
    return alike;
  }
  middle.Normalize();
  double lowest = 0.0;
  double highest = 0.0;
  for (const gp_XY& pair : pairs) {
    const double angle = std::atan2(middle.Crossed(pair), middle.Dot(pair));
    lowest = std::min(lowest, angle);
    highest = std::max(highest, angle);
  }
  if (highest - lowest >= 2.0 * kHalfPi - 1.0e-3) {
    return alike;
  }
  const double turn = (lowest + highest) / 2.0;
  const gp_XY way(middle.X() * std::cos(turn) - middle.Y() * std::sin(turn),
                  middle.X() * std::sin(turn) + middle.Y() * std::cos(turn));
  const bool backwards = way.Y() < -0.1 && way.X() + way.Y() < -0.1;
  return way * ((backwards ? -1.0 : 1.0) / std::sqrt(2.0));
}

// HeldSpeed for the sides `sides` between the vertex lines `held` of two held
// points, from the section `here` to `next`: `rails` the rails' vertex lines
// and `speeds` how fast each leaves the section. None where there is nothing to
// turn: every rail on the line, or both edges along it.
std::optional<HeldSpeed> held_speed(const Matched& here, const Matched& next,
                                    const std::pair<std::size_t, std::size_t>& held,
                                    const std::vector<std::size_t>& sides, const std::vector<std::size_t>& rails,
                                    const std::vector<double>& speeds, double tolerance) {
  // From the line through the held points straight to p.
  const auto from_line = [&held, tolerance](const Matched& section, const gp_Pnt& p) {
    const gp_Pnt from = line_point(section, held.first);
    const gp_Vec along(from, line_point(section, held.second));
    const gp_Vec way(from, p);
    return along.Magnitude() > tolerance ? way - along * (way.Dot(along) / along.SquareMagnitude()) : way;
  };
  // Towards the rail farthest from the line on both sections.
  gp_Vec up_here;
  gp_Vec up_next;
  double farthest = tolerance;
  double speed = 0.0;
  double reach = 0.0;
  for (std::size_t r = 0; r < rails.size(); ++r) {
    const gp_Vec on_here = from_line(here, line_point(here, rails[r]));
    const gp_Vec on_next = from_line(next, line_point(next, rails[r]));
    speed += speeds[r];
    reach += on_here.Magnitude();
    const double off = std::min(on_here.Magnitude(), on_next.Magnitude());
    if (off > farthest) {
      farthest = off;
      up_here = on_here / on_here.Magnitude();
      up_next = on_next / on_next.Magnitude();
    }
  }
  if (farthest <= tolerance) {
    return std::nullopt;
  }
  constexpr int kSteps = 16;
  std::vector<gp_XY> pairs;
  for (const std::size_t j : sides) {
    const auto on = [j](const Matched& section, double share) {
      const Curve& curve = section.curves[j];
      return curve->Value(curve->FirstParameter() + (curve->LastParameter() - curve->FirstParameter()) * share);
    };
    for (int k = 0; k < kSteps; ++k) {
      const double share = (k + 0.5) / kSteps;
      const gp_XY pair(from_line(here, on(here, share)).Dot(up_here), from_line(next, on(next, share)).Dot(up_next));
      if (pair.Modulus() > kSewing) {
        pairs.push_back(pair);
      }
    }
  }
  if (pairs.empty()) {
    return std::nullopt;
  }
  const gp_XY factors = held_factors(pairs) * (speed / reach);
  return HeldSpeed{line_point(here, held.first), line_point(next, held.first), up_here * factors.X(),
                   up_next * factors.Y()};
}

// The row of poles at the first (or the `last`) U of a face's surface at `p`
// where it bears on the loft between the parameters `from` and `to`: the
// vertex line of a shared point as that point exactly there, so that the face
// (or its part between them, along_part) has a degenerate edge.
void hold_line(Surface& surface, bool last, const gp_Pnt& p, double from, double to) {
  const Surface held = Handle(Geom_BSplineSurface)::DownCast(surface->Copy());
  std::vector<double> knots;
  for (int k = 1; k <= held->NbVKnots(); ++k) {
    knots.insert(knots.end(), static_cast<std::size_t>(held->VMultiplicity(k)), held->VKnot(k));
  }
  const double slack = 1.0e-9 * (knots.back() - knots.front());
  const int row = last ? held->NbUPoles() : 1;
  for (int l = 1; l <= held->NbVPoles(); ++l) {
    // The pole bears on the loft between these two knots.
    const double first = knots.at(static_cast<std::size_t>(l) - 1);
    const double end = knots.at(static_cast<std::size_t>(l + held->VDegree()));
    if (first < to - slack && end > from + slack) {
      held->SetPole(row, l, p);
    }
  }
  surface = held;
}

// The part of a loft's surface between the parameters `from` and `to` along
// the loft, a surface of its own.
Surface along_part(const Surface& surface, double from, double to) {
  const Surface part = Handle(Geom_BSplineSurface)::DownCast(surface->Copy());
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  part->Bounds(u0, u1, v0, v1);
  part->Segment(u0, u1, std::max(from, v0), std::min(to, v1));
  return part;
}

// Where the kernel cannot match sections without rails.
const char* const kUnmatched =
    "the sections could not be matched with each other; add matching points to say which places on them meet";

ShapePtr skinned_loft_steps(const std::vector<SkinSection>& sections, const LoftEnd& start, const LoftEnd& end,
                            const std::vector<Path>& rail_paths, const NamedWire& named, const NameList& first,
                            const NameList& last, bool closed, bool solid, bool seams_only, bool matched_already,
                            bool reverse_pairing, const SkinExtra& extra) {
  const std::size_t count = sections.size();
  if (seams_only &&
      (count != 2 || closed || !rail_paths.empty() || sections.front().point || sections.back().point ||
       start.kind != LoftEnd::Kind::Free || end.kind != LoftEnd::Kind::Free)) {
    return nullptr;
  }
  check_end(start, sections.front(), "start");
  check_end(end, sections.back(), "end");
  if (!rail_paths.empty() && (sections.front().point || sections.back().point)) {
    throw std::invalid_argument("unsupported: loft rails with a point section");
  }
  if (closed && (!rail_paths.empty() || count < 3)) {
    throw std::invalid_argument("a closed loft through two sections or along rails is not supported");
  }
  // Open chains of curves (mitcad#2345), a surface's sections all open: no
  // corners at their ends, never turned round, matched as open wires;
  // rails share a closed section's length between them. A solid's
  // sections are closed, as before, whatever their wires say. Rails along
  // open sections (mitcad#3822, GitHub #1321: two lugs' facing edges with
  // a blend curve from end to end on either side) run through vertices of
  // the chains, their ends too: each section is turned so that every rail
  // meets it at the same vertex as the first section, and the surface is
  // stretched between the neighbouring rails as a closed one's (beyond the
  // outermost rails by the two nearest ones' stretch carried on).
  const bool open = open_sections(sections, solid);
  if (open && closed) {
    throw std::invalid_argument("a closed loft through open sections is not supported");
  }
  const double size = sections_size(sections);
  const double tolerance = sections_tolerance(size);

  // Matching points (mitcad#4669): the sections are split and matched at
  // them as along rails (match_at_points).
  const bool by_points = !extra.matches.empty();
  if (by_points && !rail_paths.empty()) {
    throw std::invalid_argument("a loft matches its sections by its rails or by matching points, not both");
  }

  // Rails, and the sections split where the rails meet them.
  t_loft_step = "meeting the rails with the sections";
  std::vector<Rail> rails = meet_rails(rail_paths, sections, tolerance, solid ? "profile" : "section");
  // The points the sections share (mitcad#7061), split there as at the
  // rails; first those all of them share (`shared_by_all`).
  t_loft_step = "finding the points the sections share";
  std::vector<std::vector<gp_Pnt>> shared_hits =
      rails.empty() ? std::vector<std::vector<gp_Pnt>>() : shared_points(sections, rails, tolerance);
  const std::size_t shared_by_all = shared_hits.size();
  if (!rails.empty() && !open) {
    // And those only some neighbouring sections share (mitcad#7066), with
    // the points that correspond to them on the others. (Open sections meet
    // edge for edge or not at all: nothing is split for them.)
    const std::vector<std::vector<gp_Pnt>> partly = partly_shared_points(sections, rails, shared_hits, tolerance);
    shared_hits.insert(shared_hits.end(), partly.begin(), partly.end());
  }
  t_loft_step = "splitting the sections at the rails";
  std::vector<std::vector<std::pair<TopoDS_Edge, TopoDS_Edge>>> origins(count);
  NCollection_Sequence<TopoDS_Shape> wires;
  for (std::size_t i = 0; i < count; ++i) {
    if (sections[i].point) {
      wires.Append(point_wire(TopoDS::Vertex(sections[i].shape)));
      continue;
    }
    std::vector<gp_Pnt> hits;
    for (const Rail& rail : rails) {
      hits.push_back(rail.hits[i]);
    }
    for (const std::vector<gp_Pnt>& places : shared_hits) {
      hits.push_back(places[i]);
    }
    const TopoDS_Wire wire = TopoDS::Wire(sections[i].shape);
    wires.Append(
        without_seam(wire, split_at(wire, hits, tolerance, origins[i], open), hits, tolerance, origins[i]));
    if (!rails.empty() && tracing_loft_bends()) {
      // (mitcad#5672) How the rails split the section (and whether its
      // seam was joined over, without_seam).
      std::fprintf(stderr, "%s\n",
                   bends_line("section %zu: %zu edges, %zu at the rails", i + 1, wire_edges(wire).size(),
                              wire_edges(TopoDS::Wire(wires.Last())).size())
                       .c_str());
    }
  }

  // Edge for edge, from corresponding starts. With rails, where OCCT's
  // matching does not keep them at corresponding vertices, the sections are
  // matched from the rails instead (match_along_rails, mitcad#1944); lofts
  // it keeps them for keep its matching and faces.
  std::vector<Matched> matched;
  std::vector<TopoDS_Wire> section_wires(count);
  std::size_t edge_count = 0;
  const auto compatible_matching = [&]() -> bool {
    // Merged sections of one smooth edge each (mitcad#2162), and sections
    // paired at their corners (loft_corners.hpp, mitcad#7369), are matched
    // already: OCCT's matching would cut them where it relates their
    // vertices.
    BRepFill_CompatibleWires compatible(wires);
    if (!matched_already) {
      try {
        compatible.Perform();
      } catch (const Standard_Failure&) {
        if (rails.empty()) {
          throw std::runtime_error(kUnmatched); // not in the kernel's words (mitcad#7369)
        }
        return false;
      }
      if (!compatible.IsDone()) {
        if (rails.empty()) {
          throw std::runtime_error(kUnmatched);
        }
        return false;
      }
    }
    const NCollection_DataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> unchanged;
    const auto& generated = matched_already ? unchanged : compatible.Generated();
    matched.assign(count, Matched{});
    edge_count = 0;
    for (std::size_t i = 0; i < count; ++i) {
      Matched& m = matched[i];
      m.centre = centre_of(sections[i].shape);
      m.open = open;
      if (sections[i].point) {
        m.point = true;
        m.tip = BRep_Tool::Pnt(TopoDS::Vertex(sections[i].shape));
        continue;
      }
      section_wires[i] = TopoDS::Wire(matched_already ? wires.Value(static_cast<int>(i) + 1)
                                                      : compatible.Shape().Value(static_cast<int>(i) + 1));
      m.edges = wire_edges(section_wires[i]);
      for (const TopoDS_Edge& edge : m.edges) {
        TopoDS_Edge source;
        for (const auto& [piece, before] : origins[i]) {
          bool same = piece.IsSame(edge);
          if (!same && generated.IsBound(piece)) {
            for (const TopoDS_Shape& g : generated.Find(piece)) {
              same = same || g.IsSame(edge);
            }
          }
          if (same) {
            source = before;
            break;
          }
        }
        m.origins.push_back(source);
        m.curves.push_back(edge_curve(edge));
      }
      if (edge_count == 0) {
        edge_count = m.edges.size();
      } else if (m.edges.size() != edge_count) {
        if (rails.empty()) {
          throw std::runtime_error(kUnmatched);
        }
        return false;
      }
    }

    if (!matched_already) {
      align_to_previous(matched);
    }

    // The vertex of a section at a rail's hit: where one of its curves
    // starts, or on an open section the end of its last curve
    // (edge_count, mitcad#3822); -1 when none is there.
    const auto vertex_of = [&](const Matched& m, const gp_Pnt& hit) {
      int vertex = -1;
      for (std::size_t j = 0; j < edge_count; ++j) {
        const Curve& curve = m.curves[j];
        if (curve->Value(curve->FirstParameter()).Distance(hit) <= 2 * tolerance) {
          vertex = static_cast<int>(j);
        }
      }
      if (vertex < 0 && open && !m.curves.empty()) {
        const Curve& curve = m.curves.back();
        if (curve->Value(curve->LastParameter()).Distance(hit) <= 2 * tolerance) {
          vertex = static_cast<int>(edge_count);
        }
      }
      return vertex;
    };
    // Open sections (mitcad#3822) are turned by OCCT's matching to start
    // at the nearer ends, which may cross the rails (the lugs of GitHub
    // #1321: the two ways round differed by 0.03 mm in all, and the nearer
    // one twisted the surface across its rails): a section whose rails
    // meet it at the first section's vertices only when it runs the other
    // way is turned round.
    // A section run the other way: its edges and curves in reverse order,
    // each reversed (copies; the section's own are left as they are).
    const auto turned_round = [](const Matched& m) {
      Matched turned = m;
      std::reverse(turned.edges.begin(), turned.edges.end());
      for (TopoDS_Edge& edge : turned.edges) {
        edge = TopoDS::Edge(edge.Reversed());
      }
      std::reverse(turned.origins.begin(), turned.origins.end());
      std::reverse(turned.curves.begin(), turned.curves.end());
      for (Curve& curve : turned.curves) {
        curve = Handle(Geom_BSplineCurve)::DownCast(curve->Copy());
        curve->Reverse();
      }
      return turned;
    };
    if (open && !rails.empty()) {
      const auto agrees = [&](const Matched& m, std::size_t i) {
        for (const Rail& rail : rails) {
          const int here = vertex_of(m, rail.hits[i]);
          if (here < 0 || here != vertex_of(matched.front(), rail.hits.front())) {
            return false;
          }
        }
        return true;
      };
      for (std::size_t i = 1; i < count; ++i) {
        if (agrees(matched[i], i)) {
          continue;
        }
        Matched turned = turned_round(matched[i]);
        if (agrees(turned, i)) {
          matched[i] = std::move(turned);
        }
      }
    }
    // Reverse Edge Pairing (mitcad#4438, GitHub mitcad/Mitcad#1517): open
    // sections without rails, matched as OCCT matches open wires (for
    // straight ones the pairing whose ends are nearer in all, which two
    // lugs' facing edges a quarter turn apart can get the wrong way round
    // by a few hundredths of a millimetre), have every section after the
    // first that is not a point turned round: the first two meet at their
    // other ends, the later ones keep their pairing with the one before.
    if (reverse_pairing && open && rails.empty()) {
      bool before = false;
      for (Matched& m : matched) {
        if (m.point) {
          continue;
        }
        if (before) {
          m = turned_round(m);
        }
        before = true;
      }
    }

    // The rails run through corresponding vertices.
    for (std::size_t r = 0; r < rails.size(); ++r) {
      for (std::size_t i = 0; i < count; ++i) {
        const int vertex = vertex_of(matched[i], rails[r].hits[i]);
        if (vertex < 0 || (i > 0 && vertex != rails[r].vertex)) {
          return false;
        }
        rails[r].vertex = vertex;
      }
      for (std::size_t s = 0; s < r; ++s) {
        if (rails[s].vertex == rails[r].vertex) {
          throw std::invalid_argument("rails " + std::to_string(s + 1) + " and " + std::to_string(r + 1) +
                                      " meet the sections at the same points");
        }
      }
    }
    return true;
  };
  if (by_points) {
    AtPoints at_points = match_at_points(sections, extra, solid, reverse_pairing);
    matched = std::move(at_points.matched);
    section_wires = std::move(at_points.wires);
    edge_count = std::find_if(matched.begin(), matched.end(), [](const Matched& m) { return !m.point; })->curves.size();
    if (extra.by_length && edge_count > extra.matches.size()) {
      for (Matched& m : matched) {
        for (Curve& curve : m.curves) {
          curve = by_arc_length(curve);
        }
      }
    }
  } else {
    t_loft_step = "matching the sections edge for edge";
    bool vertices_meet = compatible_matching();
    // Closed sections that share points (mitcad#7061) meet there: where the
    // kernel's matching has a shared point at another point of the next
    // section, they are matched from the rails and the shared points.
    std::vector<std::vector<gp_Pnt>> rail_hits;
    for (const Rail& rail : rails) {
      rail_hits.push_back(rail.hits);
    }
    bool with_shared = false;
    while (!open && !with_shared && !shared_hits.empty()) {
      std::vector<std::vector<gp_Pnt>> all_hits = rail_hits;
      all_hits.insert(all_hits.end(), shared_hits.begin(), shared_hits.end());
      with_shared = same_order(wires, all_hits, tolerance);
      if (with_shared) {
        rail_hits = std::move(all_hits);
        vertices_meet = vertices_meet && meet_at_vertices(matched, shared_hits, tolerance);
      } else if (shared_hits.size() > shared_by_all) {
        shared_hits.resize(shared_by_all); // without those only some share (mitcad#7066)
      } else {
        break;
      }
    }
    if (!vertices_meet) {
      // Matching along the rails goes round closed sections (mitcad#1944);
      // open ones are matched edge for edge or not at all (mitcad#3822).
      if (open) {
        throw std::runtime_error("the open sections could not be matched along their rails: each rail must meet "
                                 "every section at the same corner or end of it");
      }
      t_loft_step = "matching the sections along their rails";
      if (tracing_loft_bends()) {
        std::fprintf(stderr, "%s\n", bends_line("the sections matched along their rails").c_str());
      }
      std::vector<int> vertices;
      matched = match_along_rails(sections, wires, origins, rail_hits, vertices, tolerance, section_wires, nullptr,
                                  with_shared);
      for (std::size_t r = 0; r < rails.size(); ++r) {
        rails[r].vertex = vertices[r];
      }
      edge_count = matched.front().curves.size();
    }
  }
  // With rails, each face's pieces of the sections related by arc length
  // (by_arc_length, mitcad#2320); the pieces as they were kept for their
  // easing below (ArcPiece).
  std::vector<std::vector<Curve>> section_pieces;
  if (!rails.empty()) {
    t_loft_step = "relating the sections' pieces by arc length";
    for (const Matched& m : matched) {
      section_pieces.push_back(m.curves);
    }
    for (Matched& m : matched) {
      for (Curve& curve : m.curves) {
        curve = by_arc_length(curve);
      }
    }
    if (tracing_loft_bends()) {
      trace_pieces(matched);
    }
  }
  // The guides of the bends: the rails, then the vertex lines the sections
  // share (mitcad#7061), each a rail that stays at its point. Without shared
  // points the guides are the rails.
  const std::vector<std::size_t> shared_lines =
      rails.empty() ? std::vector<std::size_t>() : shared_vertex_lines(matched, rails, open, tolerance);
  // Then the lines only some neighbouring sections have at one point
  // (mitcad#7066): guides over the spans where they stay there. The guides
  // before them (`steady`) are so all along the loft.
  const std::vector<PartLine> part_lines = rails.empty() || count < 3
                                               ? std::vector<PartLine>()
                                               : partly_shared_lines(matched, rails, shared_lines, open, tolerance);
  const std::size_t steady = rails.size() + shared_lines.size();
  const std::size_t guides = steady + part_lines.size();
  const auto guide_vertex = [&rails, &shared_lines, &part_lines, steady](std::size_t g) {
    if (g < rails.size()) {
      return static_cast<std::size_t>(rails[g].vertex);
    }
    return g < steady ? shared_lines[g - rails.size()] : part_lines[g - steady].line;
  };
  if (!part_lines.empty() && tracing_loft_bends()) {
    for (const PartLine& line : part_lines) {
      std::string spans;
      for (std::size_t s = 0; s < line.held.size(); ++s) {
        spans += line.held[s] ? " " + std::to_string(s + 1) + "-" + std::to_string(s + 2) : std::string();
      }
      std::fprintf(stderr, "%s\n",
                   bends_line("vertex line %zu stays at one point between sections%s", line.line + 1, spans.c_str())
                       .c_str());
    }
  }
  // (mitcad#5670) Closed sections along rails, three or more of them: the
  // pieces eased across every vertex line through which all the sections
  // run on smoothly, so that the faces beside it are tangent all along it
  // (ease_rail_seams); with three rails or more the stretch leaves a rail
  // at such a line without slope (rail_share), and the faces are joined
  // into pieces of one surface (joined_sides).
  const bool rail_seams = !rails.empty() && !open && !closed && count >= 3 && edge_count >= 2;
  const std::vector<bool> smooth_lines =
      rail_seams ? ease_rail_seams(matched, section_pieces, tolerance) : std::vector<bool>();
  const bool pieces_eased = std::any_of(smooth_lines.begin(), smooth_lines.end(), [](bool s) { return s; });
  // The sides along an edge two neighbouring sections share have no area
  // between them: left out there, the caps (mitcad#7061), or the sides that
  // end and start at the edge (mitcad#7066), sewn along it.
  const std::size_t span_count = count - 1;
  const auto stays = [&](std::size_t line, std::size_t s) {
    return std::find(shared_lines.begin(), shared_lines.end(), line) != shared_lines.end() ||
           std::any_of(part_lines.begin(), part_lines.end(),
                       [&](const PartLine& part) { return part.line == line && part.held[s]; });
  };
  std::vector<std::vector<bool>> along_shared_edge(edge_count, std::vector<bool>(span_count, false));
  for (std::size_t j = 0; (!shared_lines.empty() || !part_lines.empty()) && j < edge_count; ++j) {
    const std::size_t next = open ? j + 1 : (j + 1) % edge_count;
    for (std::size_t s = 0; s < span_count; ++s) {
      along_shared_edge[j][s] =
          stays(j, s) && stays(next, s) && same_run(matched[s].curves[j], matched[s + 1].curves[j]);
    }
  }
  // (mitcad#7066) The parts of the loft, spans [first, last) between two
  // sections each: one, or cut at the sections where a point or an edge is
  // let go or taken up, every side there, so that the faces meet edge for
  // edge.
  std::vector<std::pair<std::size_t, std::size_t>> parts{{0, span_count}};
  for (std::size_t s = 1; s < span_count; ++s) {
    if (std::any_of(part_lines.begin(), part_lines.end(),
                    [s](const PartLine& part) { return part.held[s] != part.held[s - 1]; }) ||
        std::any_of(along_shared_edge.begin(), along_shared_edge.end(),
                    [s](const std::vector<bool>& along) { return along[s] != along[s - 1]; })) {
      parts.back().second = s;
      parts.emplace_back(s, span_count);
    }
  }
  // The share of the way from rail a to rail b the stretch gives a point
  // whose share along the line between their points is s (stretch_share):
  // s itself (the affine map, mitcad#2374), or where a rail is at a smooth
  // line the cubic that leaves that rail without slope (and the other one
  // as before), so that the faces on either side of the rail are bent
  // alike next to it. `smooth`: per guide whether it is so (Between).
  const auto rail_share = [](const std::vector<bool>& smooth, std::size_t a, std::size_t b, double s) {
    if (!smooth[a] && !smooth[b]) {
      return s;
    }
    const double m0 = smooth[a] ? 0.0 : 1.0;
    const double m1 = smooth[b] ? 0.0 : 1.0;
    const double s2 = s * s;
    const double s3 = s2 * s;
    return (s3 - 2.0 * s2 + s) * m0 + (3.0 * s2 - 2.0 * s3) + (s3 - s2) * m1;
  };
  // Two sections with free ends: built here only where faces would meet at
  // a crease that fades out at both sections (mitcad#2141), each chain of
  // faces made tangent so one surface.
  std::optional<SeamChains> chains;
  if (seams_only) {
    chains = match_seams(matched, tolerance);
    if (!chains) {
      return nullptr;
    }
  }

  // The loft's parameter: the chord length between the sections' centres.
  std::vector<double> v{0.0};
  for (std::size_t i = 1; i < count; ++i) {
    v.push_back(v.back() + std::max(matched[i].centre.Distance(matched[i - 1].centre), 1.0e-3));
  }
  if (closed) {
    // The span back to the first section, where the surface closes.
    v.push_back(v.back() + std::max(matched.back().centre.Distance(matched.front().centre), 1.0e-3));
  }
  const bool railed = !rails.empty();
  // Along rails through three or more sections the surfaces blend
  // neighbouring sections (skin_surfaces, mitcad#2533).
  const bool blended_along = railed && !closed && count >= 3;
  // Whether the sides are cut at the loft's parameter x (`parts`,
  // mitcad#7066). Their knots there keep their full multiplicity: a knot
  // lowered within the bends' fit moves its side off the section by up to
  // that, and not the side beside it whose knot cannot be lowered (a held
  // point lets it go there), so that their corners at the section lay some
  // 1e-6 mm apart and the sewing cut a tiny edge between them. Every part
  // ends exactly on the section so, and has no such knot inside it.
  const auto cut_at = [&parts, &v](double x) {
    return std::any_of(parts.begin() + 1, parts.end(), [&](const std::pair<std::size_t, std::size_t>& part) {
      return std::abs(v[part.first] - x) <= Precision::PConfusion();
    });
  };
  std::vector<Matched> chained;
  if (chains) {
    // One surface per chain (each face a piece of its chain's).
    chained = matched;
    chained[0].curves = chains->first;
    chained[1].curves = chains->second;
  }
  // Rails (mitcad#2374): the loft is bent by the rails' distances from it
  // along the vertex lines they run through (each rail's bend), at each
  // place along the loft its section stretched between the two rails on
  // either side of it. A point p of the section between rails a and b
  // (their vertex lines' points qa and qb there) moves by
  // d_a + s (d_b - d_a), s the share of the way from qa to qb along the
  // line through them (stretch_share): an affine map of the section that
  // takes each rail's point onto the rail, moves a straight run through a
  // rail at right angles to that line as the rail moves, and keeps a rail
  // the section's outermost point where it was before the bend, so the rail
  // stays the side's outermost line between the sections too. (Before, the
  // bends were shared out by a smooth step along the section, and beside a
  // rail the neighbouring rail's share pulled the other way: on GitHub
  // #607's design the side stood out beyond its rails by up to 2.69 mm;
  // after mitcad#2374 by 0.108 mm between its rectangles, where the loft
  // without the bend did: the three sections were interpolated along it by
  // one quadratic, whose weight of the circle is negative there, and next
  // to the rail the circle curves in where the rectangles run straight.
  // Since mitcad#2533 the loft without the bend blends neighbouring
  // sections with weights that are never negative, skin_surfaces, so its
  // rails' vertex lines stay outermost between the sections too.)
  // With two rails the section is stretched by one map all round (smooth
  // wherever the section is); with three or more each part between two
  // neighbouring rails by its own. A single rail moves the whole section
  // with it (the reference model loft_rail_circle_one: the circles' loft
  // through one bent rail is the cylinder shifted along it). A point the
  // sections share counts as a rail that stays there (mitcad#7061, above).
  // The vertices' arc lengths round the first section.
  std::vector<double> at;
  double length = 0.0;
  if (!rails.empty()) {
    at.push_back(0.0);
    for (const Curve& curve : matched.front().curves) {
      at.push_back(at.back() + GCPnts_AbscissaPoint::Length(GeomAdaptor_Curve(curve)));
    }
    length = at.back();
    // An open section's far end is a vertex of its own (mitcad#3822).
    if (!open) {
      at.pop_back();
    }
  }
  // The guides `members` (rails, and points the sections share, mitcad#7061)
  // as they lie on section `section`, and those before and after each face
  // along it (Between).
  const auto between_of = [&](const std::vector<std::size_t>& members, std::size_t section) {
    Between between;
    between.has.assign(guides, false);
    between.smooth.assign(guides, false);
    std::vector<std::size_t> held_lines;
    for (const std::size_t g : members) {
      const std::size_t vertex = guide_vertex(g);
      between.has[g] = true;
      // (With one or two guides one map stretches the section all round.)
      between.smooth[g] = members.size() >= 3 && vertex < smooth_lines.size() && smooth_lines[vertex];
      if (g >= rails.size()) {
        held_lines.push_back(vertex);
      }
    }
    if (!held_lines.empty()) {
      between.axis = shared_axis(matched[section], held_lines, tolerance);
    }
    const auto place = [&](std::size_t g) { return at[guide_vertex(g)]; };
    between.order = members;
    std::sort(between.order.begin(), between.order.end(),
              [&](std::size_t a, std::size_t b) { return place(a) < place(b); });
    const std::vector<std::size_t>& order = between.order;
    // Along an open section (mitcad#3822) nothing goes round: the
    // neighbouring rails on either side of the face's middle, and beyond
    // the outermost rails the two nearest ones, whose stretch (an affine
    // map along the line between their points) carries on there.
    for (std::size_t j = 0; open && j < edge_count; ++j) {
      const double middle = (at[j] + at[j + 1]) / 2;
      if (order.size() == 1) {
        between.pairs.emplace_back(order.front(), order.front());
        continue;
      }
      std::size_t before = 0; // the rails before the middle
      while (before < order.size() && place(order[before]) <= middle) {
        ++before;
      }
      const std::size_t lower = std::min(std::max<std::size_t>(before, 1), order.size() - 1) - 1;
      between.pairs.emplace_back(order[lower], order[lower + 1]);
    }
    const auto ahead = [&](double from, double to) { return std::fmod(to - from + 2 * length, length); };
    for (std::size_t j = 0; !open && j < edge_count; ++j) {
      const double xa = at[j];
      const double xb = j + 1 < edge_count ? at[j + 1] : length;
      const double middle = xa + (xb - xa) / 2;
      std::size_t previous = members.front();
      std::size_t next = members.front();
      for (const std::size_t g : members) {
        const double p = place(g);
        if (ahead(p, middle) < ahead(place(previous), middle)) {
          previous = g;
        }
        if (ahead(middle, p) < ahead(middle, place(next))) {
          next = g;
        }
      }
      between.pairs.emplace_back(previous, next);
    }
    return between;
  };
  // Per span between two sections its guides: those held all along, and the
  // points held over it (mitcad#7066).
  std::vector<Between> spans;
  if (!rails.empty()) {
    std::vector<std::size_t> always(steady);
    for (std::size_t g = 0; g < steady; ++g) {
      always[g] = g;
    }
    if (part_lines.empty()) {
      spans.assign(count - 1, between_of(always, 0));
    }
    for (std::size_t s = 0; !part_lines.empty() && s + 1 < count; ++s) {
      std::vector<std::size_t> members = always;
      for (std::size_t k = 0; k < part_lines.size(); ++k) {
        if (part_lines[k].held[s]) {
          members.push_back(steady + k);
        }
      }
      spans.push_back(between_of(members, s));
    }
  }
  // (mitcad#7072) Whether side j lies between two held points over span s,
  // and whether it has an area there that no rail bends.
  const auto between_points = [&](std::size_t j, std::size_t s) {
    const auto [a, b] = spans[s].pairs[j];
    return a >= rails.size() && b >= rails.size();
  };
  const auto held_side = [&](std::size_t j, std::size_t s) {
    return between_points(j, s) && !along_shared_edge[j][s];
  };
  bool held_sides = false; // any such, along rails through three sections or more
  for (std::size_t j = 0; blended_along && j < edge_count; ++j) {
    for (std::size_t s = 0; s < span_count; ++s) {
      held_sides = held_sides || held_side(j, s);
    }
  }
  // The rails' distances from the loft along their vertex lines, as
  // curves in a common basis over the loft's parameter.
  std::vector<Monotone> lengths;
  for (const Rail& rail : rails) {
    lengths.emplace_back(v, rail.lengths);
  }
  // The share of the way from guide a to guide b that point p of section i
  // lies at: between two rails, or two shared points, stretch_share; between
  // a rail and a shared point (mitcad#7061) the way to the line through the
  // shared points (shared_axis).
  const auto section_share = [&](const Between& between, std::size_t i, std::size_t a, std::size_t b,
                                 const gp_Pnt& p) {
    const std::optional<std::pair<std::size_t, std::size_t>>& axis_lines = between.axis;
    const gp_Pnt on_a = line_point(matched[i], guide_vertex(a));
    const gp_Pnt on_b = line_point(matched[i], guide_vertex(b));
    // The place a shared guide's bend has faded out at, seen from a rail.
    const auto place_from = [&](const gp_Pnt& on_rail, const gp_Pnt& on_shared) {
      if (!axis_lines) {
        return on_shared;
      }
      const gp_Pnt from = line_point(matched[i], axis_lines->first);
      const gp_Vec along(from, line_point(matched[i], axis_lines->second));
      const gp_Pnt foot = from.Translated(along * (gp_Vec(from, on_rail).Dot(along) / along.SquareMagnitude()));
      return foot.Distance(on_rail) > tolerance ? foot : on_shared;
    };
    const bool rail_a = a < rails.size();
    const bool rail_b = b < rails.size();
    if (rail_a == rail_b) {
      return stretch_share(p, on_a, on_b);
    }
    return rail_a ? stretch_share(p, on_a, place_from(on_a, on_b))
                  : 1.0 - stretch_share(p, on_b, place_from(on_b, on_a));
  };
  // A Perpendicular end along rails (mitcad#2377): the takeoff runs along
  // the face's normal at every point of the section, and is as long as
  // each rail's speed at its point (the derivative of the rail's point by
  // the loft's parameter), the speeds in between shared out as the bends
  // are (by the stretch's shares between the rails on either side,
  // mitcad#2374). So the loft leaves each rail's point as the rail does,
  // its bends leave the section with no slope of their own, and the
  // surface stays at right angles to the face all along the section,
  // between the rails too. The condition's weight then sets nothing. A side
  // between two held points that has an area turns with the rails about the
  // line through them (held_speed, mitcad#7078).
  const auto speeds_of = [&](const LoftEnd& condition, bool at_start) -> Speeds {
    if (rails.empty() || condition.kind != LoftEnd::Kind::Perpendicular) {
      return Speeds();
    }
    std::vector<double> speed;
    for (const Monotone& along : lengths) {
      speed.push_back(std::abs(at_start ? along.start_slope() : along.end_slope()));
    }
    // The loft stays at a point the sections share (mitcad#7061).
    speed.resize(guides, 0.0);
    const std::size_t index = at_start ? 0 : count - 1;
    const Between* const beside = at_start ? &spans.front() : &spans.back();
    const std::size_t span = at_start ? 0 : span_count - 1;
    std::vector<std::size_t> rail_vertices;
    for (std::size_t r = 0; r < rails.size(); ++r) {
      rail_vertices.push_back(guide_vertex(r));
    }
    std::vector<std::optional<HeldSpeed>> held(edge_count);
    for (std::size_t j = 0; j < edge_count; ++j) {
      if (!held_side(j, span)) {
        continue;
      }
      // All the sides between the same two points, so that they leave the
      // corners between them alike.
      std::vector<std::size_t> sides;
      for (std::size_t k = 0; k < edge_count; ++k) {
        if (held_side(k, span) && beside->pairs[k] == beside->pairs[j]) {
          sides.push_back(k);
        }
      }
      const std::pair<std::size_t, std::size_t>& points = beside->pairs[j];
      held[j] = held_speed(matched[index], matched[at_start ? 1 : count - 2],
                           {guide_vertex(points.first), guide_vertex(points.second)}, sides, rail_vertices, speed,
                           tolerance);
    }
    return [beside, &section_share, speed, index, held](std::size_t j, const gp_Pnt& p, const gp_Pnt& q) {
      if (held.at(j)) {
        return held[j]->at(p, q);
      }
      const auto [a, b] = beside->pairs.at(j);
      if (a == b) {
        return speed[a];
      }
      return speed[a] + section_share(*beside, index, a, b, p) * (speed[b] - speed[a]);
    };
  };
  const Speeds start_speeds = speeds_of(start, true);
  const Speeds end_speeds = speeds_of(end, false);
  t_loft_step = "building the surfaces through the sections";
  // Along rails the rails carry the loft through the inner sections, those
  // crossed at right angles too (mitcad#6198, below).
  std::vector<Surface> surfaces =
      skin_surfaces(chains ? chained : matched, sections, start, end, v, false, closed, railed, start_speeds,
                    end_speeds, railed ? std::vector<std::optional<gp_Dir>>() : extra.crossing);
  // (mitcad#5697) The trace (MITCAD_TRACE_LOFT_BENDS) says how the faces
  // meet along each rail before the bends, after them and once made
  // tangent (tangent_across_rails).
  const bool tracing_rails = !rails.empty() && tracing_loft_bends();
  std::vector<double> unbent;
  if (tracing_rails) {
    for (const RailLine& line : rail_lines(rails, surfaces.size(), open)) {
      const Surface& a = surfaces[line.before];
      const Surface& b = surfaces[line.after];
      unbent.push_back(line_crease(a, b, crease_places(a, b)));
    }
  }
  bool rails_tangent = false;
  if (!rails.empty()) {
    t_loft_step = "bending the loft to its rails";
    // A rail's velocity: its point's derivative by the loft's parameter.
    const auto velocity = [&](std::size_t r, bool at_start) {
      const double x = at_start ? v.front() : v.back();
      const Monotone& along = lengths[r];
      return gp_Vec(rails[r].spine.tangent(along(x))) * (at_start ? along.start_slope() : along.end_slope());
    };
    // Rail r's vertex line at x (or guide r's, mitcad#7061): the start of
    // the face from its vertex, or at an open section's far end
    // (mitcad#3822) the end of the last face.
    const auto vertex_d1 = [&](std::size_t r, double x, gp_Pnt& p, gp_Vec& su, gp_Vec& sv) {
      const std::size_t vertex = guide_vertex(r);
      if (vertex < edge_count) {
        const Surface& surface = surfaces[vertex];
        surface->D1(surface->UKnot(1), x, p, su, sv);
      } else {
        const Surface& surface = surfaces[edge_count - 1];
        surface->D1(surface->UKnot(surface->NbUKnots()), x, p, su, sv);
      }
    };
    // Inner sections crossed at right angles along rails (mitcad#6198):
    // the blend of the sections stays still at an inner section
    // (BlendInterpolation) and the stretch's bends carry the loft through
    // it, at every point of the section as the rails on either side of it
    // run there. So the loft crosses the section along its plane's normal
    // all along it exactly when every rail does; a rail that does not is on
    // the loft all the same, which then cannot.
    for (std::size_t i = 1; i + 1 < count; ++i) {
      if (i >= extra.crossing.size() || !extra.crossing[i]) {
        continue;
      }
      const gp_Vec normal = crossing_normal(*extra.crossing[i], matched, i);
      for (std::size_t r = 0; r < rails.size(); ++r) {
        double off = 0.0;
        for (const gp_Vec& along : rail_directions(rails[r], i)) {
          off = std::max(off, normal.Angle(along));
        }
        if (off > kRailAngle) {
          char degrees[32];
          std::snprintf(degrees, sizeof degrees, "%.3g", off * 90.0 / kHalfPi);
          const std::string noun = solid ? "profile" : "section";
          throw std::invalid_argument(placed_error(
              rail_words(r, rails.size()) + " crosses " + place_words(i, count, noun) + " " + degrees +
                  " degrees off a right angle; a loft along rails crosses a " + noun +
                  " at right angles only where every rail does",
              "rail " + std::to_string(r + 1) + " crosses section " + std::to_string(i + 1) + " " + degrees +
                  " degrees off its plane's normal at " + point_words(rails[r].hits[i]),
              {point_place(rails[r].hits[i])}));
        }
      }
    }
    // A Perpendicular end's rails must leave the section at right angles
    // to the face, along the loft's takeoff at their points (mitcad#2377);
    // otherwise the loft could not leave the face at right angles there.
    for (const bool at_start : {true, false}) {
      if ((at_start ? start : end).kind != LoftEnd::Kind::Perpendicular) {
        continue;
      }
      const double x = at_start ? v.front() : v.back();
      for (std::size_t r = 0; r < rails.size(); ++r) {
        gp_Pnt p;
        gp_Vec su;
        gp_Vec sv;
        vertex_d1(r, x, p, su, sv);
        const gp_Vec rail = velocity(r, at_start);
        if (sv.Magnitude() <= 1.0e-12 || rail.Magnitude() <= 1.0e-12) {
          continue;
        }
        const double off = sv.Angle(rail);
        if (off > kRailAngle) {
          char degrees[32];
          std::snprintf(degrees, sizeof degrees, "%.3g", off * 90.0 / kHalfPi);
          const std::string which = at_start ? "start" : "end";
          const std::string what = "rail " + std::to_string(r + 1) + " leaves the " + which + " section " +
                                   degrees + " degrees off the face's normal; leaving the section at right " +
                                   "angles to the face needs rails that leave it so";
          throw std::invalid_argument(placed_error(what, what + " (at " + point_words(p) + ")", {point_place(p)}));
        }
      }
    }
    // Rail r's vertex line at x, and its bend there.
    const auto vertex_point = [&](std::size_t r, double x) {
      const std::size_t vertex = guide_vertex(r);
      if (vertex < edge_count) {
        const Surface& surface = surfaces[vertex];
        return surface->Value(surface->UKnot(1), x);
      }
      const Surface& surface = surfaces[edge_count - 1];
      return surface->Value(surface->UKnot(surface->NbUKnots()), x);
    };
    // A Tangent end along rails (mitcad#2884): each rail eased into the
    // takeoff near that section, as the `.f3d` files' lofts store it. Over
    // the first third of the span to the next section the loft follows the
    // rail plus delta s t (1 - 3t)^2 (t the share of that span, s its length
    // in the loft's parameter), delta the rail's velocity turned into the
    // takeoff's direction at the rail's vertex (as long as the rail's speed)
    // less the rail's velocity. So the loft leaves the section along the
    // faces next to it at the rails too, as fast as each rail leaves it,
    // meets the rail with its tangent where the third ends (its curvature
    // may jump there) and follows the rail exactly from there on. The
    // condition's weight sets nothing at the rails. Mirrored at a Tangent
    // last section. (Before, the bends' slopes at the section were free and
    // the loft left it at the rail's angle, the tangency lost all along it.)
    struct RailEase {
      bool on = false;
      double at = 0.0;   // the section's place along the loft's parameter
      double span = 1.0; // to the next section
      std::vector<gp_Vec> delta;
    };
    const auto rail_ease = [&](bool at_start) {
      RailEase ease;
      if ((at_start ? start : end).kind != LoftEnd::Kind::Tangent || v.size() < 2) {
        return ease;
      }
      ease.on = true;
      ease.at = at_start ? v.front() : v.back();
      ease.span = at_start ? v[1] - v[0] : v[v.size() - 1] - v[v.size() - 2];
      for (std::size_t r = 0; r < rails.size(); ++r) {
        gp_Pnt p;
        gp_Vec su;
        gp_Vec sv;
        vertex_d1(r, ease.at, p, su, sv);
        const gp_Vec rail = velocity(r, at_start);
        if (sv.Magnitude() <= 1.0e-12 || rail.Magnitude() <= 1.0e-12) {
          ease.delta.emplace_back(0, 0, 0);
          continue;
        }
        const gp_Vec along = sv.Normalized() * rail.Magnitude();
        // At the last section the easing runs backwards along the loft.
        ease.delta.push_back(at_start ? along - rail : rail - along);
      }
      return ease;
    };
    const RailEase start_ease = rail_ease(true);
    const RailEase end_ease = rail_ease(false);
    // How far the loft follows rail r off the rail at x, and the slope of
    // that by the loft's parameter at the end section.
    const auto eased = [&](std::size_t r, double x) {
      gp_Vec off(0, 0, 0);
      for (const RailEase* ease : {&start_ease, &end_ease}) {
        if (!ease->on) {
          continue;
        }
        const double t = std::abs(x - ease->at) / ease->span;
        if (t < 1.0 / 3.0) {
          const double f = 1.0 - 3.0 * t;
          off += ease->delta[r] * (ease->span * t * f * f);
        }
      }
      return off;
    };
    const auto eased_slope = [&](std::size_t r, bool at_start) {
      const RailEase& ease = at_start ? start_ease : end_ease;
      if (!ease.on) {
        return gp_Vec(0, 0, 0);
      }
      return at_start ? ease.delta[r] : -ease.delta[r];
    };
    // Where the loft follows rail r at x.
    const auto rail_point = [&](std::size_t r, double x) {
      return rails[r].spine.point(lengths[r](x)).Translated(eased(r, x));
    };
    const auto distance = [&](std::size_t r, double x) {
      return gp_Vec(vertex_point(r, x), rail_point(r, x));
    };
    // The span between two sections x lies in, and its share of the way
    // along it.
    const auto span_at = [&](double x) {
      std::size_t i = 0;
      while (i + 2 < count && x > v[i + 1]) {
        ++i;
      }
      return std::pair<std::size_t, double>(i, std::clamp((x - v[i]) / (v[i + 1] - v[i]), 0.0, 1.0));
    };
    // The bend of a line the sections share (guide g, mitcad#7061): none
    // where the loft without the bends stays at its point (free ends); an
    // end condition's takeoff there is taken back, the line held at the
    // sections' points (within the tolerance they share it in, passed over
    // smoothly from one to the next).
    const bool conditioned = start.kind != LoftEnd::Kind::Free || end.kind != LoftEnd::Kind::Free;
    const auto shared_bend = [&](std::size_t g, double x) {
      if (!conditioned) {
        return gp_Vec(0, 0, 0);
      }
      const std::pair<std::size_t, double> span = span_at(x);
      const double t = span.second;
      const gp_Pnt from = line_point(matched[span.first], guide_vertex(g));
      const gp_Pnt to = line_point(matched[span.first + 1], guide_vertex(g));
      return gp_Vec(vertex_point(g, x), from) + gp_Vec(from, to) * (t * t * (3.0 - 2.0 * t));
    };
    // What the bends are fitted to (mitcad#2374): each rail's bend and, with
    // two rails or more, the stretch's bend of each row of a face's poles
    // across the section (along the loft the curve of the row's poles). The
    // surfaces are polynomial and their basis across the section sums to 1,
    // so the stretch of a face is the stretch of its rows of poles, exactly:
    // the face's bend is a surface in the face's own basis across it whose
    // rows are these bends. A row on a rail's vertex line is that rail's
    // bend; a vertex line two faces share is one target.
    struct Target {
      std::size_t rail = 0; // a rail's bend; for a row, the rail before it (named where its fit fails)
      bool row = false;
      std::size_t face = 0; // a row: its face (the rails on either side of it)
      Curve poles;          // a row: the curve of its poles along the loft
      // A row beside a line the sections share (mitcad#7061): its share of
      // the way between the guides on either side of it, per span at the
      // sections it runs between (none beside rails alone).
      std::vector<std::optional<std::array<double, 2>>> shares;
      // A row next to a guide at a smooth line (mitcad#7066): it takes that
      // guide's bend over the spans where it is one (Between::smooth).
      std::optional<std::size_t> beside;
      // A row on the vertex line of a point only some sections share: that
      // guide.
      std::optional<std::size_t> guide;
      // Where the guides differ from span to span (mitcad#7066): per span
      // what its slope at either section lacks (span_slopes); so on a side
      // between two held points (side_slopes, mitcad#7072).
      std::vector<std::array<gp_Vec, 2>> turns;
    };
    std::vector<Target> targets;
    // Per face, the targets of its rows of poles in order across it.
    std::vector<std::vector<std::size_t>> rows;
    const auto rail_targets = [&] {
      targets.clear();
      rows.clear();
      for (std::size_t r = 0; r < steady; ++r) {
        targets.push_back({r, false, 0, Curve(), {}, std::nullopt, std::nullopt, {}});
      }
    };
    const auto row_curve = [&](std::size_t j, int k) -> Curve {
      const Surface& surface = surfaces[j];
      NCollection_Array1<gp_Pnt> poles(1, surface->NbVPoles());
      for (int l = 1; l <= surface->NbVPoles(); ++l) {
        poles(l) = surface->Pole(k, l);
      }
      return new Geom_BSplineCurve(poles, surface->VKnots(), surface->VMultiplicities(), surface->VDegree());
    };
    // The bend (or its slope) of a row on section i, from those of the guides
    // on either side of it.
    const auto on_section = [&](const Between& between, const Target& target, std::size_t i,
                                const std::vector<gp_Vec>& of_guides) {
      if (target.beside && between.smooth[*target.beside]) {
        return of_guides[*target.beside];
      }
      const auto [a, b] = between.pairs[target.face];
      if (a == b) {
        return of_guides[a];
      }
      const double s =
          rail_share(between.smooth, a, b, section_share(between, i, a, b, target.poles->Value(v[i])));
      return of_guides[a] + (of_guides[b] - of_guides[a]) * s;
    };
    // Rail r's velocity at the inner section i on the side of the span before
    // it or after it (they differ where the rail turns a corner there).
    const auto rail_slope = [&](std::size_t r, std::size_t i, bool after) {
      const std::vector<gp_Vec> along = rail_directions(rails[r], i);
      const double speed = std::abs(lengths[r].slope(i));
      if (along.empty()) {
        return gp_Vec(rails[r].spine.tangent(rails[r].lengths[i])) * lengths[r].slope(i);
      }
      const bool ahead = rails[r].lengths.back() > rails[r].lengths.front();
      return (after == ahead ? along.back() : along.front()) * speed;
    };
    // The one direction all the rails have at a section, of their slopes
    // there; none where they run in different ones.
    const auto rails_way = [&](const std::vector<gp_Vec>& slopes_at) -> std::optional<gp_Vec> {
      for (std::size_t r = 0; r < rails.size(); ++r) {
        if (!same_direction(slopes_at.front(), slopes_at[r])) {
          return std::nullopt;
        }
      }
      return slopes_at.front().Normalized();
    };
    // The guides' slopes at the inner section i on a side of it: the rails'
    // set, the points still.
    const auto slopes_on = [&](std::size_t i, bool after) {
      std::vector<gp_Vec> slopes_at(guides, gp_Vec(0, 0, 0));
      for (std::size_t r = 0; r < rails.size(); ++r) {
        slopes_at[r] = rail_slope(r, i, after);
      }
      return slopes_at;
    };
    // (mitcad#7066) Where the guides on either side of a section differ and
    // the rails cross it in different directions, what the slope of each
    // row's bend lacks there so that the faces run on with one tangent plane:
    // the slopes the guides of both sides give, but those a point has that is
    // let go there (released_slopes). Rails all in one direction leave it to
    // every row, whatever its share: nothing lacks. (The loft without the
    // bends stays still at an inner section, BlendInterpolation, so a rail's
    // bend has the rail's slope there.)
    const auto span_slopes = [&] {
      for (std::size_t i = 1; !part_lines.empty() && i + 1 < count; ++i) {
        if (spans[i - 1].has == spans[i].has) {
          continue;
        }
        std::vector<std::size_t> members;
        for (std::size_t g = 0; g < guides; ++g) {
          if (spans[i - 1].has[g] || spans[i].has[g]) {
            members.push_back(g);
          }
        }
        const Between both = between_of(members, i);
        for (const bool after : {false, true}) {
          const Between& own = spans[after ? i : i - 1];
          std::vector<gp_Vec> slopes_at = slopes_on(i, after);
          if (rails_way(slopes_at)) {
            continue;
          }
          // (mitcad#7072) Let go beside a side that has an area where the
          // points are held, they stay still at the section: moving off in
          // two directions they would turn that side's tangent plane away
          // from the one it arrived with.
          bool still = false;
          for (std::size_t j = 0; held_sides && j < edge_count; ++j) {
            still = still || (!between_points(j, after ? i : i - 1) && held_side(j, after ? i - 1 : i));
          }
          if (!still) {
            released_slopes(both, own, rails.size(), open, slopes_at);
          }
          for (Target& target : targets) {
            if (target.row) {
              target.turns.resize(count - 1);
              target.turns[after ? i : i - 1][after ? 0 : 1] =
                  on_section(both, target, i, slopes_at) - on_section(own, target, i, slopes_at);
            }
          }
        }
      }
    };
    // (mitcad#7072) The slopes at the sections of the rows of a side between
    // two held points that has an area (held_side). No rail bends it, and the
    // loft without the bends stays still at an inner section, so without them
    // each of its points turns a corner there. At a section it runs through,
    // a row takes the slope of the parabola through its points on that
    // section and the two beside it: for sections turned about the line
    // through the held points that is the way they turn (across a section
    // whose edge is straight too, where a turn of its own points about that
    // line would be nothing), one slope on both sides, so one tangent plane.
    // Where the points are let go at the section the side arrives along the
    // way the rails go on. The points themselves stay still, and where the
    // side starts or ends it runs on as a natural cubic does.
    const auto side_slopes = [&] {
      // At most this many times the slower of the two spans' own speeds: a
      // row that hardly moves over one span does not swing out there.
      constexpr double kMostSpeed = 1.5;
      for (Target& target : targets) {
        const std::size_t j = target.face;
        bool any = false;
        for (std::size_t s = 0; target.row && s < span_count; ++s) {
          any = any || held_side(j, s);
        }
        if (!any) {
          continue;
        }
        std::vector<gp_Vec> speeds; // per span, the row's straight run
        for (std::size_t s = 0; s < span_count; ++s) {
          speeds.push_back(gp_Vec(target.poles->Value(v[s]), target.poles->Value(v[s + 1])) / (v[s + 1] - v[s]));
        }
        // On a held point's line, or next to one at a smooth line, on a span
        // beside section i.
        const auto stays_at = [&](std::size_t i) {
          for (std::size_t s = i > 0 ? i - 1 : 0; s < std::min(i + 1, span_count); ++s) {
            if ((target.guide && spans[s].has[*target.guide]) || (target.beside && spans[s].smooth[*target.beside])) {
              return true;
            }
          }
          return false;
        };
        const auto through = [&](std::size_t i) {
          const double a = v[i] - v[i - 1];
          const double b = v[i + 1] - v[i];
          gp_Vec slope = (speeds[i - 1] * b + speeds[i] * a) / (a + b);
          if (i < extra.crossing.size() && extra.crossing[i]) {
            const gp_Vec normal(*extra.crossing[i]);
            slope = normal * slope.Dot(normal);
          }
          const double most = kMostSpeed * std::min(speeds[i - 1].Magnitude(), speeds[i].Magnitude());
          return slope.Magnitude() > most ? slope * (most / slope.Magnitude()) : slope;
        };
        // Per span the row's slope at the section before it and after it.
        std::vector<std::array<std::optional<gp_Vec>, 2>> run(span_count);
        for (std::size_t i = 1; i < span_count; ++i) {
          const bool before = held_side(j, i - 1);
          const bool after = held_side(j, i);
          if (!before && !after) {
            continue;
          }
          const gp_Vec none(0, 0, 0);
          if (!(before && after)) {
            if (between_points(j, before ? i : i - 1)) {
              continue; // the side ends (or starts) here, at an edge they share
            }
            if (const std::optional<gp_Vec> way = rails_way(slopes_on(i, before))) {
              const std::size_t held = before ? i - 1 : i;
              run[held][before ? 1 : 0] = stays_at(i) ? none : *way * speeds[held].Magnitude();
              continue;
            }
          }
          run[i - 1][1] = stays_at(i) ? none : through(i);
          run[i][0] = run[i - 1][1];
        }
        for (std::size_t s = 0; s < span_count; ++s) {
          if (!held_side(j, s)) {
            continue;
          }
          // (An end condition's takeoff stays as it is; a Perpendicular
          // end's is held_speed's.)
          const bool starts = !run[s][0] && (s > 0 || start.kind == LoftEnd::Kind::Free);
          const bool stops = !run[s][1] && (s + 1 < span_count || end.kind == LoftEnd::Kind::Free);
          const auto natural = [&](std::size_t i, const std::optional<gp_Vec>& other) {
            if (stays_at(i)) {
              return gp_Vec(0, 0, 0);
            }
            return other ? speeds[s] * 1.5 - *other * 0.5 : speeds[s];
          };
          const std::array<std::optional<gp_Vec>, 2> given = run[s];
          if (starts) {
            run[s][0] = natural(s, given[1]);
          }
          if (stops) {
            run[s][1] = natural(s + 1, given[0]);
          }
        }
        target.turns.resize(span_count);
        for (std::size_t s = 0; s < span_count; ++s) {
          for (const std::size_t at_end : {std::size_t{0}, std::size_t{1}}) {
            const std::size_t i = s + at_end;
            if (!run[s][at_end]) {
              continue;
            }
            // The slope the guides give it there: none between held points.
            const gp_Vec own = between_points(j, s) ? gp_Vec(0, 0, 0)
                                                    : on_section(spans[s], target, i, slopes_on(i, at_end == 0));
            target.turns[s][at_end] = *run[s][at_end] - own;
          }
        }
      }
    };
    const auto stretch_targets = [&] {
      rail_targets();
      // An open section's far end is a vertex line of its own, the last
      // face's last row (mitcad#3822); a closed one's is the first.
      const std::size_t lines = open ? edge_count + 1 : edge_count;
      std::vector<std::size_t> vertex(lines);
      // (mitcad#5670) A rail at a smooth line: the rows of poles next to it
      // take its bend, so that the bend leaves it without slope across
      // either face (rail_share).
      std::vector<std::optional<std::size_t>> held_by_rail(lines);
      const auto row_target = [&](std::size_t j, int k, const std::optional<std::size_t>& beside,
                                  const std::optional<std::size_t>& on_guide) {
        targets.push_back({spans.front().pairs[j].first, true, j, row_curve(j, k), {}, beside, on_guide, {}});
        return targets.size() - 1;
      };
      for (std::size_t j = 0; j < lines; ++j) {
        std::optional<std::size_t> guide;
        for (std::size_t g = 0; g < guides; ++g) {
          if (guide_vertex(g) == j) {
            guide = g;
          }
        }
        if (guide && std::any_of(spans.begin(), spans.end(),
                                 [&guide](const Between& between) { return between.smooth[*guide]; })) {
          held_by_rail[j] = guide;
        }
        if (guide && *guide < steady) {
          vertex[j] = *guide;
        } else if (j < edge_count) {
          vertex[j] = row_target(j, 1, std::nullopt, guide);
        } else {
          vertex[j] = row_target(edge_count - 1, surfaces[edge_count - 1]->NbUPoles(), std::nullopt, guide);
        }
      }
      // The row next to such a rail: the rail's own bend, or where the guides
      // differ from span to span a row that takes it where it is one.
      const auto next_to = [&](std::size_t line, std::size_t j, int k) {
        return part_lines.empty() ? vertex[line] : row_target(j, k, held_by_rail[line], std::nullopt);
      };
      for (std::size_t j = 0; j < edge_count; ++j) {
        if (surfaces[j]->IsUPeriodic() || surfaces[j]->IsURational() || surfaces[j]->IsVRational()) {
          throw std::runtime_error("the loft could not be stretched between its rails");
        }
        std::vector<std::size_t> face{vertex[j]};
        const std::size_t next = open ? j + 1 : (j + 1) % edge_count;
        const int last_pole = surfaces[j]->NbUPoles();
        for (int k = 2; k < last_pole; ++k) {
          if (last_pole >= 4 && k == 2 && held_by_rail[j]) {
            face.push_back(next_to(j, j, k));
            continue;
          }
          if (last_pole >= 4 && k == last_pole - 1 && held_by_rail[next]) {
            face.push_back(next_to(next, j, k));
            continue;
          }
          face.push_back(row_target(j, k, std::nullopt, std::nullopt));
        }
        face.push_back(vertex[next]);
        rows.push_back(face);
      }
      for (Target& target : targets) {
        if (!target.row) {
          continue;
        }
        target.shares.resize(count - 1);
        for (std::size_t s = 0; s + 1 < count; ++s) {
          const auto [a, b] = spans[s].pairs[target.face];
          if (a < rails.size() && b < rails.size()) {
            continue;
          }
          target.shares[s] =
              std::array<double, 2>{section_share(spans[s], s, a, b, target.poles->Value(v[s])),
                                    section_share(spans[s], s + 1, a, b, target.poles->Value(v[s + 1]))};
        }
      }
      span_slopes();
      if (held_sides) {
        side_slopes();
      }
    };
    // The share a row takes of the way between the bends of the guides a and
    // b on either side of it, their vertex lines' points at x given: measured
    // there between two rails (stretch_share), between a rail and a point the
    // sections share on the sections (mitcad#7061).
    const auto row_share = [&](const Target& target, double x, const gp_Pnt& on_a, const gp_Pnt& on_b) {
      const std::pair<std::size_t, double> span = span_at(x);
      const Between& between = spans[span.first];
      const auto [a, b] = between.pairs[target.face];
      const std::optional<std::array<double, 2>>& shares = target.shares[span.first];
      if (!shares) {
        return rail_share(between.smooth, a, b, stretch_share(target.poles->Value(x), on_a, on_b));
      }
      return rail_share(between.smooth, a, b, (*shares)[0] + ((*shares)[1] - (*shares)[0]) * span.second);
    };
    // The guide whose bend the row takes whole over a span, if any: the only
    // one there, or the one at a smooth line next to it.
    const auto whole_guide = [&](const Between& between, const Target& target) -> std::optional<std::size_t> {
      if (target.beside && between.smooth[*target.beside]) {
        return target.beside;
      }
      const auto [a, b] = between.pairs[target.face];
      return a == b ? std::optional<std::size_t>(a) : std::nullopt;
    };
    // Every target's bend at x.
    const auto bends_at = [&](double x, std::vector<gp_Vec>& out) {
      std::vector<gp_Pnt> on(guides);
      std::vector<gp_Vec> bend(guides);
      const std::pair<std::size_t, double> span = span_at(x);
      const Between& between = spans[span.first];
      for (const std::size_t r : between.order) {
        on[r] = vertex_point(r, x);
        bend[r] = r < rails.size() ? gp_Vec(on[r], rail_point(r, x)) : shared_bend(r, x);
      }
      out.resize(targets.size());
      for (std::size_t t = 0; t < targets.size(); ++t) {
        const Target& target = targets[t];
        if (!target.row) {
          out[t] = bend[target.rail];
          continue;
        }
        const auto [a, b] = between.pairs[target.face];
        const std::optional<std::size_t> whole = whole_guide(between, target);
        out[t] = whole ? bend[*whole] : bend[a] + (bend[b] - bend[a]) * row_share(target, x, on[a], on[b]);
        if (!target.turns.empty()) {
          // The cubics that are nothing at both sections with a slope at one.
          const std::array<gp_Vec, 2>& turn = target.turns[span.first];
          const double s = span.second;
          const double width = v[span.first + 1] - v[span.first];
          out[t] += (turn[0] * (s * (1.0 - s) * (1.0 - s)) - turn[1] * (s * s * (1.0 - s))) * width;
        }
      }
    };
    // Where the bends turn less smoothly (mitcad#2373): at the sections,
    // where the arc lengths along the rails (a cubic of the loft's
    // parameter per span) change their second derivative, and where a rail
    // goes on from one of its edges to the next (a spline on to a line),
    // where its curvature jumps or it turns a corner. One cubic through
    // samples of a whole bend missed it near such a break by more than the
    // fit allows however densely it was sampled ("the loft could not be
    // bent"): the bends are fitted piece by piece between the breaks and
    // the pieces joined smoothly where the bend is smooth, at a rail's
    // corner with a corner.
    // (Found again with each fit, the surfaces' knots among them: every
    // face's, whose rows of poles the stretch's bends follow.)
    std::vector<BendBreak> breaks;
    const auto find_breaks = [&] {
      std::vector<double> knots;
      for (const Surface& surface : surfaces) {
        for (int k = 1; k <= surface->NbVKnots(); ++k) {
          knots.push_back(surface->VKnot(k));
        }
      }
      // Where a Tangent end's easing of the rails ends (mitcad#2884).
      if (start_ease.on) {
        knots.push_back(start_ease.at + start_ease.span / 3.0);
      }
      if (end_ease.on) {
        knots.push_back(end_ease.at - end_ease.span / 3.0);
      }
      breaks = bend_breaks(rails, lengths, v, knots);
    };
    const double allowed = 1.0e-7 * std::max(1.0, size);
    // The targets' bends at a break: none at the sections, where the rails
    // meet them already (and so the stretch moves nothing).
    const auto bends_at_break = [&](const BendBreak& place, std::vector<gp_Vec>& out) {
      if (place.section) {
        out.assign(targets.size(), gp_Vec(0, 0, 0));
      } else {
        bends_at(place.x, out);
      }
    };
    // The derivatives of the targets' bends at the end of the piece from
    // `from` to `to` (at `to` with `at_end`) as the piece alone has them:
    // five points a thousandth of the piece apart, inside it (fourth
    // order).
    const auto slopes = [&](const BendBreak& from, const BendBreak& to, bool at_end, std::vector<gp_Vec>& out) {
      const BendBreak& end_break = at_end ? to : from;
      const double h = (to.x - from.x) * (at_end ? -1.0e-3 : 1.0e-3);
      static constexpr std::array<double, 5> weights{-25.0, 48.0, -36.0, 16.0, -3.0};
      std::vector<gp_Vec> values;
      bends_at_break(end_break, values);
      out.assign(targets.size(), gp_Vec(0, 0, 0));
      for (std::size_t k = 0; k < weights.size(); ++k) {
        if (k > 0) {
          bends_at(end_break.x + static_cast<double>(k) * h, values);
        }
        for (std::size_t t = 0; t < targets.size(); ++t) {
          out[t] += values[t] * weights[k];
        }
      }
      for (gp_Vec& slope : out) {
        slope /= 12.0 * h;
      }
    };
    // (mitcad#7072) A target's slope at the inner section i on a side of it,
    // as bends_at has it there, from the rails' tangents and the targets' own
    // slopes (Target::turns). (The loft without the bends stays still at an
    // inner section, and every bend is nothing there.) The slopes estimated
    // from the bends (above) are off by some 1e-6: a rail's point at a
    // section, found by arc length, lies some 1e-8 mm off the section's, and
    // the estimate divides that by its step. Where the guides differ from one
    // side to the other so do the errors, and next to a held point, where the
    // side hardly moves, they turned its tangent plane by more than 1e-5 rad.
    const auto slope_at_section = [&](const Target& target, std::size_t i, bool after,
                                      const std::vector<gp_Vec>& slopes_at) {
      if (!target.row) {
        return slopes_at[target.rail];
      }
      const std::size_t s = after ? i : i - 1;
      gp_Vec slope = on_section(spans[s], target, i, slopes_at);
      if (!target.turns.empty()) {
        slope += target.turns[s][after ? 0 : 1];
      }
      return slope;
    };
    // A Perpendicular end (mitcad#2345, mitcad#2377): each bend leaves that
    // section with the distance's own slope there, the rail's velocity less
    // the loft's takeoff at the rail's vertex, which the speeds above make
    // (all but) nothing; a slope off it would leave the bend off the rail
    // near the section. Exact, from the rail's tangent and the rate at
    // which the loft's parameter runs along it, not estimated from the
    // distances. So a Tangent end's (mitcad#2884), with the easing's slope:
    // the bend leaves along the takeoff. Other ends' bends are free, as
    // before. A row's bend leaves
    // the section as the stretch shares its rails' (the rails' bends being
    // nothing there, the stretch's own change along the loft adds nothing).
    const auto rail_held = [&](std::size_t r, bool at_start) {
      const double x = at_start ? v.front() : v.back();
      gp_Pnt p;
      gp_Vec su;
      gp_Vec sv;
      vertex_d1(r, x, p, su, sv);
      if (r >= rails.size()) {
        return -sv; // a point the sections share: the loft stays there (mitcad#7061)
      }
      return velocity(r, at_start) + eased_slope(r, at_start) - sv;
    };
    const auto held = [&](std::size_t t, bool at_start) {
      EndDerivatives derivatives;
      const LoftEnd::Kind kind = (at_start ? start : end).kind;
      if (kind != LoftEnd::Kind::Perpendicular && kind != LoftEnd::Kind::Tangent) {
        return derivatives;
      }
      const Target& target = targets[t];
      if (!target.row) {
        derivatives.first = rail_held(target.rail, at_start);
        return derivatives;
      }
      const double x = at_start ? v.front() : v.back();
      const Between& between = at_start ? spans.front() : spans.back();
      if (const std::optional<std::size_t> whole = whole_guide(between, target)) {
        derivatives.first = rail_held(*whole, at_start);
        return derivatives;
      }
      const auto [a, b] = between.pairs[target.face];
      const double s = row_share(target, x, vertex_point(a, x), vertex_point(b, x));
      derivatives.first = rail_held(a, at_start) * (1.0 - s) + rail_held(b, at_start) * s;
      return derivatives;
    };
    std::vector<Curve> bends;
    // The rail that names guide g where its fit fails: of a point the
    // sections share (mitcad#7061) the rail beside it.
    const auto rail_beside = [&](std::size_t g) {
      if (g < rails.size()) {
        return g;
      }
      for (const Between& between : spans) {
        for (const auto& [a, b] : between.pairs) {
          if (a == g && b < rails.size()) {
            return b;
          }
          if (b == g && a < rails.size()) {
            return a;
          }
        }
      }
      return std::size_t{0};
    };
    // Where the fit missed most: the target, the loft's parameter and by
    // how much.
    std::size_t worst_rail = 0;
    double worst_x = v.front();
    double worst = 0.0;
    const auto fit_bends = [&] {
      // Each piece's derivatives at its ends, as the piece alone has them.
      find_breaks();
      const std::size_t pieces = breaks.size() - 1;
      // The trace's lines (MITCAD_TRACE_LOFT_BENDS), written when the fit
      // fails.
      const bool tracing = tracing_loft_bends();
      std::vector<std::string> notes;
      if (tracing) {
        notes.push_back(bends_line("%zu rails, %zu sections, %zu breaks, allowed %.3g mm", rails.size(), v.size(),
                                   breaks.size(), allowed));
        for (const BendBreak& place : breaks) {
          notes.push_back(bends_line("  break at %.9g%s%s", place.x, place.section ? " section" : "",
                                     place.corner ? " corner" : ""));
        }
      }
      const std::size_t count = targets.size();
      std::vector<std::vector<gp_Vec>> starts(pieces);
      std::vector<std::vector<gp_Vec>> ends(pieces);
      for (std::size_t p = 0; p < pieces; ++p) {
        slopes(breaks[p], breaks[p + 1], false, starts[p]);
        slopes(breaks[p], breaks[p + 1], true, ends[p]);
      }
      // Exact at the inner sections where points or sides are held, so that
      // both sides of a section have one slope there (slope_at_section).
      for (std::size_t p = 1; (held_sides || !part_lines.empty()) && p < pieces; ++p) {
        if (!breaks[p].section) {
          continue;
        }
        for (std::size_t i = 1; i + 1 < v.size(); ++i) {
          if (std::abs(v[i] - breaks[p].x) > Precision::PConfusion()) {
            continue;
          }
          const std::vector<gp_Vec> arriving = slopes_on(i, false);
          const std::vector<gp_Vec> leaving = slopes_on(i, true);
          for (std::size_t t = 0; t < targets.size(); ++t) {
            ends[p - 1][t] = slope_at_section(targets[t], i, false, arriving);
            starts[p][t] = slope_at_section(targets[t], i, true, leaving);
          }
        }
      }
      // Each piece keeps its own derivatives at its ends: a mean of the two
      // pieces' there was off where they differ (a chain's spline with a
      // corner, mitcad#2373: the piece after the spline's knot missed its
      // first samples by 6e-5 mm at 64 per piece, 3e-5 at 128, the error
      // halving with the step). The joint is made smooth where the fitted
      // pieces agree (joined_bends).
      for (std::size_t p = 1; tracing && p < pieces; ++p) {
        for (std::size_t t = 0; t < count; ++t) {
          const double apart = (ends[p - 1][t] - starts[p][t]).Magnitude();
          if (apart > 1.0e-9) {
            notes.push_back(bends_line("  break at %.9g bend %zu (rail %zu%s): slopes %.3g apart", breaks[p].x,
                                       t + 1, targets[t].rail + 1, targets[t].row ? ", a row" : "", apart));
          }
        }
      }
      // A Perpendicular end holds the first piece's start, or the last
      // one's end, along the loft's takeoff (mitcad#2345).
      for (std::size_t t = 0; t < count; ++t) {
        if (const EndDerivatives first = held(t, true); first.first) {
          starts.front()[t] = *first.first;
        }
        if (const EndDerivatives last = held(t, false); last.first) {
          ends.back()[t] = *last.first;
        }
      }
      // Each target's piece: the cubic through the samples with the end
      // derivatives, in the piece's one basis (EndInterpolation, solved
      // once for all of them).
      const auto piece_of = [](const EndInterpolation& basis, const std::vector<gp_Vec>& values,
                               const gp_Vec& leaving, const gp_Vec& arriving) -> Curve {
        std::array<std::vector<double>, 3> coordinates;
        for (int c = 1; c <= 3; ++c) {
          std::vector<double> at_samples;
          for (const gp_Vec& value : values) {
            at_samples.push_back(value.Coord(c));
          }
          coordinates[static_cast<std::size_t>(c) - 1] =
              basis.solve(at_samples, {leaving.Coord(c)}, {arriving.Coord(c)});
        }
        NCollection_Array1<gp_Pnt> poles(1, basis.pole_count());
        for (int i = 1; i <= basis.pole_count(); ++i) {
          const std::size_t k = static_cast<std::size_t>(i) - 1;
          poles(i) = gp_Pnt(coordinates[0][k], coordinates[1][k], coordinates[2][k]);
        }
        return new Geom_BSplineCurve(poles, basis.knots(), basis.multiplicities(), basis.degree());
      };
      double largest = 0.0;
      for (int per_span = 8;; per_span *= 2) {
        std::vector<double> params;
        std::vector<std::vector<Curve>> fitted(count);
        largest = 0.0;
        for (std::size_t p = 0; p < pieces; ++p) {
          const BendBreak& from = breaks[p];
          const BendBreak& to = breaks[p + 1];
          std::vector<double> samples;
          for (int k = 0; k < per_span; ++k) {
            samples.push_back(from.x + (to.x - from.x) * k / per_span);
          }
          samples.push_back(to.x);
          params.insert(params.end(), samples.begin(), samples.end() - 1);
          // values[t][k]: target t at sample k, exactly through the
          // sections, and through the same point at a break from either
          // side.
          std::vector<std::vector<gp_Vec>> values(count, std::vector<gp_Vec>(samples.size()));
          std::vector<gp_Vec> at_sample;
          for (std::size_t k = 0; k < samples.size(); ++k) {
            if (k == 0) {
              bends_at_break(from, at_sample);
            } else if (k + 1 == samples.size()) {
              bends_at_break(to, at_sample);
            } else {
              bends_at(samples[k], at_sample);
            }
            for (std::size_t t = 0; t < count; ++t) {
              values[t][k] = at_sample[t];
              largest = std::max(largest, at_sample[t].Magnitude());
            }
          }
          const EndInterpolation basis(samples, 1, 1);
          for (std::size_t t = 0; t < count; ++t) {
            fitted[t].push_back(piece_of(basis, values[t], starts[p][t], ends[p][t]));
          }
        }
        params.push_back(breaks.back().x);
        bends = joined_bends(fitted, breaks, 0.1 * allowed);
        worst = 0.0;
        std::size_t worst_target = 0;
        std::vector<gp_Vec> exact;
        for (std::size_t k = 0; k + 1 < params.size(); ++k) {
          const double x = (params[k] + params[k + 1]) / 2;
          bends_at(x, exact);
          for (std::size_t t = 0; t < count; ++t) {
            const double error = gp_Vec(bends[t]->Value(x).XYZ()).Subtracted(exact[t]).Magnitude();
            if (error > worst) {
              worst = error;
              worst_target = t;
              worst_x = x;
            }
          }
        }
        worst_rail = rail_beside(targets[worst_target].rail);
        if (tracing) {
          notes.push_back(bends_line("per piece %d: worst %.3g mm on bend %zu (rail %zu%s) at %.9g (allowed %.3g)",
                                     per_span, worst, worst_target + 1, worst_rail + 1,
                                     targets[worst_target].row ? ", a row" : "", worst_x, allowed));
          // From 64 per piece, per piece and bend where it misses by more
          // than a tenth of the allowed: the fitted piece's own miss and
          // the joined curve's there (the joints' lowered knots move it).
          for (std::size_t p = 0; per_span >= 64 && p < pieces; ++p) {
            std::vector<double> own(count, 0.0);
            std::vector<double> joined(count, 0.0);
            for (int k = 0; k < per_span; ++k) {
              const double x =
                  breaks[p].x + (breaks[p + 1].x - breaks[p].x) * (static_cast<double>(k) + 0.5) / per_span;
              bends_at(x, exact);
              for (std::size_t t = 0; t < count; ++t) {
                own[t] = std::max(own[t], gp_Vec(fitted[t][p]->Value(x).XYZ()).Subtracted(exact[t]).Magnitude());
                joined[t] = std::max(joined[t], gp_Vec(bends[t]->Value(x).XYZ()).Subtracted(exact[t]).Magnitude());
              }
            }
            for (std::size_t t = 0; t < count; ++t) {
              if (std::max(own[t], joined[t]) > 0.1 * allowed) {
                notes.push_back(bends_line("  piece %zu [%.9g, %.9g] bend %zu: own %.3g joined %.3g", p,
                                           breaks[p].x, breaks[p + 1].x, t + 1, own[t], joined[t]));
              }
            }
          }
        }
        if (worst <= allowed) {
          if (tracing) {
            std::fprintf(stderr, "%s\n", notes.back().c_str());
          }
          return largest;
        }
        if (per_span >= 128) {
          if (tracing) {
            // How rough the distance is at the worst place: its fourth
            // differences at steps of 1e-2 to 1e-6 of the loft's length (a
            // smooth distance gives about step^4 times its fourth
            // derivative, noise about 16 times its own size).
            for (const double share : {1.0e-2, 1.0e-3, 1.0e-4, 1.0e-5, 1.0e-6}) {
              const double h = share * (v.back() - v.front());
              const gp_Vec fourth = distance(worst_rail, worst_x - 2 * h) -
                                    distance(worst_rail, worst_x - h) * 4.0 + distance(worst_rail, worst_x) * 6.0 -
                                    distance(worst_rail, worst_x + h) * 4.0 + distance(worst_rail, worst_x + 2 * h);
              notes.push_back(bends_line("  fourth difference at step %.3g: %.3g mm", h, fourth.Magnitude()));
            }
            for (const std::string& note : notes) {
              std::fprintf(stderr, "%s\n", note.c_str());
            }
          }
          throw std::runtime_error(
              not_followed(rails, worst_rail, lengths[worst_rail](worst_x), worst_x, v,
                           "the bend towards it could not be fitted within " + distance_words(allowed) + " mm: " +
                               distance_words(worst) + " mm off"));
        }
      }
    };
    // Rails within half the sewing distance of the loft lie on it already
    // (as straight rails on a ruled loft do).
    const double still = std::max(kSewing / 2, 1.0e-9 * size);
    rail_targets();
    t_loft_step = "fitting the rails' bends";
    // (That fit is of the rails and the points all the sections share. An end
    // condition's takeoff at a point only some of them share is taken back
    // too, however still the rails, mitcad#7066; and a side between two held
    // points runs on through the sections, mitcad#7072.)
    if (fit_bends() > still || (conditioned && !part_lines.empty()) || held_sides) {
      // The bends are polynomial: so must the surfaces be.
      bool rebuilt = false;
      if (std::any_of(surfaces.begin(), surfaces.end(),
                      [](const Surface& s) { return s->IsURational() || s->IsVRational(); })) {
        t_loft_step = "building the polynomial surfaces through the sections";
        surfaces = skin_surfaces(matched, sections, start, end, v, true, closed, railed, start_speeds,
                                 end_speeds, extra.crossing);
        rebuilt = true;
      }
      // With two rails or more (or a rail and a point the sections share,
      // mitcad#7061), the stretch's bends of the faces' rows of poles too,
      // all in one basis with the rails'.
      t_loft_step = "fitting the stretch between the rails";
      if (guides > 1) {
        stretch_targets();
        fit_bends();
      } else if (rebuilt) {
        fit_bends();
      }
      t_loft_step = "adding the bends to the surfaces";
      const int vpoles = bends.front()->NbPoles();
      for (std::size_t j = 0; j < edge_count; ++j) {
        Surface bend;
        if (rows.empty()) {
          // One rail: all of its bend all across the face (a cubic across
          // it with every pole the bend).
          NCollection_Array1<double> uknots(1, 2);
          NCollection_Array1<int> umults(1, 2);
          uknots(1) = surfaces[j]->UKnot(1);
          umults(1) = 4;
          uknots(2) = surfaces[j]->UKnot(surfaces[j]->NbUKnots());
          umults(2) = 4;
          const Curve& only = bends[spans.front().pairs[j].first];
          NCollection_Array2<gp_Pnt> net(1, 4, 1, vpoles);
          for (int k = 1; k <= 4; ++k) {
            for (int l = 1; l <= vpoles; ++l) {
              net(k, l) = only->Pole(l);
            }
          }
          bend = new Geom_BSplineSurface(net, uknots, only->Knots(), umults, only->Multiplicities(), 3,
                                         only->Degree());
        } else {
          // The stretch: across the face in its own basis, each row of
          // poles its row's bend.
          const Surface& face = surfaces[j];
          const std::vector<std::size_t>& across = rows[j];
          if (static_cast<int>(across.size()) != face->NbUPoles()) {
            throw std::runtime_error("the loft could not be stretched between its rails");
          }
          NCollection_Array2<gp_Pnt> net(1, face->NbUPoles(), 1, vpoles);
          for (int k = 1; k <= face->NbUPoles(); ++k) {
            const Curve& row = bends[across[static_cast<std::size_t>(k) - 1]];
            for (int l = 1; l <= vpoles; ++l) {
              net(k, l) = row->Pole(l);
            }
          }
          bend = new Geom_BSplineSurface(net, face->UKnots(), bends.front()->Knots(), face->UMultiplicities(),
                                         bends.front()->Multiplicities(), face->UDegree(), bends.front()->Degree());
        }
        surfaces[j] = added(surfaces[j], bend);
      }
      // The blend between neighbouring sections (mitcad#2533) has a knot of
      // full multiplicity at each inner section, where the bent surface runs
      // on with one tangent (the blend still there, each bend with its
      // rail's tangent): lowered once, so that the surface is C1 by its knots
      // too (the kernel's offset, a Thicken or Shell, refuses C0 surfaces).
      // Where a rail turns a corner the knot cannot be lowered and stays.
      // (mitcad#5670) Lowered within the distance the bends are fitted to
      // (`allowed`): each bend is smooth through the section, its fit only
      // within that of it, so the bent surface runs on there with one
      // tangent within the fit too. Within the kernel's confusion distance
      // (1e-7 mm) the knot stayed on the loft through three closed splines
      // along four rails, 247 mm across (it comes out within 1e-5 mm), and
      // the kernel's offset refused every side face (BRepOffset_C0Geometry).
      // So only on a loft whose pieces were eased (ease_rail_seams), whose
      // faces are to be one surface; any other loft keeps its faces as they
      // were (a bottle lofted through four sections along two rails, then
      // shelled, took some 45 s longer to rebuild with this branch's loft
      // changes applied to it).
      if (blended_along) {
        const double lowered_within = pieces_eased ? allowed : Precision::Confusion();
        for (Surface& surface : surfaces) {
          const int degree = surface->VDegree();
          for (int k = surface->FirstVKnotIndex() + 1; k < surface->LastVKnotIndex(); ++k) {
            if (surface->VMultiplicity(k) < degree || cut_at(surface->VKnot(k))) {
              continue;
            }
            const Surface trial = Handle(Geom_BSplineSurface)::DownCast(surface->Copy());
            if (trial->RemoveVKnot(k, degree - 1, lowered_within)) {
              surface = trial;
            }
          }
        }
      }
      // The rails lie on the faces (also on either side of each break,
      // where the bends turn).
      std::vector<double> checks;
      for (int k = 0; k <= 64; ++k) {
        checks.push_back(v.front() + (v.back() - v.front()) * k / 64);
      }
      for (std::size_t b = 0; b + 1 < breaks.size(); ++b) {
        const double gap = breaks[b + 1].x - breaks[b].x;
        checks.push_back(breaks[b].x + 0.01 * gap);
        checks.push_back(breaks[b + 1].x - 0.01 * gap);
      }
      const double most = std::max(10 * kSewing, 1.0e-6 * size);
      for (std::size_t r = 0; r < rails.size(); ++r) {
        for (const double x : checks) {
          const double off = distance(r, x).Magnitude();
          if (off > most) {
            throw std::runtime_error(not_followed(rails, r, lengths[r](x), x, v,
                                                  "it lies " + distance_words(off) +
                                                      " mm off the loft (the most allowed is " +
                                                      distance_words(most) + " mm)"));
          }
        }
      }
    }
    // (mitcad#5697) Tangent across each rail where the sections run on
    // smoothly through it; the rails' lines themselves stay as they are.
    std::vector<LineCrease> creases;
    t_loft_step = "making the faces tangent across the rails";
    // (mitcad#7066) The faces whose guides change at an inner section.
    std::vector<bool> changing(edge_count, false);
    for (std::size_t j = 0; j < edge_count; ++j) {
      for (std::size_t s = 1; s < spans.size(); ++s) {
        changing[j] = changing[j] || spans[s].pairs[j] != spans[s - 1].pairs[j];
      }
    }
    rails_tangent = tangent_across_rails(surfaces, matched, rails, v, open, start.kind != LoftEnd::Kind::Free,
                                         end.kind != LoftEnd::Kind::Free, changing, creases);
    for (std::size_t k = 0; tracing_rails && k < creases.size(); ++k) {
      const LineCrease& c = creases[k];
      std::fprintf(stderr, "%s\n",
                   bends_line("rail %zu between faces %zu and %zu (%s): crease %.3g rad unbent, %.3g bent, %.3g "
                              "turned",
                              c.line.rail + 1, c.line.before + 1, c.line.after + 1,
                              c.smooth ? "smooth sections" : "a corner of a section",
                              k < unbent.size() ? unbent[k] : -1.0, c.before, c.after)
                       .c_str());
    }
    // (mitcad#7061) The lines of the points the sections share within the
    // sewing distance: each that point exactly on the faces beside it.
    const auto hold = [&](std::size_t line, const gp_Pnt& place, double from, double to) {
      if (line < edge_count) {
        hold_line(surfaces[line], false, place, from, to);
      }
      if (!open || line > 0) {
        hold_line(surfaces[(line + edge_count - 1) % edge_count], true, place, from, to);
      }
    };
    for (const std::size_t line : shared_lines) {
      const gp_Pnt place = line_point(matched.front(), line);
      if (std::any_of(matched.begin(), matched.end(),
                      [&](const Matched& m) { return line_point(m, line).Distance(place) > kSewing; })) {
        continue;
      }
      hold(line, place, v.front(), v.back());
    }
    // (mitcad#7066) So those only some sections share, over their spans.
    for (const PartLine& part : part_lines) {
      for (std::size_t s = 0; s < part.held.size(); ++s) {
        const gp_Pnt place = line_point(matched[s], part.line);
        if (part.held[s] && line_point(matched[s + 1], part.line).Distance(place) <= kSewing) {
          hold(part.line, place, v[s], v[s + 1]);
        }
      }
    }
  }
  // (mitcad#5670) Faces tangent along the smooth lines between them as
  // pieces of one surface per chain of them (joined_sides); where the blend
  // between neighbouring sections left a knot of full multiplicity on one
  // face and not on the next, the joined surface gets it lowered too.
  bool rail_joined = false;
  // (Traced) each surface: its ranges, degrees, poles, and the knots inside
  // it at which it is continuous in position only by its knots.
  const auto trace_surfaces = [&](const char* when) {
    if (!tracing_loft_sides()) {
      return;
    }
    // The least of these distances (mm) within which the knot comes out
    // once less than the degree.
    const auto within = [](const Surface& s, bool along_u, int k) {
      for (const double tolerance : {1.0e-7, 1.0e-6, 1.0e-5, 1.0e-4, 1.0e-3, 1.0e-2}) {
        const Surface trial = Handle(Geom_BSplineSurface)::DownCast(s->Copy());
        const int degree = along_u ? s->UDegree() : s->VDegree();
        if (along_u ? trial->RemoveUKnot(k, degree - 1, tolerance) : trial->RemoveVKnot(k, degree - 1, tolerance)) {
          char words[32];
          std::snprintf(words, sizeof words, " (out within %.0e)", tolerance);
          return std::string(words);
        }
      }
      return std::string(" (not out within 1e-2)");
    };
    for (std::size_t j = 0; j < surfaces.size(); ++j) {
      const Surface& s = surfaces[j];
      std::string creases;
      for (int k = s->FirstUKnotIndex() + (s->IsUPeriodic() ? 0 : 1); k < s->LastUKnotIndex(); ++k) {
        if (s->UMultiplicity(k) >= s->UDegree()) {
          creases += " u=" + std::to_string(s->UKnot(k)) + "x" + std::to_string(s->UMultiplicity(k)) +
                     within(s, true, k);
        }
      }
      for (int k = s->FirstVKnotIndex() + 1; k < s->LastVKnotIndex(); ++k) {
        if (s->VMultiplicity(k) >= s->VDegree()) {
          creases += " v=" + std::to_string(s->VKnot(k)) + "x" + std::to_string(s->VMultiplicity(k)) +
                     within(s, false, k);
        }
      }
      sides_trace("%s, surface %zu: U %.9g..%.9g%s, V %.9g..%.9g, degrees %d, %d, %d x %d poles, %s; C0 knots:%s",
                  when, j, s->UKnot(1), s->UKnot(s->NbUKnots()), s->IsUPeriodic() ? " periodic" : "", s->VKnot(1),
                  s->VKnot(s->NbVKnots()), s->UDegree(), s->VDegree(), s->NbUPoles(), s->NbVPoles(),
                  s->Continuity() == GeomAbs_C0 ? "C0" : "C1 or more", creases.empty() ? " none" : creases.c_str());
    }
  };
  if (!smooth_lines.empty()) {
    trace_surfaces("before joining");
  }
  if (!smooth_lines.empty() && !chains) {
    // (Not across a line only some sections have at one point: a part of the
    // faces beside it ends there in that point, mitcad#7066.)
    std::vector<bool> joining = smooth_lines;
    for (const PartLine& part : part_lines) {
      if (part.line < joining.size()) {
        joining[part.line] = false;
      }
    }
    chains = joined_sides(surfaces, joining);
    rail_joined = chains.has_value();
    if (rail_joined && blended_along) {
      for (Surface& surface : surfaces) {
        const int degree = surface->VDegree();
        for (int k = surface->FirstVKnotIndex() + 1; k < surface->LastVKnotIndex(); ++k) {
          if (surface->VMultiplicity(k) < degree || cut_at(surface->VKnot(k))) {
            continue;
          }
          const Surface trial = Handle(Geom_BSplineSurface)::DownCast(surface->Copy());
          // Within the bends' fit, as each face's above.
          if (trial->RemoveVKnot(k, degree - 1, 1.0e-7 * std::max(1.0, size))) {
            surface = trial;
          }
        }
      }
    }
  }

  // One surface all round the sections (a chain round the whole section,
  // mitcad#2141; one closed edge per section, as merged tangent edges are,
  // mitcad#2271): periodic where it closes smoothly.
  const bool one_round = !open && surfaces.size() == 1 && (chains ? chains->round : edge_count == 1);
  if (one_round) {
    surfaces.front() = smooth_where_c2(periodic_where_closed(surfaces.front()));
  }
  if (!smooth_lines.empty() && tracing_loft_sides()) {
    const auto smooth_count =
        static_cast<std::size_t>(std::count(smooth_lines.begin(), smooth_lines.end(), true));
    sides_trace("%zu of %zu lines smooth; faces %s, %zu surfaces, %s", smooth_count, smooth_lines.size(),
                rail_joined ? "joined" : "not joined", surfaces.size(),
                one_round ? "one round the sections" : "not one round the sections");
    if (one_round && !surfaces.front()->IsUPeriodic()) {
      // Where it would close: its first and last rows, and the derivatives
      // there.
      const Surface& s = surfaces.front();
      double apart = 0.0;
      for (int l = 1; l <= s->NbVPoles(); ++l) {
        apart = std::max(apart, s->Pole(1, l).Distance(s->Pole(s->NbUPoles(), l)));
      }
      double derivatives = 0.0;
      double ratio = 1.0;
      for (int k = 0; k <= 16; ++k) {
        const double row_v = s->VKnot(1) + (s->VKnot(s->NbVKnots()) - s->VKnot(1)) * k / 16;
        gp_Pnt p;
        gp_Vec u0;
        gp_Vec u1;
        gp_Vec dv;
        s->D1(s->UKnot(1), row_v, p, u0, dv);
        s->D1(s->UKnot(s->NbUKnots()), row_v, p, u1, dv);
        if ((u0 - u1).Magnitude() > derivatives) {
          derivatives = (u0 - u1).Magnitude();
          ratio = u1.Magnitude() > 0.0 ? u0.Magnitude() / u1.Magnitude() : 0.0;
        }
      }
      sides_trace("not periodic: the first and last rows of poles %.3g mm apart, the derivatives there up to %.3g "
                  "apart (lengths %.9g to 1)",
                  apart, derivatives, ratio);
    }
    trace_surfaces("the faces'");
  }

  // (mitcad#6198) The finished faces along rails cross the sections asked
  // for at right angles: each face's normal there square to the section's.
  if (railed) {
    for (std::size_t i = 1; i + 1 < count; ++i) {
      if (i >= extra.crossing.size() || !extra.crossing[i]) {
        continue;
      }
      if (crossing_lean(surfaces, v[i], *extra.crossing[i]) > kCrossingAngle) {
        throw std::runtime_error("the loft along its rails could not be made to cross " +
                                 place_words(i, count, solid ? "profile" : "section") + " at right angles");
      }
    }
  }

  // The faces, sewn with the caps.
  std::vector<std::string> names(edge_count);
  const auto named_section = std::find_if(matched.begin(), matched.end(), [](const Matched& m) { return !m.point; });
  for (std::size_t j = 0; j < edge_count; ++j) {
    for (const auto& [edge, name] : named.edges) {
      if (edge.IsSame(named_section->origins[j])) {
        names[j] = name;
      }
    }
  }
  t_loft_step = "building and sewing the faces";
  BRepBuilderAPI_Sewing sewing(kSewing);
  std::vector<std::pair<TopoDS_Face, NameList>> faces;
  // Keep Opening (mitcad#5928): the sections' walls.
  const bool walls = sections.front().walls;
  // The sides' faces: every edge's over every part of the loft (one part, but
  // where sections share a point or an edge only with some others,
  // mitcad#7066).
  std::vector<std::pair<std::size_t, std::size_t>> sides; // the edge, the part
  for (std::size_t j = 0; j < edge_count; ++j) {
    for (std::size_t p = 0; p < parts.size(); ++p) {
      // An edge the sections share (two faces turned about it): its side is
      // that edge alone, no face; the caps are sewn along it.
      if (!along_shared_edge[j][parts[p].first] && !(walls && !chains && collapsed(surfaces[j]))) {
        sides.emplace_back(j, p);
      }
    }
  }
  const auto part_of = [&](const Surface& whole, std::size_t p) {
    return parts.size() == 1 ? whole : along_part(whole, v[parts[p].first], v[parts[p].second]);
  };
  for (const auto& [j, p] : sides) {
    TopoDS_Face side;
    if (chains) {
      // Its range of its chain's surface, on a copy of that surface (faces
      // on one surface object would take their common edges for seams).
      const Surface surface = part_of(surfaces[chains->chain_of[j]], p);
      double u0 = 0.0;
      double u1 = 0.0;
      double v0 = 0.0;
      double v1 = 0.0;
      surface->Bounds(u0, u1, v0, v1);
      const auto [from, to] = chains->range[j];
      BRepBuilderAPI_MakeFace piece(Handle(Geom_BSplineSurface)::DownCast(surface->Copy()), std::max(from, u0),
                                    std::min(to, u1), v0, v1, 1.0e-7);
      if (!piece.IsDone()) {
        throw std::runtime_error("a side face of the loft could not be built");
      }
      side = piece.Face();
    } else {
      BRepBuilderAPI_MakeFace face(part_of(surfaces[j], p), 1.0e-7);
      if (!face.IsDone()) {
        throw std::runtime_error("a side face of the loft could not be built");
      }
      side = face.Face();
    }
    faces.emplace_back(side, names[j].empty() ? NameList{} : NameList{names[j]});
  }
  for (const auto& [index, caps] : {std::pair<std::size_t, const NameList*>{0, &first}, {count - 1, &last}}) {
    // A closed loft and a surface loft have no caps.
    if (sections[index].point || closed || !solid) {
      continue;
    }
    BRepBuilderAPI_MakeFace cap(section_wires[index], true);
    if (cap.IsDone()) {
      faces.emplace_back(cap.Face(), *caps);
    } else if (!sections[index].face.IsNull() && !walls) {
      // (Not for Keep Opening's lofts, mitcad#5928: the opening's section
      // is the face's hole, not its outer boundary.)
      faces.emplace_back(without_holes(sections[index].face), *caps);
    } else {
      throw std::runtime_error("a cap of the loft could not be built");
    }
  }
  for (const auto& [face, face_names] : faces) {
    sewing.Add(face);
  }
  detail::interruptible([&](const Message_ProgressRange& range) { sewing.Perform(range); });
  const TopoDS_Shape sewn_shape = solid ? oriented_solid(sewing.SewedShape(), "the loft") : sewing.SewedShape();
  if (seams_only || one_round || rail_joined) {
    // The faces tangent along their lines (and a side all round the
    // sections along its seam) are marked so, as OCCT's through-sections
    // marks its own (the offsets take such edges as smooth all along).
    BRepLib::EncodeRegularity(sewn_shape, 1.0e-8);
  }
  if (rails_tangent || parts.size() > 1) {
    // (mitcad#5697) So the faces made tangent across their rails, where
    // they are within kTangentSeam all along; and a side's parts, which run
    // on with one tangent plane where the loft was cut (mitcad#7066).
    BRepLib::EncodeRegularity(sewn_shape, kTangentSeam);
  }
  FaceNamer namer(sewn_shape);
  for (const auto& [face, face_names] : faces) {
    const TopoDS_Shape sewn = sewing.IsModified(face) ? sewing.Modified(face) : face;
    for (const std::string& name : face_names) {
      namer.add(sewn, name);
    }
  }
  return namer.shape();
}

} // namespace

ShapePtr skinned_loft(const std::vector<SkinSection>& sections, const LoftEnd& start, const LoftEnd& end,
                      const std::vector<Path>& rail_paths, const NamedWire& named, const NameList& first,
                      const NameList& last, bool closed, bool solid, bool seams_only, bool matched_already,
                      bool reverse_pairing, const SkinExtra& extra) {
  t_loft_step = "starting";
  try {
    return skinned_loft_steps(sections, start, end, rail_paths, named, first, last, closed, solid, seams_only,
                              matched_already, reverse_pairing, extra);
  } catch (const Standard_Failure& failure) {
    // (mitcad#5672) Which step the kernel's error came from.
    if (!rail_paths.empty() && tracing_loft_bends()) {
      std::fprintf(stderr, "%s\n",
                   bends_line("the kernel failed while %s: %s", t_loft_step, failure.what()).c_str());
    }
    throw;
  }
}

PointMatched matched_at_points(const std::vector<SkinSection>& sections, const NamedWire& named,
                               const SkinExtra& extra, bool solid) {
  AtPoints at_points = match_at_points(sections, extra, solid, false);
  PointMatched result;
  for (std::size_t i = 0; i < sections.size(); ++i) {
    result.sections.push_back(sections[i].point ? sections[i].shape : TopoDS_Shape(at_points.wires[i]));
  }
  for (std::size_t i = 0; i < sections.size(); ++i) {
    const Matched& m = at_points.matched[i];
    if (m.point) {
      continue;
    }
    // The first section that is not a point names the faces.
    result.named.wire = at_points.wires[i];
    for (std::size_t k = 0; k < m.edges.size(); ++k) {
      for (const auto& [edge, name] : named.edges) {
        if (edge.IsSame(m.origins[k])) {
          result.named.edges.emplace_back(m.edges[k], name);
        }
      }
    }
    break;
  }
  return result;
}

bool periodic_closed_sides(const TopoDS_Shape& loft) {
  bool changed = false;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(loft, TopAbs_FACE, faces);
  BRep_Builder builder;
  for (int i = 1; i <= faces.Extent(); ++i) {
    const TopoDS_Face face = TopoDS::Face(faces(i).Oriented(TopAbs_FORWARD));
    TopLoc_Location location;
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
    const Surface spline = Handle(Geom_BSplineSurface)::DownCast(surface);
    if (spline.IsNull() || spline->IsUPeriodic()) {
      continue;
    }
    const Surface periodic = periodic_where_closed(spline);
    if (periodic == spline) {
      continue;
    }
    // The edges' curves on the face, each with the curve of its other
    // side where it is the seam, carried over to the periodic surface (the
    // same parameters: making it periodic keeps them).
    struct OnFace {
      TopoDS_Edge edge;
      occ::handle<Geom2d_Curve> forward;
      occ::handle<Geom2d_Curve> reversed;
    };
    std::vector<OnFace> curves;
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
    TopExp::MapShapes(face, TopAbs_EDGE, edges);
    bool complete = true;
    for (int e = 1; e <= edges.Extent(); ++e) {
      OnFace on;
      on.edge = TopoDS::Edge(edges(e).Oriented(TopAbs_FORWARD));
      double first = 0.0;
      double last = 0.0;
      on.forward = BRep_Tool::CurveOnSurface(on.edge, face, first, last);
      if (BRep_Tool::IsClosed(on.edge, face)) {
        on.reversed =
            BRep_Tool::CurveOnSurface(TopoDS::Edge(on.edge.Oriented(TopAbs_REVERSED)), face, first, last);
      }
      complete = complete && !on.forward.IsNull();
      curves.push_back(on);
    }
    if (!complete) {
      continue;
    }
    // Within the 1e-6 mm periodic_where_closed may move the surface where
    // it closes.
    const double tolerance = std::max(BRep_Tool::Tolerance(face), 1.0e-6);
    builder.UpdateFace(face, periodic, location, tolerance);
    for (const OnFace& on : curves) {
      const double edge_tolerance = std::max(BRep_Tool::Tolerance(on.edge), 1.0e-6);
      // Off the old surface, onto the new one.
      builder.UpdateEdge(on.edge, occ::handle<Geom2d_Curve>(), surface, location, edge_tolerance);
      if (on.reversed.IsNull()) {
        builder.UpdateEdge(on.edge, on.forward, face, edge_tolerance);
      } else {
        builder.UpdateEdge(on.edge, on.forward, on.reversed, face, edge_tolerance);
      }
    }
    changed = true;
  }
  if (changed) {
    // The seam's smoothness, on the new surface (the offsets take it as
    // smooth all along).
    BRepLib::EncodeRegularity(loft, 1.0e-8);
  }
  return changed;
}

std::vector<bool> turned_sections(const std::vector<SkinSection>& sections) {
  // As match_along_rails turns them.
  const double tolerance = sections_tolerance(sections_size(sections));
  std::vector<bool> turned(sections.size(), false);
  std::vector<Curve> before;
  gp_Pnt before_centre;
  for (std::size_t i = 0; i < sections.size(); ++i) {
    if (sections[i].point) {
      continue;
    }
    std::vector<Curve> curves;
    for (const TopoDS_Edge& edge : wire_edges(TopoDS::Wire(sections[i].shape))) {
      curves.push_back(edge_curve(edge));
    }
    const gp_Pnt centre = centre_of(sections[i].shape);
    if (!before.empty() && !same_way_round(before, before_centre, curves, centre, tolerance)) {
      turned[i] = true;
      std::reverse(curves.begin(), curves.end());
      for (Curve& curve : curves) {
        curve->Reverse();
      }
    }
    before = std::move(curves);
    before_centre = centre;
  }
  return turned;
}

bool kernel_matches(const std::vector<SkinSection>& sections) {
  NCollection_Sequence<TopoDS_Shape> wires;
  for (const SkinSection& section : sections) {
    if (section.point) {
      wires.Append(point_wire(TopoDS::Vertex(section.shape)));
    } else {
      wires.Append(section.shape);
    }
  }
  try {
    BRepFill_CompatibleWires compatible(wires);
    compatible.Perform();
    if (!compatible.IsDone()) {
      return false;
    }
    std::optional<std::size_t> edges;
    for (std::size_t i = 0; i < sections.size(); ++i) {
      if (sections[i].point) {
        continue;
      }
      const std::size_t here = wire_edges(TopoDS::Wire(compatible.Shape().Value(static_cast<int>(i) + 1))).size();
      if (here == 0 || (edges && *edges != here)) {
        return false;
      }
      edges = here;
    }
    return true;
  } catch (const Standard_Failure&) {
    return false;
  }
}

std::string section_words(std::size_t i, std::size_t count, const std::string& noun) {
  return place_words(i, count, noun);
}

} // namespace mitcad::geometry::detail
