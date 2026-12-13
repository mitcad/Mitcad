// SPDX-License-Identifier: MIT
// Port patch 4470 (mitcad#4470, follow-up of mitcad#4443): a ball
// retainer's spherical pockets moved by the offset of the body, the other
// faces at zero (BRepOffset_MakeOffset, the intersection join, Skin,
// tolerance 1e-6, offsets of their own on the pockets), as MitCad's Offset
// Face moves them. The retainer: a flat web 0.5 thick (y from -0.25 to
// 0.25) between a bore of radius 6.66 and a rim of radius 10.2 round the y
// axis, eight pockets (spheres of radius 1.96 on the circle of radius 7.6,
// at 45 k degrees, their axes the ring's, one on the bore's seam) cut
// through it; and the same with a band below the rim between two pockets,
// revolved round the same axis (a cone from the rim's bottom circle in to
// radius 9.6 at y = -0.9, from 12.5 to 32.5 degrees).
//
// A guard: these bodies are offset with and without the patch alike (the
// OCCT lab, case 4470-ball-retainer-synthetic). The retainer the patch was
// made for (88 faces: the web, bore and rim with the cage's tori and the
// pockets' housings and lips round the same axis; the lab's case
// 4470-ball-retainer-pockets-offset, its input as MitCad gives it, not
// committed) failed so, before the patch:
// - each pocket pierces the bore: the section of the bore's enlarged face
//   with the pocket's sphere is a whole ring round the pocket, in pieces,
//   of which the bore's edge to the pocket (the short piece across the
//   web) is a part; the pieces closed on themselves, the bore's offset face
//   had no end of the image to start from and the offset was not done
//   (BRepOffset_CannotExtentEdge);
// - the rim's bottom edges to the web and to the band lie on one circle,
//   continuing each other; their images (the whole circle, an arc of it)
//   met in no point and the rim's offset face got no loop.
// Each body: one pocket and all eight moved by -0.1 (into the body's
// material: the pockets grow); done, valid, as many faces as the body, the
// volume the body's less the pockets' growth (measured in the OCCT lab).

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
// The volumes in the OCCT lab (case 4470-ball-retainer-pockets-offset): the
// retainer 54.722, each pocket's growth 0.439; with the band 55.389.
constexpr double kPlainOne = 54.283;
constexpr double kPlainAll = 51.217;
constexpr double kBandOne = 54.950;
constexpr double kBandAll = 51.884;

// The retainer, with or without the band below its rim.
TopoDS_Shape retainer(bool band) {
  const gp_Ax2 axis(gp_Pnt(0.0, -0.25, 0.0), gp::DY());
  TopoDS_Shape body = BRepAlgoAPI_Cut(BRepPrimAPI_MakeCylinder(axis, 10.2, 0.5).Shape(),
                                      BRepPrimAPI_MakeCylinder(axis, 6.66, 0.5).Shape())
                        .Shape();
  if (band) {
    BRepBuilderAPI_MakePolygon profile(gp_Pnt(10.2, -0.25, 0.0), gp_Pnt(9.6, -0.25, 0.0),
                                       gp_Pnt(9.6, -0.9, 0.0), true);
    const TopoDS_Face face = BRepBuilderAPI_MakeFace(profile.Wire(), true).Face();
    const gp_Ax1 y(gp::Origin(), gp::DY());
    const TopoDS_Shape revolved = BRepPrimAPI_MakeRevol(face, y, 20.0 * kPi / 180.0).Shape();
    gp_Trsf turn;
    turn.SetRotation(y, -32.5 * kPi / 180.0);
    body = BRepAlgoAPI_Fuse(body, BRepBuilderAPI_Transform(revolved, turn, true).Shape()).Shape();
  }
  for (int k = 0; k < 8; ++k) {
    const double a = k * 45.0 * kPi / 180.0;
    const gp_Pnt centre(7.6 * std::cos(a), 0.0, 7.6 * std::sin(a));
    // the sphere's axis the ring's, its seam on the side away from the axis
    const gp_Ax2 frame(centre, gp::DY(), gp_Dir(std::cos(a), 0.0, std::sin(a)));
    body = BRepAlgoAPI_Cut(body, BRepPrimAPI_MakeSphere(frame, 1.96).Shape()).Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(body);
  unify.Build();
  return unify.Shape();
}

std::vector<TopoDS_Face> pockets_of(const TopoDS_Shape& body) {
  std::vector<TopoDS_Face> pockets;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (BRepAdaptor_Surface(face).GetType() == GeomAbs_Sphere) {
      pockets.push_back(face);
    }
  }
  return pockets;
}

// The pockets (the first, or all) moved by -0.1, the other faces at zero.
void check_moved(bool band, bool all, double volume, const char* what) {
  const TopoDS_Shape body = retainer(band);
  CHECK(port::valid(body));
  const std::vector<TopoDS_Face> pockets = pockets_of(body);
  CHECK(pockets.size() == 8);
  if (pockets.empty()) {
    return;
  }
  BRepOffset_MakeOffset offset;
  offset.Initialize(body, 0.0, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection);
  for (std::size_t i = 0; i < (all ? pockets.size() : 1); ++i) {
    offset.SetOffsetOnFace(pockets[i], -0.1);
  }
  try {
    OCC_CATCH_SIGNALS
    offset.MakeOffsetShape();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the offset raised '%s'\n", what, failure.what());
    CHECK(false);
    return;
  }
  CHECK(offset.IsDone());
  if (!offset.IsDone()) {
    std::fprintf(stderr, "%s: the offset is not done (error %d)\n", what, static_cast<int>(offset.Error()));
    return;
  }
  const TopoDS_Shape moved = offset.Shape();
  const double got = std::abs(port::volume_of(moved));
  std::printf("%s: valid %d, %d faces of %d, volume %.3f of %.3f\n", what, port::valid(moved) ? 1 : 0,
              port::count_of(moved, TopAbs_FACE), port::count_of(body, TopAbs_FACE), got,
              port::volume_of(body));
  CHECK(port::valid(moved));
  CHECK(port::count_of(moved, TopAbs_FACE) == port::count_of(body, TopAbs_FACE));
  CHECK(std::abs(got - volume) <= 0.02);
}

void test_one_pocket() { check_moved(false, false, kPlainOne, "the retainer, one pocket"); }

void test_all_pockets() { check_moved(false, true, kPlainAll, "the retainer, all pockets"); }

void test_one_pocket_beside_a_band() {
  check_moved(true, false, kBandOne, "the retainer with a band, one pocket");
}

void test_all_pockets_beside_a_band() {
  check_moved(true, true, kBandAll, "the retainer with a band, all pockets");
}

} // namespace

MITCAD_PORT_TEST("4470", test_one_pocket);
MITCAD_PORT_TEST("4470", test_all_pockets);
MITCAD_PORT_TEST("4470", test_one_pocket_beside_a_band);
MITCAD_PORT_TEST("4470", test_all_pockets_beside_a_band);
