// SPDX-License-Identifier: MIT
// Port patch 3818: the defeaturing's trims of the extended faces and its
// retry with the faces beyond the adjacent ones run in the operation's
// progress range, so that a user break stops them (mitcad#3818, a
// follow-up of mitcad#3813).
//
// The body: a 60 degree wedge of radius 120 whose three corners are
// rounded with 10, from z = 0 to 20 (port patch 3708's), its top outline
// rounded with 10, then its bottom outline with 9.99, a rounding 0.1 %
// smaller than half the thickness: a strip 0.01 high of each side face is
// left between the two roundings. Those six strips removed by OCCT's
// defeaturing, as MitCad's 0.1 % smaller retry removes the strips it
// leaves, with the bottom's two straight roundings (so that the corner
// roundings next to them are grown all the way round: with port patch 4956
// the strips alone come away in a few seconds, the corner roundings grown
// across the strips only), with a progress indicator that asks for a break
// once kBreakAt seconds have passed (the removal took 55 s in the OCCT lab
// without a break). The defeaturing grows the faces round the strips,
// the 9.99 rounding's corners among them (spindle tori), and trims each by
// a general fuse: before the patch without the range, so that nothing asked
// for a break for 10.6 s while the first face was trimmed (and for 81 s at
// the sixth), and the defeaturing returned that long after the break. With
// the patch the steps ask all the time: the last question before the break
// comes within kSilence of it, and the defeaturing returns within kReach
// of it, as a failure (stopped). The break falls into the first face's
// trims, so that the test need not wait for the sixth's. The times are
// written for a plain build; they are multiplied by MITCAD_TEST_TIME_SCALE.
//
// The second patch of the same number (3818-intpatch-singular-boundary-
// sampling): the scan of a surface's boundaries for a singular point
// (IntPatch_Intersection::CheckSingularPoints) takes its five samples
// whatever the boundary's length. A boundary on a sphere's pole of no
// length, or shorter than its parameters can be told apart, has a step that
// changes nothing: the scan stayed at its first sample for ever. Here such
// boundaries refuse the 1000th sample, so that the test ends without the
// patch too; with it the pole is found, at its distance from a plane.

#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <mutex>
#include <vector>

#include <Adaptor2d_Line2d.hxx>
#include <Adaptor3d_TopolTool.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <GC_MakeSegment.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Plane.hxx>
#include <Geom_SphericalSurface.hxx>
#include <IntPatch_Intersection.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressScope.hxx>
#include <NCollection_List.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"
#include "test_time_scale.hpp"

namespace {

using test::kPi;
using Clock = std::chrono::steady_clock;

// The break falls this long after the defeaturing starts: inside the first
// face's trims (seconds, times the time scale as those below).
constexpr double kBreakAt = 5.0;
// The last question before the break comes within this of it (the
// unpatched trim asks nothing for 10.6 s).
constexpr double kSilence = 1.0;
// The defeaturing returns within this of the break (0.001 s after it with
// the break at 20 s, in a bundle check's log).
constexpr double kReach = 5.0;

double seconds_of(Clock::duration duration) { return std::chrono::duration<double>(duration).count(); }

// A progress indicator that asks for a break once `after` seconds have
// passed since it was made, and remembers how often it was asked and when
// last before that.
class BreakAfter final : public Message_ProgressIndicator {
public:
  explicit BreakAfter(double after) : m_start(Clock::now()), m_after(after), m_last_before(m_start) {}

  bool UserBreak() override {
    const Clock::time_point now = Clock::now();
    ++m_asked;
    std::lock_guard<std::mutex> lock(m_mutex);
    if (seconds_of(now - m_start) < m_after) {
      m_last_before = now;
      return false;
    }
    m_said = true;
    return true;
  }

  void Show(const Message_ProgressScope&, const bool) override {}

  bool said() {
    std::lock_guard<std::mutex> lock(m_mutex);
    return m_said;
  }
  // How long before the break the last question came, and how long after it
  // `then` is (seconds).
  double silence_before() {
    std::lock_guard<std::mutex> lock(m_mutex);
    return m_after - seconds_of(m_last_before - m_start);
  }
  double after_the_break(Clock::time_point then) const { return seconds_of(then - m_start) - m_after; }
  long long asked() const { return m_asked.load(); }

private:
  Clock::time_point m_start;
  double m_after;
  std::atomic<long long> m_asked{0};
  std::mutex m_mutex;
  bool m_said = false;
  Clock::time_point m_last_before;
};

// The wedge of radius R, its sides at +-30 degrees from the apex at the
// origin, its corners rounded with c, from z = 0 to 2c.
TopoDS_Shape wedge(double R, double c) {
  const double t = std::sqrt((R - c) * (R - c) - c * c);
  const double c30 = std::cos(kPi / 6.0);
  const double cx = t * c30 + c * 0.5;
  const double cy = t * 0.5 - c * c30;
  const double phi = std::atan2(cy, cx);
  const double deg = kPi / 180.0;
  const double at = c * c30 / 0.5;
  const auto arc = [](double x, double y, double r, double from, double to) {
    const occ::handle<Geom_Circle> circle = new Geom_Circle(gp_Ax2(gp_Pnt(x, y, 0), gp::DZ(), gp::DX()), r);
    return BRepBuilderAPI_MakeEdge(circle, from, to).Edge();
  };
  const auto segment = [](const gp_Pnt& a, const gp_Pnt& b) {
    return BRepBuilderAPI_MakeEdge(GC_MakeSegment(a, b).Value()).Edge();
  };
  BRepBuilderAPI_MakeWire wire;
  wire.Add(segment(gp_Pnt(at * c30, -at * 0.5, 0), gp_Pnt(t * c30, -t * 0.5, 0)));
  wire.Add(arc(cx, -cy, c, -120.0 * deg, -phi));
  wire.Add(arc(0, 0, R, -phi, phi));
  wire.Add(arc(cx, cy, c, phi, 120.0 * deg));
  wire.Add(segment(gp_Pnt(t * c30, t * 0.5, 0), gp_Pnt(at * c30, at * 0.5, 0)));
  wire.Add(arc(2.0 * c, 0, c, 120.0 * deg, 240.0 * deg));
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, 2.0 * c)).Shape();
}

// The faces of `shape` less than 1 mm high and not flat in z: the strips.
NCollection_List<TopoDS_Shape> strips_of(const TopoDS_Shape& shape) {
  NCollection_List<TopoDS_Shape> strips;
  for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(ex.Current(), box, false, false);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z1 - z0 > 1.0e-6 && z1 - z0 < 1.0) {
      strips.Append(ex.Current());
    }
  }
  return strips;
}

// The straight roundings of radius r of `shape` (cylinders of that radius).
NCollection_List<TopoDS_Shape> straight_roundings_of(const TopoDS_Shape& shape, double r) {
  NCollection_List<TopoDS_Shape> roundings;
  for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
    BRepAdaptor_Surface surface(TopoDS::Face(ex.Current()));
    if (surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - r) < 1.0e-9) {
      roundings.Append(ex.Current());
    }
  }
  return roundings;
}

void test_strips_removal_stopped_by_a_break() {
  const TopoDS_Shape body = wedge(120.0, 10.0);
  const auto at_height = [](double z) {
    return [z](const gp_Pnt& p) { return std::abs(p.Z() - z) < 1.0e-6; };
  };
  const TopoDS_Shape top = port::rounded(body, port::edges_where(body, at_height(20.0)), 10.0);
  CHECK(!top.IsNull());
  if (top.IsNull()) {
    return;
  }
  const TopoDS_Shape smaller = port::rounded(top, port::edges_where(top, at_height(0.0)), 9.99);
  CHECK(!smaller.IsNull());
  if (smaller.IsNull()) {
    return;
  }
  const NCollection_List<TopoDS_Shape> strips = strips_of(smaller);
  std::printf("the wedge's top rounded with 10, its bottom with 9.99: %d faces, %d strips\n",
              port::count_of(smaller, TopAbs_FACE), strips.Extent());
  CHECK(strips.Extent() == 6);
  const NCollection_List<TopoDS_Shape> bottom = straight_roundings_of(smaller, 9.99);
  CHECK(bottom.Extent() == 2);
  if (strips.Extent() != 6 || bottom.Extent() != 2) {
    return;
  }
  BRepAlgoAPI_Defeaturing defeaturing;
  defeaturing.SetShape(smaller);
  defeaturing.AddFacesToRemove(strips);
  defeaturing.AddFacesToRemove(bottom);
  defeaturing.SetRunParallel(false);
  defeaturing.SetToFillHistory(false);
  const occ::handle<BreakAfter> breaker = new BreakAfter(mitcad::test_time::limit(kBreakAt));
  const Clock::time_point start = Clock::now();
  try {
    OCC_CATCH_SIGNALS
    defeaturing.Build(breaker->Start());
  } catch (const Standard_Failure& failure) {
    std::printf("the defeaturing threw: %s\n", failure.what());
  }
  const Clock::time_point back = Clock::now();
  const bool said = breaker->said();
  const double silence = breaker->silence_before();
  const double after = breaker->after_the_break(back);
  std::printf("the strips' removal: %s after %.3f s, %lld questions, the last %.3f s before the break, %s, "
              "back %.3f s after it\n",
              defeaturing.IsDone() && !defeaturing.HasErrors() ? "built" : "stopped or failed",
              seconds_of(back - start), breaker->asked(), silence, said ? "a break asked" : "no break asked", after);
  CHECK(said);
  CHECK(!defeaturing.IsDone() || defeaturing.HasErrors());
  CHECK(mitcad::test_time::within(silence, kSilence, "the silence before the break"));
  CHECK(mitcad::test_time::within(after, kReach, "the strips' removal after the break"));
}

// A line of a surface's parameters that gives 1000 points and then throws.
class CountedLine final : public Adaptor2d_Line2d {
public:
  CountedLine(const gp_Pnt2d& from, const gp_Dir2d& along, double first, double last)
      : Adaptor2d_Line2d(from, along, first, last) {}

  gp_Pnt2d Value(const double x) const override {
    if (++m_asked >= 1000) {
      throw Standard_Failure("the boundary was sampled 1000 times");
    }
    return Adaptor2d_Line2d::Value(x);
  }

  int asked() const { return m_asked; }

private:
  mutable int m_asked = 0;
};

// The boundaries of a surface: one line.
class OneBoundary final : public Adaptor3d_TopolTool {
public:
  explicit OneBoundary(const occ::handle<CountedLine>& line) : m_line(line) {}

  void Init() override { m_more = true; }
  bool More() override { return m_more; }
  void Next() override { m_more = false; }
  occ::handle<Adaptor2d_Curve2d> Value() override { return m_line; }

private:
  occ::handle<CountedLine> m_line;
  bool m_more = false;
};

// A sphere's pole on a boundary of no length, on one a last digit long (its
// quarter is rounded away) and on a whole one: found, 2 from the plane.
void test_singular_boundary_scanned_in_five_samples() {
  const occ::handle<GeomAdaptor_Surface> sphere =
      new GeomAdaptor_Surface(new Geom_SphericalSurface(gp_Ax3(), 5.0));
  const occ::handle<GeomAdaptor_Surface> plane =
      new GeomAdaptor_Surface(new Geom_Plane(gp_Pnt(0.0, 0.0, 7.0), gp::DZ()));
  for (const double last : {1.0, std::nextafter(1.0, 2.0), 2.0}) {
    const occ::handle<CountedLine> pole =
        new CountedLine(gp_Pnt2d(0.0, 0.5 * kPi), gp_Dir2d(1.0, 0.0), 1.0, last);
    const occ::handle<OneBoundary> boundary = new OneBoundary(pole);
    double distance = 0.0;
    bool singular = false;
    try {
      OCC_CATCH_SIGNALS
      singular = IntPatch_Intersection::CheckSingularPoints(sphere, boundary, plane, distance);
    } catch (const Standard_Failure& failure) {
      std::fprintf(stderr, "the pole's boundary, %g long: %s\n", last - 1.0, failure.what());
    }
    CHECK(singular);
    CHECK(pole->asked() == 5);
    if (singular) {
      CHECK_NEAR(distance, 2.0);
    }
  }
}

MITCAD_PORT_TEST("3818", test_strips_removal_stopped_by_a_break);
MITCAD_PORT_TEST("3818", test_singular_boundary_scanned_in_five_samples);

} // namespace
