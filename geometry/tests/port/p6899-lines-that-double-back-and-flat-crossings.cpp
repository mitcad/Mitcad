// SPDX-License-Identifier: MIT
// Port patch 6899 (mitcad#6899): no wide section where two surfaces touch,
// no edge widened past its end (a follow-up of mitcad#6799). Both on bodies
// of plain numbers (the OCCT lab's cases 6899-*):
//
// test_section_of_two_touching_tori: a torus along an arc and the spindle
// torus that goes on from it round a corner touch along a tube circle. Near
// the spindle's tips the walked lines turn back on themselves within a
// thousandth of a mm, and the curves fitted to them ran 0.04 to 0.84 mm off.
// The section is no wider than 0.001 mm.
// test_edge_beside_a_flat_crossing: a strip and a cubic face share an edge,
// and their copies of it cross at a flat angle. The crossing's vertex is
// grown along the edges (0.003 to 0.064 mm) to cover the point found, and a
// section past the end of one edge was matched with it: the fuse got an edge
// of 0.066 mm from faces of 0.002 mm that are 0.0143 mm apart at most. The
// vertex still covers its point; the edges stay below 0.0163 mm.
//
// (The removal of a wedge's strips and bottom roundings, which once needed
// the wide sections, is port test 6423's.)

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRep_Tool.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <IntTools_Curve.hxx>
#include <IntTools_FaceFace.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Sequence.hxx>
#include <Precision.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_XYZ.hxx>

#include "port_test.hpp"

namespace {

struct Tori {
  double major; // of the torus along the arc
  double tube;  // of both
  double small; // the spindle torus's major radius
  double half;  // the arc runs from -half to half (radians)
  int end;      // the spindle torus is at its end 1 or -1
  bool swapped; // the spindle torus first
};

void test_section_of_two_touching_tori() {
  const std::vector<Tori> pairs = {
      {110.01, 9.99, 0.01, 0.4325642, 1, false}, {110.01, 9.99, 0.01, 0.45, 1, false},
      {80.02, 9.98, 0.02, 0.42, 1, false},       {60.01, 9.99, 0.01, 0.3, -1, false},
      {60.01, 9.99, 0.01, 0.4, 1, false},        {110.01, 9.99, 0.01, 0.35, 1, true},
      {80.02, 9.98, 0.02, 0.3, 1, true},
  };
  for (const Tori& pair : pairs) {
    const double c = std::cos(pair.half);
    const double s = std::sin(pair.half);
    const double apart = pair.major - pair.small;
    const occ::handle<Geom_ToroidalSurface> along = new Geom_ToroidalSurface(
        gp_Ax3(gp_Pnt(0.0, 0.0, pair.tube), gp::DZ(), gp_Dir(c, -s, 0.0)), pair.major, pair.tube);
    const occ::handle<Geom_RectangularTrimmedSurface> arc =
        new Geom_RectangularTrimmedSurface(along, 0.0, 2.0 * pair.half, true);
    const gp_Dir start = pair.end > 0 ? gp_Dir(c, s, 0.0) : gp_Dir(-0.5, -std::sqrt(0.75), 0.0);
    const occ::handle<Geom_ToroidalSurface> spindle = new Geom_ToroidalSurface(
        gp_Ax3(gp_Pnt(apart * c, pair.end * apart * s, pair.tube), gp::DZ(), start), pair.small, pair.tube);
    const TopoDS_Face first = BRepBuilderAPI_MakeFace(arc, Precision::Confusion()).Face();
    const TopoDS_Face second = BRepBuilderAPI_MakeFace(spindle, Precision::Confusion()).Face();
    IntTools_FaceFace section;
    section.SetParameters(true, true, true, 1.0e-7);
    section.Perform(pair.swapped ? second : first, pair.swapped ? first : second);
    CHECK(section.IsDone());
    double widest = 0.0;
    const NCollection_Sequence<IntTools_Curve>& lines = section.Lines();
    for (int i = 1; i <= lines.Length(); ++i) {
      widest = std::max(widest, lines(i).Tolerance());
    }
    std::printf("tori %g %g %g half %g end %d: %d curves, widest %.3g\n", pair.major, pair.tube, pair.small, pair.half,
                pair.end, static_cast<int>(lines.Length()), widest);
    CHECK(lines.Length() > 0);
    if (widest >= 1.0e-3) {
      // (With its number, for a platform whose whole log is not at hand.)
      std::fprintf(stderr, "check failed: tori %g %g %g half %g end %d: the section is %.9g mm wide\n", pair.major,
                   pair.tube, pair.small, pair.half, pair.end, widest);
    }
    CHECK(widest < 1.0e-3);
  }
}

constexpr int kPoles = 7; // of a cubic with the knots 0 1 2 3 4
constexpr double kLastKnot = 4.0;

// The average of the three knots of a pole: where a cubic linear in its
// parameter has it.
double average(int pole) {
  constexpr std::array<double, 11> flat = {0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 4.0, 4.0, 4.0};
  const auto at = static_cast<std::size_t>(pole);
  return (flat[at + 1] + flat[at + 2] + flat[at + 3]) / 3.0;
}

// A strip 4.5 long, the offset by 2 of the profile z = 0.14 y^2 (y 0 to 1.2)
// along x, and a cubic face 4.8 long on the other side of the edge x = 0,
// tangent there; the far end of its copy of the edge lies `tail` off.
std::array<TopoDS_Face, 2> strip_and_face(const gp_XYZ& tail) {
  NCollection_Array1<double> knots(1, 5);
  NCollection_Array1<int> mults(1, 5);
  for (int k = 1; k <= 5; ++k) {
    knots(k) = k - 1.0;
    mults(k) = k == 1 || k == 5 ? 4 : 1;
  }
  NCollection_Array1<gp_Pnt> profile(1, kPoles);
  for (int i = 0; i < kPoles; ++i) {
    const double y = average(i) / kLastKnot * 1.2;
    profile(i + 1) = gp_Pnt(0.0, y, 0.14 * y * y);
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(profile, knots, mults, 3);
  const occ::handle<Geom_SurfaceOfLinearExtrusion> extruded =
      new Geom_SurfaceOfLinearExtrusion(curve, gp_Dir(1.0, 0.0, 0.0));
  const occ::handle<Geom_OffsetSurface> offset = new Geom_OffsetSurface(extruded, 2.0);
  const occ::handle<Geom_RectangularTrimmedSurface> strip =
      new Geom_RectangularTrimmedSurface(offset, 0.0, kLastKnot, 0.0, 4.5);

  std::array<gp_XYZ, kPoles> edge;
  for (int i = 0; i < kPoles; ++i) {
    edge[static_cast<std::size_t>(i)] = offset->Value(average(i), 0.0).XYZ();
  }
  const auto beside_end = [&](double end, double step) {
    const gp_XYZ p0 = offset->Value(end, 0.0).XYZ();
    const gp_XYZ p1 = offset->Value(end + step, 0.0).XYZ();
    const gp_XYZ p2 = offset->Value(end + 2.0 * step, 0.0).XYZ();
    return p0 + (p1 * 4.0 - p0 * 3.0 - p2) / 6.0e-4;
  };
  edge[1] = beside_end(0.0, 1.0e-4);
  edge[kPoles - 2] = beside_end(kLastKnot, -1.0e-4) + tail * 0.5;
  edge[kPoles - 1] += tail;

  const double y0 = edge[0].Y();
  NCollection_Array2<gp_Pnt> poles(1, kPoles, 1, kPoles);
  for (int j = 0; j < kPoles; ++j) {
    const gp_XYZ& at = edge[static_cast<std::size_t>(j)];
    const double along = at.Y() - y0;
    for (int i = 0; i < kPoles; ++i) {
      const double t = -4.8 * (1.0 - average(i) / kLastKnot);
      poles(i + 1, j + 1) = gp_Pnt(at.X() - 5.0e-9 * along + t, at.Y(), at.Z() - 4.0e-9 * along + 0.05 * t * t);
    }
  }
  const occ::handle<Geom_BSplineSurface> beside = new Geom_BSplineSurface(poles, knots, knots, mults, mults, 3, 3);
  return {BRepBuilderAPI_MakeFace(strip, Precision::Confusion()).Face(),
          BRepBuilderAPI_MakeFace(beside, Precision::Confusion()).Face()};
}

void test_edge_beside_a_flat_crossing() {
  constexpr double kTolerance = 0.002;
  const gp_XYZ tail(0.007, -0.01, -0.007);
  const std::array<TopoDS_Face, 2> faces = strip_and_face(tail);
  ShapeFix_ShapeTolerance tolerance;
  double area = 0.0;
  for (const TopoDS_Face& face : faces) {
    tolerance.SetTolerance(face, kTolerance, TopAbs_VERTEX);
    tolerance.SetTolerance(face, kTolerance, TopAbs_EDGE);
    area += port::area_of(face);
  }
  NCollection_List<TopoDS_Shape> objects;
  objects.Append(faces[0]);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(faces[1]);
  BRepAlgoAPI_Fuse fuse;
  fuse.SetArguments(objects);
  fuse.SetTools(tools);
  fuse.SetNonDestructive(true);
  fuse.SetRunParallel(false);
  fuse.Build();
  const bool done = fuse.IsDone() && !fuse.HasErrors();
  CHECK(done);
  if (!done) {
    return;
  }
  double widest = 0.0;
  for (TopExp_Explorer e(fuse.Shape(), TopAbs_EDGE); e.More(); e.Next()) {
    widest = std::max(widest, BRep_Tool::Tolerance(TopoDS::Edge(e.Current())));
  }
  std::printf("flat crossing: valid %d widest edge %.4f area %.4f of %.4f\n", port::valid(fuse.Shape()) ? 1 : 0, widest,
              port::area_of(fuse.Shape()), area);
  CHECK(port::valid(fuse.Shape()));
  CHECK(widest < tail.Modulus() + kTolerance);
  CHECK(std::abs(port::area_of(fuse.Shape()) - area) < 0.02);
  CHECK(port::valid(faces[0]));
  CHECK(port::valid(faces[1]));
}

} // namespace

MITCAD_PORT_TEST("6899", test_section_of_two_touching_tori);
MITCAD_PORT_TEST("6899", test_edge_beside_a_flat_crossing);
