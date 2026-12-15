// SPDX-License-Identifier: MIT
// Port patch 4499: the flat end of a swept body drafted under the sweep's
// curved faces, leaning in and out (mitcad#4499). Without the patch, leaning
// in, the end at x = 16 comes out invalid (its new edge's curve on the torus
// a period away from the torus's face); leaning out, the draft takes the
// torus's far loop and meets the nose (a surface of revolution of the
// profile's arc) only past the arc's end, and fails or comes out invalid.
//
// With OCCT alone, the body of a reported design: a profile in the XY plane
// (a top from x = 16 round to x = -16 through (0, 32), two lines 4 down from
// its ends at y = 27.71, the line across at y = 23.71) swept (a pipe shell,
// corrected Frenet, right-corner transitions as MitCad's Sweep makes them)
// along a tangent chain of three arcs in the plane x = 0
// (radius 32 about the origin from (0, 32, 0) up to (0, 0, 32), radius 85.69
// about (0, 0, -53.69) down to (0, -49.37, 16.35), radius 20 about
// (0, -37.85, 0) down to (0, -57.85, 0)), fused with the slab that fills it,
// extruded across x = -16..16 from an outline in the plane x = 0 (the line
// z = 0 from y = -49.56 to y = 23.71, arcs of radius 23.71, 77.41 and 11.71
// about the arcs' centres), the faces in one plane merged (their B-spline
// edges not joined, as the OCCT lab's case). Every arc is made through three
// points, so each circle, and each swept surface's seam, starts where its arc
// starts: the drafted end's edges start on those seams (the lab's case
// 4499-draft-ends-of-a-swept-loaf-three-point-arcs). The top of the
// profile:
// - the arc of radius 32 about the origin (the reported design: a sphere, a
//   torus and a nose);
// - a quadratic Bezier curve through the arc's ends and its middle: the
//   swept faces turn the curve, continued straight on past its ends.
// Each flat end drafted 15 degrees about the XY plane, the pull +Z,
// leaning out and in, and both ends: valid, one solid, the
// volume changed by the wedge between the end and its drafted plane (tan 15
// times the end's first moment about the XY plane: less leaning out, where
// the top continues past its edge falling away; more leaning in, where the
// top rises inward).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepBuilderAPI_TransitionMode.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepOffsetAPI_MakePipeShell.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GC_MakeSegment.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kRadius = 32.0;
const double kHigh = std::sqrt(kRadius * kRadius - 16.0 * 16.0); // 27.71
const double kLow = kHigh - 4.0;                                  // 23.71
const double kTan = std::tan(15.0 * test::kPi / 180.0);

TopoDS_Edge segment(const gp_Pnt& a, const gp_Pnt& b) { return BRepBuilderAPI_MakeEdge(GC_MakeSegment(a, b).Value()); }

TopoDS_Edge arc(const gp_Pnt& a, const gp_Pnt& m, const gp_Pnt& b) {
  return BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(a, m, b).Value());
}

// The point at `angle` on the circle of `radius` about (0, y, z) in the
// plane x = 0 (the angle from +Y towards +Z).
gp_Pnt on_circle(double y, double z, double radius, double angle) {
  return gp_Pnt(0.0, y + radius * std::cos(angle), z + radius * std::sin(angle));
}

// The body; `bezier_top`: the profile's top the quadratic.
TopoDS_Shape body(bool bezier_top) {
  const gp_Pnt right(16.0, kHigh, 0.0);
  const gp_Pnt left(-16.0, kHigh, 0.0);
  TopoDS_Edge top;
  if (bezier_top) {
    NCollection_Array1<gp_Pnt> poles(1, 3);
    poles(1) = right;
    poles(2) = gp_Pnt(0.0, 2.0 * kRadius - kHigh, 0.0);
    poles(3) = left;
    top = BRepBuilderAPI_MakeEdge(occ::handle<Geom_BezierCurve>(new Geom_BezierCurve(poles)));
  } else {
    top = arc(right, gp_Pnt(0.0, kRadius, 0.0), left);
  }
  BRepBuilderAPI_MakeWire profile;
  profile.Add(top);
  profile.Add(segment(left, gp_Pnt(-16.0, kLow, 0.0)));
  profile.Add(segment(gp_Pnt(-16.0, kLow, 0.0), gp_Pnt(16.0, kLow, 0.0)));
  profile.Add(segment(gp_Pnt(16.0, kLow, 0.0), right));
  // The path: a tangent chain of three arcs in the plane x = 0.
  const double big = -53.69267318488112;
  const double nose = -37.850021881593904;
  const gp_Pnt join(0.0, -49.373383634607485, 16.34662454175742);
  const double bend = std::atan2(join.Z() - big, join.Y());
  const double q = kRadius * std::sqrt(0.5);
  BRepBuilderAPI_MakeWire path;
  path.Add(arc(gp_Pnt(0.0, kRadius, 0.0), gp_Pnt(0.0, q, q), gp_Pnt(0.0, 0.0, kRadius)));
  path.Add(arc(gp_Pnt(0.0, 0.0, kRadius), on_circle(0.0, big, kRadius - big, (test::kPi / 2.0 + bend) / 2.0), join));
  path.Add(arc(join, on_circle(nose, 0.0, 20.0, (bend + test::kPi) / 2.0), gp_Pnt(0.0, nose - 20.0, 0.0)));
  BRepOffsetAPI_MakePipeShell pipe(path.Wire());
  pipe.SetMode(false);
  pipe.SetTransitionMode(BRepBuilderAPI_RightCorner);
  pipe.Add(profile.Wire());
  pipe.Build();
  CHECK(pipe.IsDone() && pipe.MakeSolid());
  // The slab's outline in the plane x = 0.
  const double foot = -49.56283480269598;
  const gp_Pnt knee(0.0, -44.59857090335544, 9.573247757455032);
  const double knee_big = std::atan2(knee.Z() - big, knee.Y());
  const double knee_nose = std::atan2(knee.Z(), knee.Y() - nose);
  BRepBuilderAPI_MakeWire outline;
  outline.Add(segment(gp_Pnt(0.0, foot, 0.0), gp_Pnt(0.0, kLow, 0.0)));
  outline.Add(arc(gp_Pnt(0.0, kLow, 0.0), on_circle(0.0, 0.0, kLow, test::kPi / 4.0), gp_Pnt(0.0, 0.0, kLow)));
  outline.Add(arc(gp_Pnt(0.0, 0.0, kLow), on_circle(0.0, big, kLow - big, (test::kPi / 2.0 + knee_big) / 2.0), knee));
  outline.Add(arc(knee, on_circle(nose, 0.0, nose - foot, (knee_nose + test::kPi) / 2.0), gp_Pnt(0.0, foot, 0.0)));
  const TopoDS_Face section = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const TopoDS_Shape prism = BRepPrimAPI_MakePrism(section, gp_Vec(32.0, 0.0, 0.0));
  gp_Trsf shift;
  shift.SetTranslation(gp_Vec(-16.0, 0.0, 0.0));
  const TopoDS_Shape slab = BRepBuilderAPI_Transform(prism, shift, true).Shape();
  BRepAlgoAPI_Fuse fuse(pipe.Shape(), slab);
  CHECK(fuse.IsDone());
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape(), true, true, false);
  unify.Build();
  return unify.Shape();
}

// The planar face in the plane x = `x`.
TopoDS_Face end_face(const TopoDS_Shape& shape, double x) {
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Plane) {
      continue;
    }
    Bnd_Box box;
    BRepBndLib::AddOptimal(face, box, false, false);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(x0 - x) < 1e-6 && std::abs(x1 - x) < 1e-6) {
      return face;
    }
  }
  return TopoDS_Face();
}

// tan 15 times the face's first moment about the XY plane.
double wedge(const TopoDS_Face& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return kTan * props.Mass() * props.CentreOfMass().Z();
}

// The faces drafted by `degrees` (negative: outward) about the XY plane,
// the pull +Z; a null shape where the draft refuses or fails.
TopoDS_Shape drafted(const TopoDS_Shape& shape, const std::vector<TopoDS_Face>& faces, double degrees) {
  try {
    OCC_CATCH_SIGNALS
    BRepOffsetAPI_DraftAngle draft(shape);
    for (const TopoDS_Face& face : faces) {
      if (face.IsNull()) {
        return TopoDS_Shape();
      }
      draft.Add(face, gp::DZ(), degrees * test::kPi / 180.0, gp_Pln(gp::Origin(), gp::DZ()));
      if (!draft.AddDone()) {
        return TopoDS_Shape();
      }
    }
    draft.Build();
    return draft.IsDone() ? draft.Shape() : TopoDS_Shape();
  } catch (const Standard_Failure& failure) {
    std::printf("draft: %s\n", failure.what());
    return TopoDS_Shape();
  }
}

void check_ends_drafted(bool bezier_top) {
  const char* what = bezier_top ? "quadratic top" : "arc top";
  const TopoDS_Shape shape = body(bezier_top);
  CHECK(port::valid(shape));
  CHECK(port::count_of(shape, TopAbs_SOLID) == 1);
  const TopoDS_Face right = end_face(shape, 16.0);
  const TopoDS_Face left = end_face(shape, -16.0);
  CHECK(!right.IsNull() && !left.IsNull());
  if (right.IsNull() || left.IsNull()) {
    return;
  }
  // The arc turned: a sphere and a torus among the faces; the quadratic
  // turned: neither.
  int round = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const GeomAbs_SurfaceType type = BRepAdaptor_Surface(TopoDS::Face(f.Current())).GetType();
    round += type == GeomAbs_Sphere || type == GeomAbs_Torus ? 1 : 0;
  }
  CHECK(bezier_top ? round == 0 : round == 2);
  const double before = port::volume_of(shape);
  struct Case {
    const char*              name;
    std::vector<TopoDS_Face> faces;
    double                   degrees;
  };
  const Case cases[] = {{"the right end in", {right}, 15.0},  {"the left end in", {left}, 15.0},
                        {"both ends in", {right, left}, 15.0}, {"the right end out", {right}, -15.0},
                        {"the left end out", {left}, -15.0},   {"both ends out", {right, left}, -15.0}};
  for (const Case& c : cases) {
    const TopoDS_Shape result = drafted(shape, c.faces, c.degrees);
    double wedges = 0.0;
    for (const TopoDS_Face& face : c.faces) {
      wedges += wedge(face);
    }
    const double change = result.IsNull() ? 0.0 : port::volume_of(result) - before;
    std::printf("%s, %s: done %d, valid %d, volume change %.3f, wedges %.3f\n", what, c.name, result.IsNull() ? 0 : 1,
                port::valid(result) ? 1 : 0, change, wedges);
    CHECK(port::valid(result));
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    if (c.degrees < 0.0) {
      CHECK(change > 0.7 * wedges && change < 1.001 * wedges);
    } else {
      CHECK(-change > 0.999 * wedges && -change < 1.3 * wedges);
    }
  }
}

void test_arc_topped_ends_drafted() { check_ends_drafted(false); }

void test_bezier_topped_ends_drafted() { check_ends_drafted(true); }

// mitcad#4642: the patch's growth of a B-spline neighbour (FreeFormGrown)
// had no case: the swept tops above are surfaces of revolution. Here a block
// lofted (smooth, not ruled) through three sections in the planes x = -16,
// 0 and 16, each the line z = 0 from y = -20 to 20, 24 up at y = +-20 and a
// quadratic Bezier top from (y, z) = (-20, 24) to (20, 24) through the
// middle at height 30, 36 and 30. The loft's faces are B-spline surfaces
// whose bounds lie in the end planes x = +-16 (the top a true B-spline
// surface, curved both ways); its ends are its planar caps. Drafted out, an
// end leans past the top's edge (and the sides' and the bottom's), and the
// draft meets them only on their surfaces grown along their tangents.

// The section in the plane x = `x`, its top through height `peak`.
TopoDS_Wire loft_section(double x, double peak) {
  NCollection_Array1<gp_Pnt> poles(1, 3);
  poles(1) = gp_Pnt(x, -20.0, 24.0);
  poles(2) = gp_Pnt(x, 0.0, 2.0 * peak - 24.0);
  poles(3) = gp_Pnt(x, 20.0, 24.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(segment(gp_Pnt(x, 20.0, 24.0), gp_Pnt(x, 20.0, 0.0)));
  wire.Add(segment(gp_Pnt(x, 20.0, 0.0), gp_Pnt(x, -20.0, 0.0)));
  wire.Add(segment(gp_Pnt(x, -20.0, 0.0), gp_Pnt(x, -20.0, 24.0)));
  wire.Add(BRepBuilderAPI_MakeEdge(occ::handle<Geom_BezierCurve>(new Geom_BezierCurve(poles))).Edge());
  return wire.Wire();
}

TopoDS_Shape lofted_block() {
  BRepOffsetAPI_ThruSections loft(true, false);
  loft.AddWire(loft_section(-16.0, 30.0));
  loft.AddWire(loft_section(0.0, 36.0));
  loft.AddWire(loft_section(16.0, 30.0));
  loft.Build();
  CHECK(loft.IsDone());
  return loft.IsDone() ? loft.Shape() : TopoDS_Shape();
}

void test_lofted_top_ends_drafted() {
  const TopoDS_Shape shape = lofted_block();
  CHECK(port::valid(shape));
  CHECK(port::count_of(shape, TopAbs_SOLID) == 1);
  const TopoDS_Face right = end_face(shape, 16.0);
  const TopoDS_Face left = end_face(shape, -16.0);
  CHECK(!right.IsNull() && !left.IsNull());
  if (right.IsNull() || left.IsNull()) {
    return;
  }
  // The loft's faces between the sections: B-spline surfaces.
  CHECK(port::count_of(shape, TopAbs_FACE) == 6);
  int free_form = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    free_form += BRepAdaptor_Surface(TopoDS::Face(f.Current())).GetType() == GeomAbs_BSplineSurface ? 1 : 0;
  }
  CHECK(free_form == 4);
  const double before = port::volume_of(shape);
  struct Case {
    const char*              name;
    std::vector<TopoDS_Face> faces;
    double                   degrees;
  };
  const Case cases[] = {{"the right end out", {right}, -15.0}, {"the left end out", {left}, -15.0},
                        {"both ends out", {right, left}, -15.0}, {"the right end in", {right}, 15.0},
                        {"the left end in", {left}, 15.0},     {"both ends in", {right, left}, 15.0}};
  double alone = 0.0;
  for (const Case& c : cases) {
    const TopoDS_Shape result = drafted(shape, c.faces, c.degrees);
    double wedges = 0.0;
    for (const TopoDS_Face& face : c.faces) {
      wedges += wedge(face);
    }
    const double change = result.IsNull() ? 0.0 : port::volume_of(result) - before;
    std::printf("lofted top, %s: done %d, valid %d, volume change %.3f, wedges %.3f\n", c.name,
                result.IsNull() ? 0 : 1, port::valid(result) ? 1 : 0, change, wedges);
    CHECK(port::valid(result));
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    if (c.degrees < 0.0) {
      // Out: the top falls away past its edge, so less than the wedge.
      CHECK(change > 0.7 * wedges && change < 1.001 * wedges);
    } else {
      // In: the top rises inward, so more than the wedge.
      CHECK(-change > 0.999 * wedges && -change < 1.3 * wedges);
    }
    // The block is symmetric about x = 0: each end alone changes it alike,
    // and both by the two together (in the OCCT lab 3777.3 out and -4780.1
    // in, each end alike, of 39 253.3). Within 1e-5 of the volume: OCCT's
    // integration measured the arc top's two ends leaning out 148 mm3 apart
    // though the results are mirror images (mitcad#4642; the drafted sphere's
    // area off on one of them), so the bound leaves room for its noise.
    if (c.faces.size() == 1 && c.faces.front().IsSame(right)) {
      alone = change;
    } else if (c.faces.size() == 1) {
      CHECK(std::abs(change - alone) < 1e-5 * before);
    } else {
      CHECK(std::abs(change - 2.0 * alone) < 1e-5 * before);
    }
  }
}

MITCAD_PORT_TEST("4499", test_arc_topped_ends_drafted);
MITCAD_PORT_TEST("4499", test_bezier_topped_ends_drafted);
MITCAD_PORT_TEST("4499", test_lofted_top_ends_drafted);

} // namespace
