// SPDX-License-Identifier: MIT
// Port patch 2993: a guide whose end span runs along its spine's straight
// extension runs on straight past its end (mitcad#2993, GitHub #978).
//
// A plate 60 x 50, 10 thick, with an opening: an elliptical arc (semiaxes
// 20 and 17.5 about (0, -22.5), its major axis along x) round the bottom
// from (-17.186, -13.550) to (17.186, -13.550), two arcs of radius 6 up to
// the line y = -11.550 (they meet it tangentially) and that line. The arcs
// meet the ellipse at 7.59 degrees: there the walls meet at slightly concave
// vertical edges. The start face's edges chamfered with OCCT's chamfer: the
// ellipse's bevel and the arcs' meet at those corners, where the chamfer
// extends each spine by its tangent past the vertex, only 0.06 at 0.3 (the
// bevels' contacts cross that near the vertex), and the ellipse's guide (a
// B-spline of degree 9) ends in a span that short along that extension. The
// walk to the corner goes on past the guide's end, where the guide was its
// end span's polynomial continued: it turned back within half a millimetre,
// the walk's section through the vertex was found on it 0.57 further on, and
// the bevel's approximation failed ("compute of chamfer failed") at 0.1 to
// 1 (at 1 only with the opening's straight chain given first). Now the
// guide runs on straight there, as the spine does.
//
// The volume taken away: the bevel's section is the right triangle with legs
// d in the edge's normal plane, so each edge takes d^2 / 2 times its length
// plus d^3 / 6 times the angle it turns through (its centroid d / 3 inside
// the curve: the opening's material lies outside its curves); the outline's
// four convex corners give back d^3 / 3 each (the bevels overlap there), and
// at each of the opening's two slightly concave corners the bevels run on
// into the wedge between the edges' normals, d^3 / 3 tan(phi / 2) more for
// straight edges meeting at phi (curved ones differ by a small part of that).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GProp_GProps.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Elips.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHeight = 10.0;

// The design's points (sketch coordinates as stored).
constexpr double kCx = -9.166036659780683e-11;
constexpr double kCy = -22.500000000053944;
constexpr double kMajor = 20.0;
constexpr double kMinor = 17.5;
constexpr double kArcY = -17.54950000005395;    // the radius 6 arcs' centres
constexpr double kArcX = 12.714039780495334;    // (-kArcX, kArcY) and (kArcX, kArcY)
constexpr double kLineY = -11.54950000005395;   // the line, 6 above them
constexpr double kKinkX = 17.186175735494913;   // the arcs meet the ellipse at
constexpr double kKinkY = -13.54950000005395;   // (-kKinkX, kKinkY) and (kKinkX, kKinkY)

// The ellipse's parameter of a point of it, its major axis along -x (as
// the sketch's major point (-20, -22.5) has it): x = cx - a cos t, y = cy -
// b sin t.
double ellipse_parameter(double x, double y) {
  return std::atan2(-(y - kCy) / kMinor, -(x - kCx) / kMajor);
}

// The angle at which a radius 6 arc meets the ellipse: between the arc's
// radius and the ellipse's normal at the left corner.
double kink() {
  const double arc_normal = std::atan2(kKinkY - kArcY, -kKinkX + kArcX);
  const double ellipse_normal = std::atan2((kKinkY - kCy) / (kMinor * kMinor), (-kKinkX - kCx) / (kMajor * kMajor));
  return std::abs(ellipse_normal - arc_normal);
}

struct Plate {
  TopoDS_Shape body;
  std::vector<TopoDS_Edge> outline;  // the start face's outline edges
  std::vector<TopoDS_Edge> opening;  // its opening's: arc, ellipse, arc, line
  double length = 0.0;               // of all the start face's edges
};

Plate plate() {
  const double pi = test::kPi;
  const gp_Elips ellipse(gp_Ax2(gp_Pnt(kCx, kCy, 0.0), gp::DZ(), -gp::DX()), kMajor, kMinor);
  double from = ellipse_parameter(-kKinkX, kKinkY);
  double to = ellipse_parameter(kKinkX, kKinkY);
  while (to <= from) {
    to += 2.0 * pi;
  }
  const double meet = std::atan2(kKinkY - kArcY, kKinkX - kArcX);  // the right arc's end at the ellipse
  BRepBuilderAPI_MakeWire opening;
  opening.Add(BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(gp_Pnt(-kArcX, kArcY, 0.0), gp::DZ()), 6.0), 0.5 * pi,
                                      pi - meet)
                .Edge());
  opening.Add(BRepBuilderAPI_MakeEdge(ellipse, from, to).Edge());
  opening.Add(
    BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(gp_Pnt(kArcX, kArcY, 0.0), gp::DZ()), 6.0), meet, 0.5 * pi).Edge());
  opening.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(kArcX, kLineY, 0.0), gp_Pnt(-kArcX, kLineY, 0.0)).Edge());
  CHECK(opening.IsDone());
  const TopoDS_Face hole = BRepBuilderAPI_MakeFace(opening.Wire(), true).Face();
  BRepBuilderAPI_MakePolygon outline(gp_Pnt(-30.0, -50.0, 0.0), gp_Pnt(30.0, -50.0, 0.0), gp_Pnt(30.0, 0.0, 0.0),
                                     gp_Pnt(-30.0, 0.0, 0.0), true);
  const TopoDS_Face outer = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const TopoDS_Shape face = BRepAlgoAPI_Cut(outer, hole).Shape();
  Plate p;
  p.body = BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, kHeight)).Shape();
  for (TopExp_Explorer it(p.body, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face f = TopoDS::Face(it.Current());
    const BRepAdaptor_Surface surface(f);
    if (surface.GetType() != GeomAbs_Plane || std::abs(surface.Plane().Location().Z()) > 1e-9 ||
        std::abs(surface.Plane().Axis().Direction().Z()) < 0.999) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::LinearProperties(f, props);
    p.length = props.Mass();
    p.outline = port::edges_where(f, [](const gp_Pnt& m) {
      return std::abs(std::abs(m.X()) - 30.0) < 1e-6 || std::abs(m.Y()) < 1e-6 || std::abs(m.Y() + 50.0) < 1e-6;
    });
    // The opening's edges in its wire's order: the left arc, the ellipse,
    // the right arc and the line.
    const auto opening_edge = [&f](double x0, double x1, double y0, double y1) {
      const std::vector<TopoDS_Edge> edges = port::edges_where(
        f, [&](const gp_Pnt& m) { return m.X() > x0 && m.X() < x1 && m.Y() > y0 && m.Y() < y1; });
      return edges.size() == 1 ? edges.front() : TopoDS_Edge();
    };
    p.opening = {opening_edge(-17.2, -12.7, -13.6, -11.5), opening_edge(-1.0, 1.0, -41.0, -39.0),
                 opening_edge(12.7, 17.2, -13.6, -11.5), opening_edge(-1.0, 1.0, -11.6, -11.5)};
  }
  return p;
}

// The volume an equal distance chamfer d of the edges takes away: of the
// whole face when `opening_only` is false.
double taken(const Plate& p, double d, bool opening_only) {
  const double pi = test::kPi;
  const double phi = kink();
  const double outline_length = 220.0;
  const double length = opening_only ? p.length - outline_length : p.length;
  double v = 0.5 * d * d * length;
  v += d * d * d / 6.0 * (2.0 * pi - 2.0 * phi);         // the opening's curves turn through 2 pi less the kinks
  v += 2.0 * d * d * d / 3.0 * std::tan(0.5 * phi);      // its two concave corners
  if (!opening_only) {
    v -= 4.0 * d * d * d / 3.0;                         // the outline's convex corners
  }
  return v;
}

bool all_found(const Plate& p) {
  bool found = !p.body.IsNull() && p.outline.size() == 4 && p.opening.size() == 4 && p.length > 0.0;
  for (const TopoDS_Edge& e : p.opening) {
    found = found && !e.IsNull();
  }
  return found;
}

void check_chamfer(const Plate& p, const char* what, const std::vector<TopoDS_Edge>& edges, double d, int faces,
                   bool opening_only) {
  const TopoDS_Shape result = port::chamfered(p.body, edges, d);
  const bool ok = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  if (!ok) {
    std::printf("%s at %g: not a valid solid\n", what, d);
  }
  CHECK(ok);
  if (!ok) {
    return;
  }
  CHECK(port::count_of(result, TopAbs_FACE) == faces);
  const double removed = port::volume_of(p.body) - port::volume_of(result);
  const double expected = taken(p, d, opening_only);
  std::printf("%s at %g: %.6f taken away, expected %.6f\n", what, d, removed, expected);
  // The concave corners' term is that of straight edges: within 2e-3 d.
  CHECK(std::abs(removed - expected) <= 2e-3 * d);
}

// The whole start face and the opening's rim, at 0.1, 0.3 (the report's
// size), 0.5 and 1, the opening's edges given from the left arc and from
// the ellipse: one valid solid, every edge bevelled (18 or 14 faces, no
// corner faces) and the volume above.
void test_start_face_and_opening_rim() {
  const Plate p = plate();
  CHECK(all_found(p));
  if (!all_found(p)) {
    return;
  }
  CHECK(std::abs(port::volume_of(p.body) - 20452.424548818) < 1e-5);
  std::vector<TopoDS_Edge> face = p.outline;
  face.insert(face.end(), p.opening.begin(), p.opening.end());
  const std::vector<TopoDS_Edge> ellipse_first{p.opening[1], p.opening[3], p.opening[2], p.opening[0]};
  for (const double d : {0.1, 0.3, 0.5, 1.0}) {
    check_chamfer(p, "the start face", face, d, 18, false);
    check_chamfer(p, "the opening's rim", p.opening, d, 14, true);
    check_chamfer(p, "the opening's rim from the ellipse", ellipse_first, d, 14, true);
  }
}

// At 2 the extension is long enough without the patch: as before, the
// same solid.
void test_start_face_at_two() {
  const Plate p = plate();
  if (!all_found(p)) {
    CHECK(false);
    return;
  }
  std::vector<TopoDS_Edge> face = p.outline;
  face.insert(face.end(), p.opening.begin(), p.opening.end());
  check_chamfer(p, "the start face", face, 2.0, 18, false);
}

} // namespace

MITCAD_PORT_TEST("2993", test_start_face_and_opening_rim);
MITCAD_PORT_TEST("2993", test_start_face_at_two);
