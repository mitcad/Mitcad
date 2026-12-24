// SPDX-License-Identifier: MIT
// Symmetry Check (mitcad#3867): the classes of a body's faces about a plane,
// on the exact faces (symmetry_check.hpp), with a tolerance of 0.01 mm.
//
// A box from -10 to 10 on each axis: every face Symmetric about x = 0 (the
// four faces crossing the plane too); about its face x = 10 that face is
// Symmetric, x = -10 Unique (its image 20 mm away) and the four sides
// Asymmetric. The plane moved to x = 0.0025 (images 0.005 mm off) leaves
// every face Symmetric, as does x = 0.005 (0.01 mm off: exactly the
// tolerance, which matches); at x = 0.01 (0.02 mm off) the face x = 10 is
// Asymmetric and x = -10, whose image lies wholly outside, Unique.
// A blind hole of radius 2 from x = 10 to x = 7: the holed face and the
// sides Symmetric, the opposite face and the hole's wall Asymmetric, its
// bottom Unique; with the bottom at x = 9.995 every face Symmetric; a hole
// of radius 0.02 at y = 3, z = 4 to x = 7 classed as the first. A sphere of
// radius 10 Symmetric about x = 0, Asymmetric moved to x = 0.02. A
// cylinder Symmetric about a plane through its axis. A face split in two
// pieces still covered across the split. Two boxes apart from the plane
// each wholly Unique. The classes the same after the bodies are meshed
// coarsely and finely. Tolerances that are not positive and finite or that
// are too fine are refused; the face centroid of two-face planes.
//
// B-spline faces (mitcad#3950): the box with its faces converted to
// B-spline surfaces Symmetric about x = 0 and z = 0; the same box with its
// face x = 10 moved out to x = 10.02 has that face Unique, the opposite one
// and the four sides Asymmetric, and every face Symmetric at a tolerance of
// 0.02. A cylinder with B-spline faces (rational ones on its side) is
// Symmetric about the plane through its axis and its seam, its end faces
// trimmed by their circles.
//
// Extruded free-form profiles (mitcad#5459, a sketch's lettering extruded
// 5 mm): a profile closed by a cubic B-spline of two spans and one closed by
// the middle of a Bezier curve, each extruded from z = 0 to z = 5, its
// curved side a linear extrusion of the curve: every face Symmetric about
// z = 2.5, alone and with the bodies side by side in one compound; about
// z = 2.51 the curved sides Asymmetric (their images reach 0.02 mm past the
// ends), and every face Symmetric at a tolerance of 0.02.
//
// The yes-or-no test of a mirrored component's contents (mitcad#6117,
// symmetric_plane): the same answer as the classes of every face for the
// bodies above; a mounted bearing of seven bodies in one compound (housing,
// two rings, collar, set screw, two balls) symmetric about x = 0 with its
// screw on top, found after the plane it is not symmetric about, and about
// none of its planes with the screw to the side, which takes only point
// distances (a cap on the work); a limit too small leaves the answer open;
// a cancel request ends the test.

#include <cmath>
#include <cstdio>
#include <limits>
#include <stdexcept>
#include <string>
#include <tuple>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRep_Builder.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/symmetry_check.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kTolerance = 0.01;
const gp_Dir kX(1, 0, 0);

TopoDS_Shape centeredBox() { return BRepPrimAPI_MakeBox(gp_Pnt(-10, -10, -10), gp_Pnt(10, 10, 10)).Shape(); }

// The centered box with a blind hole along -X from its face x = 10 down to
// x = `bottom`, of `radius` about the line y = `y`, z = `z`.
TopoDS_Shape holedBox(double bottom, double radius, double y, double z) {
  const TopoDS_Shape drill =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(bottom, y, z), kX), radius, 11.0 - bottom).Shape();
  return BRepAlgoAPI_Cut(centeredBox(), drill).Shape();
}

std::vector<FaceSymmetry> classes(const Shape& body, double planeX, double tolerance = kTolerance) {
  return symmetry_check(body, gp_Pnt(planeX, 0, 0), kX, tolerance);
}

// The class of the face whose area centroid is nearest `at`.
SymmetryClass classAt(const Shape& body, const std::vector<FaceSymmetry>& found, const gp_Pnt& at) {
  int nearest = -1;
  double nearestDistance = std::numeric_limits<double>::infinity();
  for (int f = 0; f < body.face_count(); ++f) {
    const double distance = faces_centroid(body, {f}).Distance(at);
    if (distance < nearestDistance) {
      nearest = f;
      nearestDistance = distance;
    }
  }
  bool classed = false;
  SymmetryClass symmetry = SymmetryClass::Unique;
  for (const FaceSymmetry& face : found) {
    if (face.face == nearest) {
      classed = true;
      symmetry = face.symmetry;
    }
  }
  CHECK(classed);
  return symmetry;
}

bool all(const std::vector<FaceSymmetry>& found, SymmetryClass symmetry) {
  for (const FaceSymmetry& face : found) {
    if (face.symmetry != symmetry) {
      return false;
    }
  }
  return !found.empty();
}

// The six faces' middles of the centered box.
const gp_Pnt kPlusX(10, 0, 0);
const gp_Pnt kMinusX(-10, 0, 0);
const gp_Pnt kSides[] = {gp_Pnt(0, 10, 0), gp_Pnt(0, -10, 0), gp_Pnt(0, 0, 10), gp_Pnt(0, 0, -10)};

void test_box_about_its_middle_and_an_outer_face() {
  const Shape box(centeredBox());
  const std::vector<FaceSymmetry> middle = classes(box, 0.0);
  CHECK(middle.size() == 6);
  CHECK(all(middle, SymmetryClass::Symmetric));

  const std::vector<FaceSymmetry> outer = classes(box, 10.0);
  CHECK(classAt(box, outer, kPlusX) == SymmetryClass::Symmetric);
  CHECK(classAt(box, outer, kMinusX) == SymmetryClass::Unique);
  for (const gp_Pnt& side : kSides) {
    CHECK(classAt(box, outer, side) == SymmetryClass::Asymmetric);
  }
}

void test_plane_moved_against_the_tolerance() {
  const Shape box(centeredBox());
  // Images 0.005 mm off: within the tolerance.
  CHECK(all(classes(box, 0.0025), SymmetryClass::Symmetric));
  // Images 0.01 mm off: exactly the tolerance, which matches.
  CHECK(all(classes(box, 0.005), SymmetryClass::Symmetric));
  // Images 0.02 mm off: the image of x = 10 lies inside the box at
  // x = -9.98, its inside past the tolerance and its rim on the side faces
  // within it (Asymmetric); the image of x = -10 lies outside at x = 10.02,
  // no point of it within the tolerance of the box (Unique).
  const std::vector<FaceSymmetry> off = classes(box, 0.01);
  CHECK(!all(off, SymmetryClass::Symmetric));
  CHECK(classAt(box, off, kPlusX) == SymmetryClass::Asymmetric);
  CHECK(classAt(box, off, kMinusX) == SymmetryClass::Unique);
  // A tolerance of 0.02 takes them in again.
  CHECK(all(classes(box, 0.01, 0.02), SymmetryClass::Symmetric));
}

void test_blind_holes() {
  for (const auto& [radius, y, z] : {std::tuple(2.0, 0.0, 0.0), std::tuple(0.02, 3.0, 4.0)}) {
    const Shape body(holedBox(7.0, radius, y, z));
    CHECK(body.face_count() == 8);
    const std::vector<FaceSymmetry> found = classes(body, 0.0);
    CHECK(classAt(body, found, kPlusX) == SymmetryClass::Symmetric);
    CHECK(classAt(body, found, kMinusX) == SymmetryClass::Asymmetric);
    CHECK(classAt(body, found, gp_Pnt(8.5, y, z)) == SymmetryClass::Asymmetric); // the wall
    CHECK(classAt(body, found, gp_Pnt(7.0, y, z)) == SymmetryClass::Unique);     // the bottom
    for (const gp_Pnt& side : kSides) {
      CHECK(classAt(body, found, side) == SymmetryClass::Symmetric);
    }
  }
  // The bottom 0.005 mm under the face: the wall's and the bottom's images
  // lie within 0.005 mm of the opposite face, and its image over the
  // opening within 0.005 mm of the bottom.
  CHECK(all(classes(Shape(holedBox(9.995, 2.0, 0.0, 0.0)), 0.0), SymmetryClass::Symmetric));
}

void test_curved_faces() {
  const Shape sphere(BRepPrimAPI_MakeSphere(gp_Pnt(0, 0, 0), 10.0).Shape());
  const std::vector<FaceSymmetry> centered = classes(sphere, 0.0);
  CHECK(centered.size() == 1);
  CHECK(all(centered, SymmetryClass::Symmetric));
  // Moved 0.02 mm: it crosses the plane, while its image's far side lies
  // 0.04 mm from it.
  const Shape moved(BRepPrimAPI_MakeSphere(gp_Pnt(0.02, 0, 0), 10.0).Shape());
  CHECK(all(classes(moved, 0.0), SymmetryClass::Asymmetric));

  // A cylinder along Z about a plane through its axis: its side lies on
  // itself, seam and all.
  const Shape cylinder(BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, -10), gp_Dir(0, 0, 1)), 5.0, 20.0).Shape());
  CHECK(all(classes(cylinder, 0.0), SymmetryClass::Symmetric));
}

void test_split_faces_cover_across_the_split() {
  // A block inside the box's corner fused with it: the box's faces x = 10
  // and y = -10 and both z faces come in two pieces, while x = -10 stays
  // whole; each image is covered across the split.
  const TopoDS_Shape inner = BRepPrimAPI_MakeBox(gp_Pnt(0, -10, -10), gp_Pnt(10, 0, 10)).Shape();
  const Shape split(BRepAlgoAPI_Fuse(centeredBox(), inner).Shape());
  int onPlusX = 0;
  for (int f = 0; f < split.face_count(); ++f) {
    onPlusX += std::abs(faces_centroid(split, {f}).X() - 10.0) < 1e-6 ? 1 : 0;
  }
  CHECK(onPlusX == 2);
  CHECK(all(classes(split, 0.0), SymmetryClass::Symmetric));
}

void test_bodies_apart_from_the_plane() {
  for (const double from : {1.0, -5.0}) {
    const Shape apart(BRepPrimAPI_MakeBox(gp_Pnt(from, -2, -2), gp_Pnt(from + 4.0, 2, 2)).Shape());
    CHECK(all(classes(apart, 0.0), SymmetryClass::Unique));
  }
}

void test_classes_do_not_depend_on_the_view_mesh() {
  for (const double bottom : {7.0, 9.995}) {
    TopoDS_Shape coarse = holedBox(bottom, 0.02, 3.0, 4.0);
    TopoDS_Shape fine = holedBox(bottom, 0.02, 3.0, 4.0);
    const BRepMesh_IncrementalMesh coarseMesh(coarse, 5.0, false, 1.0);
    const BRepMesh_IncrementalMesh fineMesh(fine, 0.001, false, 0.05);
    const std::vector<FaceSymmetry> a = classes(Shape(coarse), 0.0);
    const std::vector<FaceSymmetry> b = classes(Shape(fine), 0.0);
    CHECK(a.size() == b.size());
    for (std::size_t i = 0; i < a.size() && i < b.size(); ++i) {
      CHECK(a[i].face == b[i].face);
      CHECK(a[i].symmetry == b[i].symmetry);
    }
  }
  const TopoDS_Shape sphere = BRepPrimAPI_MakeSphere(gp_Pnt(0.02, 0, 0), 10.0).Shape();
  const BRepMesh_IncrementalMesh sphereMesh(sphere, 5.0, false, 1.0);
  CHECK(all(classes(Shape(sphere), 0.0), SymmetryClass::Asymmetric));
}

// The shape with every face's surface converted to a B-spline surface.
TopoDS_Shape asSplines(const TopoDS_Shape& shape) { return BRepBuilderAPI_NurbsConvert(shape, true).Shape(); }

bool allSplineFaces(const Shape& body) {
  for (int f = 0; f < body.face_count(); ++f) {
    if (BRepAdaptor_Surface(body.face(f), false).GetType() != GeomAbs_BSplineSurface) {
      return false;
    }
  }
  return body.face_count() > 0;
}

void test_bspline_faces() {
  // Each outer face's image lies on the opposite face's control net, each
  // side's on its own net reversed.
  const Shape box(asSplines(centeredBox()));
  CHECK(box.face_count() == 6);
  CHECK(allSplineFaces(box));
  CHECK(all(classes(box, 0.0), SymmetryClass::Symmetric));
  CHECK(all(symmetry_check(box, gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), kTolerance), SymmetryClass::Symmetric));

  // The face x = 10 moved out 0.02 mm: its image lies 0.02 mm outside the
  // face x = -10 (Unique), that face's image 0.02 mm inside the moved one
  // (Asymmetric), and each side's image reaches 0.02 mm past the face
  // x = -10 (Asymmetric).
  const Shape moved(asSplines(BRepPrimAPI_MakeBox(gp_Pnt(-10, -10, -10), gp_Pnt(10.02, 10, 10)).Shape()));
  CHECK(moved.face_count() == 6);
  CHECK(allSplineFaces(moved));
  const std::vector<FaceSymmetry> off = classes(moved, 0.0);
  CHECK(off.size() == 6);
  CHECK(classAt(moved, off, kPlusX) == SymmetryClass::Unique);
  CHECK(classAt(moved, off, kMinusX) == SymmetryClass::Asymmetric);
  for (const gp_Pnt& side : kSides) {
    CHECK(classAt(moved, off, side) == SymmetryClass::Asymmetric);
  }
  // A tolerance of 0.02 takes them in: the nets differ by 0.02 mm.
  CHECK(all(classes(moved, 0.0, 0.02), SymmetryClass::Symmetric));

  // A cylinder along Z with its seam on the plane y = 0: the side's image
  // lies on its own rational net with the angle reversed, each end's on its
  // own net with the circle that trims it reversed.
  const Shape cylinder(asSplines(
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, -10), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), 5.0, 20.0).Shape()));
  CHECK(cylinder.face_count() == 3);
  CHECK(allSplineFaces(cylinder));
  CHECK(all(symmetry_check(cylinder, gp_Pnt(0, 0, 0), gp_Dir(0, 1, 0), kTolerance), SymmetryClass::Symmetric));
}

// A profile in the plane z = 0 extruded along +Z from z = 0 to z = 5, as a
// sketch's extrusion: its free-form edges make linear extrusions.
TopoDS_Shape extruded(const TopoDS_Wire& profile) {
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(profile, true).Face(), gp_Vec(0, 0, 5)).Shape();
}

// From (dx + 10, 0) back to (dx, 0) along a cubic B-spline of two spans
// above the x axis (not symmetric in itself), closed along the axis.
TopoDS_Shape splineProfile(double dx) {
  NCollection_Array1<gp_Pnt> poles(1, 5);
  poles(1) = gp_Pnt(dx + 10, 0, 0);
  poles(2) = gp_Pnt(dx + 8, 6, 0);
  poles(3) = gp_Pnt(dx + 3, 2, 0);
  poles(4) = gp_Pnt(dx + 1, 7, 0);
  poles(5) = gp_Pnt(dx, 0, 0);
  NCollection_Array1<double> knots(1, 3);
  NCollection_Array1<int> mults(1, 3);
  knots(1) = 0.0;
  knots(2) = 1.0;
  knots(3) = 2.0;
  mults(1) = 4;
  mults(2) = 1;
  mults(3) = 4;
  const Handle(Geom_BSplineCurve) curve = new Geom_BSplineCurve(poles, knots, mults, 3);
  BRepBuilderAPI_MakeWire wire(BRepBuilderAPI_MakeEdge(gp_Pnt(dx, 0, 0), gp_Pnt(dx + 10, 0, 0)).Edge(),
                               BRepBuilderAPI_MakeEdge(curve).Edge());
  return extruded(wire.Wire());
}

// The middle of a convex cubic Bezier arch (its parameters 0.2 to 0.8, so
// that the extrusion's net is a piece of the curve's) closed by its chord.
TopoDS_Shape bezierProfile(double dx) {
  NCollection_Array1<gp_Pnt> poles(1, 4);
  poles(1) = gp_Pnt(dx + 10, 0, 0);
  poles(2) = gp_Pnt(dx + 9, 5, 0);
  poles(3) = gp_Pnt(dx + 2, 8, 0);
  poles(4) = gp_Pnt(dx, 0, 0);
  const Handle(Geom_BezierCurve) curve = new Geom_BezierCurve(poles);
  BRepBuilderAPI_MakeWire wire(BRepBuilderAPI_MakeEdge(curve, 0.2, 0.8).Edge(),
                               BRepBuilderAPI_MakeEdge(curve->Value(0.8), curve->Value(0.2)).Edge());
  return extruded(wire.Wire());
}

// The indices of the body's faces on linear extrusions.
std::vector<int> extrusionFaces(const Shape& body) {
  std::vector<int> found;
  for (int f = 0; f < body.face_count(); ++f) {
    if (BRepAdaptor_Surface(body.face(f), false).GetType() == GeomAbs_SurfaceOfExtrusion) {
      found.push_back(f);
    }
  }
  return found;
}

std::vector<FaceSymmetry> aboutZ(const Shape& body, double planeZ, double tolerance = kTolerance) {
  return symmetry_check(body, gp_Pnt(0, 0, planeZ), gp_Dir(0, 0, 1), tolerance);
}

void test_extruded_free_form_profiles() {
  // Each curved side's image is the side itself with its extrusion
  // reversed: the nets of the extrusions over the face match row for row.
  const TopoDS_Shape profiles[] = {splineProfile(0.0), bezierProfile(0.0)};
  for (const TopoDS_Shape& profile : profiles) {
    const Shape body(profile);
    const std::vector<int> curved = extrusionFaces(body);
    CHECK(curved.size() == 1);
    CHECK(all(aboutZ(body, 2.5), SymmetryClass::Symmetric));

    // The plane 0.01 mm up: each curved side's image reaches 0.02 mm past
    // the top, and its ends 0.02 mm past the body.
    const std::vector<FaceSymmetry> off = aboutZ(body, 2.51);
    CHECK(off.size() == static_cast<std::size_t>(body.face_count()));
    for (const FaceSymmetry& face : off) {
      for (const int f : curved) {
        if (face.face == f) {
          CHECK(face.symmetry == SymmetryClass::Asymmetric);
        }
      }
    }
    // A tolerance of 0.02 takes them in.
    CHECK(all(aboutZ(body, 2.51, 0.02), SymmetryClass::Symmetric));
  }

  // Several bodies side by side in one compound, as a component's lettering
  // is checked together.
  BRep_Builder builder;
  TopoDS_Compound together;
  builder.MakeCompound(together);
  builder.Add(together, splineProfile(0.0));
  builder.Add(together, bezierProfile(12.0));
  builder.Add(together, splineProfile(24.0));
  const Shape lettering(together);
  CHECK(extrusionFaces(lettering).size() == 3);
  CHECK(all(aboutZ(lettering, 2.5), SymmetryClass::Symmetric));
}

const std::vector<gp_Dir> kAxes = {gp_Dir(0, 1, 0), gp_Dir(1, 0, 0), gp_Dir(0, 0, 1)};

// symmetric_plane finds the first plane whose faces are all Symmetric by
// their classes.
void checkAgrees(const Shape& body, const gp_Pnt& origin) {
  int first = -1;
  for (std::size_t i = 0; i < kAxes.size() && first < 0; ++i) {
    if (all(symmetry_check(body, origin, kAxes[i], kTolerance), SymmetryClass::Symmetric)) {
      first = static_cast<int>(i);
    }
  }
  const SymmetricPlane found = symmetric_plane(body, origin, kAxes, kTolerance);
  CHECK(found.plane == first);
  CHECK(found.tested);
  CHECK(!found.ran_out);
}

void test_yes_or_no_agrees_with_the_classes() {
  const gp_Pnt middle(0, 0, 0);
  checkAgrees(Shape(centeredBox()), middle);
  // The plane 0.005 mm off (within the tolerance) and 0.01 mm off.
  checkAgrees(Shape(centeredBox()), gp_Pnt(0.0025, 0.0025, 0.0025));
  checkAgrees(Shape(centeredBox()), gp_Pnt(0.01, 0.01, 0.01));
  // A hole off every middle, and one on two of them.
  checkAgrees(Shape(holedBox(7.0, 2.0, 3.0, 4.0)), middle);
  checkAgrees(Shape(holedBox(7.0, 2.0, 0.0, 0.0)), middle);
  checkAgrees(Shape(BRepPrimAPI_MakeSphere(gp_Pnt(0.02, 0, 0), 10.0).Shape()), middle);
  checkAgrees(Shape(asSplines(BRepPrimAPI_MakeBox(gp_Pnt(-10, -10, -10), gp_Pnt(10.02, 10, 10)).Shape())), middle);
  // Lettering: about its mid-plane only, the last one tested.
  checkAgrees(Shape(splineProfile(0.0)), gp_Pnt(5, 3, 2.5));
}

// A ring along Y between the radii about the bearing's axis (x = 0,
// z = 26), its seams on the plane x = 0.
TopoDS_Shape ring(double inner, double outer, double from, double to) {
  const gp_Ax2 at(gp_Pnt(0, from, 26), gp_Dir(0, 1, 0), gp_Dir(0, 0, 1));
  return BRepAlgoAPI_Cut(BRepPrimAPI_MakeCylinder(at, outer, to - from).Shape(),
                         BRepPrimAPI_MakeCylinder(at, inner, to - from).Shape())
      .Shape();
}

// A mounted bearing of seven bodies, the collar on one side of the housing
// and its set screw `turn` radians from the top.
Shape mountedBearing(double turn) {
  const gp_Ax2 bore(gp_Pnt(0, -12, 26), gp_Dir(0, 1, 0), gp_Dir(0, 0, 1));
  TopoDS_Shape housing = BRepAlgoAPI_Fuse(BRepPrimAPI_MakeBox(gp_Pnt(-40, -12, 0), gp_Pnt(40, 12, 12)).Shape(),
                                          BRepPrimAPI_MakeCylinder(bore, 24.0, 24.0).Shape())
                             .Shape();
  housing = BRepAlgoAPI_Cut(housing, BRepPrimAPI_MakeCylinder(bore, 17.0, 24.0).Shape()).Shape();
  for (const double x : {-32.0, 32.0}) {
    housing = BRepAlgoAPI_Cut(
                  housing, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, 0, -1), gp_Dir(0, 0, 1)), 4.0, 14.0).Shape())
                  .Shape();
  }
  const TopoDS_Shape groove =
      BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(0, 0, 26), gp_Dir(0, 1, 0), gp_Dir(0, 0, 1)), 12.5, 2.5).Shape();
  const gp_Dir out(std::sin(turn), 0, std::cos(turn));
  BRep_Builder builder;
  TopoDS_Compound together;
  builder.MakeCompound(together);
  builder.Add(together, housing);
  builder.Add(together, BRepAlgoAPI_Cut(ring(14, 17, -6, 6), groove).Shape());
  builder.Add(together, BRepAlgoAPI_Cut(ring(8, 11, -10, 10), groove).Shape());
  builder.Add(together, ring(8, 12, 10, 16));
  builder.Add(together, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 13, 26).Translated(gp_Vec(out) * 9.0), out), 1.5, 5.0)
                            .Shape());
  for (const double side : {-1.0, 1.0}) {
    builder.Add(together, BRepPrimAPI_MakeSphere(gp_Pnt(side * 12.5, 0, 26), 2.5).Shape());
  }
  return Shape(together);
}

void test_yes_or_no_of_a_bearing() {
  const gp_Pnt middle(0, 2, 25);
  // The screw on top: about x = 0, the second plane, and not the first.
  const Shape symmetric = mountedBearing(0.0);
  const SymmetricPlane found = symmetric_plane(symmetric, middle, kAxes, kTolerance);
  CHECK(found.plane == 1);
  CHECK(found.tested);
  CHECK(!found.ran_out);

  // The screw to the side: about none, told by point distances alone, not
  // by the Boolean of each face (30 each).
  const Shape turned = mountedBearing(0.7);
  const SymmetricPlane none = symmetric_plane(turned, middle, kAxes, kTolerance);
  CHECK(none.plane == -1);
  CHECK(none.tested);
  CHECK(!none.ran_out);
  std::printf("symmetric_plane work: symmetric %.0f, not symmetric %.0f, %d faces\n", found.work, none.work,
              turned.face_count());
  CHECK(none.work < 1000.0);

  // Too little work allowed to tell: left open, said so.
  SymmetryLimit little;
  little.work = 20.0;
  const SymmetricPlane open = symmetric_plane(symmetric, middle, {gp_Dir(1, 0, 0)}, kTolerance, little);
  CHECK(open.plane == -1);
  CHECK(!open.tested);
  CHECK(open.ran_out);
  // Nor any time.
  SymmetryLimit no_time;
  no_time.seconds = 0.0;
  CHECK(symmetric_plane(symmetric, middle, kAxes, kTolerance, no_time).ran_out);

  // The caller's own request to stop is no answer.
  CancelFlag flag;
  flag.cancel();
  const CancelScope scope(flag);
  bool cancelled = false;
  try {
    symmetric_plane(symmetric, middle, kAxes, kTolerance);
  } catch (const Cancelled&) {
    cancelled = true;
  }
  CHECK(cancelled);
}

void test_refused_tolerances() {
  const Shape box(centeredBox());
  for (const double tolerance : {0.0, -0.01, std::numeric_limits<double>::quiet_NaN(),
                                 std::numeric_limits<double>::infinity(), kSymmetryMinTolerance / 10.0}) {
    bool refused = false;
    try {
      classes(box, 0.0, tolerance);
    } catch (const std::invalid_argument& error) {
      refused = std::string(error.what()).find("tolerance") != std::string::npos;
    }
    CHECK(refused);
  }
  // The finest tolerance taken.
  CHECK(all(classes(box, 0.0, kSymmetryMinTolerance), SymmetryClass::Symmetric));
}

void test_face_centroids() {
  const Shape box(centeredBox());
  for (int f = 0; f < box.face_count(); ++f) {
    const gp_Pnt centroid = faces_centroid(box, {f});
    // Each face's middle: one coordinate at +-10, the others 0.
    CHECK(near(std::abs(centroid.X()) + std::abs(centroid.Y()) + std::abs(centroid.Z()), 10.0, 1e-9));
  }
  bool refused = false;
  try {
    faces_centroid(box, {});
  } catch (const std::invalid_argument&) {
    refused = true;
  }
  CHECK(refused);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(symmetry_check) {
  test::guarded("test_box_about_its_middle_and_an_outer_face", test::test_box_about_its_middle_and_an_outer_face);
  test::guarded("test_plane_moved_against_the_tolerance", test::test_plane_moved_against_the_tolerance);
  test::guarded("test_blind_holes", test::test_blind_holes);
  test::guarded("test_curved_faces", test::test_curved_faces);
  test::guarded("test_split_faces_cover_across_the_split", test::test_split_faces_cover_across_the_split);
  test::guarded("test_bodies_apart_from_the_plane", test::test_bodies_apart_from_the_plane);
  test::guarded("test_classes_do_not_depend_on_the_view_mesh", test::test_classes_do_not_depend_on_the_view_mesh);
  test::guarded("test_bspline_faces", test::test_bspline_faces);
  test::guarded("test_refused_tolerances", test::test_refused_tolerances);
  test::guarded("test_face_centroids", test::test_face_centroids);
  test::guarded("test_extruded_free_form_profiles", test::test_extruded_free_form_profiles);
  test::guarded("test_yes_or_no_agrees_with_the_classes", test::test_yes_or_no_agrees_with_the_classes);
  test::guarded("test_yes_or_no_of_a_bearing", test::test_yes_or_no_of_a_bearing);
  if (test::failures == 0) {
    std::puts("test_symmetry_check: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
