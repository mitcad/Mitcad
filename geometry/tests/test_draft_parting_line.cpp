// SPDX-License-Identifier: MIT
// Draft from a parting line (mitcad#4618), the reported shape rebuilt from
// its description: a round body (a cylinder of radius 15, 30 high) whose
// side is split by a wavy sheet (z = 15 + 2 sin(2 pi x / 40), swept along y,
// as Split Face splits it with a sketch spline projected along a
// direction), a curved parting line that lies in no plane. The side's
// upper piece drafted 5 degrees from it, pulled up along +z: a valid solid
// that keeps the piece's name, its face making the draft angle with the
// pull direction at the parting line, the material removed what the
// rulings leaning in from the line take (integrated round the side, within
// a few percent: the line's slope leans them a little further).
// Other Side drafts the lower piece, which then widens
// downwards (material added). A draft about fixed edges still refuses the
// curved edge, as before.
//
// The straight case against the draft about fixed edges (mitcad#2834): a
// box's front drafted from its top edge (Other Side: the front lies below
// it) gives the fixed-edges draft's body, by the draft about the edge and
// by the drafted surface the curved case builds; the front from its top
// edge and the back from its bottom edge, the faces given, as the
// fixed-edges draft of both. A parting line edge with no face on the
// drafted side is refused in words.
//
// Two-sided drafts and Tangent Chain with the faces given (mitcad#4819),
// one face given where both faces beside a curved edge fall away from it
// (mitcad#5808), a barrel drafted from its widest circle and a bore from its
// middle one (mitcad#7003), and a pocket's three walls that meet at sharp
// corners drafted at once from its rim (mitcad#6032): see their tests below.

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <set>
#include <sstream>
#include <string>
#include <tuple>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepLProp_SLProps.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_PointsToBSpline.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "../src/parting_draft.hpp"
#include "../src/shell_cavity.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/revolve.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/split.hpp"
#include "mitcad/geometry/tool.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

const double kAngle = 5.0 * kPi / 180.0;
const double kRadius = 15.0;
const double kHeight = 30.0;
// The same body built two ways, of a box 40 x 20 and 10 or 30 high: 1e-6 mm
// over its faces, as a part of its volume.
const double kSameVolume = 2.0e-7;

// The faces a name (or its pieces) finds.
std::size_t count_named(const Shape& shape, const std::string& name) { return shape.find_faces(name).size(); }

double centre_z(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.CentreOfMass().Z();
}

ShapePtr primitive_of(PrimitiveKind kind, double a, double b, double c) {
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.kind = kind;
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return primitive(spec);
}

gp_Pln xy() { return gp_Pln(gp_Ax3(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0))); }

// The parting line's height over the point (x, y) of the side.
double parting_height(double x) { return 15.0 + 2.0 * std::sin(2.0 * kPi * x / 40.0); }

// The round body with its side split along the wavy sheet (Split Face F2):
// its pieces "F1:side0#0" and "#1".
ShapePtr split_round() {
  NCollection_Array1<gp_Pnt> points(1, 41);
  for (int i = 0; i < 41; ++i) {
    const double x = -20.0 + i;
    points.SetValue(i + 1, gp_Pnt(x, -20.0, parting_height(x)));
  }
  const GeomAPI_PointsToBSpline fit(points, 3, 8, GeomAbs_C2, 1.0e-7);
  const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(fit.Curve()).Edge();
  const TopoDS_Shape sheet = BRepPrimAPI_MakePrism(edge, gp_Vec(0.0, 40.0, 0.0)).Shape();
  std::vector<Shape::NamedFace> named;
  for (TopExp_Explorer f(sheet, TopAbs_FACE); f.More(); f.Next()) {
    named.push_back({f.Current(), {"F9:sheet"}});
  }
  const ShapePtr tool = std::make_shared<Shape>(sheet, named);
  return split_faces("F2", *primitive_of(PrimitiveKind::Cylinder, kRadius, 0.0, kHeight), {"F1:side0"},
                     Tool::of_body(tool));
}

// The piece of the split side above the parting line, and the one below.
std::pair<std::string, std::string> pieces(const Shape& body) {
  const std::vector<int> a = body.find_faces("F1:side0#0");
  const std::vector<int> b = body.find_faces("F1:side0#1");
  CHECK(a.size() == 1 && b.size() == 1);
  if (a.size() != 1 || b.size() != 1) {
    return {"F1:side0#0", "F1:side0#1"};
  }
  return centre_z(body.face(a.front())) > centre_z(body.face(b.front()))
             ? std::make_pair(std::string("F1:side0#0"), std::string("F1:side0#1"))
             : std::make_pair(std::string("F1:side0#1"), std::string("F1:side0#0"));
}

DraftSpec parting_spec(double angle) {
  DraftSpec spec;
  spec.plane = Tool::of_plane(xy());
  spec.angle = angle;
  spec.parting_edges = {make_edge_name("F1:side0#0", "F1:side0#1")};
  return spec;
}

// What the rulings leaning in from the parting line by `angle` take from
// the side above it: per unit of arc, R t h^2 / 2 - t^2 h^3 / 6 (t the
// angle's tangent, h the height above the line), round the side.
double removed_above(double angle) {
  const double t = std::tan(angle);
  double removed = 0.0;
  const int steps = 3600;
  for (int i = 0; i < steps; ++i) {
    const double theta = 2.0 * kPi * (i + 0.5) / steps;
    const double h = kHeight - parting_height(kRadius * std::cos(theta));
    removed += (kRadius * t * h * h / 2.0 - t * t * h * h * h / 6.0) * (2.0 * kPi / steps);
  }
  return removed;
}

// The same below the parting line, the rulings leaning in going down
// (a two-sided draft's other side, mitcad#4819).
double removed_below(double angle) {
  const double t = std::tan(angle);
  double removed = 0.0;
  const int steps = 3600;
  for (int i = 0; i < steps; ++i) {
    const double theta = 2.0 * kPi * (i + 0.5) / steps;
    const double h = parting_height(kRadius * std::cos(theta));
    removed += (kRadius * t * h * h / 2.0 - t * t * h * h * h / 6.0) * (2.0 * kPi / steps);
  }
  return removed;
}

// The largest difference between the sine of the angle the drafted face
// makes with the pull direction (+z) and the angle's, at points along the
// parting line (the edges between the two pieces).
double angle_off_at_parting_line(const Shape& body, const std::string& upper, double angle) {
  const std::vector<int> faces = body.find_faces(upper);
  if (faces.size() != 1) {
    return 1.0;
  }
  const TopoDS_Face& face = body.face(faces.front());
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  double worst = 0.0;
  for (const int e : body.find_edges(make_edge_name("F1:side0#0", "F1:side0#1"))) {
    const BRepAdaptor_Curve curve(body.edge(e));
    for (const double s : {0.1, 0.3, 0.5, 0.7, 0.9}) {
      const gp_Pnt p = curve.Value(curve.FirstParameter() + s * (curve.LastParameter() - curve.FirstParameter()));
      GeomAPI_ProjectPointOnSurf projection(p, surface);
      if (projection.NbPoints() == 0) {
        return 1.0;
      }
      double u = 0.0;
      double v = 0.0;
      projection.LowerDistanceParameters(u, v);
      const BRepAdaptor_Surface adaptor(face);
      BRepLProp_SLProps props(adaptor, u, v, 1, 1.0e-9);
      if (!props.IsNormalDefined()) {
        return 1.0;
      }
      gp_Dir normal = props.Normal();
      if (face.Orientation() == TopAbs_REVERSED) {
        normal.Reverse();
      }
      worst = std::max(worst, std::abs(normal.Z() - std::sin(angle)));
    }
  }
  return worst;
}

// The faces a draft from a parting line pulled up drafts, with their
// parting edges and sides, in an order of their own. The draft reads
// `faces` and `other_side` only for this list, so equal lists give the same
// draft (test_tangent_chain_with_faces_given builds such a pair).
std::set<std::tuple<int, std::vector<int>, bool>> chosen(const Shape& body, const DraftSpec& spec) {
  std::set<std::tuple<int, std::vector<int>, bool>> faces;
  for (detail::PartingFace face : detail::parting_faces(body, spec, gp_Dir(0.0, 0.0, 1.0))) {
    std::sort(face.edges.begin(), face.edges.end());
    faces.emplace(face.face, face.edges, face.other);
  }
  CHECK(!faces.empty());
  return faces;
}

void test_curved_parting_line() {
  const ShapePtr body = split_round();
  const auto [upper, lower] = pieces(*body);
  const double before = volume(*body);
  ShapePtr drafted;
  std::vector<std::string> trace;
  {
    const detail::ShellTraceCapture capture;
    drafted = draft("F3", *body, parting_spec(kAngle));
    trace = capture.lines();
  }
  // No cell here is thin (the one taken away has 910 mm3): none is integrated
  // precisely, which took seconds, most of them for the space round the
  // others (mitcad#7417: their size was taken from their surfaces' poles).
  const auto precisely = [](const std::string& line) {
    return line.find("step region: a thin cell's volume: ") != std::string::npos;
  };
  const bool none_precisely = std::none_of(trace.begin(), trace.end(), precisely);
  CHECK(none_precisely);
  for (const std::string& line : trace) {
    if (line.rfind("step ", 0) == 0 ? line.find(": begins") == std::string::npos : !none_precisely) {
      std::printf("curved: %s\n", line.c_str());
    }
  }
  CHECK(BRepCheck_Analyzer(drafted->occt()).IsValid());
  CHECK(count_named(*drafted, upper) == 1);
  CHECK(count_named(*drafted, lower) == 1);
  CHECK(count_named(*drafted, "F1:top") == 1);
  const double removed = before - volume(*drafted);
  std::printf("curved: removed %.4f, expected about %.4f\n", removed, removed_above(kAngle));
  CHECK_NEAR_TOL(removed, removed_above(kAngle), 0.08);
  CHECK(angle_off_at_parting_line(*drafted, upper, kAngle) < 2.0e-3);
  // The parting line stays where it was: the lower piece is untouched.
  const std::vector<int> below_before = body->find_faces(lower);
  const std::vector<int> below_after = drafted->find_faces(lower);
  if (below_before.size() == 1 && below_after.size() == 1) {
    GProp_GProps a;
    GProp_GProps b;
    BRepGProp::SurfaceProperties(body->face(below_before.front()), a);
    BRepGProp::SurfaceProperties(drafted->face(below_after.front()), b);
    CHECK_NEAR_TOL(b.Mass(), a.Mass(), 1.0e-5);
  }

  // The other side: the lower piece leans out going down (the pull is up).
  DraftSpec other = parting_spec(kAngle);
  other.other_side = true;
  const ShapePtr widened = draft("F3", *body, other);
  CHECK(BRepCheck_Analyzer(widened->occt()).IsValid());
  CHECK(volume(*widened) > before);
  CHECK(count_named(*widened, lower) == 1);

  // The faces given: the same as the side picked by the pull.
  DraftSpec given = parting_spec(kAngle);
  given.faces = {upper};
  CHECK(chosen(*body, given) == chosen(*body, parting_spec(kAngle)));

  // A draft about fixed edges still takes straight edges only.
  DraftSpec fixed;
  fixed.plane = Tool::of_plane(xy());
  fixed.angle = kAngle;
  fixed.faces = {upper};
  fixed.fixed_edges = {make_edge_name("F1:side0#0", "F1:side0#1")};
  CHECK(throws_with([&] { draft("F3", *body, fixed); }, "must be straight"));
}

void test_straight_parting_line_as_fixed_edges() {
  const ShapePtr box = primitive_of(PrimitiveKind::Box, 40.0, 20.0, 30.0);
  const std::string front_top = make_edge_name("F1:side0", "F1:top");
  const std::string back_bottom = make_edge_name("F1:bottom", "F1:side2");
  DraftSpec fixed;
  fixed.plane = Tool::of_plane(xy());
  fixed.angle = kAngle;
  fixed.faces = {"F1:side0"};
  fixed.fixed_edges = {front_top};
  const double about_edges = volume(*draft("F5", *box, fixed));
  CHECK(about_edges > volume(*box));

  // The front lies below its top edge: Other Side.
  DraftSpec parting;
  parting.plane = Tool::of_plane(xy());
  parting.angle = kAngle;
  parting.parting_edges = {front_top};
  parting.other_side = true;
  const ShapePtr drafted = draft("F5", *box, parting);
  CHECK(BRepCheck_Analyzer(drafted->occt()).IsValid());
  CHECK_NEAR_TOL(volume(*drafted), about_edges, kSameVolume);
  CHECK(count_named(*drafted, "F1:side0") == 1);

  // The drafted surface the curved case builds gives the same body.
  const gp_Dir up(0.0, 0.0, 1.0);
  const std::vector<detail::PartingFace> faces = detail::parting_faces(*box, parting, up);
  CHECK(faces.size() == 1);
  const ShapePtr by_surface = detail::parting_draft_by_surfaces("F5", *box, faces, up, kAngle);
  CHECK(BRepCheck_Analyzer(by_surface->occt()).IsValid());
  CHECK_NEAR_TOL(volume(*by_surface), about_edges, 1.0e-6);
  CHECK(count_named(*by_surface, "F1:side0") == 1);

  // Two faces, on either side of their edges, given.
  DraftSpec both = parting;
  both.other_side = false;
  both.faces = {"F1:side0", "F1:side2"};
  both.parting_edges = {front_top, back_bottom};
  DraftSpec fixed_both = fixed;
  fixed_both.faces = {"F1:side0", "F1:side2"};
  fixed_both.fixed_edges = {front_top, back_bottom};
  CHECK_NEAR_TOL(volume(*draft("F5", *box, both)), volume(*draft("F5", *box, fixed_both)), kSameVolume);

  // No face beside the top edge on the pull side (the top runs square to
  // the pull direction, the front goes down from it).
  DraftSpec none = parting;
  none.other_side = false;
  CHECK(throws_with([&] { draft("F5", *box, none); }, "lies on the pull side of it"));
}

// Two-sided (mitcad#4819) on the curved case: the round body's upper piece
// drafted 5 degrees from the wavy parting line along the pull direction
// and its lower piece 3 degrees against it, each by the drafted surface:
// a valid solid keeping both pieces' names, each piece making its angle
// with the pull direction at the line (the lower one leaning down), the
// material removed what the rulings leaning in on each side take.
void test_two_sided_curved_parting_line() {
  const ShapePtr body = split_round();
  const auto [upper, lower] = pieces(*body);
  const double before = volume(*body);
  const double angle2 = 3.0 * kPi / 180.0;
  DraftSpec two = parting_spec(kAngle);
  two.angle2 = angle2;
  const ShapePtr drafted = draft("F3", *body, two);
  CHECK(BRepCheck_Analyzer(drafted->occt()).IsValid());
  CHECK(count_named(*drafted, upper) == 1);
  CHECK(count_named(*drafted, lower) == 1);
  CHECK(count_named(*drafted, "F1:top") == 1);
  CHECK(count_named(*drafted, "F1:bottom") == 1);
  const double removed = before - volume(*drafted);
  std::printf("two-sided curved: removed %.4f, expected about %.4f\n", removed,
              removed_above(kAngle) + removed_below(angle2));
  CHECK_NEAR_TOL(removed, removed_above(kAngle) + removed_below(angle2), 0.08);
  CHECK(angle_off_at_parting_line(*drafted, upper, kAngle) < 2.0e-3);
  CHECK(angle_off_at_parting_line(*drafted, lower, -angle2) < 2.0e-3);
}

// Tangent Chain with the faces given (mitcad#4819): a box 40 x 20 x 10 with
// one upright edge rounded (radius 5), its front drafted 5 degrees from its
// bottom edge. The parting line runs on round the rounding's bottom edge
// into the next side's, as it does with no faces given, and the three faces
// are drafted as one: the same body as without the faces, one face holding
// the front's and the next side's names, the material removed the wedge
// along the line, h^2 tan(angle) / 2 per unit of its length (the rounding's
// curve takes a little less).
void test_tangent_chain_with_faces_given() {
  const ShapePtr box = primitive_of(PrimitiveKind::Box, 40.0, 20.0, 10.0);
  std::string next;
  for (const char* side : {"F1:side1", "F1:side3"}) {
    if (!box->find_edges(make_edge_name("F1:side0", side)).empty()) {
      next = side;
      break;
    }
  }
  CHECK(!next.empty());
  if (next.empty()) {
    return;
  }
  const ShapePtr rounded = fillet("F2", *box, {make_edge_name("F1:side0", next)}, 5.0);
  const double before = volume(*rounded);
  DraftSpec spec;
  spec.plane = Tool::of_plane(xy());
  spec.angle = kAngle;
  spec.parting_edges = {make_edge_name("F1:bottom", "F1:side0")};
  const ShapePtr chained = draft("F3", *rounded, spec);
  CHECK(BRepCheck_Analyzer(chained->occt()).IsValid());

  DraftSpec given = spec;
  given.faces = {"F1:side0"};
  const ShapePtr drafted = draft("F3", *rounded, given);
  CHECK(BRepCheck_Analyzer(drafted->occt()).IsValid());
  CHECK_NEAR_TOL(volume(*drafted), volume(*chained), kSameVolume);
  const std::vector<int> front = drafted->find_faces("F1:side0");
  CHECK(front.size() == 1 && front == drafted->find_faces(next));
  // The line: both straight runs (40 and 20 less the radius each) and the
  // quarter round between them.
  const double length = 35.0 + 15.0 + kPi / 2.0 * 5.0;
  const double removed = before - volume(*drafted);
  std::printf("tangent chain: removed %.4f, expected about %.4f\n", removed,
              length * 100.0 * std::tan(kAngle) / 2.0);
  CHECK_NEAR_TOL(removed, length * 100.0 * std::tan(kAngle) / 2.0, 0.03);
}

// Two faces falling away from one curved edge (mitcad#5808, MitCad Cloud
// report 2253 rebuilt from its description): a quarter of a round post
// (radius 20 about the z axis, x >= 0 and y >= 0, standing on z = 0) whose
// top is cut by a plane tilted 20 degrees, highest where it meets the
// round wall halfway round (z = 40 there) and falling towards the axis.
// Along the rim, the curved edge between the wall and the tilted cap, the
// wall runs down from the edge and so does the cap (towards the axis):
// with the pull direction +z neither lies on the pull side, and against it
// both lie on the drafted side, so a draft without faces cannot tell which
// to draft and says to pick it in Faces. The wall given alone is drafted
// 15 degrees from the rim: the rim stays where it is, the cap is not
// touched, the wall's normal makes 15 degrees with the plane square to the
// pull direction all along the rim, and the material added below the rim
// (the wall leans out going down) is what the rulings take; Other Side
// changes nothing with the face given. Flip Pull Direction leans the wall in
// going down (mitcad#5871): the same checks with the material removed what
// the rulings take; where one fails, the trim's trace is printed.
const double kTilt = 20.0 * kPi / 180.0;
const double kPostRadius = 20.0;
const double kRimTop = 40.0;
const double kWallAngle = 15.0 * kPi / 180.0;

// The tilted cap's normal out of the material.
gp_Dir cap_normal() {
  const double s = std::sin(kTilt) / std::sqrt(2.0);
  return gp_Dir(-s, -s, std::cos(kTilt));
}

// The rim's height halfway along the wall at the angle `theta` from +x.
double rim_height(double theta) {
  return kRimTop + std::tan(kTilt) * (kPostRadius * (std::cos(theta) + std::sin(theta)) / std::sqrt(2.0) -
                                      kPostRadius);
}

// The quarter post, its faces named "T:wall" (the round one), "T:cap",
// "T:bottom", "T:yz" (on x = 0) and "T:xz" (on y = 0).
ShapePtr quarter_post() {
  const gp_Pnt origin(0.0, 0.0, 0.0);
  const gp_Pnt on_x(kPostRadius, 0.0, 0.0);
  const gp_Pnt on_y(0.0, kPostRadius, 0.0);
  const double half = kPostRadius / std::sqrt(2.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(origin, on_x).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(on_x, gp_Pnt(half, half, 0.0), on_y).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(on_y, origin).Edge());
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Shape post = BRepPrimAPI_MakePrism(base, gp_Vec(0.0, 0.0, 60.0)).Shape();
  // The half-space above the tilted plane: a large box standing on it.
  const gp_Dir normal = cap_normal();
  const gp_Dir across(1.0, -1.0, 0.0);
  const gp_Dir along = normal.Crossed(across);
  const gp_Pnt on_plane(0.0, 0.0, kRimTop - kPostRadius * std::tan(kTilt));
  const gp_Pnt corner = on_plane.Translated(gp_Vec(across) * -100.0 + gp_Vec(along) * -100.0);
  const TopoDS_Shape above = BRepPrimAPI_MakeBox(gp_Ax2(corner, normal, across), 200.0, 200.0, 100.0).Shape();
  const TopoDS_Shape cut = BRepAlgoAPI_Cut(post, above).Shape();
  TopoDS_Shape solid;
  for (TopExp_Explorer s(cut, TopAbs_SOLID); s.More() && solid.IsNull(); s.Next()) {
    solid = s.Current();
  }
  CHECK(!solid.IsNull());
  std::vector<Shape::NamedFace> named;
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    std::string name = "T:wall";
    if (surface.GetType() == GeomAbs_Plane) {
      const gp_Dir d = surface.Plane().Axis().Direction();
      name = std::abs(d.Dot(normal)) > 0.999 ? "T:cap"
             : std::abs(d.Z()) > 0.999       ? "T:bottom"
             : std::abs(d.X()) > 0.999       ? "T:yz"
                                             : "T:xz";
    }
    named.push_back({f.Current(), {name}});
  }
  return std::make_shared<Shape>(solid, named);
}

// What the wall's rulings leaning out (or in) by `angle` from the rim add
// below it (or take): per unit of angle round the axis R t h^2 / 2 plus (or
// less) t^2 h^3 / 6, t the angle's tangent, h the rim's height.
double below_rim(double angle, bool out) {
  const double t = std::tan(angle);
  double total = 0.0;
  const int steps = 900;
  for (int i = 0; i < steps; ++i) {
    const double theta = kPi / 2.0 * (i + 0.5) / steps;
    const double h = rim_height(theta);
    const double sideways = t * t * h * h * h / 6.0;
    total += (kPostRadius * t * h * h / 2.0 + (out ? sideways : -sideways)) * (kPi / 2.0 / steps);
  }
  return total;
}

// Points along the edges a name finds (at 10 % to 90 % of each).
std::vector<gp_Pnt> points_along(const Shape& body, const std::string& edge) {
  std::vector<gp_Pnt> points;
  for (const int e : body.find_edges(edge)) {
    const BRepAdaptor_Curve curve(body.edge(e));
    for (const double s : {0.1, 0.3, 0.5, 0.7, 0.9}) {
      points.push_back(curve.Value(curve.FirstParameter() + s * (curve.LastParameter() - curve.FirstParameter())));
    }
  }
  return points;
}

// The largest distance of the points from the face a name finds (1 when it
// finds none or several).
double off_face(const Shape& body, const std::string& face, const std::vector<gp_Pnt>& points) {
  const std::vector<int> found = body.find_faces(face);
  if (found.size() != 1) {
    return 1.0;
  }
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(body.face(found.front()));
  double worst = 0.0;
  for (const gp_Pnt& p : points) {
    GeomAPI_ProjectPointOnSurf projection(p, surface);
    if (projection.NbPoints() == 0) {
      return 1.0;
    }
    worst = std::max(worst, projection.LowerDistance());
  }
  return worst;
}

// The largest difference between the z of the face's normal out of the
// material and `z` at the points (1 where it cannot be read).
double normal_z_off(const Shape& body, const std::string& face, const std::vector<gp_Pnt>& points, double z) {
  const std::vector<int> found = body.find_faces(face);
  if (found.size() != 1) {
    return 1.0;
  }
  const TopoDS_Face& drafted = body.face(found.front());
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(drafted);
  const BRepAdaptor_Surface adaptor(drafted);
  double worst = 0.0;
  for (const gp_Pnt& p : points) {
    GeomAPI_ProjectPointOnSurf projection(p, surface);
    if (projection.NbPoints() == 0) {
      return 1.0;
    }
    double u = 0.0;
    double v = 0.0;
    projection.LowerDistanceParameters(u, v);
    BRepLProp_SLProps props(adaptor, u, v, 1, 1.0e-9);
    if (!props.IsNormalDefined()) {
      return 1.0;
    }
    gp_Dir normal = props.Normal();
    if (drafted.Orientation() == TopAbs_REVERSED) {
      normal.Reverse();
    }
    worst = std::max(worst, std::abs(normal.Z() - z));
  }
  return worst;
}

double face_area(const Shape& body, const std::string& face) {
  const std::vector<int> found = body.find_faces(face);
  if (found.size() != 1) {
    return -1.0;
  }
  GProp_GProps props;
  BRepGProp::SurfaceProperties(body.face(found.front()), props);
  return props.Mass();
}

void test_two_faces_falling_from_one_curved_edge() {
  const ShapePtr post = quarter_post();
  CHECK(BRepCheck_Analyzer(post->occt()).IsValid());
  for (const char* face : {"T:wall", "T:cap", "T:bottom", "T:yz", "T:xz"}) {
    CHECK(count_named(*post, face) == 1);
  }
  const std::string rim = make_edge_name("T:cap", "T:wall");
  CHECK(post->find_edges(rim).size() == 1);
  const double before = volume(*post);
  const std::vector<gp_Pnt> on_rim = points_along(*post, rim);
  CHECK(on_rim.size() == 5);
  const double cap_before = face_area(*post, "T:cap");

  // No faces: neither face lies on the pull side; against it, both lie on
  // the drafted side. Either way the panel is pointed to Faces.
  DraftSpec spec;
  spec.plane = Tool::of_plane(xy());
  spec.angle = kWallAngle;
  spec.parting_edges = {rim};
  spec.tangent_chain = false;
  const auto refused_with = [&post](const DraftSpec& asked, const char* side) {
    std::string said;
    try {
      draft("F3", *post, asked);
    } catch (const std::exception& error) {
      said = error.what();
    }
    std::printf("two faces falling from a curved edge: %s\n", said.empty() ? "not refused" : said.c_str());
    return said.find(side) != std::string::npos && said.find("the face to draft in") != std::string::npos;
  };
  CHECK(refused_with(spec, "lie on the other side of it"));
  DraftSpec other = spec;
  other.other_side = true;
  CHECK(refused_with(other, "lie on the drafted side of it"));
  DraftSpec flipped = spec;
  flipped.flip = true;
  CHECK(throws_with([&] { draft("F3", *post, flipped); }, "lie on the drafted side of it"));

  // The wall given: selected alone (apart from the surface and its trim).
  DraftSpec given = spec;
  given.faces = {"T:wall"};
  const gp_Dir up(0.0, 0.0, 1.0);
  const std::vector<detail::PartingFace> selected = detail::parting_faces(*post, given, up);
  CHECK(selected.size() == 1);
  if (selected.size() == 1) {
    CHECK(post->find_faces("T:wall") == std::vector<int>{selected.front().face});
    CHECK(selected.front().edges.size() == 1 && !selected.front().other);
  }

  // Drafted from the rim: a valid solid, the rim and the cap as they were,
  // the wall at the angle along the rim, leaning out going down.
  const ShapePtr drafted = draft("F3", *post, given);
  CHECK(BRepCheck_Analyzer(drafted->occt()).IsValid());
  CHECK(count_named(*drafted, "T:wall") == 1);
  CHECK(count_named(*drafted, "T:cap") == 1);
  CHECK(drafted->find_edges(rim).size() == 1);
  CHECK(off_face(*drafted, "T:wall", on_rim) < 1.0e-6);
  CHECK(off_face(*drafted, "T:cap", on_rim) < 1.0e-6);
  const std::vector<int> cap = drafted->find_faces("T:cap");
  if (cap.size() == 1) {
    const BRepAdaptor_Surface surface(drafted->face(cap.front()));
    CHECK(surface.GetType() == GeomAbs_Plane);
    if (surface.GetType() == GeomAbs_Plane) {
      CHECK(surface.Plane().Axis().Direction().IsParallel(cap_normal(), 1.0e-9));
    }
  }
  CHECK_NEAR_TOL(face_area(*drafted, "T:cap"), cap_before, 1.0e-6);
  CHECK(normal_z_off(*drafted, "T:wall", on_rim, std::sin(kWallAngle)) < 2.0e-3);
  const double added = volume(*drafted) - before;
  std::printf("two faces falling from a curved edge: added %.4f, expected about %.4f\n", added,
              below_rim(kWallAngle, true));
  CHECK_NEAR_TOL(added, below_rim(kWallAngle, true), 0.08);

  // Other Side changes nothing where the face is given.
  DraftSpec given_other = given;
  given_other.other_side = true;
  CHECK(chosen(*post, given_other) == chosen(*post, given));

  // Flip Pull Direction: the wall leans in going down, the material between
  // it and the rulings removed (mitcad#5871). Its rulings lean in towards
  // the post's axis and meet there, just past the drafted surface's reach;
  // the trim continued the surface past them, where it folded back through
  // itself on the planes of the post's flat sides, and found no region at
  // the wall ("the target does not meet the body where the faces are"). The
  // continuation now stops short of where the rulings meet. Drafted: a
  // valid solid, the rim and the cap as they were, the wall at the angle
  // along the rim, leaning in going down. Where a check fails, the region
  // division's trace is printed, to read the first step that is not what
  // the geometry gives.
  const int failures_before = failures;
  DraftSpec given_flipped = given;
  given_flipped.flip = true;
  ShapePtr leaning_in;
  std::string refused;
  std::vector<std::string> trace;
  {
    const detail::ShellTraceCapture capture;
    try {
      leaning_in = draft("F3", *post, given_flipped);
    } catch (const std::exception& error) {
      refused = error.what();
    }
    trace = capture.lines();
  }
  CHECK(leaning_in != nullptr);
  if (leaning_in) {
    CHECK(BRepCheck_Analyzer(leaning_in->occt()).IsValid());
    CHECK(count_named(*leaning_in, "T:wall") == 1);
    CHECK(count_named(*leaning_in, "T:cap") == 1);
    CHECK(leaning_in->find_edges(rim).size() == 1);
    CHECK(off_face(*leaning_in, "T:wall", on_rim) < 1.0e-6);
    CHECK(off_face(*leaning_in, "T:cap", on_rim) < 1.0e-6);
    CHECK_NEAR_TOL(face_area(*leaning_in, "T:cap"), cap_before, 1.0e-6);
    CHECK(normal_z_off(*leaning_in, "T:wall", on_rim, -std::sin(kWallAngle)) < 2.0e-3);
    const double removed = before - volume(*leaning_in);
    std::printf("two faces falling from a curved edge, flipped: removed %.4f, expected about %.4f\n", removed,
                below_rim(kWallAngle, false));
    CHECK_NEAR_TOL(removed, below_rim(kWallAngle, false), 0.08);
  } else {
    std::printf("two faces falling from a curved edge, flipped: refused: %s\n", refused.c_str());
  }
  if (failures != failures_before) {
    std::printf("two faces falling from a curved edge, flipped: its shell trace (%zu lines)\n", trace.size());
    for (const std::string& line : trace) {
      std::printf("flipped trace: %s\n", line.c_str());
    }
  }
  std::fflush(stdout);
}


// A pocket's three walls drafted at once from its rim (mitcad#6032, MitCad
// Cloud report 2337 rebuilt from its design): a block 120 x 60 under a top
// tilted 15 degrees (rising towards +x), a pocket cut down to z = 7 from an
// outline that is one spline (along y = 7 .. 15 on each side, round the
// middle of a boss and back) closed by a line at x = -10, less the boss, a
// circle of radius 14.5 about (-100, 0). The pocket's walls along it, both
// on the spline's surface, meet the boss's round wall at sharp corners
// (about 70 degrees inside the pocket). With pull +z, at the long walls'
// rims the top leaves almost level and the wall falls away; at the boss the
// top slopes down to it: without faces no side drafts all three, and each
// refusal points to Faces. With the three walls given, 7 degrees: one
// valid solid, the rims and the top as they were,
// each wall's normal making 7 degrees with the plane square to the pull
// direction along its rim, the pocket narrower at its floor (material
// added); Flip Pull Direction leans the walls the other way (material
// removed). One chain after another, the boss's wall met the drafted long
// wall and the other long wall's surface running on through its rim, and
// the trim found no region at it ("the target does not meet the body where
// the faces are"); the three are now drafted in one trim. Where a check
// fails, the region division's trace is printed.
const double kTopSlope = 15.0 * kPi / 180.0;
const double kPocketAngle = 7.0 * kPi / 180.0;
const double kBossRadius = 14.5;
const double kPocketFloor = 7.0;
// What the three walls drafted at once add to the block, and flipped take
// from it (mm3), as measured before their trim was made faster
// (mitcad#6822): the same shape from the same inputs.
const double kPocketAdded = 5644.4094;
const double kPocketRemoved = 5734.8487;

// The top's height over x.
double top_height(double x) { return 20.0 + (x + 87.0) * std::tan(kTopSlope); }

// The pocketed block, its faces named "P:top" (the tilted top), "P:floor"
// (the pocket's), "P:bottom", "P:boss" (the boss's round wall), "P:left"
// and "P:right" (the walls along the pocket, y > 0 and y < 0), "P:end"
// (the pocket's flat end at x = -10) and "P:outer<k>" (the block's sides).
ShapePtr pocketed_block() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-120.0, -30.0, 0.0), gp_Pnt(0.0, 30.0, 80.0)).Shape();
  // The half-space above the tilted top: a large box standing on it.
  const gp_Dir normal(-std::sin(kTopSlope), 0.0, std::cos(kTopSlope));
  const gp_Dir along(std::cos(kTopSlope), 0.0, std::sin(kTopSlope));
  const gp_Pnt on_top(-87.0, 0.0, top_height(-87.0));
  const gp_Pnt corner = on_top.Translated(gp_Vec(along) * -200.0 + gp_Vec(0.0, -100.0, 0.0));
  const TopoDS_Shape above = BRepPrimAPI_MakeBox(gp_Ax2(corner, normal, along), 400.0, 200.0, 200.0).Shape();
  const TopoDS_Shape block = BRepAlgoAPI_Cut(box, above).Shape();
  // The outline at the floor: from (-10, 15) along y = 7 + 8 (x + 95) / 85
  // to x = -95, round the boss's middle and back on the other side.
  std::vector<gp_Pnt> through;
  for (int i = 0; i <= 17; ++i) {
    const double x = -10.0 - 5.0 * i;
    through.push_back(gp_Pnt(x, 7.0 + 8.0 * (x + 95.0) / 85.0, kPocketFloor));
  }
  const std::array<std::array<double, 2>, 7> round_end{{{-100.0, 6.5},
                                                         {-104.0, 5.0},
                                                         {-106.0, 2.5},
                                                         {-106.5, 0.0},
                                                         {-106.0, -2.5},
                                                         {-104.0, -5.0},
                                                         {-100.0, -6.5}}};
  for (const std::array<double, 2>& p : round_end) {
    through.push_back(gp_Pnt(p[0], p[1], kPocketFloor));
  }
  for (int i = 17; i >= 0; --i) {
    const double x = -10.0 - 5.0 * i;
    through.push_back(gp_Pnt(x, -(7.0 + 8.0 * (x + 95.0) / 85.0), kPocketFloor));
  }
  NCollection_Array1<gp_Pnt> points(1, static_cast<int>(through.size()));
  for (std::size_t i = 0; i < through.size(); ++i) {
    points.SetValue(static_cast<int>(i) + 1, through[i]);
  }
  const GeomAPI_PointsToBSpline fit(points, 3, 8, GeomAbs_C2, 1.0e-7);
  const occ::handle<Geom_BSplineCurve> spline = fit.Curve();
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(spline).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(spline->EndPoint(), spline->StartPoint()).Edge());
  const TopoDS_Face outline = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  // The circle's seam on the far side of the boss, outside the pocket, so
  // that the boss's wall in the pocket is one face with one rim.
  const gp_Ax2 boss_axis(gp_Pnt(-100.0, 0.0, kPocketFloor), gp_Dir(0.0, 0.0, 1.0), gp_Dir(-1.0, 0.0, 0.0));
  const TopoDS_Edge circle = BRepBuilderAPI_MakeEdge(gp_Circ(boss_axis, kBossRadius)).Edge();
  const TopoDS_Face disk = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(circle).Wire(), true).Face();
  const gp_Vec rise(0.0, 0.0, 80.0);
  const TopoDS_Shape hollow =
      BRepAlgoAPI_Cut(BRepPrimAPI_MakePrism(outline, rise).Shape(), BRepPrimAPI_MakePrism(disk, rise).Shape()).Shape();
  const TopoDS_Shape cut = BRepAlgoAPI_Cut(block, hollow).Shape();
  TopoDS_Shape solid;
  for (TopExp_Explorer s(cut, TopAbs_SOLID); s.More() && solid.IsNull(); s.Next()) {
    solid = s.Current();
  }
  CHECK(!solid.IsNull());
  std::vector<Shape::NamedFace> named;
  int outer = 0;
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    GProp_GProps props;
    BRepGProp::SurfaceProperties(f.Current(), props);
    const gp_Pnt centre = props.CentreOfMass();
    std::string name;
    if (surface.GetType() == GeomAbs_Plane) {
      const gp_Dir d = surface.Plane().Axis().Direction();
      if (std::abs(d.Dot(normal)) > 0.999) {
        name = "P:top";
      } else if (std::abs(d.Z()) > 0.999) {
        name = centre.Z() > 1.0 ? "P:floor" : "P:bottom";
      } else if (std::abs(d.X()) > 0.999 && std::abs(centre.X() + 10.0) < 1.0e-3) {
        name = "P:end";
      } else {
        name = "P:outer" + std::to_string(outer++);
      }
    } else if (surface.GetType() == GeomAbs_Cylinder) {
      name = "P:boss";
    } else {
      name = centre.Y() > 0.0 ? "P:left" : "P:right";
    }
    named.push_back({f.Current(), {name}});
  }
  return std::make_shared<Shape>(solid, named);
}

// What the long walls' rulings leaning by `angle` from their rims add below
// them or take, the boss's wall and the corners left out: per unit of
// length along x h^2 tan(angle) / 2, h the rim's height over the floor,
// from the boss's corners (x about -87.7) to the pocket's end, both walls.
double along_long_walls(double angle) {
  const double from = -87.7;
  const double to = -10.0;
  const int steps = 400;
  double total = 0.0;
  for (int i = 0; i < steps; ++i) {
    const double h = top_height(from + (to - from) * (i + 0.5) / steps) - kPocketFloor;
    total += h * h * std::tan(angle) / 2.0 * ((to - from) / steps);
  }
  return 2.0 * total;
}

void test_three_walls_meeting_at_corners() {
  const ShapePtr block = pocketed_block();
  CHECK(BRepCheck_Analyzer(block->occt()).IsValid());
  for (const char* face : {"P:top", "P:floor", "P:boss", "P:left", "P:right", "P:end"}) {
    CHECK(count_named(*block, face) == 1);
  }
  const std::vector<std::string> walls{"P:left", "P:boss", "P:right"};
  std::vector<std::string> rims;
  std::vector<std::vector<gp_Pnt>> on_rims;
  for (const std::string& wall : walls) {
    rims.push_back(make_edge_name(wall, "P:top"));
    CHECK(block->find_edges(rims.back()).size() == 1);
    on_rims.push_back(points_along(*block, rims.back()));
    CHECK(on_rims.back().size() == 5);
  }
  const double before = volume(*block);
  const double top_before = face_area(*block, "P:top");

  // No faces: no side drafts the three walls (the top leaves the long
  // walls' rims almost level and slopes down to the boss), and every
  // refusal points to Faces.
  DraftSpec spec;
  spec.plane = Tool::of_plane(xy());
  spec.angle = kPocketAngle;
  spec.parting_edges = rims;
  spec.tangent_chain = false;
  CHECK(throws_with([&] { draft("F3", *block, spec); },
                    "no face beside an edge of the parting line lies on the pull side of it; pick the face to "
                    "draft in Faces"));
  for (const bool other : {false, true}) {
    for (const bool flip : {false, true}) {
      DraftSpec without = spec;
      without.other_side = other;
      without.flip = flip;
      CHECK(throws_with([&] { draft("F3", *block, without); }, "; pick the face to draft in Faces"));
    }
  }
  DraftSpec other_flipped = spec;
  other_flipped.other_side = true;
  other_flipped.flip = true;
  CHECK(throws_with([&] { draft("F3", *block, other_flipped); },
                    "no face beside an edge of the parting line lies on the other side of it; pick the face to "
                    "draft in Faces"));

  // The three walls given, and flipped.
  DraftSpec given = spec;
  given.faces = walls;
  DraftSpec flipped = given;
  flipped.flip = true;
  for (const auto& [label, case_spec] :
       std::vector<std::pair<std::string, DraftSpec>>{{"given", given}, {"flipped", flipped}}) {
    const int failures_before = failures;
    ShapePtr drafted;
    std::string refused;
    std::vector<std::string> trace;
    {
      const detail::ShellTraceCapture capture;
      try {
        drafted = draft("F3", *block, case_spec);
      } catch (const std::exception& error) {
        refused = error.what();
      }
      trace = capture.lines();
    }
    // The steps' times (mitcad#6822), which tell where a slow draft's go.
    for (const char* const step : {"step parting: the faces drafted at once: ", "step region: space divided: ",
                                   "step region: the result's check: "}) {
      CHECK(std::any_of(trace.begin(), trace.end(), [&](const std::string& line) {
        return line.rfind(step, 0) == 0 && line.size() > 2 && line.compare(line.size() - 2, 2, " s") == 0;
      }));
    }
    // Leaning into the pocket the drafted walls cross at its corners and
    // give several cells, face to face: joined to the block as fewer solids
    // than cells (mitcad#6822).
    if (!case_spec.flip) {
      CHECK(std::any_of(trace.begin(), trace.end(), [](const std::string& line) {
        // "region: <n> cell(s) to add in <m> solid(s)", read as words.
        std::istringstream words(line);
        std::string region;
        std::string cell_word;
        std::string to;
        std::string add;
        std::string in;
        int cells = 0;
        int solids = 0;
        words >> region >> cells >> cell_word >> to >> add >> in >> solids;
        return !words.fail() && region == "region:" && cell_word == "cell(s)" && to == "to" && add == "add" &&
               in == "in" && solids >= 1 && solids < cells;
      }));
    }
    CHECK(drafted != nullptr);
    if (drafted) {
      CHECK(BRepCheck_Analyzer(drafted->occt()).IsValid());
      CHECK(count_named(*drafted, "P:top") == 1);
      CHECK_NEAR_TOL(face_area(*drafted, "P:top"), top_before, 1.0e-6);
      for (std::size_t w = 0; w < walls.size(); ++w) {
        CHECK(count_named(*drafted, walls[w]) == 1);
        CHECK(drafted->find_edges(rims[w]).size() == 1);
        CHECK(off_face(*drafted, walls[w], on_rims[w]) < 1.0e-6);
        CHECK(off_face(*drafted, "P:top", on_rims[w]) < 1.0e-6);
        const double z = case_spec.flip ? -std::sin(kPocketAngle) : std::sin(kPocketAngle);
        CHECK(normal_z_off(*drafted, walls[w], on_rims[w], z) < 2.0e-3);
      }
      const double change = volume(*drafted) - before;
      std::printf("three walls meeting at corners, %s: volume %+.4f, the long walls' wedges about %.4f\n",
                  label.c_str(), change, along_long_walls(kPocketAngle));
      if (case_spec.flip) {
        CHECK(-change > along_long_walls(kPocketAngle) * 0.9);
        CHECK_NEAR_TOL(-change, kPocketRemoved, 0.05);
      } else {
        CHECK(change > along_long_walls(kPocketAngle) * 0.9);
        CHECK_NEAR_TOL(change, kPocketAdded, 0.05);
      }
    } else {
      std::printf("three walls meeting at corners, %s: refused: %s\n", label.c_str(), refused.c_str());
    }
    if (failures != failures_before) {
      std::printf("three walls meeting at corners, %s: its shell trace (%zu lines)\n", label.c_str(), trace.size());
      for (const std::string& line : trace) {
        std::printf("%s trace: %s\n", label.c_str(), line.c_str());
      }
    }
    std::fflush(stdout);
  }
}

// A straight side of a profile.
Segment straight(const char* name, double x0, double y0, double x1, double y1) {
  Segment segment;
  segment.name = name;
  segment.kind = SegmentKind::Line;
  segment.start = gp_Pnt2d(x0, y0);
  segment.end = gp_Pnt2d(x1, y1);
  return segment;
}

// A profile turned once round y (F1), its face `side` split at the height
// `y` (F2).
ShapePtr turned_and_split(const Region& region, const std::string& side, double y) {
  RevolveSpec turned;
  turned.feature = "F1";
  turned.regions = {region};
  turned.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0));
  turned.angle1 = 2.0 * kPi;
  return split_faces("F2", *revolve(turned), {side},
                     Tool::of_plane(gp_Pln(gp_Pnt(0.0, y, 0.0), gp_Dir(0.0, 1.0, 0.0))));
}

// The upper piece of the split `side` drafted by kAngle from the circle
// between the pieces, the pull up along y: a valid body of the volume
// `expected`, both pieces' names kept, the drafted face a cone. Prints the
// region's trace where a check fails.
void check_drafted_from_the_circle(const char* what, const Shape& body, const std::string& side, double expected) {
  DraftSpec spec;
  spec.plane = Tool::of_plane(gp_Pln(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0)));
  spec.angle = kAngle;
  spec.parting_edges = {make_edge_name(side + "#0", side + "#1")};
  CHECK(body.find_edges(spec.parting_edges.front()).size() == 1);
  const int failures_before = failures;
  ShapePtr drafted;
  std::string refused;
  std::vector<std::string> trace;
  {
    const detail::ShellTraceCapture capture;
    try {
      drafted = draft("F3", body, spec);
    } catch (const std::exception& error) {
      refused = error.what();
    }
    trace = capture.lines();
  }
  CHECK(drafted != nullptr);
  if (drafted) {
    CHECK(BRepCheck_Analyzer(drafted->occt()).IsValid());
    std::printf("%s: drafted to %.6f mm3\n", what, volume(*drafted));
    CHECK_NEAR_TOL(volume(*drafted), expected, 1.0e-5);
    CHECK(count_named(*drafted, side + "#0") >= 1);
    CHECK(count_named(*drafted, side + "#1") >= 1);
    int cones = 0;
    for (int f = 0; f < drafted->face_count(); ++f) {
      cones += BRepAdaptor_Surface(drafted->face(f)).GetType() == GeomAbs_Cone ? 1 : 0;
    }
    CHECK(cones >= 1);
  } else {
    std::printf("%s: refused: %s\n", what, refused.c_str());
  }
  if (failures != failures_before) {
    for (const std::string& text : trace) {
      std::printf("%s trace: %s\n", what, text.c_str());
    }
  }
  std::fflush(stdout);
}

// A barrel drafted from its widest circle (mitcad#7003: the silhouette of a
// body to be moulded): a profile from the axis (y) to x = 11, 12 high, with
// an arc of radius 6.5 about (8.5, 6) bulging to x = 15, turned about y; the
// side split at y = 6. There the side runs along the pull direction, so the
// drafted cone starts inside the old side, crosses it 1.1 mm further on and
// ends outside it: material goes beside the line and comes beyond. The
// upper half is then a cone frustum on the circle of radius 15, the lower
// half stays.
void test_barrel_from_its_widest_circle() {
  const double bottom = std::atan2(-6.0, 2.5);
  Segment bulge;
  bulge.name = "c2[c1,c3]";
  bulge.kind = SegmentKind::Arc;
  bulge.center = gp_Pnt2d(8.5, 6.0);
  bulge.radius = 6.5;
  bulge.start_angle = bottom;
  bulge.end_angle = -bottom;
  Region region;
  region.name = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
  region.loops.push_back(
      Loop{{straight("c1[c4,c2]", 0.0, 0.0, 11.0, 0.0), bulge, straight("c3[c2,c4]", 11.0, 12.0, 0.0, 12.0),
            straight("c4[c3,c1]", 0.0, 12.0, 0.0, 0.0)}});
  const std::string side = "F1:side(c2[c1,c3])";
  const ShapePtr body = turned_and_split(region, side, 6.0);
  CHECK_NEAR_TOL(volume(*body), 7318.860774091517, 1.0e-6);
  check_drafted_from_the_circle("barrel", *body, side, 7753.890802620652);
}

// Two-sided (mitcad#4819) on a flat face: a box 40 x 20 x 30 whose front is
// split at half its height, the upper piece drafted 5 degrees along the pull
// direction and the lower one 3 degrees against it. Each piece runs on
// smoothly into the other across the line, so each is drafted by the drafted
// surface, not by the draft about the line (which would carry the draft on
// into the other piece): each takes its own wedge, 40 wide, 15 high and
// 15 tan(angle) deep; the upper piece alone only its own.
void test_two_sided_straight_parting_line() {
  const ShapePtr box = primitive_of(PrimitiveKind::Box, 40.0, 20.0, 30.0);
  const ShapePtr body = split_faces("F2", *box, {"F1:side0"},
                                    Tool::of_plane(gp_Pln(gp_Ax3(gp_Pnt(0.0, 0.0, 15.0), gp_Dir(0.0, 0.0, 1.0)))));
  const auto [upper, lower] = pieces(*body);
  const double before = volume(*body);
  const double half = 40.0 * 15.0 * 15.0 / 2.0;
  DraftSpec two;
  two.plane = Tool::of_plane(xy());
  two.angle = kAngle;
  two.angle2 = 3.0 * kPi / 180.0;
  two.parting_edges = {make_edge_name(upper, lower)};
  const ShapePtr drafted = draft("F3", *body, two);
  CHECK(BRepCheck_Analyzer(drafted->occt()).IsValid());
  CHECK(count_named(*drafted, upper) == 1);
  CHECK(count_named(*drafted, lower) == 1);
  CHECK_NEAR_TOL(before - volume(*drafted), half * (std::tan(kAngle) + std::tan(3.0 * kPi / 180.0)), 1.0e-6);
  DraftSpec only = two;
  only.faces = {upper};
  CHECK_NEAR_TOL(before - volume(*draft("F3", *body, only)), half * std::tan(kAngle), 1.0e-6);

  // A face given is drafted on the side of the line it lies on: the top,
  // square to the pull direction, lies on neither and is refused.
  DraftSpec square = two;
  square.faces = {"F1:top"};
  square.parting_edges = {make_edge_name("F1:top", upper)};
  CHECK(throws_with([&] { draft("F3", *body, square); }, "lies on neither side of the parting line"));
}

// A bore drafted from its middle circle: a ring of radius 10 to 30, 20 high,
// its inner wall split at y = 10. The wall's upper half leans into the
// material as the pull goes up, so the bore widens there, a frustum from
// radius 10 to 10 + 10 tan(5 degrees).
void test_bore_from_its_middle_circle() {
  Region region;
  region.name = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
  region.loops.push_back(
      Loop{{straight("c1[c4,c2]", 10.0, 0.0, 30.0, 0.0), straight("c2[c1,c3]", 30.0, 0.0, 30.0, 20.0),
            straight("c3[c2,c4]", 30.0, 20.0, 10.0, 20.0), straight("c4[c3,c1]", 10.0, 20.0, 10.0, 0.0)}});
  const std::string side = "F1:side(c4[c3,c1])";
  const ShapePtr body = turned_and_split(region, side, 10.0);
  const double ring = kPi * 800.0 * 20.0;
  CHECK_NEAR_TOL(volume(*body), ring, 1.0e-6);
  const double top = 10.0 + 10.0 * std::tan(kAngle);
  const double widened = kPi * 10.0 / 3.0 * (100.0 + 10.0 * top + top * top) - kPi * 1000.0;
  check_drafted_from_the_circle("bore", *body, side, ring - widened);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(draft_parting_line) {
  test::guarded("curved parting line", test::test_curved_parting_line);
  test::guarded("straight parting line as fixed edges", test::test_straight_parting_line_as_fixed_edges);
  test::guarded("two-sided curved parting line", test::test_two_sided_curved_parting_line);
  test::guarded("tangent chain with faces given", test::test_tangent_chain_with_faces_given);
  test::guarded("two faces falling from one curved edge", test::test_two_faces_falling_from_one_curved_edge);
  test::guarded("three walls meeting at corners", test::test_three_walls_meeting_at_corners);
  test::guarded("barrel from its widest circle", test::test_barrel_from_its_widest_circle);
  test::guarded("two-sided straight parting line", test::test_two_sided_straight_parting_line);
  test::guarded("bore from its middle circle", test::test_bore_from_its_middle_circle);
  if (test::failures == 0) {
    std::puts("test_draft_parting_line: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
