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
// a few percent: the line's slope leans them a little further); 3 degrees
// removes less. Other Side drafts the lower piece, which then widens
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
// and one face given where both faces beside a curved edge fall away from
// it (mitcad#5808): see their tests below.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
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
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/parting_draft.hpp"
#include "../src/shell_cavity.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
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

void test_curved_parting_line() {
  const ShapePtr body = split_round();
  const auto [upper, lower] = pieces(*body);
  const double before = volume(*body);
  const ShapePtr drafted = draft("F3", *body, parting_spec(kAngle));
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

  // A smaller angle removes less.
  const ShapePtr less = draft("F3", *body, parting_spec(3.0 * kPi / 180.0));
  CHECK(BRepCheck_Analyzer(less->occt()).IsValid());
  const double removed_less = before - volume(*less);
  CHECK(removed_less > 0.0 && removed_less < removed);
  CHECK_NEAR_TOL(removed_less, removed_above(3.0 * kPi / 180.0), 0.08);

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
  CHECK_NEAR_TOL(volume(*draft("F3", *body, given)), volume(*drafted), 1.0e-9);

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
  CHECK_NEAR_TOL(volume(*drafted), about_edges, 1.0e-9);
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
  CHECK_NEAR_TOL(volume(*draft("F5", *box, both)), volume(*draft("F5", *box, fixed_both)), 1.0e-9);

  // No face beside the top edge on the pull side (the top runs square to
  // the pull direction, the front goes down from it).
  DraftSpec none = parting;
  none.other_side = false;
  CHECK(throws_with([&] { draft("F5", *box, none); }, "lies on the pull side of it"));
}

// Two-sided (mitcad#4819) on the straight case: a box 40 x 20 x 30 whose
// front is split at half its height. The upper piece drafted 5 degrees
// along the pull direction and the lower one 3 degrees against it, each
// narrowing away from the parting line, take what the two one-sided drafts
// take apart (the upper piece pulled up, the lower pulled down); the faces
// given on both sides are each drafted on their side, the upper one alone
// as its one-sided draft, the same angle on both sides twice the upper's.
// Each piece runs on smoothly into the other across the line, so each is
// drafted by the drafted surface, not by the draft about the line (which
// would carry the draft on into the other piece): the upper piece takes
// the wedge 40 wide, 15 high and 15 tan(angle) deep.
void test_two_sided_straight_parting_line() {
  const ShapePtr box = primitive_of(PrimitiveKind::Box, 40.0, 20.0, 30.0);
  const ShapePtr body = split_faces("F2", *box, {"F1:side0"},
                                    Tool::of_plane(gp_Pln(gp_Ax3(gp_Pnt(0.0, 0.0, 15.0), gp_Dir(0.0, 0.0, 1.0)))));
  const auto [upper, lower] = pieces(*body);
  const double before = volume(*body);
  const double angle2 = 3.0 * kPi / 180.0;
  const std::string line = make_edge_name(upper, lower);
  DraftSpec two;
  two.plane = Tool::of_plane(xy());
  two.angle = kAngle;
  two.angle2 = angle2;
  two.parting_edges = {line};
  const ShapePtr drafted = draft("F3", *body, two);
  CHECK(BRepCheck_Analyzer(drafted->occt()).IsValid());
  CHECK(count_named(*drafted, upper) == 1);
  CHECK(count_named(*drafted, lower) == 1);

  DraftSpec up;
  up.plane = Tool::of_plane(xy());
  up.angle = kAngle;
  up.parting_edges = {line};
  up.faces = {upper};
  DraftSpec down = up;
  down.faces = {lower};
  down.angle = angle2;
  down.flip = true;
  const double removed_up = before - volume(*draft("F3", *body, up));
  const double removed_down = before - volume(*draft("F3", *body, down));
  CHECK(removed_up > 0.0 && removed_down > 0.0);
  std::printf("two-sided straight: up %.4f (wedge %.4f), down %.4f\n", removed_up,
              40.0 * 15.0 * 15.0 * std::tan(kAngle) / 2.0, removed_down);
  CHECK_NEAR_TOL(removed_up, 40.0 * 15.0 * 15.0 * std::tan(kAngle) / 2.0, 1.0e-6);
  CHECK_NEAR_TOL(before - volume(*drafted), removed_up + removed_down, 1.0e-6);

  DraftSpec given = two;
  given.faces = {lower, upper};
  CHECK_NEAR_TOL(volume(*draft("F3", *body, given)), volume(*drafted), 1.0e-9);
  DraftSpec only = two;
  only.faces = {upper};
  CHECK_NEAR_TOL(before - volume(*draft("F3", *body, only)), removed_up, 1.0e-6);
  DraftSpec same = two;
  same.angle2 = kAngle;
  CHECK_NEAR_TOL(before - volume(*draft("F3", *body, same)), 2.0 * removed_up, 1.0e-6);

  // A face given is drafted on the side of the line it lies on: the top,
  // square to the pull direction, lies on neither and is refused.
  DraftSpec square = two;
  square.faces = {"F1:top"};
  square.parting_edges = {make_edge_name("F1:top", upper)};
  CHECK(throws_with([&] { draft("F3", *body, square); }, "lies on neither side of the parting line"));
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
  CHECK_NEAR_TOL(volume(*drafted), volume(*chained), 1.0e-9);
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
  CHECK(throws_with([&] { draft("F3", *post, spec); }, "lie on the other side of it"));
  CHECK(throws_with([&] { draft("F3", *post, spec); }, "the face to draft in"));
  DraftSpec other = spec;
  other.other_side = true;
  CHECK(throws_with([&] { draft("F3", *post, other); }, "lie on the drafted side of it"));
  CHECK(throws_with([&] { draft("F3", *post, other); }, "the face to draft in"));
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
  CHECK_NEAR_TOL(volume(*draft("F3", *post, given_other)), volume(*drafted), 1.0e-9);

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

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(draft_parting_line) {
  test::guarded("curved parting line", test::test_curved_parting_line);
  test::guarded("straight parting line as fixed edges", test::test_straight_parting_line_as_fixed_edges);
  test::guarded("two-sided straight parting line", test::test_two_sided_straight_parting_line);
  test::guarded("two-sided curved parting line", test::test_two_sided_curved_parting_line);
  test::guarded("tangent chain with faces given", test::test_tangent_chain_with_faces_given);
  test::guarded("two faces falling from one curved edge", test::test_two_faces_falling_from_one_curved_edge);
  if (test::failures == 0) {
    std::puts("test_draft_parting_line: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
