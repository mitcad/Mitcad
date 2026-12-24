// SPDX-License-Identifier: MIT
// Port patch 3740: offsets with sharp joins, without the complete
// intersection, where a face joined smoothly to its neighbours at a vertex
// is met there only by a face meeting its neighbours at an angle
// (mitcad#3740, MitCad Cloud report #1368).
//
// The plate of the report: 80 x 80 x 20 from z = 0, its corners cut by
// cylinders of 30 about the corners' upright axes, the cuts' top and bottom
// edges rounded with 10, half the thickness (a full round: the two roundings
// of a corner one torus (40, 10) about the corner's axis at z = 10), built
// here as the box less, at each corner, the cylinder of 40 less that torus.
// Its four end faces are discs of 10 at x = +-40 and y = +-40; each meets
// the top and the bottom only at a point, the tip of the cusp between two
// roundings, where the top is tangent to both roundings and the end square
// to them. Hollowed 2 inside with some ends kept, the kept end's offset and
// the top's meet along an edge 0.1 long the body does not have, between the
// points where the top's offset edges (the roundings' smooth edges moved)
// cross the end's offset; the roundings' sections with the end's offset only
// touch that edge there. The offset intersected faces only along common
// edges (and at vertices only in the planar mode, or where the faces round
// the vertex had offsets of their own differing, patch 3880): the top's
// offset kept its edges past the end and no wall closed; the thick solid
// was not done with one, two or three ends open, nor the closed offset.
// Now the two faces are intersected there, the new edge's ends are those
// crossings, and every face's images meet it there.
//
// Each case, sharp joins: one valid solid (the closed offset one closed
// shell), its tolerances within 1e-4 (the body's own reach 6.4e-5), and the
// body less it is the cavity built by hand (the same construction 16 high
// from z = 2 with the torus (40, 8), less the 2 next to each kept end)
// within 1e-3; the wall 2 thick at the kept ends, the open ends open.
// Without the patch none of these is done.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>

#include "port_test.hpp"

namespace {

constexpr double kTol  = 1e-7;
constexpr double kWall = 2.0;

// The ends' outward directions: +x, +y, -x, -y.
const double kEnds[4][2] = {{1, 0}, {0, 1}, {-1, 0}, {0, -1}};

// A null shape where the boolean fails.
TopoDS_Shape cut(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  if (a.IsNull() || b.IsNull()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut maker(a, b);
  if (!maker.IsDone() || maker.HasErrors()) {
    std::fprintf(stderr, "cut failed\n");
    return TopoDS_Shape();
  }
  return maker.Shape();
}

// The plate from z = z0, `h` high, less at each corner the cylinder of 40
// less the torus (40, h / 2) at mid height.
TopoDS_Shape plate(double z0, double h) {
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(-40, -40, z0), 80, 80, h).Shape();
  const double corners[4][2] = {{40, 40}, {-40, 40}, {-40, -40}, {40, -40}};
  for (const auto& c : corners) {
    const TopoDS_Shape cylinder =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(c[0], c[1], z0), gp::DZ()), 40, h).Shape();
    const TopoDS_Shape torus =
      BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(c[0], c[1], z0 + h / 2), gp::DZ()), 40, h / 2).Shape();
    body = cut(body, cut(cylinder, torus));
    if (body.IsNull()) {
      return TopoDS_Shape();
    }
  }
  ShapeUpgrade_UnifySameDomain unify(body);
  unify.Build();
  return unify.Shape();
}

// The body's end face at end `e`.
TopoDS_Shape end_face(const TopoDS_Shape& body, int e) {
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() != GeomAbs_Plane) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(it.Current(), props);
    const gp_Pnt c = props.CentreOfMass();
    if (std::abs(c.Z() - 10) < 1e-6 && std::abs(c.X() - 40 * kEnds[e][0]) < 1e-6
        && std::abs(c.Y() - 40 * kEnds[e][1]) < 1e-6) {
      return it.Current();
    }
  }
  return TopoDS_Shape();
}

// The cavity by hand: the plate hollowed with every end open, less the 2
// next to each kept end.
TopoDS_Shape cavity(const std::vector<bool>& open) {
  TopoDS_Shape inner = plate(2, 16);
  for (int e = 0; e < 4; ++e) {
    if (open[static_cast<std::size_t>(e)]) {
      continue;
    }
    const double dx = kEnds[e][0];
    const double dy = kEnds[e][1];
    const gp_Pnt corner(dx > 0 ? 38 : -50, dy > 0 ? 38 : -50, -10);
    inner = cut(inner, BRepPrimAPI_MakeBox(corner, dx != 0 ? 12 : 100, dy != 0 ? 12 : 100, 40).Shape());
  }
  return inner;
}

bool inside(const TopoDS_Shape& solid, const gp_Pnt& p) {
  BRepClass3d_SolidClassifier classifier(solid, p, 1e-7);
  return classifier.State() == TopAbs_IN;
}

// The body hollowed inside by the wall with the ends of `open` open (none:
// the closed offset), sharp joins; a null shape where it fails or throws.
TopoDS_Shape hollowed(const TopoDS_Shape& body, const std::vector<bool>& open) {
  NCollection_List<TopoDS_Shape> faces;
  for (int e = 0; e < 4; ++e) {
    if (open[static_cast<std::size_t>(e)]) {
      faces.Append(end_face(body, e));
    }
  }
  try {
    OCC_CATCH_SIGNALS
    if (faces.IsEmpty()) {
      BRepOffset_MakeOffset maker;
      maker.Initialize(body, -kWall, kTol, BRepOffset_Skin, false, false, GeomAbs_Intersection, false);
      maker.MakeOffsetShape();
      if (!maker.IsDone()) {
        std::fprintf(stderr, "closed offset: not done (error %d)\n", static_cast<int>(maker.Error()));
        return TopoDS_Shape();
      }
      return maker.Shape();
    }
    BRepOffsetAPI_MakeThickSolid maker;
    maker.MakeThickSolidByJoin(body, faces, -kWall, kTol, BRepOffset_Skin, false, false, GeomAbs_Intersection,
                               false);
    if (!maker.IsDone()) {
      std::fprintf(stderr, "thick solid: not done (error %d)\n", static_cast<int>(maker.MakeOffset().Error()));
      return TopoDS_Shape();
    }
    return maker.Shape();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "offset: %s\n", failure.what());
    return TopoDS_Shape();
  }
}

void check_case(const TopoDS_Shape& body, const std::vector<bool>& open) {
  int nb_open = 0;
  for (const bool o : open) {
    nb_open += o ? 1 : 0;
  }
  const TopoDS_Shape result = hollowed(body, open);
  const TopoDS_Shape by_hand = cavity(open);
  CHECK(port::valid(result));
  CHECK(port::valid(by_hand));
  if (!port::valid(result) || !port::valid(by_hand)) {
    std::fprintf(stderr, "%d ends open: no valid result\n", nb_open);
    return;
  }
  CHECK(port::max_tolerance(result) < 1e-4);
  if (nb_open == 0) {
    // The closed offset (one closed shell) is the cavity itself.
    std::printf("closed offset: %.6f, by hand %.6f, tolerance %g\n", std::abs(port::volume_of(result)),
                port::volume_of(by_hand), port::max_tolerance(result));
    CHECK(port::count_of(result, TopAbs_SHELL) == 1);
    CHECK(std::abs(std::abs(port::volume_of(result)) - port::volume_of(by_hand)) < 1e-3);
    return;
  }
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  const double hollow = port::volume_of(body) - port::volume_of(result);
  std::printf("%d ends open (%d%d%d%d): hollow %.6f, by hand %.6f, tolerance %g\n", nb_open, int(open[0]),
              int(open[1]), int(open[2]), int(open[3]), hollow, port::volume_of(by_hand),
              port::max_tolerance(result));
  CHECK(std::abs(hollow - port::volume_of(by_hand)) < 1e-3);
  // The top's wall 2 thick, hollow beneath it.
  CHECK(inside(result, gp_Pnt(0, 0, 19)));
  CHECK(!inside(result, gp_Pnt(0, 0, 17)));
  for (int e = 0; e < 4; ++e) {
    const auto at = [&](double d, double z) { return gp_Pnt(d * kEnds[e][0], d * kEnds[e][1], z); };
    CHECK(!inside(result, at(30, 10)));
    CHECK(inside(result, at(39.9, 19)));
    if (open[static_cast<std::size_t>(e)]) {
      CHECK(!inside(result, at(39.9, 10)));
    } else {
      // The kept end's wall from 38 to 40, up to the top's wall.
      CHECK(inside(result, at(39.9, 10)));
      CHECK(inside(result, at(38.1, 10)));
      CHECK(inside(result, at(38.1, 17.9)));
      CHECK(!inside(result, at(37.9, 10)));
      CHECK(!inside(result, at(37.9, 17.9)));
    }
  }
}

void test_full_round_plate_with_ends_kept() {
  const TopoDS_Shape body = plate(0, 20);
  CHECK(port::valid(body) && port::count_of(body, TopAbs_SOLID) == 1);
  if (!port::valid(body)) {
    return;
  }
  for (int e = 0; e < 4; ++e) {
    CHECK(!end_face(body, e).IsNull());
    if (end_face(body, e).IsNull()) {
      return;
    }
  }
  // One end open, two beside each other, two opposite, three; the closed
  // offset.
  const std::vector<std::vector<bool>> cases = {{true, false, false, false},
                                                {true, true, false, false},
                                                {true, false, true, false},
                                                {true, true, true, false},
                                                {false, false, false, false}};
  for (const std::vector<bool>& open : cases) {
    check_case(body, open);
  }
}

} // namespace

MITCAD_PORT_TEST("3740", test_full_round_plate_with_ends_kept);
