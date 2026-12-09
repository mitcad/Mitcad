// SPDX-License-Identifier: MIT
// Port patch 3784: a half torus's rim chamfered wider across its flat face
// than down the torus, a notch on the rim beside the torus's seam
// (mitcad#3784, the stress corpus' items S1558, S7577, S4426 and S9537;
// after port patch 3782).
//
// The upper half of a torus cut at z = 0 (each cut followed by the face and
// edge merge, as MitCad's booleans make it), a notch centred on the flat
// face's outer rim beside the torus's +X seam, the flat face's outer loop
// (the rim's pieces and the notch's edge), alone and with the inner rim,
// chamfered as MitCad's Chamfer builds it (tangent chains):
// - the torus of 1.8 and 0.6, the notch of 0.07 its near side 2e-5 clear of
//   the seam (the rim's last piece a sliver of 1.75e-5), 0.12 across the
//   flat face and 0.06 down the torus. The rim's stripe stops where its
//   contact on the torus crosses the seam, 3.8e-5 short of the notch's cut
//   on the torus, and patch 3782 ends it there on that cut. That cut runs
//   up from the notch's vertex, forwards in the torus's face, and its
//   transition at the end came out the wrong way round: the torus kept the
//   cut's stretch under the chamfer (and the rim's edges) and lost the rest,
//   an invalid solid. With the notch 1e-5 clear (patch 3782's case) the cut
//   runs the other way in its face.
// - the torus of 30 and 8, the notch of 0.95 over the seam by 1e-5 at the
//   rim, 1.6 across and 0.8 down.
//
// Each result is one valid solid whose volume is the one the same body
// gets with the notch 1e-3 clear of the seam (the bodies are the same all
// round).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

// A cut followed by the face and edge merge, as MitCad's booleans make it.
TopoDS_Shape cut_and_merged(const TopoDS_Shape& body, const TopoDS_Shape& tool) {
  ShapeUpgrade_UnifySameDomain merge(BRepAlgoAPI_Cut(body, tool).Shape(), true, true, true);
  merge.Build();
  return merge.Shape();
}

struct Torus {
  double major;
  double minor;
  double notch_r;
  double notch_depth;
};

// The half torus with a notch centred on the flat face's outer rim at the
// angle `angle` from the seam, its flat face's outer loop (and with
// `inner_too` its inner rim) chamfered `across` across the flat face and
// `down` down the torus. Its volume, or -1 when it is not one valid solid.
double chamfered_volume(const Torus& t, double angle, double across, double down, bool inner_too,
                        const char* what) {
  const TopoDS_Shape torus = BRepPrimAPI_MakeTorus(t.major, t.minor).Shape();
  const double       reach = t.major + t.minor + 1.0;
  const TopoDS_Shape below =
    BRepPrimAPI_MakeBox(gp_Pnt(-reach, -reach, -t.minor - 1.0), 2.0 * reach, 2.0 * reach, t.minor + 1.0).Shape();
  const TopoDS_Shape half  = cut_and_merged(torus, below);
  const double       outer = t.major + t.minor;
  const gp_Pnt       foot(outer * std::cos(angle), outer * std::sin(angle), 0.0);
  const TopoDS_Shape notch =
    BRepPrimAPI_MakeCylinder(gp_Ax2(foot, gp::DZ()), t.notch_r, t.notch_depth).Shape();
  const TopoDS_Shape body = cut_and_merged(half, notch);
  CHECK(port::valid(body));
  // The flat face (the plane z = 0; with the notch clear of the seam the
  // torus face's vertices all lie at z = 0 too), and its edges on the outer
  // loop (and the inner rim).
  TopoDS_Face flat;
  for (TopExp_Explorer ex(body, TopAbs_FACE); ex.More() && flat.IsNull(); ex.Next()) {
    const TopoDS_Face         face = TopoDS::Face(ex.Current());
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Location().Z()) < 1e-6 &&
        surface.Plane().Axis().Direction().IsParallel(gp::DZ(), 1e-9)) {
      flat = face;
    }
  }
  CHECK(!flat.IsNull());
  const double                   middle = t.major;
  const std::vector<TopoDS_Edge> edges  = port::edges_where(
    flat, [&](const gp_Pnt& m) { return inner_too || std::hypot(m.X(), m.Y()) > middle; });
  BRepFilletAPI_MakeChamfer chamfer(body);
  chamfer.SetTangentEdges(true);
  for (const TopoDS_Edge& edge : edges) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(across, down, edge, flat);
    }
  }
  const TopoDS_Shape result = port::built(chamfer, "chamfer");
  const bool ok = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  if (!ok) {
    std::printf("%s: not one valid solid\n", what);
    return -1.0;
  }
  const double volume = port::volume_of(result);
  std::printf("%s: %.8f\n", what, volume);
  return volume;
}

// The notch `gap` clear of the seam along the rim (negative: over it),
// against the notch 1e-3 clear.
void check_beside_and_clear(const Torus& t, double gap, double across, double down, bool inner_too,
                            const char* what) {
  const double outer  = t.major + t.minor;
  const double beside = chamfered_volume(t, (t.notch_r + gap) / outer, across, down, inner_too, what);
  const double clear  = chamfered_volume(t, (t.notch_r + 1e-3) / outer, across, down, inner_too,
                                         "  the notch 1e-3 clear of the seam");
  CHECK(beside > 0.0 && clear > 0.0);
  CHECK(std::abs(beside - clear) <= 1e-5 * clear);
}

const Torus kSmall{1.8, 0.6, 0.07, 0.3};
const Torus kBig{30.0, 8.0, 0.95, 4.0};

void test_small_torus_notch_2e5_clear_loop() {
  check_beside_and_clear(kSmall, 2e-5, 0.12, 0.06, false, "0.12 across, 0.06 down, the notch 2e-5 clear, the loop");
}

void test_small_torus_notch_2e5_clear_both_rims() {
  check_beside_and_clear(kSmall, 2e-5, 0.12, 0.06, true,
                         "0.12 across, 0.06 down, the notch 2e-5 clear, the loop and the inner rim");
}

void test_big_torus_notch_over_the_seam_both_rims() {
  check_beside_and_clear(kBig, -1e-5, 1.6, 0.8, true,
                         "1.6 across, 0.8 down, the notch over the seam, the loop and the inner rim");
}

} // namespace

MITCAD_PORT_TEST("3784", test_small_torus_notch_2e5_clear_loop);
MITCAD_PORT_TEST("3784", test_small_torus_notch_2e5_clear_both_rims);
MITCAD_PORT_TEST("3784", test_big_torus_notch_over_the_seam_both_rims);
