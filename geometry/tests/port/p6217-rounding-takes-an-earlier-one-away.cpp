// SPDX-License-Identifier: MIT
// OCCT port patch 6217 (mitcad#6217): a straight edge between a plane
// and an earlier rounding along it that is narrower there than the new
// rounding's reach (a plate's upper layer set back 1 mm from the lower one,
// whose upright edges were rounded with 2 through both layers; then the upper
// layer's edges beside those roundings rounded with 2). No ball of the radius
// touches both faces, and the fillet failed. The new rounding takes the
// earlier one away along the edge and is tangent to the plane beyond it; the
// step's floor grows up to it, the earlier rounding stays below the floor.
// The reported part has it in a pocket (concave): the corner of a slot under
// a lip of 1 mm, the same section with the body on its other side.
#include "port_test.hpp"

#include <cmath>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Lin.hxx>
#include <gp_Vec.hxx>

namespace {

const double kPi = std::acos(-1.0);

// The area a corner of the interior angle loses to a rounding of radius r.
double corner(double r, double angle) {
  return r * r * (1.0 / std::tan(0.5 * angle) - 0.5 * (kPi - angle));
}

bool same(double a, double b, double tolerance = 1e-6) { return std::abs(a - b) <= tolerance; }

// The cylinder faces of radius r about the upright line through (x, y).
int cylinders_about(const TopoDS_Shape& shape, double x, double y, double r) {
  int count = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()), false);
    if (surface.GetType() == GeomAbs_Cylinder && same(surface.Cylinder().Radius(), r) &&
        gp_Lin(surface.Cylinder().Axis()).Distance(gp_Pnt(x, y, 0)) < 1e-6 &&
        gp_Lin(surface.Cylinder().Axis()).Distance(gp_Pnt(x, y, 10)) < 1e-6) {
      ++count;
    }
  }
  return count;
}

// The faces that lie at r from the upright line through (x, y), whatever their
// surface: at the earlier rounding's own radius the last digits decide whether
// the kernel's own walk gets through, and it leaves a surface within 1e-4 of
// the cylinder (checked at twice that).
int faces_at(const TopoDS_Shape& shape, double x, double y, double r) {
  int count = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    const double u = surface.FirstUParameter();
    const double v = surface.FirstVParameter();
    const double du = surface.LastUParameter() - u;
    const double dv = surface.LastVParameter() - v;
    bool all = true;
    for (int i = 1; i < 10 && all; ++i) {
      for (int k = 1; k < 10 && all; ++k) {
        const gp_Pnt p = surface.Value(u + 0.1 * i * du, v + 0.1 * k * dv);
        all = same(std::hypot(p.X() - x, p.Y() - y), r, 2e-4);
      }
    }
    count += all ? 1 : 0;
  }
  return count;
}

void check_result(const TopoDS_Shape& result, const TopoDS_Shape& input, double volume, int more_faces,
                  const char* what) {
  const bool sound = port::valid(result);
  if (!sound) {
    std::fprintf(stderr, "%s: not built or not valid\n", what);
  }
  CHECK(sound);
  if (!sound) {
    return;
  }
  const double made = port::volume_of(result);
  const int faces = port::count_of(result, TopAbs_FACE);
  const int before = port::count_of(input, TopAbs_FACE);
  std::fprintf(stderr, "%s: volume %.6f (exact %.6f), %d faces (%d before), tolerance %.2g\n", what, made, volume,
               faces, before, port::max_tolerance(result));
  CHECK(same(made, volume, 1e-4));
  CHECK(faces == before + more_faces);
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  // (The kernel's own walk, at the other radii, leaves 1.1e-4.)
  CHECK(port::max_tolerance(result) <= 2e-4);
}

// The two-layer plate, its upright edges at the front rounded with 2.
struct Plate {
  TopoDS_Shape body;
  std::vector<TopoDS_Edge> left;
  std::vector<TopoDS_Edge> right;
};

Plate plate() {
  Plate p;
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(27, 80, 16).Shape();
  const TopoDS_Shape once = port::rounded(block, port::edges_where(block, [](const gp_Pnt& m) {
                                            return same(m.Y(), 80) && same(m.Z(), 8) &&
                                                   (same(m.X(), 0) || same(m.X(), 27));
                                          }),
                                          2.0);
  if (once.IsNull()) {
    return p;
  }
  // The upper layer's sides, set back 1.
  const TopoDS_Shape left = BRepPrimAPI_MakeBox(gp_Pnt(-1, -1, 15), 2, 82, 2).Shape();
  const TopoDS_Shape right = BRepPrimAPI_MakeBox(gp_Pnt(26, -1, 15), 2, 82, 2).Shape();
  p.body = BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(once, left).Shape(), right).Shape();
  const double y = 78.0 + std::sqrt(3.0);
  p.left = port::edges_where(
      p.body, [y](const gp_Pnt& m) { return same(m.X(), 1) && same(m.Y(), y, 1e-4) && same(m.Z(), 15.5, 1e-4); });
  p.right = port::edges_where(
      p.body, [y](const gp_Pnt& m) { return same(m.X(), 26) && same(m.Y(), y, 1e-4) && same(m.Z(), 15.5, 1e-4); });
  return p;
}

// What the earlier rounding of 2 took from the upper layer's corner, 1 in
// from its side.
double taken_before() { return 2.0 - 0.5 * std::sqrt(3.0) - kPi / 3.0; }

// The reported shape: one edge, the other, both; the new cylinder's axis is 2
// from the side and from the front beyond the earlier rounding, which stays
// below the step's floor.
void test_upper_layer_beside_the_earlier_roundings() {
  const Plate p = plate();
  CHECK(port::valid(p.body));
  CHECK(p.left.size() == 1 && p.right.size() == 1);
  if (p.left.size() != 1 || p.right.size() != 1) {
    return;
  }
  const double right_angle = 0.5 * kPi;
  const double sharp = 27.0 * 80.0 * 15.0 + 25.0 * 80.0 - 30.0 * corner(2.0, right_angle);
  const double one = sharp - corner(2.0, right_angle) - taken_before();
  const TopoDS_Shape left = port::rounded(p.body, p.left, 2.0);
  check_result(left, p.body, one, 1, "the left edge");
  CHECK(faces_at(left, 3, 78, 2) == 1);
  CHECK(cylinders_about(left, 2, 78, 2) == 1);
  const TopoDS_Shape right = port::rounded(p.body, p.right, 2.0);
  check_result(right, p.body, one, 1, "the right edge");
  CHECK(faces_at(right, 24, 78, 2) == 1);
  const TopoDS_Shape both = port::rounded(p.body, {p.left[0], p.right[0]}, 2.0);
  check_result(both, p.body, sharp - 2.0 * corner(2.0, right_angle), 2, "both edges");
  CHECK(faces_at(both, 3, 78, 2) == 1);
  CHECK(faces_at(both, 24, 78, 2) == 1);
  // Smaller than the earlier one, where no ball fits beside it either (from
  // 1.5 on); at 1.4 and 3 the kernel's own walk goes on to the face beyond.
  for (const double r : {1.4, 1.6, 3.0}) {
    const std::string what = "the left edge with " + std::to_string(r);
    const TopoDS_Shape other = port::rounded(p.body, p.left, r);
    check_result(other, p.body, sharp - corner(r, right_angle) - taken_before(), 1, what.c_str());
    if (r == 1.6) { // the walk has no section here: the exact cylinder
      CHECK(cylinders_about(other, 1 + r, 80 - r, r) == 1);
    }
  }
}

// The edge between two caps: the earlier rounding goes whole.
void test_earlier_rounding_between_two_caps() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(27, 80, 5).Shape();
  const TopoDS_Shape once = port::rounded(
      box, port::edges_where(box, [](const gp_Pnt& m) { return same(m.X(), 0) && same(m.Y(), 80); }), 2.0);
  CHECK(!once.IsNull());
  const TopoDS_Shape side = BRepPrimAPI_MakeBox(gp_Pnt(-1, -1, -1), 2, 82, 7).Shape();
  const TopoDS_Shape body = BRepAlgoAPI_Cut(once, side).Shape();
  CHECK(port::valid(body));
  const double y = 78.0 + std::sqrt(3.0);
  const std::vector<TopoDS_Edge> edge = port::edges_where(
      body, [y](const gp_Pnt& m) { return same(m.X(), 1) && same(m.Y(), y, 1e-4) && same(m.Z(), 2.5); });
  CHECK(edge.size() == 1);
  const TopoDS_Shape result = port::rounded(body, edge, 2.0);
  check_result(result, body, 5.0 * (26.0 * 80.0 - corner(2.0, 0.5 * kPi)), 0, "between two caps");
  if (!result.IsNull()) {
    CHECK(faces_at(result, 3, 78, 2) == 1);
    CHECK(cylinders_about(result, 2, 78, 2) == 0);
  }
}

// The edge between two step floors (a tongue between two blocks): the earlier
// rounding is parted in two.
void test_earlier_rounding_between_two_steps() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(27, 80, 13).Shape();
  const TopoDS_Shape once = port::rounded(
      box, port::edges_where(box, [](const gp_Pnt& m) { return same(m.X(), 0) && same(m.Y(), 80); }), 2.0);
  CHECK(!once.IsNull());
  const TopoDS_Shape groove = BRepPrimAPI_MakeBox(gp_Pnt(-1, -1, 5), 2, 82, 3).Shape();
  const TopoDS_Shape body = BRepAlgoAPI_Cut(once, groove).Shape();
  CHECK(port::valid(body));
  const double y = 78.0 + std::sqrt(3.0);
  const std::vector<TopoDS_Edge> edge = port::edges_where(
      body, [y](const gp_Pnt& m) { return same(m.X(), 1) && same(m.Y(), y, 1e-4) && same(m.Z(), 6.5); });
  CHECK(edge.size() == 1);
  const double lost = corner(2.0, 0.5 * kPi);
  const TopoDS_Shape result = port::rounded(body, edge, 2.0);
  check_result(result, body, 10.0 * (27.0 * 80.0 - lost) + 3.0 * (26.0 * 80.0 - lost), 2, "between two steps");
  if (!result.IsNull()) {
    CHECK(faces_at(result, 3, 78, 2) == 1);
    CHECK(cylinders_about(result, 2, 78, 2) == 2);
  }
}

// The upright edge at (x, 78 + sqrt(3)), its middle at z: beside an earlier
// rounding of 2 about (2, 78) or (25, 78), 1 in from the side it rounded.
std::vector<TopoDS_Edge> lip_edge(const TopoDS_Shape& body, double x, double z) {
  const double y = 78.0 + std::sqrt(3.0);
  return port::edges_where(body, [x, y, z](const gp_Pnt& m) {
    return same(m.X(), x) && same(m.Y(), y, 1e-4) && same(m.Z(), z, 1e-4);
  });
}

// The reported part's shape: a slot 27 wide through a plate, open at the
// front, its upright edges rounded with 2; above 15 a lip of 1 at each side.
// The lip's edges beside the roundings are concave: the body grows, the lip's
// underside and the top up to the new rounding.
void test_slot_under_a_lip() {
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-30, 0, 0), 87, 100, 16).Shape();
  const TopoDS_Shape wide = BRepPrimAPI_MakeBox(gp_Pnt(0, -1, -1), 27, 81, 16).Shape();
  const TopoDS_Shape narrow = BRepPrimAPI_MakeBox(gp_Pnt(1, -1, 14), 25, 81, 3).Shape();
  const TopoDS_Shape slot = BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(plate, wide).Shape(), narrow).Shape();
  // (As the import makes it: the kernel alone does not round the edges up to
  // the lip, so the lip is taken out, the edges are rounded through the plate
  // and the lip is put back, its faces joined with the plate's.)
  const TopoDS_Shape through = BRepPrimAPI_MakeBox(gp_Pnt(0, -1, -1), 27, 81, 18).Shape();
  const TopoDS_Shape lip = BRepAlgoAPI_Common(slot, through).Shape();
  const TopoDS_Shape without_lip = BRepAlgoAPI_Cut(plate, through).Shape();
  const TopoDS_Shape once = port::rounded(without_lip, port::edges_where(without_lip, [](const gp_Pnt& m) {
                                            return same(m.Y(), 80) && same(m.Z(), 8) &&
                                                   (same(m.X(), 0) || same(m.X(), 27));
                                          }),
                                          2.0);
  CHECK(!once.IsNull());
  if (once.IsNull()) {
    return;
  }
  ShapeUpgrade_UnifySameDomain joined(BRepAlgoAPI_Fuse(once, lip).Shape());
  joined.Build();
  const TopoDS_Shape body = joined.Shape();
  CHECK(!body.IsNull() && port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> left = lip_edge(body, 1, 15.5);
  const std::vector<TopoDS_Edge> right = lip_edge(body, 26, 15.5);
  CHECK(left.size() == 1 && right.size() == 1);
  if (left.size() != 1 || right.size() != 1) {
    return;
  }
  const double lost = corner(2.0, 0.5 * kPi);
  const double sharp = 87.0 * 100.0 * 16.0 - 27.0 * 80.0 * 15.0 - 25.0 * 80.0 + 30.0 * lost;
  const TopoDS_Shape one = port::rounded(body, left, 2.0);
  check_result(one, body, sharp + lost + taken_before(), 1, "a slot's left edge");
  if (!one.IsNull()) {
    CHECK(faces_at(one, 3, 78, 2) == 1);
    CHECK(cylinders_about(one, 2, 78, 2) == 1);
  }
  const TopoDS_Shape both = port::rounded(body, {left[0], right[0]}, 2.0);
  check_result(both, body, sharp + 2.0 * lost, 2, "both of a slot's edges");
  if (!both.IsNull()) {
    CHECK(faces_at(both, 3, 78, 2) == 1);
    CHECK(faces_at(both, 24, 78, 2) == 1);
  }
}

// A blind pocket's corner, its side moved in by 1: the pocket's floor is cut
// along the rounding, the top grows up to it.
void test_blind_pocket() {
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-30, 0, 0), 87, 100, 16).Shape();
  const TopoDS_Shape pocket =
      BRepAlgoAPI_Cut(plate, BRepPrimAPI_MakeBox(gp_Pnt(0, -1, 11), 27, 81, 7).Shape()).Shape();
  const TopoDS_Shape once = port::rounded(
      pocket, port::edges_where(pocket, [](const gp_Pnt& m) { return same(m.X(), 0) && same(m.Y(), 80); }), 2.0);
  CHECK(!once.IsNull());
  ShapeUpgrade_UnifySameDomain joined(
      BRepAlgoAPI_Fuse(once, BRepPrimAPI_MakeBox(gp_Pnt(-1, 0, 11), 2, 81, 5).Shape()).Shape());
  joined.Build();
  const TopoDS_Shape body = joined.Shape();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> edge = lip_edge(body, 1, 13.5);
  CHECK(edge.size() == 1);
  const TopoDS_Shape result = port::rounded(body, edge, 2.0);
  check_result(result, body, 87.0 * 100.0 * 16.0 - 5.0 * (26.0 * 80.0 - corner(2.0, 0.5 * kPi)), 0,
               "a blind pocket");
}

// A column on a foot plate (convex): the foot's face grows over the corner.
void test_column_on_a_foot() {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(0, 10, 0), 27, 70, 9).Shape();
  const TopoDS_Shape once = port::rounded(
      block, port::edges_where(block, [](const gp_Pnt& m) { return same(m.X(), 0) && same(m.Y(), 80); }), 2.0);
  CHECK(!once.IsNull());
  const TopoDS_Shape column =
      BRepAlgoAPI_Cut(once, BRepPrimAPI_MakeBox(gp_Pnt(-1, 0, -1), 2, 90, 11).Shape()).Shape();
  const TopoDS_Shape body =
      BRepAlgoAPI_Fuse(BRepPrimAPI_MakeBox(gp_Pnt(-30, 0, -5), 87, 100, 5).Shape(), column).Shape();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> edge = lip_edge(body, 1, 4.5);
  CHECK(edge.size() == 1);
  const TopoDS_Shape result = port::rounded(body, edge, 2.0);
  check_result(result, body, 87.0 * 100.0 * 5.0 + 9.0 * (26.0 * 70.0 - corner(2.0, 0.5 * kPi)), 0,
               "a column on a foot");
}

// Another geometry: a corner of 70 degrees, the edge between a step's floor
// and a cap.
void test_acute_corner() {
  const double angle = 70.0 * kPi / 180.0;
  const double set_back = 0.8 / std::sin(angle);
  const gp_Vec along(40.0 * std::cos(angle), 40.0 * std::sin(angle), 0.0);
  const auto prism = [&along](double x1, double x2, double z, double height) {
    const gp_Vec beyond = 0.05 * along;
    const gp_Pnt a(x1, 0, z), b(x2, 0, z);
    const bool block = z == 0.0;
    const gp_Vec start = block ? gp_Vec(0, 0, 0) : -beyond;
    const gp_Vec end = block ? along : along + beyond;
    BRepBuilderAPI_MakePolygon outline(a.Translated(start), b.Translated(start), b.Translated(end),
                                       a.Translated(end), true);
    return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Face(), gp_Vec(0, 0, height)).Shape();
  };
  const TopoDS_Shape block = prism(0, 40, 0, 8);
  const TopoDS_Shape once = port::rounded(
      block,
      port::edges_where(block, [](const gp_Pnt& m) { return same(m.X(), 0) && same(m.Y(), 0) && same(m.Z(), 4); }),
      1.5);
  CHECK(!once.IsNull());
  // The upper layer's side set back.
  const TopoDS_Shape body = BRepAlgoAPI_Cut(once, prism(-3, set_back, 6, 3)).Shape();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> edge = port::edges_where(
      body, [](const gp_Pnt& m) { return m.X() < 5 && m.Y() < 5 && same(m.Z(), 7, 1e-4) && m.Y() > 1e-3; });
  // (The upright edges of the upper layer there: the one to round and the
  // earlier rounding's tangent edge, which lies on y = 0.)
  CHECK(edge.size() == 1);
  if (edge.size() != 1) {
    return;
  }
  const double volume = 6.0 * (1600.0 * std::sin(angle) - corner(1.5, angle)) +
                        2.0 * ((40.0 - set_back) * 40.0 * std::sin(angle) - corner(1.5, angle));
  check_result(port::rounded(body, edge, 1.5), body, volume, 1, "the acute corner");
}

} // namespace

MITCAD_PORT_TEST("6217", test_upper_layer_beside_the_earlier_roundings);
MITCAD_PORT_TEST("6217", test_earlier_rounding_between_two_caps);
MITCAD_PORT_TEST("6217", test_earlier_rounding_between_two_steps);
MITCAD_PORT_TEST("6217", test_slot_under_a_lip);
MITCAD_PORT_TEST("6217", test_blind_pocket);
MITCAD_PORT_TEST("6217", test_column_on_a_foot);
MITCAD_PORT_TEST("6217", test_acute_corner);
