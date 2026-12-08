// SPDX-License-Identifier: MIT
// Port patch 3433: an analytic rounding carried across a seam onto the short
// piece past it at the stripe's end (mitcad#3433).
//
// A cone frustum's top rim with a round notch centred on the rim, its near
// side 1e-4 from the cone's seam line, and the top's loop (the rim and the
// notch's edge) rounded. The rim is a long edge from the notch's far vertex
// round to the seam and an edge of 3e-5 from the seam to the notch's near
// vertex. The rim's rounding is a torus (an analytic piece) up to the seam,
// and a piece of its own past the seam up to the notch's wall, its surface's
// parameters starting at the seam. The corner with the notch's rounding
// finds the two contacts' crossing on the top 0.09 back, before that piece's
// start: taken round the surface's period, the corner's face twisted and the
// solid came out invalid. The torus is now carried on across the seam to the
// stripe's end and split back into two pieces on that one surface.
//
// Each result is one valid solid, and the volume it takes away is the one it
// takes with the notch turned 0.3 rad away from the seam (the bodies are the
// same all round).
//
// Chamfers alike (mitcad#3573): a frustum of 25 to 10 over 50 with a notch of
// 1.2 centred on its top's rim, the rim and the notch's edge chamfered 2
// across the top and 1 down, the notch's near side 1e-4, 0.1 and 0.5 clear
// of the seam. With 1e-4 the bevels' corner failed; with 0.1 and 0.5 the
// rim's two ends, once its end piece was carried across the seam, were joined
// over the notch and the notch's own bevel was dropped (a valid solid 2.8
// too large). Each is one valid solid with the exact mitre's volume.
//
// The notch within a width or so of the seam (mitcad#3616): the chamfer with
// the notch 0.7, 1.0 and 1.6 clear, the exact mitre's volume; the loop
// rounded 1 (0.3, 0.5, 0.8 clear) and 2 (0.7, 1.0, 1.6 clear), the volume of
// the notch turned away. Each was an invalid solid before.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Map.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

struct Frustum {
  double bottom;   // the radius at z = 0
  double top;      // the radius at the top
  double height;   // the top's z
  double notch;    // the notch's radius
  double depth;    // the notch's depth below the top
  double rounding; // the rounding's radius
};

// The edges rounded with radius r as MitCad's Fillet builds them: the
// contours stop where their edges turn and are carried across notches.
TopoDS_Shape rounded_as_mitcad(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, double r) {
  BRepFilletAPI_MakeFillet                               fillet(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  fillet.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    if (fillet.Contour(edge) == 0) {
      fillet.Add(r, edge);
    }
  }
  fillet.CarryChainsAcrossNotches();
  return port::built(fillet, "fillet");
}

// The volume of `shape` in a box about the frustum's top (a tall cone's whole
// volume integrates too coarsely for a rounding of a few thousandths).
double volume_at_top(const Frustum& f, const TopoDS_Shape& shape) {
  const double       w   = 2.0 * f.top;
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-w, -w, f.height - 2.0 * f.depth), 2.0 * w, 2.0 * w,
                                               3.0 * f.depth)
                             .Shape();
  return port::volume_of(BRepAlgoAPI_Common(shape, box).Shape());
}

// The frustum with the notch centred on its top's rim, its near side 1e-4
// past the angle `turn` from the seam, and the top's loop rounded: the volume
// the rounding takes away, or -1 when it is not one valid solid.
double taken(const Frustum& f, double turn, const char* what) {
  // (The frames as DRAW's pcone and pcylinder: the seams at +x.)
  const TopoDS_Shape cone =
    BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp::DZ(), gp::DX()), f.bottom, f.top, f.height).Shape();
  const double       angle = turn + (f.notch + 1e-4) / f.top;
  const gp_Pnt       foot(f.top * std::cos(angle), f.top * std::sin(angle), f.height - f.depth);
  const TopoDS_Shape notch = BRepPrimAPI_MakeCylinder(gp_Ax2(foot, gp::DZ(), gp::DX()), f.notch, f.depth).Shape();
  const TopoDS_Shape body  = BRepAlgoAPI_Cut(cone, notch).Shape();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> edges =
    port::edges_where(body, [&](const gp_Pnt& m) { return std::abs(m.Z() - f.height) < 1e-6; });
  // (The rim, split at the seam's vertex, and the notch's arc.)
  CHECK(edges.size() == 3);
  const TopoDS_Shape result = rounded_as_mitcad(body, edges, f.rounding);
  const bool         ok     = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  if (!ok) {
    std::printf("%s: not one valid solid\n", what);
    return -1.0;
  }
  const double volume = volume_at_top(f, body) - volume_at_top(f, result);
  std::printf("%s: took %.10f\n", what, volume);
  return volume;
}

void check_frustum(const Frustum& f, const char* what) {
  const double beside = taken(f, 0.0, what);
  const double away   = taken(f, 0.3, "  the notch turned away from the seam");
  CHECK(beside > 0.0 && away > 0.0);
  // (In the lab both took the same to seven digits.)
  CHECK(std::abs(beside - away) <= 1e-5 * away);
}

void test_funnel_rounded_narrower_than_the_notch() {
  // (A rounding narrower than the notch: its ends meet the notch's own
  // rounding at the notch's vertices; 0.0065991.)
  check_frustum({2.0, 1.0, 3.0, 0.12, 1.0, 0.1}, "frustum of 2 to 1, notch of 0.12, rounded 0.1");
}

void test_funnel_rounded_wider_than_the_notch() {
  // (0.0129386.)
  check_frustum({2.0, 1.0, 3.0, 0.12, 1.0, 0.14}, "frustum of 2 to 1, notch of 0.12, rounded 0.14");
}

void test_tall_tip_rounded() {
  // (A frustum 1000 tall, 3 to 0.5, a notch of 0.06, rounded 0.07; 0.003236.)
  check_frustum({3.0, 0.5, 1000.0, 0.06, 0.5, 0.07}, "frustum of 3 to 0.5, notch of 0.06, rounded 0.07");
}

// The chamfered frustum of 25 to 10 over 50.
constexpr double kNotch  = 1.2;
constexpr double kAcross = 2.0;
constexpr double kDown   = 1.0;

TopoDS_Shape big_cone() {
  return BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp::DZ(), gp::DX()), 25.0, 10.0, 50.0).Shape();
}

// The notch's axis at height z, its near side `clear` along the rim from the
// seam.
gp_Pnt notch_axis(double clear, double z) {
  const double a = 2.0 * std::asin(kNotch / 20.0) + clear / 10.0;
  return gp_Pnt(10.0 * std::cos(a), 10.0 * std::sin(a), z);
}

std::vector<TopoDS_Edge> top_edges(const TopoDS_Shape& shape) {
  return port::edges_where(shape, [](const gp_Pnt& m) { return std::abs(m.Z() - 50.0) < 1e-6; });
}

TopoDS_Shape chamfered_top(const TopoDS_Shape& shape) {
  TopoDS_Face top;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More() && top.IsNull(); it.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Location().Z() - 50.0) < 1e-6) {
      top = TopoDS::Face(it.Current());
    }
  }
  CHECK(!top.IsNull());
  BRepFilletAPI_MakeChamfer chamfer(shape);
  chamfer.SetTangentEdges(true);
  for (const TopoDS_Edge& edge : top_edges(shape)) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(kAcross, kDown, edge, top);
    }
  }
  return port::built(chamfer, "chamfer");
}

void check_chamfer_clear_of_the_seam(double clear) {
  const TopoDS_Shape notch =
    BRepPrimAPI_MakeCylinder(gp_Ax2(notch_axis(clear, 40.0), gp::DZ(), gp::DX()), kNotch, 10.0).Shape();
  const TopoDS_Shape body = BRepAlgoAPI_Cut(big_cone(), notch).Shape();
  CHECK(port::valid(body));
  // (The rim, split at the seam's vertex, and the notch's arc.)
  CHECK(top_edges(body).size() == 3);
  const TopoDS_Shape result = chamfered_top(body);
  const bool         ok     = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  if (!ok) {
    std::printf("cone chamfered, notch %g clear of the seam: not one valid solid\n", clear);
  }
  CHECK(ok);
  // The exact mitre: the whole rim chamfered, then the notch and its bevel
  // cut (a cone from radius 1.2 at z = 49 to 3.2 at z = 50, its apex at
  // z = 48.4).
  const TopoDS_Shape whole_rim = chamfered_top(big_cone());
  CHECK(!whole_rim.IsNull());
  const TopoDS_Shape countersink =
    BRepPrimAPI_MakeCone(gp_Ax2(notch_axis(clear, 48.4), gp::DZ(), gp::DX()), 0.0, 4.2, 2.1).Shape();
  const TopoDS_Shape exact =
    BRepAlgoAPI_Cut(BRepAlgoAPI_Common(body, whole_rim).Shape(), countersink).Shape();
  const double taken = port::volume_of(body) - port::volume_of(result);
  const double want  = port::volume_of(body) - port::volume_of(exact);
  std::printf("cone chamfered, notch %g clear of the seam: took %.8f, exact %.8f\n", clear, taken, want);
  CHECK(want > 50.0);
  CHECK(std::abs(taken - want) <= 1e-6 * want);
}

void test_cone_rim_and_notch_chamfered_beside_the_seam() {
  // (In the lab each took the exact mitre's volume to the 1e-8 the volumes
  // are integrated to; 0.1 and 0.5 took 2.8 less before the join's check.)
  for (const double clear : {1e-4, 0.1, 0.5}) {
    check_chamfer_clear_of_the_seam(clear);
  }
}

// mitcad#3616: the notch within a width or so of the seam. The end piece
// past the seam is then longer than the quarter of the blend's width the
// step first took, and the corner at the notch's near vertex still reaches
// back across the seam: the bevels' contacts on the top cross 1.6 back along
// the rim from the notch's vertex (rounded 1: 0.87). Before, the chamfer with
// the notch 0.7 to 1.6 clear and the roundings of 1 (0.3 to 0.8 clear) and 2
// (0.7 to 1.6 clear) were invalid solids, the end piece's face running round
// the whole cone.
void test_cone_rim_and_notch_chamfered_within_a_width_of_the_seam() {
  // (In the lab each took the exact mitre's volume, 50951.7422 left.)
  for (const double clear : {0.7, 1.0, 1.6}) {
    check_chamfer_clear_of_the_seam(clear);
  }
}

// The frustum of 25 to 10 with the notch of 1.2 centred on its top's rim,
// its near side `clear` from the seam past the angle `turn`, the top's loop
// rounded r: the volume taken away, or -1 when not one valid solid.
double big_cone_rounding_taken(double clear, double turn, double r) {
  const double       a = 2.0 * std::asin(kNotch / 20.0) + clear / 10.0 + turn;
  const gp_Pnt       foot(10.0 * std::cos(a), 10.0 * std::sin(a), 40.0);
  const TopoDS_Shape notch = BRepPrimAPI_MakeCylinder(gp_Ax2(foot, gp::DZ(), gp::DX()), kNotch, 10.0).Shape();
  const TopoDS_Shape body  = BRepAlgoAPI_Cut(big_cone(), notch).Shape();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> edges = top_edges(body);
  // (The rim, split at the seam's vertex, and the notch's arc.)
  CHECK(edges.size() == 3);
  const TopoDS_Shape result = rounded_as_mitcad(body, edges, r);
  const bool         ok     = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  if (!ok) {
    std::printf("cone rounded %g, notch %g clear of the seam (turned %g): not one valid solid\n", r, clear, turn);
    return -1.0;
  }
  const double volume = port::volume_of(body) - port::volume_of(result);
  std::printf("cone rounded %g, notch %g clear of the seam (turned %g): took %.8f\n", r, clear, turn, volume);
  return volume;
}

void test_cone_rim_and_notch_rounded_within_a_width_of_the_seam() {
  // (In the lab each left the volume of the notch turned away: 51002.5464
  // rounded 1, 50981.3956 rounded 2.)
  for (const double r : {1.0, 2.0}) {
    const double away = big_cone_rounding_taken(1.0, 0.3, r);
    CHECK(away > 1.0);
    const std::vector<double> clears = r == 1.0 ? std::vector<double>{0.3, 0.5, 0.8} : std::vector<double>{0.7, 1.0, 1.6};
    for (const double clear : clears) {
      const double beside = big_cone_rounding_taken(clear, 0.0, r);
      CHECK(beside > 0.0);
      CHECK(std::abs(beside - away) <= 1e-5 * away);
    }
  }
}

// The step only where the piece past the seam lies on the analytic piece's
// surface: a cylinder of 20 (80 tall) with a notch of 2.4 whose near side is
// 6 clear of the seam, the rim split at the seam's vertex, the piece from the
// seam to the notch rounded from 2.8 to 5.6 halfway and back, the notch's
// edge 2.8. The rest of the rim is a torus whose contacts meet the piece's
// ends; carried on across the piece it took the piece's place and the body
// took the constant radius' 208.19. In the lab the variable piece is kept:
// one valid solid taking 220.841.
void test_variable_piece_past_the_seam_kept() {
  const TopoDS_Shape cylinder =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp::DZ(), gp::DX()), 20.0, 80.0).Shape();
  const double       a = (2.4 + 6.0) / 20.0;
  const TopoDS_Shape notch =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(20.0 * std::cos(a), 20.0 * std::sin(a), 40.0), gp::DZ(), gp::DX()), 2.4,
                             80.0)
      .Shape();
  const TopoDS_Shape body = BRepAlgoAPI_Cut(cylinder, notch).Shape();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> piece = port::edges_where(body, [](const gp_Pnt& m) {
    return std::abs(m.Z() - 80.0) < 1e-6 && std::abs(std::hypot(m.X(), m.Y()) - 20.0) < 1e-4 && m.Y() > 0.0
           && m.Y() < 6.0;
  });
  const std::vector<TopoDS_Edge> notch_edge = port::edges_where(body, [a](const gp_Pnt& m) {
    return std::abs(m.Z() - 80.0) < 1e-6
           && std::abs(std::hypot(m.X() - 20.0 * std::cos(a), m.Y() - 20.0 * std::sin(a)) - 2.4) < 1e-4;
  });
  // (The piece's middle lies 3 along the rim from the seam.)
  CHECK(piece.size() == 1);
  CHECK(notch_edge.size() == 1);
  BRepFilletAPI_MakeFillet     fillet(body);
  NCollection_Array1<gp_Pnt2d> law(1, 3);
  law(1) = gp_Pnt2d(0.0, 2.8);
  law(2) = gp_Pnt2d(0.5, 5.6);
  law(3) = gp_Pnt2d(1.0, 2.8);
  fillet.Add(law, piece.front());
  NCollection_Array1<gp_Pnt2d> constant(1, 2);
  constant(1) = gp_Pnt2d(0.0, 2.8);
  constant(2) = gp_Pnt2d(1.0, 2.8);
  fillet.Add(constant, notch_edge.front());
  const TopoDS_Shape result = port::built(fillet, "fillet");
  const bool         ok     = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  if (!ok) {
    std::printf("cylinder, variable piece past the seam: not one valid solid\n");
  }
  CHECK(ok);
  const double taken = port::volume_of(body) - port::volume_of(result);
  std::printf("cylinder, variable piece past the seam: took %.6f\n", taken);
  CHECK(std::abs(taken - 220.841) <= 1e-4 * 220.841);
}

} // namespace

MITCAD_PORT_TEST("3433", test_funnel_rounded_narrower_than_the_notch);
MITCAD_PORT_TEST("3433", test_funnel_rounded_wider_than_the_notch);
MITCAD_PORT_TEST("3433", test_tall_tip_rounded);
MITCAD_PORT_TEST("3433", test_cone_rim_and_notch_chamfered_beside_the_seam);
MITCAD_PORT_TEST("3433", test_cone_rim_and_notch_chamfered_within_a_width_of_the_seam);
MITCAD_PORT_TEST("3433", test_cone_rim_and_notch_rounded_within_a_width_of_the_seam);
MITCAD_PORT_TEST("3433", test_variable_piece_past_the_seam_kept);
