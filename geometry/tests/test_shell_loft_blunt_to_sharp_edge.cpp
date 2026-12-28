// SPDX-License-Identifier: MIT
// Shell Inside, Sharp, of a solid loft along two rails from a section with a
// blunt trailing edge to one with a sharp trailing edge (mitcad#7296, GitHub
// mitcad/Mitcad#2021), through the geometry facade as the model builds it.
//
// The body is a wing's section of the reported design's sizes: its first
// section, in the plane x = 0, is two fitted splines 400 long that meet at
// the leading edge and a third, 35 tall, that closes them at the trailing
// edge; its second one, some 107 mm away and turned 1.6 degrees, is two
// fitted splines 226 long that meet at both edges. One rail runs along the
// leading edge, the other from the middle of the blunt end to the sharp
// edge. The loft so has four side faces: the two large ones, and between
// them two narrow ones, 18 wide at the blunt end and 9 at the sharp one,
// where they run on smoothly from the large ones: the creases between a
// narrow face and its large one fade out there. At the sharp end the body
// is 3.2 thick where the narrow faces begin, so inside a wall of 2 mm they
// end before the far end, and inside one of 1 or 0.8 mm they reach it.
//
// The first section's end is removed (Tangent Chain on). For each wall:
// - the shell is built well within the kernel's time limit (300 s), one
//   valid solid, its opening open, and the loft is left as it was;
// - the outside is unchanged: every kept face of the loft keeps its area;
// - the inside is nowhere nearer than the wall to a kept face, and it lies
//   the wall away from each large face and from the far end;
// - the volume is that of the wall, within a few percent of the kept faces'
//   area times it (the wall is solid at the sharp edge, where it does not
//   fit).
// The kernel's own wall builds all three (with port patch 7296 well within
// the limit). On a body close to this one it fails from 2 mm up, and the
// cavity is then built from the moved faces intersected with one another
// (cavity_between_moved_faces, geometry/src/shell_cavity.cpp): the 2 mm wall
// is built that way too, with every offset of the kernel refused
// (MITCAD_TEST_OCCT_REFUSES), and is held to the same checks and to the
// kernel's own wall's volume.
// Cancelled while it runs, the 2 mm shell stops.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <memory>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Tool.hxx>
#include <Extrema_ExtAlgo.hxx>
#include <GProp_GProps.hxx>
#include <Geom2dAPI_Interpolate.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_HArray1.hxx>
#include <Precision.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/naming.hpp"
#include "test_time_scale.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

const char* const kLoft = "F8";
const char* const kBlunt = "r{c2[c11,c20],c11[c2,c20],c20[c2,c11]}";
const char* const kSharp = "r{c1[c17,c17],c17[c1,c1]}";

// The time each wall may take (s), a third of the kernel's time limit.
constexpr double kSeconds = 100.0;

// The sections' points along the chord and across it.
const std::vector<gp_Pnt2d> kUpper{{0.0, 0.0},      {4.667, 17.651},  {21.918, 31.793},
                                   {62.701, 43.220}, {123.013, 46.555}, {180.605, 42.053},
                                   {288.905, 28.532}, {358.659, 20.357}, {399.008, 17.951}};
const std::vector<gp_Pnt2d> kBluntEnd{{399.008, 17.951}, {399.258, 0.0}, {399.505, -17.538}};
const std::vector<gp_Pnt2d> kLower{{399.505, -17.538}, {355.482, -20.352}, {286.021, -24.555},
                                   {179.491, -31.858}, {120.761, -33.000}, {58.715, -29.040},
                                   {22.017, -21.701},  {6.964, -13.200},   {0.0, 0.0}};
const std::vector<gp_Pnt2d> kFarUpper{{121.110, 0.0},    {121.613, 3.921},  {125.221, 7.532},  {135.694, 12.406},
                                      {151.399, 16.558}, {169.632, 18.905}, {196.712, 19.086}, {237.508, 15.656},
                                      {277.595, 9.155},  {304.472, 3.385},  {325.969, 1.575},  {347.065, 0.0}};
const std::vector<gp_Pnt2d> kFarLower{{347.065, 0.0},    {326.836, -4.918}, {309.739, -7.455},
                                      {271.208, -8.703}, {217.498, -8.191}, {166.560, -7.776},
                                      {131.722, -5.466}, {124.350, -3.056}, {121.110, 0.0}};

// The sections' planes: x = 0, and one turned 1.6 degrees about z.
g::Frame blunt_frame() {
  g::Frame frame;
  frame.x_axis = gp_Dir(0.0, 1.0, 0.0);
  frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  return frame;
}

g::Frame sharp_frame() {
  g::Frame frame;
  frame.origin = gp_Pnt(100.353, -2.727, 0.0);
  frame.x_axis = gp_Dir(0.0271639, 0.9996310, 0.0);
  frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  return frame;
}

// The parameters of the points by chord length, as a sketch's fitted spline
// has them.
template <class Point>
occ::handle<NCollection_HArray1<double>> chord_lengths(const std::vector<Point>& points) {
  occ::handle<NCollection_HArray1<double>> at = new NCollection_HArray1<double>(1, static_cast<int>(points.size()));
  double length = 0.0;
  at->SetValue(1, 0.0);
  for (std::size_t i = 1; i < points.size(); ++i) {
    length += points[i].Distance(points[i - 1]);
    at->SetValue(static_cast<int>(i) + 1, length);
  }
  return at;
}

g::Segment spline(const std::string& name, const std::vector<gp_Pnt2d>& points) {
  occ::handle<NCollection_HArray1<gp_Pnt2d>> through =
      new NCollection_HArray1<gp_Pnt2d>(1, static_cast<int>(points.size()));
  for (std::size_t i = 0; i < points.size(); ++i) {
    through->SetValue(static_cast<int>(i) + 1, points[i]);
  }
  Geom2dAPI_Interpolate interpolate(through, chord_lengths(points), false, 1.0e-9);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  const occ::handle<Geom2d_BSplineCurve> curve = interpolate.Curve();
  g::Segment segment;
  segment.name = name;
  segment.kind = g::SegmentKind::BSpline;
  segment.degree = curve->Degree();
  for (int i = 1; i <= curve->NbPoles(); ++i) {
    segment.poles.push_back(curve->Pole(i));
  }
  for (int i = 1; i <= curve->NbKnots(); ++i) {
    segment.knots.push_back(curve->Knot(i));
    segment.multiplicities.push_back(curve->Multiplicity(i));
  }
  segment.start = points.front();
  segment.end = points.back();
  return segment;
}

g::Path rail(const std::string& name, const std::vector<gp_Pnt>& points) {
  occ::handle<NCollection_HArray1<gp_Pnt>> through =
      new NCollection_HArray1<gp_Pnt>(1, static_cast<int>(points.size()));
  for (std::size_t i = 0; i < points.size(); ++i) {
    through->SetValue(static_cast<int>(i) + 1, points[i]);
  }
  GeomAPI_Interpolate interpolate(through, chord_lengths(points), false, 1.0e-9);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  const occ::handle<Geom_BSplineCurve> curve = interpolate.Curve();
  g::PathCurve piece;
  piece.name = name;
  piece.curve.kind = g::ModelCurveKind::BSpline;
  piece.curve.degree = curve->Degree();
  for (int i = 1; i <= curve->NbPoles(); ++i) {
    piece.curve.poles.push_back(curve->Pole(i));
  }
  const NCollection_Array1<double>& knots = curve->KnotSequence();
  for (int i = knots.Lower(); i <= knots.Upper(); ++i) {
    piece.curve.knots.push_back(knots(i));
  }
  piece.curve.first = curve->FirstParameter();
  piece.curve.last = curve->LastParameter();
  piece.curve.closed = false;
  return {piece};
}

g::ShapePtr build_loft() {
  g::LoftSpec spec;
  spec.feature = kLoft;
  spec.merge_tangent = true;
  g::LoftSection blunt;
  blunt.frame = blunt_frame();
  blunt.region.name = kBlunt;
  blunt.region.loops.push_back(g::Loop{
      {spline("c2[c11,c20]", kUpper), spline("c20[c2,c11]", kBluntEnd), spline("c11[c2,c20]", kLower)}});
  spec.sections.push_back(blunt);
  g::LoftSection sharp;
  sharp.frame = sharp_frame();
  sharp.region.name = kSharp;
  sharp.region.loops.push_back(g::Loop{{spline("c1[c17,c17]", kFarUpper), spline("c17[c1,c1]", kFarLower)}});
  spec.sections.push_back(sharp);
  spec.rails.push_back(rail("c8", {blunt.frame.point(kUpper.front()),
                                   {15.335, 3.911, 0.0},
                                   {36.008, 22.001, 0.0},
                                   {62.712, 73.685, 0.0},
                                   sharp.frame.point(kFarUpper.front())}));
  spec.rails.push_back(rail("c13", {blunt.frame.point(kBluntEnd[1]),
                                    {7.145, 399.253, 0.0},
                                    {15.909, 399.008, 0.0},
                                    {22.946, 394.463, 0.0},
                                    {27.792, 387.990, 0.0},
                                    {64.267, 356.222, 0.0},
                                    sharp.frame.point(kFarUpper.back())}));
  g::ShapePtr loft;
  try {
    loft = g::loft(spec);
  } catch (const std::exception& error) {
    std::printf("the loft: %s\n", error.what());
  }
  CHECK(loft != nullptr);
  return loft;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

double area_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape, props);
  return props.Mass();
}

int count(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int n = 0;
  for (TopExp_Explorer it(shape, type); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

// A kept face of the loft, and the distance of points from it. One
// projector serves them all: the points it samples the surface by do not
// depend on the point.
class KeptFace {
public:
  explicit KeptFace(const TopoDS_Face& face) : m_area(area_of(face)) {
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    m_projector.Init(BRep_Tool::Surface(face), u0, u1, v0, v1, Precision::Confusion(), Extrema_ExtAlgo_Grad);
  }

  double area() const { return m_area; }

  // Far where no normal of the face runs through the point (the face beside
  // it is nearer there, or the opening).
  double distance(const gp_Pnt& p) {
    m_projector.Perform(p);
    return m_projector.IsDone() && m_projector.NbPoints() > 0 ? m_projector.LowerDistance() : 1.0e9;
  }

private:
  double m_area = 0.0;
  GeomAPI_ProjectPointOnSurf m_projector;
};

// Points inside a face, on a grid over its parameters.
std::vector<gp_Pnt> points_inside(const TopoDS_Face& face, int grid) {
  std::vector<gp_Pnt> points;
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  const BRepTopAdaptor_FClass2d within(face, 1.0e-9);
  for (int i = 1; i < grid; ++i) {
    for (int k = 1; k < grid; ++k) {
      const gp_Pnt2d at(u0 + (u1 - u0) * i / grid, v0 + (v1 - v0) * k / grid);
      if (within.Perform(at) == TopAbs_IN) {
        points.push_back(surface->Value(at.X(), at.Y()));
      }
    }
  }
  return points;
}

// The wall of `thickness` with the blunt end open (see the top).
void check_wall(double thickness) {
  const g::ShapePtr loft = build_loft();
  if (!loft) {
    return;
  }
  CHECK(BRepCheck_Analyzer(loft->occt()).IsValid());
  // Four sides and two ends.
  CHECK(loft->face_count() == 6);
  const std::vector<int> blunt = loft->find_faces(g::face_name(kLoft, "start", kBlunt));
  const std::vector<int> sharp = loft->find_faces(g::face_name(kLoft, "end", kSharp));
  CHECK(blunt.size() == 1 && sharp.size() == 1);
  if (blunt.size() != 1 || sharp.size() != 1) {
    return;
  }
  const double before = volume_of(loft->occt());
  std::vector<std::unique_ptr<KeptFace>> kept;
  double kept_area = 0.0;
  for (int f = 0; f < loft->face_count(); ++f) {
    if (f != blunt.front()) {
      kept.push_back(std::make_unique<KeptFace>(TopoDS::Face(loft->face(f))));
      kept_area += kept.back()->area();
    }
  }

  g::ShellSpec spec;
  spec.faces = {g::face_name(kLoft, "start", kBlunt)};
  spec.inside = thickness;
  spec.tangent_chain = true;
  const auto started = std::chrono::steady_clock::now();
  g::ShapePtr shell;
  try {
    shell = g::shell("F9", *loft, spec);
  } catch (const std::exception& error) {
    std::printf("a wall of %g mm: refused: %s\n", thickness, error.what());
  }
  const double took = std::chrono::duration<double>(std::chrono::steady_clock::now() - started).count();
  std::printf("a wall of %g mm: %s in %.1f s\n", thickness, shell ? "built" : "not built", took);
  CHECK(mitcad::test_time::within(took, kSeconds, "the shell"));
  CHECK(near(volume_of(loft->occt()), before, 1.0e-9));
  CHECK(shell != nullptr);
  if (!shell) {
    return;
  }
  CHECK(BRepCheck_Analyzer(shell->occt()).IsValid());
  CHECK(count(shell->occt(), TopAbs_SOLID) == 1);
  CHECK(count(shell->occt(), TopAbs_SHELL) == 1); // open: no closed void inside

  // The outside's faces and the inside's: a face whose points lie on a kept
  // face of the loft, or not; the rim lies in the removed face's plane.
  std::vector<double> outside(kept.size(), 0.0);
  std::vector<double> nearest(kept.size(), 1.0e9);
  double rim = 0.0;
  double least = 1.0e9;
  int inside_faces = 0;
  for (int f = 0; f < shell->face_count(); ++f) {
    const TopoDS_Face face = TopoDS::Face(shell->face(f));
    std::vector<gp_Pnt> points = points_inside(face, 8);
    if (points.empty()) {
      points = points_inside(face, 60);
    }
    CHECK(!points.empty());
    if (points.empty()) {
      continue;
    }
    if (std::all_of(points.begin(), points.end(), [](const gp_Pnt& p) { return std::abs(p.X()) < 1.0e-6; })) {
      rim += area_of(face);
      continue;
    }
    std::size_t on = kept.size();
    for (std::size_t k = 0; k < kept.size() && on == kept.size(); ++k) {
      if (std::all_of(points.begin(), points.end(),
                      [&](const gp_Pnt& p) { return kept[k]->distance(p) < 1.0e-4; })) {
        on = k;
      }
    }
    if (on < kept.size()) {
      outside[on] += area_of(face);
      continue;
    }
    ++inside_faces;
    for (const gp_Pnt& p : points) {
      for (std::size_t k = 0; k < kept.size(); ++k) {
        const double d = kept[k]->distance(p);
        nearest[k] = std::min(nearest[k], d);
        least = std::min(least, d);
      }
    }
  }
  for (std::size_t k = 0; k < kept.size(); ++k) {
    const double area = kept[k]->area();
    std::printf("a wall of %g mm: kept face %zu: %.4f mm2, %.4f in the shell; the inside comes to %.6f mm\n",
                thickness, k, area, outside[k], nearest[k]);
    CHECK(near(outside[k], area, 1.0e-4));
  }
  std::printf("a wall of %g mm: %d faces inside, no nearer than %.6f mm; the rim %.3f mm2\n", thickness,
              inside_faces, least, rim);
  // Nowhere thinner than asked, and as asked under the large faces and the
  // far end (3000 mm2 and more each).
  CHECK(least > thickness - 1.0e-3);
  for (std::size_t k = 0; k < kept.size(); ++k) {
    if (kept[k]->area() > 3000.0) {
      CHECK(near(nearest[k], thickness, 1.0e-3));
    }
  }
  // The opening: only the wall's end is left of the removed face.
  CHECK(rim > 0.0 && rim < 0.5 * area_of(loft->face(blunt.front())));
  const double volume = volume_of(shell->occt());
  const double share = volume / (kept_area * thickness);
  std::printf("a wall of %g mm: volume %.4f mm3, %.4f of the kept faces' area %.4f mm2 times the wall\n", thickness,
              volume, share, kept_area);
  CHECK(share > 0.9 && share < 1.01);
  // The 2 mm wall, whichever way builds it, holds what the kernel's own
  // does: 0.9719 (each volume by the kernel's quick rule).
  if (thickness == 2.0) {
    CHECK(near(share, 0.9719, 0.005));
  }
}

// The same wall with each of the kernel's offsets refused, that of the shell
// and those of its cavity: only the moved faces intersected with one another
// are left to build it.
void check_between_moved_faces(double thickness) {
#ifdef _WIN32
  _putenv_s("MITCAD_TEST_OCCT_REFUSES", "shell and cavity offsets");
#else
  setenv("MITCAD_TEST_OCCT_REFUSES", "shell and cavity offsets", 1);
#endif
  check_wall(thickness);
#ifdef _WIN32
  _putenv_s("MITCAD_TEST_OCCT_REFUSES", "");
#else
  unsetenv("MITCAD_TEST_OCCT_REFUSES");
#endif
}

// A source that asks the shell to stop once `seconds` have passed.
class StopAfter final : public g::CancelSource {
public:
  explicit StopAfter(double seconds)
      : m_until(std::chrono::steady_clock::now() +
                std::chrono::duration_cast<std::chrono::steady_clock::duration>(
                    std::chrono::duration<double>(seconds))) {}

  bool cancel_requested() const noexcept override { return std::chrono::steady_clock::now() >= m_until; }

  // The seconds since it asked.
  double since() const {
    return std::chrono::duration<double>(std::chrono::steady_clock::now() - m_until).count();
  }

private:
  std::chrono::steady_clock::time_point m_until;
};

// The time a cancelled shell may take to stop (s). The kernel looks for a
// cancel between two pairs of offset faces, and the first pair, the two large
// sides, takes 10 s in one piece on a check machine (8.1 s from the cancel).
constexpr double kStopSeconds = 25.0;

// The wall of 2 mm cancelled two seconds after it started: it stops at the
// kernel's next look, long before the shell would be built, and the loft is
// as it was.
void check_cancelled(double thickness) {
  const g::ShapePtr loft = build_loft();
  if (!loft) {
    return;
  }
  const double before = volume_of(loft->occt());
  g::ShellSpec spec;
  spec.faces = {g::face_name(kLoft, "start", kBlunt)};
  spec.inside = thickness;
  spec.tangent_chain = true;
  bool cancelled = false;
  double late = 0.0;
  {
    const StopAfter stop(2.0);
    const g::CancelScope scope(stop);
    try {
      const g::ShapePtr shell = g::shell("F9", *loft, spec);
      std::printf("a wall of %g mm: %s before the cancel took it\n", thickness, shell ? "built" : "not built");
    } catch (const g::Cancelled&) {
      cancelled = true;
    }
    late = stop.since();
  }
  std::printf("a wall of %g mm: %s, %.2f s after it was asked to stop\n", thickness,
              cancelled ? "cancelled" : "not cancelled", late);
  CHECK(cancelled);
  CHECK(mitcad::test_time::within(late, kStopSeconds, "stopping the shell"));
  CHECK(near(volume_of(loft->occt()), before, 1.0e-9));
}

struct Part {
  const char* name;
  double thickness;
  void (*check)(double thickness);
};

const std::vector<Part> kParts{{"wall_2", 2.0, check_wall},
                               {"wall_1", 1.0, check_wall},
                               {"wall_0_8", 0.8, check_wall},
                               {"wall_2_between_moved_faces", 2.0, check_between_moved_faces},
                               {"wall_2_cancelled", 2.0, check_cancelled}};

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST_ARGS(shell_loft_blunt_to_sharp_edge) {
  const std::vector<std::string> args(argv + 1, argv + argc);
  int run = 0;
  for (const test::Part& part : test::kParts) {
    if (args.empty() || (args.size() == 1 && args[0] == part.name)) {
      test::guarded(part.name, [&part] { part.check(part.thickness); });
      ++run;
    }
  }
  if (run == 0) {
    std::fprintf(stderr, "usage: test_shell_loft_blunt_to_sharp_edge "
                         "[wall_2|wall_1|wall_0_8|wall_2_between_moved_faces|wall_2_cancelled]\n");
    return 2;
  }
  return test::failures == 0 ? 0 : 1;
}
