// SPDX-License-Identifier: MIT
// Crashes inside OCCT's frames under an operation (run_operation,
// guard.hpp; mitcad#4095, GitHub mitcad/Mitcad#1381): the operation's error
// and the process goes on. 0.84.0 ended (SIGABRT) when a distance between
// two bodies faulted deep inside OCCT's extrema, in the evaluation of an
// edge's curve under the classification of a point in a solid; the tests
// of the guard crashed only in MitCad's own frames.
//   test_guard_occt_frames distance -> "error: distance between: SIGSEGV ..."
//       and "next distance: 10.000": an edge of a solid whose curve faults
//       when it is evaluated, measured as the analysis bridge measures,
//       then measured again with the curve whole.
//   test_guard_occt_frames noexcept -> "error: probe: SIGSEGV ..." and
//       "next operation: done": a crash whose exception, thrown from a
//       handler of OCCT's own nearer the crash, meets a noexcept frame.
//   test_guard_occt_frames abort    -> the same for an abort after a crash
//       that was turned into an exception in the operation.
//   test_guard_occt_frames broken-spline -> "refused: ..." lines and
//       "valid: accepted": analysis::require_evaluable refuses broken
//       spline definitions in words (the crash modes POSIX only, see the
//       .cmake file).

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <limits>
#include <stdexcept>
#include <string>

#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Line.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "mitcad/analysis/measure.hpp"
#include "mitcad/geometry/guard.hpp"
#include "bundled_test.hpp"

namespace {

double* volatile g_nowhere = nullptr;
bool g_armed = false;
int g_faults = 0;

// Reads through a null pointer: a real fault at that instruction, as the
// knot search's read of a knot array that is not there.
double fault() {
  ++g_faults;
  const double* target = g_nowhere;
  return *target;
}

// A straight line whose evaluation faults while armed: OCCT's adaptors
// call it from inside the extrema and the classification of points, so the
// fault is deep in OCCT's frames.
class FaultingLine : public Geom_Curve {
public:
  explicit FaultingLine(const gp_Lin& line) : m_line(line) {}

  void Reverse() override { m_line.Reverse(); }
  double ReversedParameter(const double u) const override { return -u; }
  double FirstParameter() const override { return -Precision::Infinite(); }
  double LastParameter() const override { return Precision::Infinite(); }
  bool IsClosed() const override { return false; }
  bool IsPeriodic() const override { return false; }
  GeomAbs_Shape Continuity() const override { return GeomAbs_CN; }
  bool IsCN(const int) const override { return true; }

  gp_Pnt EvalD0(const double u) const override { return point(u); }
  ResD1 EvalD1(const double u) const override {
    ResD1 result;
    result.Point = point(u);
    result.D1 = gp_Vec(m_line.Direction());
    return result;
  }
  ResD2 EvalD2(const double u) const override {
    ResD2 result;
    result.Point = point(u);
    result.D1 = gp_Vec(m_line.Direction());
    result.D2 = gp_Vec(0.0, 0.0, 0.0);
    return result;
  }
  ResD3 EvalD3(const double u) const override {
    ResD3 result;
    result.Point = point(u);
    result.D1 = gp_Vec(m_line.Direction());
    result.D2 = gp_Vec(0.0, 0.0, 0.0);
    result.D3 = gp_Vec(0.0, 0.0, 0.0);
    return result;
  }
  gp_Vec EvalDN(const double u, const int n) const override {
    const double offset = g_armed ? fault() : 0.0;
    (void)u;
    return n == 1 ? gp_Vec(m_line.Direction()) * (1.0 + offset) : gp_Vec(0.0, 0.0, 0.0);
  }

  void Transform(const gp_Trsf& transformation) override { m_line.Transform(transformation); }
  occ::handle<Geom_Geometry> Copy() const override { return new FaultingLine(m_line); }

  DEFINE_STANDARD_RTTI_INLINE(FaultingLine, Geom_Curve)

private:
  gp_Pnt point(const double u) const {
    const double offset = g_armed ? fault() : 0.0;
    return m_line.Location().Translated(gp_Vec(m_line.Direction()) * (u + offset));
  }

  gp_Lin m_line;
};

// A 10 mm cube whose first edge's curve is a FaultingLine (on a copy: the
// box's own edge stays as it was).
TopoDS_Shape cube_with_faulting_edge() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(10.0, 10.0, 10.0).Shape();
  BRepBuilderAPI_Copy copy(box, true);
  const TopoDS_Shape cube = copy.Shape();
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(cube, TopAbs_EDGE, edges);
  const TopoDS_Edge edge = TopoDS::Edge(edges(1));
  TopLoc_Location location;
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, location, first, last);
  const occ::handle<Geom_Line> line = occ::handle<Geom_Line>::DownCast(curve);
  if (line.IsNull()) {
    std::printf("the cube's edge is not a line\n");
    std::exit(1);
  }
  BRep_Builder().UpdateEdge(edge, new FaultingLine(line->Lin()), location, BRep_Tool::Tolerance(edge));
  return cube;
}

int distance_faulting_in_occt() {
  mitcad::geometry::catch_occt_crashes();
  const TopoDS_Shape cube = cube_with_faulting_edge();
  const TopoDS_Shape point = BRepBuilderAPI_MakeVertex(gp_Pnt(20.0, 5.0, 5.0)).Shape();
  g_armed = true;
  try {
    mitcad::geometry::run_operation("distance between", [&] {
      const auto measured = mitcad::analysis::min_distance(cube, point);
      std::printf("distance: %.3f\n", measured.value);
    });
    std::printf("no error (faults: %d)\n", g_faults);
    return 1;
  } catch (const std::runtime_error& error) {
    std::printf("error: %s\n", error.what());
  }
  // The thread goes on: the same cube measured with its curve whole.
  g_armed = false;
  double value = -1.0;
  mitcad::geometry::run_operation("distance between",
                                  [&] { value = mitcad::analysis::min_distance(cube, point).value; });
  std::printf("next distance: %.3f\n", value);
  return std::abs(value - 10.0) < 1.0e-6 ? 0 : 1;
}

// A crash under a handler of OCCT's own in a noexcept frame: OCCT's handler
// jumps to that handler, whose exception cannot leave the frame.
int fault_under_noexcept_handler() noexcept {
  OCC_CATCH_SIGNALS
  return static_cast<int>(fault());
}

int (*volatile g_noexcept_fault)() = fault_under_noexcept_handler;

// A crash that the operation's own code caught as OCCT's algorithms catch
// theirs, then the end of the process.
void fault_caught_then_abort() {
  try {
    OCC_CATCH_SIGNALS
    std::printf("not crashed: %f\n", fault());
  } catch (const Standard_Failure&) {
  }
  std::abort();
}

void (*volatile g_abort_after_fault)() = fault_caught_then_abort;

int crash_and_go_on(bool abort) {
  mitcad::geometry::catch_occt_crashes();
  try {
    mitcad::geometry::run_operation("probe", [abort] {
      const std::string outer("outer");
      if (abort) {
        g_abort_after_fault();
      } else {
        std::printf("not crashed: %d\n", g_noexcept_fault());
      }
    });
    std::printf("no error\n");
    return 1;
  } catch (const std::runtime_error& error) {
    std::printf("error: %s\n", error.what());
  }
  int done = 0;
  mitcad::geometry::run_operation("next", [&done] { done = 1; });
  std::printf("next operation: %s\n", done == 1 ? "done" : "not done");
  return done == 1 ? 0 : 1;
}

// A cubic spline edge along x from 0 to 30 mm.
occ::handle<Geom_BSplineCurve> spline() {
  NCollection_Array1<gp_Pnt> poles(1, 4);
  for (int i = 1; i <= 4; ++i) {
    poles(i) = gp_Pnt(10.0 * (i - 1), 0.0, 0.0);
  }
  NCollection_Array1<double> knots(1, 2);
  knots(1) = 0.0;
  knots(2) = 1.0;
  NCollection_Array1<int> multiplicities(1, 2);
  multiplicities(1) = 4;
  multiplicities(2) = 4;
  return new Geom_BSplineCurve(poles, knots, multiplicities, 3);
}

TopoDS_Edge edge_of(const occ::handle<Geom_Curve>& curve, double first, double last) {
  BRep_Builder builder;
  TopoDS_Edge edge;
  builder.MakeEdge(edge, curve, 1.0e-7);
  builder.Range(edge, first, last);
  return edge;
}

// Prints the check's refusal; false when it accepted the shape.
bool refused(const TopoDS_Shape& shape) {
  try {
    mitcad::analysis::require_evaluable(shape, "the distance");
  } catch (const mitcad::analysis::Error& error) {
    std::printf("refused: %s\n", error.what());
    return true;
  }
  return false;
}

int broken_splines() {
  int failures = 0;
  const double nan = std::numeric_limits<double>::quiet_NaN();
  const occ::handle<Geom_BSplineCurve> pole = spline();
  pole->SetPole(2, gp_Pnt(nan, 0.0, 0.0));
  failures += refused(edge_of(pole, 0.0, 1.0)) ? 0 : 1;
  failures += refused(edge_of(new Geom_Line(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), nan, 1.0)) ? 0 : 1;
  const occ::handle<Geom_BSplineCurve> knot = spline();
  bool knot_set = true;
  try {
    knot->InsertKnot(0.5);
    knot->SetKnot(2, nan);
  } catch (const Standard_Failure& failure) {
    // The kernel itself refuses a knot that is not a number.
    std::printf("knot not set: %s\n", failure.what());
    knot_set = false;
  }
  if (knot_set) {
    failures += refused(edge_of(knot, 0.0, 1.0)) ? 0 : 1;
  }
  // Whole definitions pass: a spline edge and a box.
  const bool whole_refused =
      refused(edge_of(spline(), 0.0, 1.0)) || refused(BRepPrimAPI_MakeBox(10.0, 10.0, 10.0).Shape());
  std::printf("valid: %s\n", whole_refused ? "refused" : "accepted");
  failures += whole_refused ? 1 : 0;
  // The ctest passes on its expression alone, whatever the exit code: the
  // count of the refusals that did not come ends it.
  std::printf("refusals missing: %d\n", failures);
  return failures == 0 ? 0 : 1;
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(guard_occt_frames) {
  const std::string mode = argc == 2 ? argv[1] : "";
  if (mode == "distance") {
    return distance_faulting_in_occt();
  }
  if (mode == "noexcept" || mode == "abort") {
    return crash_and_go_on(mode == "abort");
  }
  if (mode == "broken-spline") {
    return broken_splines();
  }
  std::fprintf(stderr, "usage: test_guard_occt_frames distance|noexcept|abort|broken-spline\n");
  return 2;
}
