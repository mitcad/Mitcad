// SPDX-License-Identifier: MIT
// Port patch 5237: OCCT's fillet build stopped by a user break of its
// progress range while it makes its corners or rebuilds its result
// (mitcad#5237, a follow-up of mitcad#5210).
//
// Port patch 5210 made the build ask its range before every section of its
// walks and between its stripes, corners and reconstruction; two stretches
// still asked nothing, and a break asked for in them waited for their ends:
// - a wavy plate (a sine of 0.5 over 200 mm, 5 thick, extruded 20), its four
//   long wavy edges rounded with 0.5: each of the eight corners at their
//   ends spent 0.5 to 0.9 s in one way of making the corner (the pivot about
//   a crease, hundreds of projections of points on the blend's surface);
// - the twelve wavy prisms of port test 5210, their 24 rims rounded with
//   0.5: the reconstruction's coding of the regularities between the new
//   faces took most of a second.
// With the patch the build's scope is the thread's (Message_ThreadUserBreak):
// the projections, walking intersections and sections a corner runs ask it,
// the corners stop between the ways they are tried, and the reconstruction
// between the faces it builds, the regularities it codes and the faces it
// makes same-parameter. A break asked for kBreakIn seconds after the build
// reaches its corners (the plate) or its reconstruction (the prisms) is
// answered within kReach: the build is not done, and the input is as it was
// (its faces, validity and tolerances). Unbroken, the plate's build asks at
// least every kLongestGap. The times are written for a plain build; they are
// multiplied by MITCAD_TEST_TIME_SCALE.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressScope.hxx>
#include <NCollection_Array1.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"
#include "test_time_scale.hpp"

namespace {

using test::kPi;
using Clock = mitcad::test_time::WorkClock;

// The break is asked for this long after the build reaches the stretch
// (seconds): inside the first corner's pivot try, inside the coding of the
// regularities.
constexpr double kBreakInCorners = 0.25;
constexpr double kBreakInReconstruction = 0.5;
// The build returns within this of the break (seconds, times the time
// scale); in the OCCT lab it answered within 0.01 s.
constexpr double kReach = 0.3;
// The longest time between two questions of the plate's unbroken build
// (seconds, times the time scale); 0.07 to 0.09 s in the lab, 0.6 to 0.9 s
// before the patch.
constexpr double kLongestGap = 0.3;

double seconds_of(Clock::duration duration) { return std::chrono::duration<double>(duration).count(); }

// A progress indicator that asks for a break `after` seconds after the
// build's progress first reaches `phase` (a fraction of its range; never
// when `after` is negative), and remembers when the phase began, when the
// break was first answered, and the longest time between two questions.
class BreakInPhase final : public Message_ProgressIndicator {
public:
  BreakInPhase(double phase, double after) : m_start(Clock::now()), m_phase(phase), m_after(after) {}

  bool UserBreak() override {
    const Clock::time_point now = Clock::now();
    m_longest_gap = std::max(m_longest_gap, seconds_of(now - m_last));
    m_last = now;
    ++m_asked;
    if (m_after < 0.0 || !m_began || seconds_of(now - m_phase_start) < m_after) {
      return false;
    }
    if (!m_said) {
      m_said = true;
      m_first = now;
    }
    return true;
  }

  void Show(const Message_ProgressScope&, const bool) override {
    if (!m_began && GetPosition() >= m_phase - 1.0e-9) {
      m_began = true;
      m_phase_start = Clock::now();
    }
  }

  bool began() const { return m_began; }
  bool said() const { return m_said; }
  Clock::time_point first() const { return m_first; }
  long long asked() const { return m_asked; }
  double longest_gap() const { return m_longest_gap; }

private:
  Clock::time_point m_start;
  double m_phase;
  double m_after;
  Clock::time_point m_last = m_start;
  long long m_asked = 0;
  double m_longest_gap = 0.0;
  bool m_began = false;
  Clock::time_point m_phase_start;
  bool m_said = false;
  Clock::time_point m_first;
};

// The build's range: one step per contour, then one for the corners and one
// for the reconstruction (ChFi3d_Builder::Compute).
double corners_position(int contours) { return double(contours + 1) / double(contours + 2); }
constexpr double kReconstructionPosition = 1.0;

// A cubic B-spline through z = z0 + 0.5 sin(2 pi x / 4) for x from 0 to 200,
// in the plane y = 0 (401 poles, clamped).
occ::handle<Geom_BSplineCurve> wave(double z0) {
  constexpr int kPoles = 401;
  constexpr double kLength = 200.0;
  NCollection_Array1<gp_Pnt> poles(1, kPoles);
  for (int i = 0; i < kPoles; ++i) {
    const double x = kLength * i / (kPoles - 1.0);
    poles(i + 1) = gp_Pnt(x, 0.0, z0 + 0.5 * std::sin(2.0 * kPi * x / 4.0));
  }
  constexpr int kKnots = kPoles - 2;
  NCollection_Array1<double> knots(1, kKnots);
  NCollection_Array1<int> mults(1, kKnots);
  for (int k = 0; k < kKnots; ++k) {
    knots(k + 1) = k;
    mults(k + 1) = (k == 0 || k == kKnots - 1) ? 4 : 1;
  }
  return new Geom_BSplineCurve(poles, knots, mults, 3);
}

// The plate 5 thick between two such waves, closed by straight ends and
// extruded 20 along y.
TopoDS_Shape wavy_plate() {
  const occ::handle<Geom_BSplineCurve> top = wave(5.0);
  const occ::handle<Geom_BSplineCurve> bottom = wave(0.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(top).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(top->EndPoint(), bottom->EndPoint()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(bottom).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(bottom->StartPoint(), top->StartPoint()).Edge());
  const gp_Pln plane(gp_Ax3(gp::Origin(), gp::DY(), gp::DX()));
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(plane, wire.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0, 20, 0)).Shape();
}

// The edges of a shape lying on a B-spline curve.
std::vector<TopoDS_Edge> wavy_edges_of(const TopoDS_Shape& shape) {
  std::vector<TopoDS_Edge> edges;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
  TopExp::MapShapes(shape, TopAbs_EDGE, all);
  for (int i = 1; i <= all.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(all(i));
    if (BRepAdaptor_Curve(edge).GetType() == GeomAbs_BSplineCurve) {
      edges.push_back(edge);
    }
  }
  return edges;
}

// A prism 10 high over a closed wavy outline round the origin (port test
// 5210's).
TopoDS_Shape wavy_prism() {
  constexpr int kPoints = 400;
  constexpr double kLobes = 40.0;
  NCollection_Array1<gp_Pnt> poles(1, kPoints);
  for (int i = 0; i < kPoints; ++i) {
    const double t = 2.0 * kPi * i / kPoints;
    const double r = 20.0 + 0.4 * std::sin(kLobes * t);
    poles(i + 1) = gp_Pnt(r * std::cos(t), r * std::sin(t), 0.0);
  }
  NCollection_Array1<double> knots(1, kPoints + 1);
  NCollection_Array1<int> mults(1, kPoints + 1);
  for (int k = 0; k <= kPoints; ++k) {
    knots(k + 1) = k;
    mults(k + 1) = 1;
  }
  const occ::handle<Geom_BSplineCurve> outline = new Geom_BSplineCurve(poles, knots, mults, 3, true);
  const TopoDS_Wire wire = BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(outline).Edge()).Wire();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(gp_Pln(gp::XOY()), wire, true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, 10)).Shape();
}

// Twelve copies of the prism, 50 apart in a 4 x 3 grid, in one compound.
TopoDS_Shape twelve_prisms() {
  const TopoDS_Shape prism = wavy_prism();
  BRep_Builder builder;
  TopoDS_Compound all;
  builder.MakeCompound(all);
  for (int i = 0; i < 12; ++i) {
    gp_Trsf move;
    move.SetTranslation(gp_Vec(50.0 * (i % 4), 50.0 * (i / 4), 0.0));
    builder.Add(all, BRepBuilderAPI_Copy(prism).Shape().Moved(TopLoc_Location(move)));
  }
  return all;
}

// The tolerances of the shape's vertices, edges and faces, in their order.
std::vector<double> tolerances_of(const TopoDS_Shape& shape) {
  std::vector<double> tolerances;
  for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
    tolerances.push_back(BRep_Tool::Tolerance(TopoDS::Vertex(v.Current())));
  }
  for (TopExp_Explorer e(shape, TopAbs_EDGE); e.More(); e.Next()) {
    tolerances.push_back(BRep_Tool::Tolerance(TopoDS::Edge(e.Current())));
  }
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    tolerances.push_back(BRep_Tool::Tolerance(TopoDS::Face(f.Current())));
  }
  return tolerances;
}

// The edges rounded with 0.5 in the breaker's range; whether the build was
// done.
bool rounded(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, BreakInPhase& breaker) {
  BRepFilletAPI_MakeFillet fillet(body, ChFi3d_Rational);
  fillet.SetParams(1.0e-2, 1.0e-4, 1.0e-5, 1.0e-4, 1.0e-5, 1.0e-3);
  for (const TopoDS_Edge& edge : edges) {
    fillet.Add(0.5, edge);
  }
  try {
    OCC_CATCH_SIGNALS
    fillet.Build(breaker.Start());
  } catch (const Standard_Failure& failure) {
    std::printf("the rounding threw: %s\n", failure.what());
    return false;
  }
  return fillet.IsDone() && !fillet.Shape().IsNull();
}

// The build with a break asked for `after` seconds into the phase: stopped
// within kReach, not done, the input as it was.
void check_stopped_in(const char* what, const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges,
                      double phase, double after) {
  const std::vector<double> before = tolerances_of(body);
  const int faces = port::count_of(body, TopAbs_FACE);
  const occ::handle<BreakInPhase> breaker = new BreakInPhase(phase, after);
  const Clock::time_point start = Clock::now();
  const bool done = rounded(body, edges, *breaker);
  const Clock::time_point back = Clock::now();
  const double reach = breaker->said() ? seconds_of(back - breaker->first()) : 0.0;
  std::printf("%s, a break %.2f s in: %s after %.3f s, %lld questions, %s, back %.3f s after the break\n", what,
              after, done ? "built" : "stopped or failed", seconds_of(back - start), breaker->asked(),
              breaker->said() ? "a break asked" : "no break asked", reach);
  CHECK(breaker->began());
  CHECK(breaker->said());
  CHECK(!done);
  CHECK(mitcad::test_time::within(reach, kReach, std::string(what) + " after the break"));
  // The input as it was.
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == faces);
  CHECK(tolerances_of(body) == before);
}

void test_rounding_stopped_in_a_corner() {
  const TopoDS_Shape plate = wavy_plate();
  CHECK(port::valid(plate));
  const std::vector<TopoDS_Edge> waves = wavy_edges_of(plate);
  std::printf("the wavy plate: %d faces, %zu wavy edges\n", port::count_of(plate, TopAbs_FACE), waves.size());
  CHECK(waves.size() == 4);
  if (waves.size() != 4) {
    return;
  }

  // The whole build, unbroken: done, and asking all along.
  {
    const occ::handle<BreakInPhase> never = new BreakInPhase(0.0, -1.0);
    const Clock::time_point start = Clock::now();
    const bool done = rounded(plate, waves, *never);
    std::printf("the wavy edges rounded without a break: %s in %.3f s, %lld questions, the longest time "
                "between two %.3f s\n",
                done ? "built" : "failed", seconds_of(Clock::now() - start), never->asked(),
                never->longest_gap());
    CHECK(done);
    CHECK(mitcad::test_time::within(never->longest_gap(), kLongestGap,
                                    "the longest time between two questions of the plate's build"));
  }

  // Each contour is one edge: four contours.
  check_stopped_in("the wavy edges rounded", plate, waves, corners_position(4), kBreakInCorners);
}

void test_rounding_stopped_in_the_reconstruction() {
  const TopoDS_Shape body = twelve_prisms();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> rims = port::edges_where(
      body, [](const gp_Pnt& p) { return std::abs(p.Z()) < 1.0e-6 || std::abs(p.Z() - 10.0) < 1.0e-6; });
  CHECK(rims.size() == 24);
  if (rims.size() != 24) {
    return;
  }
  check_stopped_in("the rims rounded", body, rims, kReconstructionPosition, kBreakInReconstruction);
}

MITCAD_PORT_TEST("5237", test_rounding_stopped_in_a_corner);
MITCAD_PORT_TEST("5237", test_rounding_stopped_in_the_reconstruction);

} // namespace
