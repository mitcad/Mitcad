// SPDX-License-Identifier: MIT
// A walked piece of a rounding that lies exactly on the torus of the
// kernel's analytic piece of the same rounding beside it goes on that torus
// through the walked faces' conversion (canonical_walked, mitcad#4927).
// A reported design's rounding along a circle came as two pieces of its
// torus and a B-spline piece between them, exactly on that torus: the walk
// left the piece to the conversion within 1e-7, where the torus recognized
// from the piece alone did not check valid on it (its wire not closed), so
// the piece stayed a B-spline where the file has one torus face.
//
// The body: a ring revolved round z from a profile in the xz plane, from
// radius 10 to 40, its plate 2 high out to radius 32.5, a boss 6 high
// inside radius 31.5, and between them the corner rounded with 1 (an arc
// about (32.5, 3)): the rounding is the torus about z of major radius 32.5
// and minor radius 1, 3 up (the reported design's). Revolved in two parts,
// 0.163 rad and the rest of the turn, and fused, its faces are each in two
// pieces; the small part's piece of the torus is made a B-spline (exactly
// on the torus) and sewn back in its place.
//
// The piece's surface is recognized as a torus within 1e-7. The walked
// faces' conversion now converts it, instead of leaving it to
// that one: onto the surface of the torus piece beside it, the same torus
// (its axis, centre and radii), the body valid and its volume kept. The
// dressup's join of faces on one surface then has the torus's area on one
// torus (how many faces it makes of a whole turn is printed).
//
// As in the reported design, the small part also without the boss: a slot
// cut through the boss down to the rounding's contact circle, the piece's
// upper edge on the slot's floor. At the ends of the edges between the
// pieces the boss's wall, the slot's floor and its side meet, not on one
// surface, and the conversion left the piece apart from the torus beside
// it, as where a rounding's contact passes from one face onto another
// (mitcad#4542). The rounding's contact runs on along the wall's circle
// there (contact_runs_on): the piece goes on the torus, and the join makes
// the rounding one face round the whole turn, as the file has it.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <GeomConvert_SurfToAnaSurf.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Pnt.hxx>
#include <gp_Torus.hxx>
#include <gp_Trsf.hxx>

#include "../src/canonical.hpp"
#include "../src/face_join.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/shape.hpp"

using namespace mitcad::geometry;

namespace {

// The small part's share of the turn (the reported piece's).
constexpr double kPiece = 0.163;
constexpr double kMajor = 32.5;
constexpr double kMinor = 1.0;
constexpr double kHeight = 3.0;

double area_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

gp_Pnt centre_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.CentreOfMass();
}

bool is_torus(const TopoDS_Shape& face) {
  return BRepAdaptor_Surface(TopoDS::Face(face)).GetType() == GeomAbs_Torus;
}

// The profile (see the header), in the xz plane; with `floor` without the
// boss, its top a floor 3 up from the rounding inwards.
TopoDS_Face profile(bool floor) {
  const double s = std::sqrt(0.5);
  const gp_Pnt a(10, 0, 0);
  const gp_Pnt b(40, 0, 0);
  const gp_Pnt c(40, 0, 2);
  const gp_Pnt d(kMajor, 0, 2);
  const gp_Pnt e(kMajor - kMinor, 0, kHeight);
  const gp_Pnt f(kMajor - kMinor, 0, 6);
  const gp_Pnt g(10, 0, 6);
  const gp_Pnt h(10, 0, kHeight);
  const occ::handle<Geom_TrimmedCurve> arc =
      GC_MakeArcOfCircle(d, gp_Pnt(kMajor - s * kMinor, 0, kHeight - s * kMinor), e).Value();
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(a, b).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(b, c).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(c, d).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(arc).Edge());
  if (floor) {
    wire.Add(BRepBuilderAPI_MakeEdge(e, h).Edge());
    wire.Add(BRepBuilderAPI_MakeEdge(h, a).Edge());
  } else {
    wire.Add(BRepBuilderAPI_MakeEdge(e, f).Edge());
    wire.Add(BRepBuilderAPI_MakeEdge(f, g).Edge());
    wire.Add(BRepBuilderAPI_MakeEdge(g, a).Edge());
  }
  CHECK(wire.IsDone());
  BRepBuilderAPI_MakeFace face(wire.Wire(), true);
  CHECK(face.IsDone());
  return face.Face();
}

// The ring revolved in two parts and fused, the small part's piece of the
// torus a B-spline sewn back in its place; `piece` is its centre. With
// `slot` the small part without the boss: a slot cut through the boss down
// to the rounding's contact circle.
ShapePtr ring_with_spline_piece(gp_Pnt& piece, bool slot) {
  const gp_Ax1 axis(gp::Origin(), gp::DZ());
  const TopoDS_Face section = profile(false);
  const TopoDS_Shape part = BRepPrimAPI_MakeRevol(profile(slot), axis, kPiece).Shape();
  gp_Trsf turn;
  turn.SetRotation(axis, kPiece);
  const TopoDS_Shape turned = BRepBuilderAPI_Transform(section, turn, true).Shape();
  const TopoDS_Shape rest = BRepPrimAPI_MakeRevol(turned, axis, 2.0 * test::kPi - kPiece).Shape();
  BRepAlgoAPI_Fuse fuse(part, rest);
  CHECK(fuse.IsDone());
  if (!fuse.IsDone()) {
    return nullptr;
  }
  // The small part's torus piece: the smaller of the two.
  TopoDS_Face spline_of;
  int tori = 0;
  for (TopExp_Explorer it(fuse.Shape(), TopAbs_FACE); it.More(); it.Next()) {
    if (!is_torus(it.Current())) {
      continue;
    }
    ++tori;
    if (spline_of.IsNull() || area_of(it.Current()) < area_of(spline_of)) {
      spline_of = TopoDS::Face(it.Current());
    }
  }
  std::printf("rounding piece: the fused ring has %d torus pieces\n", tori);
  CHECK(tori == 2);
  if (spline_of.IsNull()) {
    return nullptr;
  }
  piece = centre_of(spline_of);
  const TopoDS_Face spline = TopoDS::Face(BRepBuilderAPI_NurbsConvert(spline_of).Shape());
  CHECK(BRep_Tool::Surface(spline)->IsKind(STANDARD_TYPE(Geom_BSplineSurface)));
  BRepBuilderAPI_Sewing sewing(1e-6);
  for (TopExp_Explorer it(fuse.Shape(), TopAbs_FACE); it.More(); it.Next()) {
    if (!it.Current().IsSame(spline_of)) {
      sewing.Add(it.Current());
    }
  }
  sewing.Add(spline);
  sewing.Perform();
  TopExp_Explorer shells(sewing.SewedShape(), TopAbs_SHELL);
  CHECK(shells.More());
  if (!shells.More()) {
    return nullptr;
  }
  BRepBuilderAPI_MakeSolid make(TopoDS::Shell(shells.Current()));
  CHECK(make.IsDone());
  TopoDS_Solid solid = make.Solid();
  BRepLib::OrientClosedSolid(solid);
  CHECK(BRepCheck_Analyzer(solid).IsValid());
  // Named as a rounding's pieces (the torus) and others.
  std::vector<Shape::NamedFace> names;
  int k = 0;
  int pieces = 0;
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    std::string name = "R:f" + std::to_string(k++);
    if (centre_of(it.Current()).Distance(piece) < 1e-6) {
      name = "F3:fillet(E{F1:end|F2:side})#0";
    } else if (is_torus(it.Current())) {
      name = "F3:fillet(E{F1:end|F2:side})#" + std::to_string(++pieces);
    }
    names.push_back({it.Current(), {name}});
  }
  return std::make_shared<Shape>(solid, names);
}

// The face of `shape` whose centre lies at `at`, or -1.
int face_at(const Shape& shape, const gp_Pnt& at) {
  for (int i = 0; i < shape.face_count(); ++i) {
    if (centre_of(shape.face(i)).Distance(at) < 1e-6) {
      return i;
    }
  }
  return -1;
}

void spline_piece_goes_on_the_torus_beside_it(bool slot) {
  gp_Pnt at;
  const ShapePtr body = ring_with_spline_piece(at, slot);
  CHECK(body != nullptr);
  if (body == nullptr) {
    return;
  }
  const int piece = face_at(*body, at);
  CHECK(piece >= 0);
  if (piece < 0) {
    return;
  }
  CHECK(!is_torus(body->face(piece)));
  BRep_Builder builder;
  TopoDS_Compound empty;
  builder.MakeCompound(empty);
  const Shape none(empty);
  // The piece is exact within 1e-7: its surface is recognized as a torus
  // within it (as the conversion within 1e-7 recognizes it), so before
  // mitcad#4927's change the walked faces' conversion left it to that one
  // (none converted beyond 1e-7).
  {
    GeomConvert_SurfToAnaSurf recognize(BRep_Tool::Surface(TopoDS::Face(body->face(piece))));
    const occ::handle<Geom_Surface> exact = recognize.ConvertToAnalytical(1e-7);
    CHECK(!exact.IsNull() && exact->IsKind(STANDARD_TYPE(Geom_ToroidalSurface)));
  }
  // The walked faces' conversion takes it too, on the torus beside it.
  const ShapePtr out = detail::canonical_walked(none, *body);
  CHECK(out != nullptr);
  if (out == nullptr) {
    return;
  }
  CHECK(out->face_count() == body->face_count());
  CHECK(BRepCheck_Analyzer(out->occt()).IsValid());
  const double before = volume_of(body->occt());
  const double after = volume_of(out->occt());
  std::printf("rounding piece%s: volume %.9f before, %.9f after\n", slot ? " under the slot" : "", before, after);
  CHECK(std::abs(after - before) <= 1e-7 * std::abs(before));
  const int converted = face_at(*out, at);
  CHECK(converted >= 0);
  if (converted < 0) {
    return;
  }
  const BRepAdaptor_Surface surface(out->face(converted));
  CHECK(surface.GetType() == GeomAbs_Torus);
  if (surface.GetType() != GeomAbs_Torus) {
    return;
  }
  const gp_Torus torus = surface.Torus();
  std::printf("rounding piece: torus %.12f %.12f at (%.3g, %.3g, %.12f)\n", torus.MajorRadius(), torus.MinorRadius(),
              torus.Location().X(), torus.Location().Y(), torus.Location().Z());
  CHECK(torus.Axis().Direction().IsParallel(gp::DZ(), 1e-12));
  CHECK(torus.Location().Distance(gp_Pnt(0, 0, kHeight)) < 1e-9);
  CHECK(std::abs(torus.MajorRadius() - kMajor) < 1e-9);
  CHECK(std::abs(torus.MinorRadius() - kMinor) < 1e-9);
  // The same torus as the piece beside it: the kernel's.
  for (int i = 0; i < out->face_count(); ++i) {
    if (i == converted || !is_torus(out->face(i))) {
      continue;
    }
    const gp_Torus beside = BRepAdaptor_Surface(out->face(i)).Torus();
    CHECK(beside.Location().Distance(torus.Location()) < 1e-12);
    CHECK(std::abs(beside.MajorRadius() - torus.MajorRadius()) < 1e-12);
    CHECK(std::abs(beside.MinorRadius() - torus.MinorRadius()) < 1e-12);
  }
  // Joined: the whole rounding's area on tori, all on that torus.
  const ShapePtr joined = detail::join_same_surfaces(out);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  int tori = 0;
  double area = 0.0;
  for (int i = 0; i < joined->face_count(); ++i) {
    if (!is_torus(joined->face(i))) {
      continue;
    }
    ++tori;
    area += area_of(joined->face(i));
    const gp_Torus on = BRepAdaptor_Surface(joined->face(i)).Torus();
    CHECK(on.Location().Distance(gp_Pnt(0, 0, kHeight)) < 1e-9);
    CHECK(std::abs(on.MajorRadius() - kMajor) < 1e-9);
  }
  // A quarter of the tube round the whole turn.
  const double whole = 2.0 * test::kPi * kMinor * (kMajor * test::kPi / 2.0 - kMinor);
  std::printf("rounding piece%s: joined, %d torus faces of %.6f mm2 (the quarter tube %.6f)\n",
              slot ? " under the slot" : "", tori, area, whole);
  CHECK(tori >= 1);
  // Under the slot one face round the whole turn, as the file has it: the
  // other faces at the ends of the edges between the pieces (the boss's
  // wall, the slot's floor and side) do not lie on one surface, but the
  // rounding's contact runs on along the wall's circle there (the floor
  // meets the wall on it; contact_runs_on), so the pieces are not kept
  // apart as where a rounding's contact passes onto another face.
  if (slot) {
    CHECK(tori == 1);
  }
  CHECK(std::abs(area - whole) < 1e-4);
  CHECK(BRepCheck_Analyzer(joined->occt()).IsValid());
}

void test_spline_piece_goes_on_the_torus_beside_it() {
  spline_piece_goes_on_the_torus_beside_it(false);
}

// mitcad#4927: the reported design's piece lies under a slot cut through
// the wall down to the rounding's contact circle; the walked faces'
// conversion left it as a piece apart from the torus beside it (the faces
// at the ends of the edge between them not on one surface).
void test_spline_piece_under_a_slot_goes_on_the_torus() {
  spline_piece_goes_on_the_torus_beside_it(true);
}

} // namespace

MITCAD_BUNDLED_TEST(rounding_piece_on_its_torus) {
  test::guarded("spline_piece_goes_on_the_torus_beside_it", test_spline_piece_goes_on_the_torus_beside_it);
  test::guarded("spline_piece_under_a_slot_goes_on_the_torus", test_spline_piece_under_a_slot_goes_on_the_torus);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("a rounding's spline piece exact on the torus beside it is put on that torus: ok\n");
  return 0;
}
