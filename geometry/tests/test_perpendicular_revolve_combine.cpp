// SPDX-License-Identifier: MIT
// Combine of two spline revolves on perpendicular axes (mitcad#2860, GitHub
// mitcad/Mitcad#914), built as the reporter's design builds them, without
// the design. Each body is the same profile turned a full turn: a cubic
// Bezier spline from the axis at the origin (poles (0, 0), (50/3, 0),
// (100/3, 25), (50, 50), its tangent across the axis there), a line across
// the top from (50, 50) back to the axis, and the axis line itself. Sketch
// x is the radius r and sketch y the height h along the axis, the spline
// h = G(r) = 75 s^2 - 25 s^3 with s = r / 50: a bowl filled up to its rim,
// its apex on the axis at the origin. Revolve1 (F7) turns the profile in
// the XZ plane about +Z (h = z), Revolve2 (F12) the same profile in the XY
// plane about +Y (h = y); Combine1 (F13) takes Revolve1's body as the target
// and Revolve2's as the tool.
//
// The two walls cross on a closed loop in the plane y = z (a point of both
// walls with z > y would need sqrt(x^2 + y^2) > sqrt(x^2 + z^2)): through
// the origin, where both apexes lie (each wall's pole, a degenerate edge of
// its face), and through (0, 50, 50), where the two rim circles touch each
// other and both flat tops touch at that one point. Each body holds
// V = 2 pi int_0^50 r (50 - G(r)) dr = 56250 pi; the common volume I is
// integrated here (common_volume), and Join must hold 2 V - I, Cut V - I and
// Intersect I, each one valid closed solid whose every face meshes. In
// MitCad 0.77.0 Join showed an opening (a face the view could not mesh),
// Cut left the target as it was while the tool was taken away, and
// Intersect failed ("the target and the tool bodies do not intersect") or
// showed a face that did not mesh. A cut that removes nothing, or an
// intersection that keeps nothing, of solids that overlap is now made again
// with the smallest fuzzy value that takes the common material, and fails
// in words where none does (geometry/src/boolean.cpp, overlaps); a tool
// that only touches the target still leaves it alone (test_touching_tool).
//
// The cause (mitcad#2934): the kernel found both lines where the walls
// cross, but the line with x > 0 starts at the origin on the first wall's
// seam, and the boolean's line decomposition recomputed that end with the
// second wall's angle taken from a projection onto that wall's pole, where
// every angle gives the same point: 0.2036 instead of the line's own 2 pi.
// Its curve on the second wall crossed that wall's seam near the pole, the
// wall was split wrongly (its inside piece joined to the strip beside the
// seam), and the union kept one body, the cut the target, the common part
// nothing. OCCT port patch 2934 takes such an end's angle where the line
// runs to (geometry.port.2934). Join, Cut and Intersect are now checked in
// full, the cut both ways round.
//
// For the diagnosis, instead of checking: `test_perpendicular_revolve_combine
// --probe` prints the two bodies' faces, the section of the two bodies, the
// kernel's own fuse, cut and common of them (done, errors, warnings, valid,
// volume, faces), MitCad's Join, Cut and Intersect, and for each result the
// faces the checker or the mesher fails on. `--write <folder>` writes the
// two bodies as 2860-revolve-z.brep and 2860-revolve-y.brep there.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <functional>
#include <iostream>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_ListOfStatus.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepCheck_Status.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_List.hxx>
#include <Poly_Triangulation.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax1.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/pattern.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/revolve.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/io/mesh.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kSize = 50.0; // the sketches' lengths d4, d1, d2

// The profile's height at radius r (the spline, as h of r: its poles' x
// are evenly spaced, so x runs linearly with the parameter).
double height_at(double r) {
  const double s = r / kSize;
  return 75.0 * s * s - 25.0 * s * s * s;
}

// The radius at height h (0 <= h <= 50): height_at's inverse.
double radius_at(double h) {
  double lo = 0.0;
  double hi = 1.0;
  for (int i = 0; i < 80; ++i) {
    const double mid = 0.5 * (lo + hi);
    (75.0 * mid * mid - 25.0 * mid * mid * mid < h ? lo : hi) = mid;
  }
  return kSize * 0.5 * (lo + hi);
}

// One step of simpson: [lo, hi] with f at its ends and middle and Simpson's
// value of it, halved until the halves agree with it to `tolerance`.
double simpson_step(const std::function<double(double)>& f, double lo, double hi, double flo, double fmid,
                    double fhi, double whole, double tolerance, int depth) {
  const double mid = 0.5 * (lo + hi);
  const double fl = f(0.5 * (lo + mid));
  const double fr = f(0.5 * (mid + hi));
  const double left = (mid - lo) / 6.0 * (flo + 4.0 * fl + fmid);
  const double right = (hi - mid) / 6.0 * (fmid + 4.0 * fr + fhi);
  if (depth <= 0 || std::abs(left + right - whole) <= 15.0 * tolerance) {
    return left + right + (left + right - whole) / 15.0;
  }
  return simpson_step(f, lo, mid, flo, fl, fmid, left, 0.5 * tolerance, depth - 1) +
         simpson_step(f, mid, hi, fmid, fr, fhi, right, 0.5 * tolerance, depth - 1);
}

// Adaptive Simpson's rule of f over [a, b] to about `eps`.
double simpson(const std::function<double(double)>& f, double a, double b, double eps) {
  const double fa = f(a);
  const double fb = f(b);
  const double fm = f(0.5 * (a + b));
  return simpson_step(f, a, b, fa, fm, fb, (b - a) / 6.0 * (fa + 4.0 * fm + fb), eps, 40);
}

// Revolve1's body as a set: z between the wall and the top, within the rim.
// Revolve2's is the same with y and z swapped. The common part, for a given
// x, is the region of the (y, z) plane where z >= G(sqrt(x^2 + y^2)) and
// x^2 + z^2 <= R(y)^2; for each y the z between those two, over the y where
// G(sqrt(x^2 + y^2)) <= y (the two are the same condition, G growing).
double common_area(double x) {
  const auto outside = [x](double y) { return height_at(std::hypot(x, y)) - y; };
  std::vector<double> roots;
  const int samples = 400;
  for (int i = 0; i < samples; ++i) {
    double lo = kSize * i / samples;
    double hi = kSize * (i + 1) / samples;
    const bool lo_out = outside(lo) > 0.0;
    if (lo_out == (outside(hi) > 0.0)) {
      continue;
    }
    for (int k = 0; k < 80; ++k) {
      const double mid = 0.5 * (lo + hi);
      ((outside(mid) > 0.0) == lo_out ? lo : hi) = mid;
    }
    roots.push_back(0.5 * (lo + hi));
  }
  if (roots.size() < 2) {
    return 0.0;
  }
  return simpson(
      [x](double y) {
        const double top = std::sqrt(std::max(0.0, radius_at(y) * radius_at(y) - x * x));
        return std::max(0.0, top - height_at(std::hypot(x, y)));
      },
      roots.front(), roots.back(), 1e-9);
}

// The loop's widest |x|: the largest sqrt(R(y)^2 - y^2) (on the loop y = z).
double loop_half_width() {
  double best = 0.0;
  for (int i = 1; i <= 50000; ++i) {
    const double y = kSize * i / 50000;
    best = std::max(best, radius_at(y) * radius_at(y) - y * y);
  }
  return std::sqrt(best);
}

// Each body's volume, 56250 pi.
double body_volume() { return 56250.0 * kPi; }

// The common volume, about 15267.1139 (two independent integrations agree
// to 3e-7).
double common_volume() {
  static const double volume = 2.0 * simpson(common_area, 0.0, loop_half_width(), 1e-7);
  return volume;
}

// The reporter's profile: region r{c2[c5,c6],c5[c6,c2],c6[c5,c2]}.
g::Region profile() {
  g::Segment spline;
  spline.name = "c2[c5,c6]";
  spline.kind = g::SegmentKind::BSpline;
  spline.degree = 3;
  spline.poles = {gp_Pnt2d(0.0, 0.0), gp_Pnt2d(kSize / 3.0, 0.0), gp_Pnt2d(2.0 * kSize / 3.0, kSize / 2.0),
                  gp_Pnt2d(kSize, kSize)};
  spline.knots = {0.0, 1.0};
  spline.multiplicities = {4, 4};
  g::Segment top;
  top.name = "c5[c6,c2]";
  top.start = gp_Pnt2d(kSize, kSize);
  top.end = gp_Pnt2d(0.0, kSize);
  g::Segment axis;
  axis.name = "c6[c5,c2]";
  axis.start = gp_Pnt2d(0.0, kSize);
  axis.end = gp_Pnt2d(0.0, 0.0);
  g::Region region;
  region.name = "r{c2[c5,c6],c5[c6,c2],c6[c5,c2]}";
  region.loops.push_back(g::Loop{{spline, top, axis}});
  return region;
}

// Revolve1 (about +Z, sketch y along +Z) or Revolve2 (about +Y, sketch y
// along +Y), a full turn.
g::ShapePtr revolved(bool about_z) {
  g::RevolveSpec spec;
  spec.feature = about_z ? "F7" : "F12";
  spec.frame.origin = gp_Pnt(0.0, 0.0, 0.0);
  spec.frame.x_axis = gp_Dir(1.0, 0.0, 0.0);
  spec.frame.y_axis = about_z ? gp_Dir(0.0, 0.0, 1.0) : gp_Dir(0.0, 1.0, 0.0);
  spec.regions = {profile()};
  spec.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), spec.frame.y_axis);
  spec.angle1 = 2.0 * kPi;
  return g::revolve(spec);
}

bool valid(const TopoDS_Shape& shape) { return BRepCheck_Analyzer(shape).IsValid(); }

int solid_count(const g::Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// Whether every edge that is not degenerate bounds two faces (a seam twice
// one): no opening.
bool closed(const TopoDS_Shape& shape) {
  g::ShapeMap edges;
  std::vector<int> uses;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      if (BRep_Tool::Degenerated(TopoDS::Edge(e.Current()))) {
        continue;
      }
      const int index = edges.Add(e.Current());
      uses.resize(static_cast<std::size_t>(edges.Extent()), 0);
      ++uses[static_cast<std::size_t>(index - 1)];
    }
  }
  return !uses.empty() && std::all_of(uses.begin(), uses.end(), [](int n) { return n == 2; });
}

// The faces of a copy of `shape` the mesher leaves without triangles, with
// the view's deviation and angle.
int unmeshed_faces(const TopoDS_Shape& shape, double deviation = 0.03) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(shape, true, false).Shape();
  mitcad::io::MeshOptions options;
  options.linear_deflection = deviation;
  mitcad::io::mesh_in_place(copy, options);
  int failed = 0;
  for (TopExp_Explorer it(copy, TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> mesh = BRep_Tool::Triangulation(TopoDS::Face(it.Current()), location);
    failed += mesh.IsNull() || mesh->NbTriangles() == 0 ? 1 : 0;
  }
  return failed;
}

// One valid closed solid of `expected` volume whose faces all mesh.
void check_result(const char* what, const g::Shape& result, double expected) {
  const bool is_valid = valid(result.occt());
  const bool is_closed = closed(result.occt());
  const int unmeshed = unmeshed_faces(result.occt());
  std::printf("%s: valid %d, closed %d, %d faces, %d not meshed, volume %.4f (expected %.4f)\n", what,
              is_valid ? 1 : 0, is_closed ? 1 : 0, result.face_count(), unmeshed, g::volume(result), expected);
  CHECK(is_valid);
  CHECK(is_closed);
  CHECK(unmeshed == 0);
  CHECK_NEAR_TOL(g::volume(result), expected, 1e-5);
}

void test_bodies() {
  for (const bool about_z : {true, false}) {
    const g::ShapePtr body = revolved(about_z);
    check_result(about_z ? "Revolve1" : "Revolve2", *body, body_volume());
    const g::BoundingBox box = g::bounding_box(*body);
    // The rim's radius 50 across the axis, the apex at the origin.
    CHECK(std::abs(box.min.X() + kSize) < 1e-3 && std::abs(box.max.X() - kSize) < 1e-3);
    CHECK(about_z ? std::abs(box.min.Z()) < 1e-3 && std::abs(box.max.Z() - kSize) < 1e-3
                  : std::abs(box.min.Y()) < 1e-3 && std::abs(box.max.Y() - kSize) < 1e-3);
  }
}

// Combine's Join: the union of the target and the tool (combine.rs: the
// context's union, without a join tolerance in a design of its own), one
// valid closed solid of 2 V - I reaching both bowls' boxes.
void test_join() {
  const g::ShapePtr target = revolved(true);
  const g::ShapePtr tool = revolved(false);
  const g::ShapePtr joined = g::unite({target.get(), tool.get()});
  CHECK(solid_count(*joined) == 1);
  check_result("Join", *joined, 2.0 * body_volume() - common_volume());
  const g::BoundingBox box = g::bounding_box(*joined);
  CHECK(std::abs(box.min.Y() + kSize) < 1e-3 && std::abs(box.min.Z() + kSize) < 1e-3);
  CHECK(std::abs(box.max.Y() - kSize) < 1e-3 && std::abs(box.max.Z() - kSize) < 1e-3);
}

// Combine's Cut: the target changed (touched), one piece, the common volume
// taken out of it; never the target as it was. Both ways round: the bowl
// about Y cut by the bowl about Z is the same shape turned over.
void test_cut() {
  for (const bool target_about_z : {true, false}) {
    const g::ShapePtr target = revolved(target_about_z);
    const g::ShapePtr tool = revolved(!target_about_z);
    const g::BooleanResult cut = g::boolean(g::BooleanOp::Cut, {target.get()}, *tool);
    CHECK(cut.touched.size() == 1 && cut.touched.front());
    CHECK(cut.pieces.size() == 1);
    if (cut.pieces.size() != 1) {
      std::fprintf(stderr, "Cut: %zu pieces\n", cut.pieces.size());
      continue;
    }
    check_result(target_about_z ? "Cut" : "Cut the other way", *cut.pieces.front().shape,
                 body_volume() - common_volume());
  }
}

// Combine's Intersect: one piece, the common volume, within the loop's
// width across x and the quarter y, z >= 0; never "do not intersect".
void test_intersect() {
  const g::ShapePtr target = revolved(true);
  const g::ShapePtr tool = revolved(false);
  const g::BooleanResult common = g::boolean(g::BooleanOp::Intersect, {target.get()}, *tool);
  CHECK(common.touched.size() == 1 && common.touched.front());
  CHECK(common.pieces.size() == 1);
  if (common.pieces.size() != 1) {
    std::fprintf(stderr, "Intersect: %zu pieces\n", common.pieces.size());
    return;
  }
  const g::Shape& result = *common.pieces.front().shape;
  check_result("Intersect", result, common_volume());
  const g::BoundingBox box = g::bounding_box(result);
  const double width = loop_half_width();
  CHECK(std::abs(box.min.X() + width) < 1e-2 && std::abs(box.max.X() - width) < 1e-2);
  CHECK(box.min.Y() > -1e-3 && box.min.Z() > -1e-3);
  CHECK(std::abs(box.max.Y() - kSize) < 1e-3 && std::abs(box.max.Z() - kSize) < 1e-3);
}

// Join, Cut and Intersect agree: union + common = both bodies, cut + common
// = the target.
void test_volumes_agree() {
  const g::ShapePtr target = revolved(true);
  const g::ShapePtr tool = revolved(false);
  const double joined = g::volume(*g::unite({target.get(), tool.get()}));
  const g::BooleanResult cut = g::boolean(g::BooleanOp::Cut, {target.get()}, *tool);
  const g::BooleanResult common = g::boolean(g::BooleanOp::Intersect, {target.get()}, *tool);
  CHECK(cut.pieces.size() == 1 && common.pieces.size() == 1);
  if (cut.pieces.size() != 1 || common.pieces.size() != 1) {
    return;
  }
  const double taken = g::volume(*common.pieces.front().shape);
  const double left = g::volume(*cut.pieces.front().shape);
  std::printf("union + common %.4f (both %.4f), cut + common %.4f (target %.4f)\n", joined + taken,
              g::volume(*target) + g::volume(*tool), left + taken, g::volume(*target));
  CHECK_NEAR_TOL(joined + taken, g::volume(*target) + g::volume(*tool), 1e-6);
  CHECK_NEAR_TOL(left + taken, g::volume(*target), 1e-6);
}

// A tool that only touches the target (a block standing on its flat top)
// holds no material in common with it: the cut leaves the target alone,
// without the error of a cut that removes nothing from bodies that overlap,
// and the intersection keeps nothing.
void test_touching_tool() {
  const g::ShapePtr target = revolved(true);
  const g::Shape block(BRepPrimAPI_MakeBox(gp_Pnt(-10.0, -10.0, kSize), 20.0, 20.0, 10.0).Shape());
  const g::BooleanResult cut = g::boolean(g::BooleanOp::Cut, {target.get()}, block);
  CHECK(cut.touched.size() == 1 && !cut.touched.front());
  CHECK(cut.pieces.empty());
  const g::BooleanResult common = g::boolean(g::BooleanOp::Intersect, {target.get()}, block);
  CHECK(common.pieces.empty());
  // A pin dipping 0.002 mm into the flat top removes 2e-5 mm3, less than
  // the billionth of the body's box, but it is a real cut (mitcad#2969: the
  // faces the cut added decide, not the volume): the target gets a pocket
  // 0.002 mm deep, its floor 0.1 x 0.1 mm.
  const g::Shape pin(BRepPrimAPI_MakeBox(gp_Pnt(-0.05, -0.05, kSize - 0.002), 0.1, 0.1, 1.0).Shape());
  const g::BooleanResult dipped = g::boolean(g::BooleanOp::Cut, {target.get()}, pin);
  CHECK(dipped.touched.size() == 1 && dipped.touched.front());
  CHECK(dipped.pieces.size() == 1);
  if (dipped.pieces.size() == 1) {
    const TopoDS_Shape& pocketed = dipped.pieces.front().shape->occt();
    CHECK(valid(pocketed));
    int floors = 0;
    for (TopExp_Explorer it(pocketed, TopAbs_FACE); it.More(); it.Next()) {
      const TopoDS_Face face = TopoDS::Face(it.Current());
      const BRepAdaptor_Surface surface(face, false);
      // (a horizontal plane at the pocket's depth)
      if (surface.GetType() != GeomAbs_Plane ||
          std::abs(std::abs(surface.Plane().Axis().Direction().Z()) - 1.0) > 1e-12 ||
          std::abs(surface.Plane().Location().Z() - (kSize - 0.002)) > 1e-9) {
        continue;
      }
      GProp_GProps area;
      BRepGProp::SurfaceProperties(face, area);
      floors += std::abs(area.Mass() - 0.01) < 1e-9 ? 1 : 0;
    }
    CHECK(floors == 1);
  }
}

// --- The probe --------------------------------------------------------------

const char* surface_kind(const TopoDS_Face& face) {
  switch (BRepAdaptor_Surface(face, false).GetType()) {
  case GeomAbs_Plane:
    return "plane";
  case GeomAbs_SurfaceOfRevolution:
    return "revolution";
  case GeomAbs_BSplineSurface:
    return "bspline";
  case GeomAbs_BezierSurface:
    return "bezier";
  default:
    return "other";
  }
}

// Each face: its surface, its parameter bounds, its edges (degenerate ones
// counted), whether the checker finds it valid and whether it meshes.
void print_faces(const char* what, const TopoDS_Shape& shape) {
  BRepCheck_Analyzer checker(shape);
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(shape, true, false).Shape();
  mitcad::io::mesh_in_place(copy, mitcad::io::MeshOptions());
  std::vector<TopoDS_Face> copies;
  for (TopExp_Explorer it(copy, TopAbs_FACE); it.More(); it.Next()) {
    copies.push_back(TopoDS::Face(it.Current()));
  }
  int index = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next(), ++index) {
    const TopoDS_Face face = TopoDS::Face(it.Current());
    double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
    BRepTools::UVBounds(face, u1, u2, v1, v2);
    int edges = 0;
    int degenerate = 0;
    int wires = 0;
    for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next()) {
      ++wires;
    }
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      ++edges;
      degenerate += BRep_Tool::Degenerated(TopoDS::Edge(e.Current())) ? 1 : 0;
    }
    std::string statuses;
    const occ::handle<BRepCheck_Result> result = checker.Result(face);
    if (!result.IsNull()) {
      for (const BRepCheck_Status status : result->Status()) {
        if (status != BRepCheck_NoError) {
          statuses += " " + std::to_string(static_cast<int>(status));
        }
      }
    }
    int triangles = -1;
    if (static_cast<std::size_t>(index) < copies.size()) {
      TopLoc_Location location;
      const occ::handle<Poly_Triangulation> mesh =
          BRep_Tool::Triangulation(copies[static_cast<std::size_t>(index)], location);
      triangles = mesh.IsNull() ? 0 : mesh->NbTriangles();
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props);
    std::printf("  %s face %d: %s, orientation %d, u %.6g .. %.6g, v %.6g .. %.6g, %d wires, %d edges "
                "(%d degenerate), area %.4f, triangles %d, checker%s\n",
                what, index, surface_kind(face), static_cast<int>(face.Orientation()), u1, u2, v1, v2, wires,
                edges, degenerate, props.Mass(), triangles, statuses.empty() ? " ok" : statuses.c_str());
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge edge = TopoDS::Edge(e.Current());
      if (BRep_Tool::Degenerated(edge)) {
        double first = 0.0;
        double last = 0.0;
        BRep_Tool::Range(edge, face, first, last);
        TopExp_Explorer vertices(edge, TopAbs_VERTEX);
        const gp_Pnt at = vertices.More() ? BRep_Tool::Pnt(TopoDS::Vertex(vertices.Current())) : gp_Pnt();
        std::printf("    degenerate edge at (%.6f, %.6f, %.6f), range %.6g .. %.6g, tolerance %.3g\n", at.X(),
                    at.Y(), at.Z(), first, last, BRep_Tool::Tolerance(edge));
      }
    }
  }
}

void print_section(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  try {
    BRepAlgoAPI_Section section(a, b, false);
    section.Approximation(true);
    section.ComputePCurveOn1(true);
    section.ComputePCurveOn2(true);
    section.Build();
    if (!section.IsDone()) {
      std::printf("section: not done\n");
      return;
    }
    int edges = 0;
    double length = 0.0;
    for (TopExp_Explorer it(section.Shape(), TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge edge = TopoDS::Edge(it.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const BRepAdaptor_Curve curve(edge);
      const double l = GCPnts_AbscissaPoint::Length(curve);
      const gp_Pnt s = curve.Value(curve.FirstParameter());
      const gp_Pnt e = curve.Value(curve.LastParameter());
      std::printf("  section edge %d: length %.6f, from (%.6f, %.6f, %.6f) to (%.6f, %.6f, %.6f), "
                  "tolerance %.3g\n",
                  ++edges, l, s.X(), s.Y(), s.Z(), e.X(), e.Y(), e.Z(), BRep_Tool::Tolerance(edge));
      length += l;
    }
    std::printf("section: %d edges, length %.6f%s%s\n", edges, length, section.HasWarnings() ? " (warnings)" : "",
                section.HasErrors() ? " (errors)" : "");
    if (section.HasWarnings()) {
      section.DumpWarnings(std::cout);
      std::cout.flush();
    }
  } catch (const Standard_Failure& failure) {
    std::printf("section raised %s\n", failure.what());
  }
}

void print_kernel(const char* what, BRepAlgoAPI_BooleanOperation& operation, const TopoDS_Shape& a,
                  const TopoDS_Shape& b) {
  try {
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(a);
    NCollection_List<TopoDS_Shape> tools;
    tools.Append(b);
    operation.SetArguments(arguments);
    operation.SetTools(tools);
    operation.SetNonDestructive(true);
    operation.Build();
    std::printf("kernel %s: done %d, errors %d, warnings %d\n", what, operation.IsDone() ? 1 : 0,
                operation.HasErrors() ? 1 : 0, operation.HasWarnings() ? 1 : 0);
    std::cout.flush();
    if (operation.HasErrors()) {
      operation.DumpErrors(std::cout);
    }
    if (operation.HasWarnings()) {
      operation.DumpWarnings(std::cout);
    }
    std::cout.flush();
    if (!operation.IsDone()) {
      return;
    }
    const TopoDS_Shape result = operation.Shape();
    GProp_GProps props;
    BRepGProp::VolumeProperties(result, props);
    int solids = 0;
    for (TopExp_Explorer it(result, TopAbs_SOLID); it.More(); it.Next()) {
      ++solids;
    }
    std::printf("kernel %s: %d solids, valid %d, closed %d, volume %.4f, %d faces not meshed\n", what, solids,
                valid(result) ? 1 : 0, closed(result) ? 1 : 0, props.Mass(), unmeshed_faces(result));
    print_faces(what, result);
  } catch (const Standard_Failure& failure) {
    std::printf("kernel %s raised %s\n", what, failure.what());
  }
  std::fflush(stdout);
}

void print_result(const char* what, const g::Shape& result) {
  std::printf("%s: %d solids, valid %d, closed %d, volume %.4f, %d faces, %d not meshed (0.1 mm: %d, "
              "0.01 mm: %d)\n",
              what, solid_count(result), valid(result.occt()) ? 1 : 0, closed(result.occt()) ? 1 : 0,
              g::volume(result), result.face_count(), unmeshed_faces(result.occt()),
              unmeshed_faces(result.occt(), 0.1), unmeshed_faces(result.occt(), 0.01));
  print_faces(what, result.occt());
  std::fflush(stdout);
}

void probe() {
  const double v = body_volume();
  const double i = common_volume();
  std::printf("expected: body %.4f, join %.4f, cut %.4f, intersect %.4f, loop half width %.6f\n", v, 2.0 * v - i,
              v - i, i, loop_half_width());
  const g::ShapePtr target = revolved(true);
  const g::ShapePtr tool = revolved(false);
  print_result("Revolve1", *target);
  print_result("Revolve2", *tool);
  print_section(target->occt(), tool->occt());
  {
    BRepAlgoAPI_Fuse fuse;
    print_kernel("fuse", fuse, target->occt(), tool->occt());
  }
  {
    BRepAlgoAPI_Cut cut;
    print_kernel("cut", cut, target->occt(), tool->occt());
  }
  {
    BRepAlgoAPI_Common common;
    print_kernel("common", common, target->occt(), tool->occt());
  }
  try {
    print_result("MitCad Join", *g::unite({target.get(), tool.get()}));
  } catch (const std::exception& error) {
    std::printf("MitCad Join raised %s\n", error.what());
  }
  for (const g::BooleanOp op : {g::BooleanOp::Cut, g::BooleanOp::Intersect}) {
    const char* name = op == g::BooleanOp::Cut ? "MitCad Cut" : "MitCad Intersect";
    try {
      const g::BooleanResult result = g::boolean(op, {target.get()}, *tool);
      std::printf("%s: touched %d, %zu pieces\n", name, !result.touched.empty() && result.touched.front() ? 1 : 0,
                  result.pieces.size());
      for (const g::BooleanPiece& piece : result.pieces) {
        print_result(name, *piece.shape);
      }
    } catch (const std::exception& error) {
      std::printf("%s raised %s\n", name, error.what());
    }
  }
  std::fflush(stdout);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST_ARGS(perpendicular_revolve_combine) {
  if (argc > 1 && std::string(argv[1]) == "--probe") {
    test::probe();
    return 0;
  }
  if (argc > 2 && std::string(argv[1]) == "--write") {
    const std::string folder = argv[2];
    const bool written =
        BRepTools::Write(test::revolved(true)->occt(), (folder + "/2860-revolve-z.brep").c_str()) &&
        BRepTools::Write(test::revolved(false)->occt(), (folder + "/2860-revolve-y.brep").c_str());
    std::printf("%s\n", written ? "written" : "not written");
    return written ? 0 : 1;
  }
  test::guarded("test_bodies", test::test_bodies);
  test::guarded("test_join", test::test_join);
  test::guarded("test_cut", test::test_cut);
  test::guarded("test_intersect", test::test_intersect);
  test::guarded("test_volumes_agree", test::test_volumes_agree);
  test::guarded("test_touching_tool", test::test_touching_tool);
  if (test::failures == 0) {
    std::puts("test_perpendicular_revolve_combine: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
