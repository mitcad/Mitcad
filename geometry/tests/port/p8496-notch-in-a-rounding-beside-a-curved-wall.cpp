// SPDX-License-Identifier: MIT
// Port patches 8496 (W-496): the rounding round a whole rim that a slanting
// plane cuts, of a cylinder and of a cone, whose surface closes on itself.
// - A notch cut through the rounding on the side away from the line where it
//   closes, taken away again, gives the body from before the notch. Without the
//   first patch the rounding was grown over the wall it is tangent to: the notch
//   was not removed, or the body was not valid, a tolerance of 8.4 mm in it.
// - A flat face down the post, drafted by 0.05 rad about its foot, in and out,
//   gives the post cut by the leaning plane. It crosses the rounding in the line
//   where that closes, or 1 mm beside it. Without the second patch no such body
//   is valid, and one leaning out has the rounding on the wrong side.
// - A block's top drafted to both sides of a boss's seam, in halves that are joined
//   again: the halves keep both curves of the wall's edge in the seam. Without the
//   second patch they are not valid where the boss's foot was rounded before.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BOPAlgo_Alerts.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Plane.hxx>
#include <NCollection_List.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kLevel = 30.0;

// A post cut at the height 30 by a plane tilted about y, the whole rim rounded;
// the last weights of the rounding's surface are the first ones times `weights`.
TopoDS_Shape rounded_post(bool cone, double weights) {
  const TopoDS_Shape post = cone ? BRepPrimAPI_MakeCone(20.0, 12.0, 45.0).Shape()
                                 : BRepPrimAPI_MakeCylinder(16.0, 45.0).Shape();
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, kLevel), gp_Dir(0, 1, 0)), cone ? 0.2 : 0.3);
  const TopoDS_Shape above =
      BRepBuilderAPI_Transform(BRepPrimAPI_MakeBox(gp_Pnt(-60, -60, kLevel), gp_Pnt(60, 60, 100)).Shape(), turn, true)
          .Shape();
  const TopoDS_Shape cut = BRepAlgoAPI_Cut(post, above).Shape();
  const gp_Pln plane = gp_Pln(gp_Pnt(0, 0, kLevel), gp_Dir(0, 0, 1)).Transformed(turn);
  TopoDS_Edge rim;
  for (TopExp_Explorer ex(cut, TopAbs_EDGE); ex.More(); ex.Next()) {
    double first = 0.0, last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(TopoDS::Edge(ex.Current()), first, last);
    if (!curve.IsNull() && plane.Distance(curve->Value(first)) < 1.0e-6 &&
        plane.Distance(curve->Value(first + 0.4 * (last - first))) < 1.0e-6) {
      rim = TopoDS::Edge(ex.Current());
    }
  }
  CHECK(!rim.IsNull());
  if (rim.IsNull()) {
    return {};
  }
  BRepFilletAPI_MakeFillet fillet(cut);
  fillet.Add(cone ? 5.0 : 2.0, rim);
  const TopoDS_Shape shape = port::built(fillet, "rounding");
  occ::handle<Geom_BSplineSurface> ring;
  if (!shape.IsNull() && !fillet.Generated(rim).IsEmpty()) {
    ring = occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(TopoDS::Face(fillet.Generated(rim).First())));
  }
  CHECK(!ring.IsNull());
  if (ring.IsNull()) {
    return {};
  }
  for (int i = 1; i <= ring->NbUPoles(); ++i) {
    ring->SetWeight(i, ring->NbVPoles(), ring->Weight(i, 1) * weights);
  }
  return shape;
}

// A notch 5 wide through the rounding where it is highest, away from the line
// where it closes: the ring is two faces there, on one surface, that meet in
// that line.
void check_notch_removed(bool cone, double weights) {
  const TopoDS_Shape post = rounded_post(cone, weights);
  if (post.IsNull()) {
    return;
  }
  const TopoDS_Shape notched =
      BRepAlgoAPI_Cut(post, BRepPrimAPI_MakeBox(gp_Pnt(-40, -2, 10), gp_Pnt(-8, 3, 60)).Shape()).Shape();
  // Its two upright walls across y, the one across x and its floor.
  NCollection_List<TopoDS_Shape> faces;
  for (TopExp_Explorer f(notched, TopAbs_FACE); f.More(); f.Next()) {
    const occ::handle<Geom_Plane> plane = occ::down_cast<Geom_Plane>(BRep_Tool::Surface(TopoDS::Face(f.Current())));
    if (plane.IsNull()) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(f.Current(), props);
    const double upright = std::abs(plane->Pln().Axis().Direction().Z());
    if (upright < 1.0e-9 || (upright > 1.0 - 1.0e-9 && props.CentreOfMass().Z() > 5.0)) {
      faces.Append(f.Current());
    }
  }
  CHECK(faces.Extent() == 4);
  BRepAlgoAPI_Defeaturing maker;
  maker.SetShape(notched);
  maker.AddFacesToRemove(faces);
  maker.SetRunParallel(false);
  maker.Build();
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    return;
  }
  const bool refused = maker.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature));
  const double volume = port::volume_of(maker.Shape());
  const double expected = port::volume_of(post);
  std::printf("%s, weights off by %g: notch %s, valid %d, volume %.6f, expected %.6f, tolerance %.3g\n",
              cone ? "cone" : "cylinder", weights - 1.0, refused ? "not removed" : "removed",
              port::valid(maker.Shape()) ? 1 : 0, volume, expected, port::max_tolerance(maker.Shape()));
  CHECK(!refused);
  CHECK(port::valid(maker.Shape()));
  CHECK_NEAR_TOL(volume, expected, 1.0e-6);
  CHECK(port::max_tolerance(maker.Shape()) < 1.0e-3);
}

void test_notch_in_a_ring_beside_a_cylinder() { check_notch_removed(false, 1.0 + 1.0e-14); }

void test_notch_in_a_ring_beside_a_cone() { check_notch_removed(true, 1.0); }

// The post without what lies before a plane that stands at y = `at` on the
// ground and leans by `lean` about the line where it does.
TopoDS_Shape cut_down(const TopoDS_Shape& post, double at, double lean) {
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0, at, 0), gp_Dir(1, 0, 0)), lean);
  const TopoDS_Shape before = BRepPrimAPI_MakeBox(gp_Pnt(-90, -90, -30), gp_Pnt(90, at, 120)).Shape();
  return BRepAlgoAPI_Cut(post, BRepBuilderAPI_Transform(before, turn, true).Shape()).Shape();
}

void check_drafted(bool cone, double weights, double at) {
  const TopoDS_Shape post = rounded_post(cone, weights);
  if (post.IsNull()) {
    return;
  }
  const TopoDS_Shape body = cut_down(post, at, 0.0);
  CHECK(port::valid(body));
  TopoDS_Face flat;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const occ::handle<Geom_Plane> plane = occ::down_cast<Geom_Plane>(BRep_Tool::Surface(TopoDS::Face(f.Current())));
    if (!plane.IsNull() && std::abs(plane->Pln().Axis().Direction().Y()) > 0.999) {
      flat = TopoDS::Face(f.Current());
    }
  }
  CHECK(!flat.IsNull());
  if (flat.IsNull()) {
    return;
  }
  for (const double angle : {0.05, -0.05}) {
    BRepOffsetAPI_DraftAngle maker(body);
    maker.Add(flat, gp_Dir(0, 0, 1), angle, gp_Pln(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)));
    const TopoDS_Shape drafted = port::built(maker, "draft");
    CHECK(!drafted.IsNull());
    if (drafted.IsNull()) {
      continue;
    }
    // A positive angle leans in, which takes from the body.
    const double volume = port::volume_of(drafted);
    const double expected = port::volume_of(cut_down(post, at, -angle));
    std::printf("%s, flat face at y = %g drafted by %g: valid %d, volume %.6f, expected %.6f, tolerance %.3g\n",
                cone ? "cone" : "cylinder", at, angle, port::valid(drafted) ? 1 : 0, volume, expected,
                port::max_tolerance(drafted));
    CHECK(port::valid(drafted));
    CHECK_NEAR_TOL(volume, expected, 1.0e-6);
    CHECK(port::max_tolerance(drafted) < 1.0e-3);
  }
}

void test_flat_face_through_the_closing_line_drafted() {
  check_drafted(false, 1.0 + 1.0e-14, 0.0);
  check_drafted(true, 1.0, 0.0);
}

void test_flat_face_beside_the_closing_line_drafted() { check_drafted(false, 1.0, 1.0); }

// A block 88 x 88 x 12 with a boss of radius 20 up to z = 35 on it, its seam
// over the block's middle line y = 0. Cut in halves there, the block's top is
// drafted on each about its far edge and the halves are joined again: a roof.
// The wall's edge in the seam only gets longer or shorter, on a wall that stays:
// each half's wall uses one of its two curves, and joined they need both.
void check_roof(const TopoDS_Shape& body, const char* what, double degrees) {
  const double pi = std::acos(-1.0);
  const TopoDS_Shape cutter =
      BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0, 0, 0), gp_Dir(0, 1, 0)), -200, 200, -200, 200).Face();
  BRepAlgoAPI_Splitter splitter;
  NCollection_List<TopoDS_Shape> bodies, cutters;
  bodies.Append(body);
  cutters.Append(cutter);
  splitter.SetArguments(bodies);
  splitter.SetTools(cutters);
  splitter.SetNonDestructive(true);
  splitter.Build();
  NCollection_List<TopoDS_Shape> one, other;
  for (TopExp_Explorer s(splitter.Shape(), TopAbs_SOLID); s.More(); s.Next()) {
    GProp_GProps props;
    BRepGProp::VolumeProperties(s.Current(), props);
    const double side = props.CentreOfMass().Y() > 0.0 ? 1.0 : -1.0;
    BRepOffsetAPI_DraftAngle maker(s.Current());
    for (TopExp_Explorer f(s.Current(), TopAbs_FACE); f.More(); f.Next()) {
      const TopoDS_Face face = TopoDS::Face(f.Current());
      const BRepAdaptor_Surface surface(face, false);
      if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Axis().Direction().Z()) > 0.999 &&
          std::abs(surface.Plane().Location().Z() - 12.0) < 1.0e-6) {
        maker.Add(face, gp_Dir(0, side, 0), degrees * pi / 180.0, gp_Pln(gp_Pnt(0, 44.0 * side, 0), gp_Dir(0, 1, 0)));
      }
    }
    const TopoDS_Shape half = port::built(maker, "draft of a half");
    CHECK(port::valid(half));
    if (half.IsNull()) {
      return;
    }
    (side > 0.0 ? one : other).Append(half);
  }
  CHECK(one.Extent() == 1 && other.Extent() == 1);
  BRepAlgoAPI_Fuse join;
  join.SetArguments(one);
  join.SetTools(other);
  join.SetNonDestructive(true);
  join.Build();
  const TopoDS_Shape roof = join.Shape();
  // The block, the boss over it, and what the slopes add round the boss.
  const double round = 44.0 * pi * 400.0 - 4.0 / 3.0 * 8000.0;
  const double expected =
      88.0 * 88.0 * 12.0 + pi * 400.0 * 23.0 + std::tan(degrees * pi / 180.0) * (88.0 * 44.0 * 44.0 - round);
  const double volume = port::volume_of(roof);
  std::printf("%s, a ridge of %g degrees: valid %d, volume %.6f, expected %.6f, tolerance %.3g\n", what, degrees,
              port::valid(roof) ? 1 : 0, volume, expected, port::max_tolerance(roof));
  CHECK(port::valid(roof));
  CHECK_NEAR_TOL(volume, expected, 1.0e-6);
  CHECK(port::max_tolerance(roof) < 1.0e-3);
}

void test_halves_cut_along_a_seam_drafted_and_joined() {
  BRepAlgoAPI_Fuse join(
      BRepPrimAPI_MakeBox(gp_Pnt(-44, -44, 0), 88, 88, 12).Shape(),
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 1), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), 20.0, 34.0).Shape());
  join.SimplifyResult();
  const TopoDS_Shape plain = join.Shape();
  check_roof(plain, "a boss's sharp foot", 2.5);
  check_roof(plain, "a boss's sharp foot", -2.5);
  const TopoDS_Shape rounded = port::rounded(plain, port::edges_where(plain, [](const gp_Pnt& p) {
                                               return std::abs(std::hypot(p.X(), p.Y()) - 20.0) < 1.0e-6 &&
                                                      std::abs(p.Z() - 12.0) < 1.0e-6;
                                             }), 2.0);
  CHECK(!rounded.IsNull());
  if (rounded.IsNull()) {
    return;
  }
  BRepAlgoAPI_Defeaturing remover;
  remover.SetShape(rounded);
  for (TopExp_Explorer f(rounded, TopAbs_FACE); f.More(); f.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(f.Current()), false).GetType() == GeomAbs_Torus) {
      remover.AddFaceToRemove(f.Current());
    }
  }
  remover.SetRunParallel(false);
  remover.Build();
  CHECK(remover.IsDone());
  if (remover.IsDone()) {
    check_roof(remover.Shape(), "a boss's foot with its rounding taken away", 2.5);
    check_roof(remover.Shape(), "a boss's foot with its rounding taken away", 1.0);
  }
}

MITCAD_PORT_TEST("8496", test_notch_in_a_ring_beside_a_cylinder);
MITCAD_PORT_TEST("8496", test_notch_in_a_ring_beside_a_cone);
MITCAD_PORT_TEST("8496", test_flat_face_through_the_closing_line_drafted);
MITCAD_PORT_TEST("8496", test_flat_face_beside_the_closing_line_drafted);
MITCAD_PORT_TEST("8496", test_halves_cut_along_a_seam_drafted_and_joined);

} // namespace
