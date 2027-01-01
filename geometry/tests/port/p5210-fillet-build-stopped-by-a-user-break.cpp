// SPDX-License-Identifier: MIT
// Port patch 5210: OCCT's fillet build stopped by a user break of its
// progress range (mitcad#5210, a follow-up of mitcad#4965).
//
// The body: twelve prisms 10 high in one compound, each over a closed wavy
// outline (a periodic B-spline through 400 points of a circle of radius 20
// with 40 lobes of 0.4), their 24 rims rounded with 0.5 in one build: some
// 4 s on the lab's nodes, most of it the walks of the 24 stripes, the
// reconstruction of the result about a third at its end. Before the patch
// BRepFilletAPI_MakeFillet::Build ignored its range (ChFi3d_Builder::Compute
// asked no user break), so a build whose break was asked for kBreakAt
// seconds in ran to its end. (That such rims can be rounded is seen on one
// prism, unbroken.) With the patch each walk asks before every
// section and the build between its stripes: it returns within kReach of the
// break, not done, and the input compound is as it was (its sub-shapes and
// their tolerances). The times are written for a plain build; they are
// multiplied by MITCAD_TEST_TIME_SCALE.

#include <chrono>
#include <cmath>
#include <cstdio>
#include <vector>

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
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"
#include "test_time_scale.hpp"

namespace {

using test::kPi;
using Clock = mitcad::test_time::WorkClock;

// The break is asked for this long after the build starts (seconds): well
// inside the walks of its stripes.
constexpr double kBreakAt = 0.5;
// The build returns within this of the break (seconds, times the time
// scale); the longest stretch without a question inside the stripes is an
// approximation of one walked line, about 0.1 s on the lab's nodes.
constexpr double kReach = 0.5;

double seconds_of(Clock::duration duration) { return std::chrono::duration<double>(duration).count(); }

// A progress indicator that asks for a break once `after` seconds have
// passed since it was made (never when negative), and remembers when it
// first did and how often it was asked.
class BreakAfter final : public Message_ProgressIndicator {
public:
  explicit BreakAfter(double after) : m_start(Clock::now()), m_after(after) {}

  bool UserBreak() override {
    const Clock::time_point now = Clock::now();
    ++m_asked;
    if (m_after < 0.0 || seconds_of(now - m_start) < m_after) {
      return false;
    }
    if (!m_said) {
      m_said = true;
      m_first = now;
    }
    return true;
  }

  void Show(const Message_ProgressScope&, const bool) override {}

  bool said() const { return m_said; }
  Clock::time_point first() const { return m_first; }
  long long asked() const { return m_asked; }

private:
  Clock::time_point m_start;
  double m_after;
  long long m_asked = 0;
  bool m_said = false;
  Clock::time_point m_first;
};

// A prism 10 high over a closed wavy outline round the origin.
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

// The tolerances of the shape's vertices and edges, in their order.
std::vector<double> tolerances_of(const TopoDS_Shape& shape) {
  std::vector<double> tolerances;
  for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
    tolerances.push_back(BRep_Tool::Tolerance(TopoDS::Vertex(v.Current())));
  }
  for (TopExp_Explorer e(shape, TopAbs_EDGE); e.More(); e.Next()) {
    tolerances.push_back(BRep_Tool::Tolerance(TopoDS::Edge(e.Current())));
  }
  return tolerances;
}

// The rims rounded with 0.5 in a progress range whose break is asked for
// `after` seconds in (never when negative); whether the build was done.
bool rims_rounded(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& rims, BreakAfter& breaker) {
  BRepFilletAPI_MakeFillet fillet(body, ChFi3d_Rational);
  fillet.SetParams(1.0e-2, 1.0e-4, 1.0e-5, 1.0e-4, 1.0e-5, 1.0e-3);
  for (const TopoDS_Edge& rim : rims) {
    fillet.Add(0.5, rim);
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

void test_rounding_stopped_by_a_break() {
  const auto on_rim = [](const gp_Pnt& p) { return std::abs(p.Z()) < 1.0e-6 || std::abs(p.Z() - 10.0) < 1.0e-6; };

  // One prism's rims, unbroken: they can be rounded, so that a refusal below
  // is the break's.
  {
    const TopoDS_Shape one = wavy_prism();
    const std::vector<TopoDS_Edge> rims = port::edges_where(one, on_rim);
    CHECK(rims.size() == 2);
    const occ::handle<BreakAfter> never = new BreakAfter(-1.0);
    const Clock::time_point start = Clock::now();
    const bool done = rims_rounded(one, rims, *never);
    std::printf("one prism's rims rounded without a break: %s in %.3f s, %lld questions for a user break\n",
                done ? "built" : "failed", seconds_of(Clock::now() - start), never->asked());
    CHECK(done);
  }

  const TopoDS_Shape body = twelve_prisms();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> rims = port::edges_where(body, on_rim);
  std::printf("twelve wavy prisms: %d faces, %zu rims\n", port::count_of(body, TopAbs_FACE), rims.size());
  CHECK(rims.size() == 24);
  if (rims.size() != 24) {
    return;
  }

  // All twelve with a break asked for kBreakAt seconds in.
  const std::vector<double> before = tolerances_of(body);
  const int faces = port::count_of(body, TopAbs_FACE);
  const occ::handle<BreakAfter> breaker = new BreakAfter(kBreakAt);
  const Clock::time_point start = Clock::now();
  const bool done = rims_rounded(body, rims, *breaker);
  const Clock::time_point back = Clock::now();
  const double after = breaker->said() ? seconds_of(back - breaker->first()) : 0.0;
  std::printf("the rims rounded with a break at %.1f s: %s after %.3f s, %lld questions, %s, back %.3f s after "
              "the break\n",
              kBreakAt, done ? "built" : "stopped or failed", seconds_of(back - start), breaker->asked(),
              breaker->said() ? "a break asked" : "no break asked", after);
  CHECK(breaker->said());
  CHECK(!done);
  CHECK(mitcad::test_time::within(after, kReach, "the rounding after the break"));
  // The input as it was.
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == faces);
  CHECK(tolerances_of(body) == before);
}

MITCAD_PORT_TEST("5210", test_rounding_stopped_by_a_break);

} // namespace
