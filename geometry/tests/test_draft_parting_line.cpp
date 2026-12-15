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
// Two-sided drafts and Tangent Chain with the faces given (mitcad#4819):
// see their tests below.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepLProp_SLProps.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_PointsToBSpline.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/parting_draft.hpp"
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

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(draft_parting_line) {
  test::guarded("curved parting line", test::test_curved_parting_line);
  test::guarded("straight parting line as fixed edges", test::test_straight_parting_line_as_fixed_edges);
  test::guarded("two-sided straight parting line", test::test_two_sided_straight_parting_line);
  test::guarded("two-sided curved parting line", test::test_two_sided_curved_parting_line);
  test::guarded("tangent chain with faces given", test::test_tangent_chain_with_faces_given);
  if (test::failures == 0) {
    std::puts("test_draft_parting_line: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
