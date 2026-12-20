// SPDX-License-Identifier: MIT
// Port patch 5376: OCCT's fillet build stopped by a user break of its
// progress range while it tries the rounding over slot mouths after its
// computation failed (mitcad#5376, a follow-up of mitcad#5237).
//
// Port patches 5210 and 5237 made the build ask its range in its walks,
// between its stripes, in its corners and in its reconstruction. The
// rounding over slot mouths (port patch 1210) runs after the computation
// has returned, and asked nothing: the lip of port test 1210 (a disk of
// radius 93.5, its lower edge rounded with 5, eight fins whose tops touch
// the rim), its rim rounded with 2.5, fails at the eight mouths in about
// 0.1 s and spends the next 2 to 3 s on the construction over them (the body
// cut by slabs, its rounding, whose joins of the blends across the slabs'
// notches took a third of a second without a question, then the slabs split
// and put back by booleans). A break asked for there waited until the
// build's end, or 0.4 to 0.6 s in the joins. With the patch the range's
// scope is the thread's for the whole build: the booleans are given ranges
// asking it, the inner rounding keeps it, and the joins ask between their
// ends. A break asked for kBreaksIn seconds after the build's progress
// reaches its end (the failed computation's end) is answered within kReach:
// the build is not done, and the input is as it was. Unbroken, it is built
// and asks at least every kLongestGap. A broken build leaves the input's
// tolerances as they were: the construction's booleans set the body's
// vertex and edge tolerances in place (a build broken in its cut left 96
// of the lip's set lower than before it), and the construction puts them
// back when it builds nothing. The times are written for a plain
// build; they are multiplied by MITCAD_TEST_TIME_SCALE.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressScope.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"
#include "test_time_scale.hpp"

namespace {

using Clock = std::chrono::steady_clock;

constexpr double kRim = 93.5;     // the lip's radius
constexpr double kTop = 307.5;    // its top
constexpr double kBottom = 300.33; // its underside
constexpr double kUnder = 5.0;    // the rounding of its lower outer edge
constexpr double kRho = 0.75;     // the fins' half thickness, their tops' radius
constexpr double kOut = 1.5;      // how far a fin stands out of the wall
constexpr double kFinFoot = 301.5; // the fins' bottom
constexpr int kFins = 8;
constexpr double kRadius = 2.5; // the rim's rounding

// The breaks, seconds after the computation's end (inside the construction
// over the mouths: its cut and inner rounding, the joins across the notches,
// the slabs' splits and booleans).
constexpr double kBreaksIn[] = {0.05, 0.25, 0.7, 1.2};
// The build returns within this of the break (seconds, times the time
// scale); in the OCCT lab within 0.005 s (0.4 to 0.6 s in the joins and
// the build's end elsewhere before the patch).
constexpr double kReach = 0.3;
// The longest time between two questions of the unbroken build (seconds,
// times the time scale); 0.025 s in the lab, 0.43 s with the joins asking
// nothing, the whole construction before the patch.
constexpr double kLongestGap = 0.3;

double seconds_of(Clock::duration duration) { return std::chrono::duration<double>(duration).count(); }

// A progress indicator that asks for a break `after` seconds after the
// build's progress first reaches `phase` (a fraction of its range; never
// when `after` is negative), and remembers when the break was first
// answered and the longest time between two questions.
class BreakInPhase final : public Message_ProgressIndicator {
public:
  BreakInPhase(double phase, double after) : m_phase(phase), m_after(after) {}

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
  double m_phase;
  double m_after;
  Clock::time_point m_last = Clock::now();
  long long m_asked = 0;
  double m_longest_gap = 0.0;
  bool m_began = false;
  Clock::time_point m_phase_start;
  bool m_said = false;
  Clock::time_point m_first;
};

// The lip with its fins (port test 1210's).
TopoDS_Shape lip_with_fins() {
  const TopoDS_Shape disk =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, kBottom), gp_Dir(0, 0, 1)), kRim, kTop - kBottom).Shape();
  const std::vector<TopoDS_Edge> foot = port::edges_where(disk, [](const gp_Pnt& m) {
    return std::abs(m.Z() - kBottom) < 1e-7 && std::hypot(m.X(), m.Y()) > kRim - 1e-6;
  });
  TopoDS_Shape body = port::rounded(disk, foot, kUnder);
  CHECK(port::valid(body));
  const double axis = kTop - kRho;
  const double x0 = kRim - 3.0;
  BRepBuilderAPI_MakeWire profile;
  profile.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(x0, -kRho, kFinFoot), gp_Pnt(x0, kRho, kFinFoot)).Edge());
  profile.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(x0, kRho, kFinFoot), gp_Pnt(x0, kRho, axis)).Edge());
  profile.Add(BRepBuilderAPI_MakeEdge(
                  GC_MakeArcOfCircle(gp_Pnt(x0, kRho, axis), gp_Pnt(x0, 0, kTop), gp_Pnt(x0, -kRho, axis)).Value())
                  .Edge());
  profile.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(x0, -kRho, axis), gp_Pnt(x0, -kRho, kFinFoot)).Edge());
  const TopoDS_Shape prism =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(profile.Wire(), true).Face(), gp_Vec(3.0 + kOut, 0, 0)).Shape();
  const TopoDS_Shape wall = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 280), gp_Dir(0, 0, 1)), kRim, 40).Shape();
  const TopoDS_Shape fin = BRepAlgoAPI_Cut(prism, wall).Shape();
  for (int k = 0; k < kFins; ++k) {
    gp_Trsf turn;
    turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 2.0 * test::kPi * k / kFins);
    body = BRepAlgoAPI_Fuse(body, BRepBuilderAPI_Transform(fin, turn, true).Shape()).Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(body, true, true, true);
  unify.Build();
  return unify.Shape();
}

// The rim's eight arcs.
std::vector<TopoDS_Edge> rim_of(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& m) {
    return std::abs(m.Z() - kTop) < 1e-6 && std::abs(std::hypot(m.X(), m.Y()) - kRim) < 1e-6;
  });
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

// The rim rounded with kRadius in the breaker's range; whether the build was
// done.
bool rounded(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& rim, BreakInPhase& breaker) {
  BRepFilletAPI_MakeFillet fillet(body);
  for (const TopoDS_Edge& edge : rim) {
    fillet.Add(kRadius, edge);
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

void test_rounding_over_slot_mouths_stopped_by_a_user_break() {
  const TopoDS_Shape body = lip_with_fins();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> rim = rim_of(body);
  CHECK(static_cast<int>(rim.size()) == kFins);
  if (static_cast<int>(rim.size()) != kFins) {
    return;
  }

  // The input's tolerances before any build (mitcad#5493): the construction
  // over the mouths runs its destructive booleans on a copy of the body, so
  // that every build, whole or broken, leaves them as they were (before, one
  // that built raised 274 of them in place, its result sharing them).
  const std::vector<double> before = tolerances_of(body);
  const int faces = port::count_of(body, TopAbs_FACE);

  // Unbroken: built over the mouths, and asking all along.
  {
    const occ::handle<BreakInPhase> never = new BreakInPhase(0.0, -1.0);
    const Clock::time_point start = Clock::now();
    const bool done = rounded(body, rim, *never);
    std::printf("the rim rounded without a break: %s in %.3f s, %lld questions, the longest time between two "
                "%.3f s\n",
                done ? "built" : "failed", seconds_of(Clock::now() - start), never->asked(), never->longest_gap());
    CHECK(done);
    CHECK(mitcad::test_time::within(never->longest_gap(), kLongestGap,
                                    "the longest time between two questions of the lip's build"));
    const std::vector<double> after = tolerances_of(body);
    int changed = 0;
    for (std::size_t i = 0; i < before.size() && i < after.size(); ++i) {
      changed += before[i] != after[i] ? 1 : 0;
    }
    std::printf("the input's tolerances after the unbroken build: %d of %zu changed\n", changed, before.size());
    CHECK(port::valid(body));
    CHECK(port::count_of(body, TopAbs_FACE) == faces);
    CHECK(after == before);
  }

  // The unbroken build's history: each of the input's faces is deleted or
  // has an image in the result (the faces left as they were are copies now,
  // given as their images), and each face of the result has an origin in
  // the input (an image of its face or generated from a rounded edge) or is
  // one of its faces.
  {
    BRepFilletAPI_MakeFillet fillet(body);
    for (const TopoDS_Edge& edge : rim) {
      fillet.Add(kRadius, edge);
    }
    fillet.Build();
    CHECK(fillet.IsDone());
    if (fillet.IsDone()) {
      const TopoDS_Shape result = fillet.Shape();
      NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> result_faces;
      TopExp::MapShapes(result, TopAbs_FACE, result_faces);
      NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> from_input;
      int without_image = 0;
      for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
        bool imaged = result_faces.Contains(f.Current());
        if (imaged) {
          from_input.Add(f.Current());
        }
        for (const TopoDS_Shape& image : fillet.Modified(f.Current())) {
          if (result_faces.Contains(image)) {
            imaged = true;
            from_input.Add(image);
          }
        }
        without_image += !imaged && !fillet.IsDeleted(f.Current()) ? 1 : 0;
      }
      for (const TopoDS_Edge& edge : rim) {
        for (const TopoDS_Shape& image : fillet.Generated(edge)) {
          if (result_faces.Contains(image)) {
            from_input.Add(image);
          }
        }
      }
      std::printf("the unbroken build's history: %d of the input's faces kept without an image, %d of the "
                  "result's %d faces from the input\n",
                  without_image, from_input.Extent(), result_faces.Extent());
      CHECK(without_image == 0);
      CHECK(from_input.Extent() == result_faces.Extent());
    }
    CHECK(tolerances_of(body) == before);
  }

  // A break inside the construction over the mouths, counted from the end of
  // the build's progress (the computation's end): one stopped by a break
  // builds nothing and leaves the input as it was too.
  for (const double after : kBreaksIn) {
    const occ::handle<BreakInPhase> breaker = new BreakInPhase(1.0, after);
    const Clock::time_point start = Clock::now();
    const bool done = rounded(body, rim, *breaker);
    const Clock::time_point back = Clock::now();
    const double reach = breaker->said() ? seconds_of(back - breaker->first()) : 0.0;
    std::printf("a break %.2f s after the computation: %s after %.3f s, %s, back %.3f s after the break\n", after,
                done ? "built" : "stopped or failed", seconds_of(back - start),
                breaker->said() ? "a break asked" : "no break asked", reach);
    CHECK(breaker->began());
    CHECK(breaker->said());
    CHECK(!done);
    CHECK(mitcad::test_time::within(reach, kReach, "the build after the break"));
    // The input as it was.
    CHECK(port::valid(body));
    CHECK(port::count_of(body, TopAbs_FACE) == faces);
    CHECK(tolerances_of(body) == before);
  }
}

MITCAD_PORT_TEST("5376", test_rounding_over_slot_mouths_stopped_by_a_user_break);

} // namespace
