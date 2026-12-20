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
// a general fuse: before the patch without the range, so no break was asked
// for up to 81 s while one face was trimmed, and the defeaturing returned
// that long after the break. With the patch it returns within kReach of
// it (the longest stretch left is one edge-face intersection against a
// spindle torus's piece, about 14 s on the lab's nodes: mitcad#3973), as
// a failure (stopped). The times are written for a plain build; they are
// multiplied by MITCAD_TEST_TIME_SCALE.

#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <mutex>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <GC_MakeSegment.hxx>
#include <Geom_Circle.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressScope.hxx>
#include <NCollection_List.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"
#include "test_time_scale.hpp"

namespace {

using test::kPi;
using Clock = std::chrono::steady_clock;

// The break is asked for this long after the defeaturing starts (seconds).
constexpr double kBreakAt = 20.0;
// The defeaturing returns within this of the break (seconds, times the
// time scale).
constexpr double kReach = 30.0;

double seconds_of(Clock::duration duration) { return std::chrono::duration<double>(duration).count(); }

// A progress indicator that asks for a break once `after` seconds have
// passed since it was made, and remembers when it first did and how often
// it was asked.
class BreakAfter final : public Message_ProgressIndicator {
public:
  explicit BreakAfter(double after) : m_start(Clock::now()), m_after(after) {}

  bool UserBreak() override {
    const Clock::time_point now = Clock::now();
    ++m_asked;
    if (seconds_of(now - m_start) < m_after) {
      return false;
    }
    std::lock_guard<std::mutex> lock(m_mutex);
    if (!m_said) {
      m_said = true;
      m_first = now;
    }
    return true;
  }

  void Show(const Message_ProgressScope&, const bool) override {}

  bool said() {
    std::lock_guard<std::mutex> lock(m_mutex);
    return m_said;
  }
  Clock::time_point first() {
    std::lock_guard<std::mutex> lock(m_mutex);
    return m_first;
  }
  long long asked() const { return m_asked.load(); }

private:
  Clock::time_point m_start;
  double m_after;
  std::atomic<long long> m_asked{0};
  std::mutex m_mutex;
  bool m_said = false;
  Clock::time_point m_first;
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
  const occ::handle<BreakAfter> breaker = new BreakAfter(kBreakAt);
  const Clock::time_point start = Clock::now();
  try {
    OCC_CATCH_SIGNALS
    defeaturing.Build(breaker->Start());
  } catch (const Standard_Failure& failure) {
    std::printf("the defeaturing threw: %s\n", failure.what());
  }
  const Clock::time_point back = Clock::now();
  const bool said = breaker->said();
  const double after = said ? seconds_of(back - breaker->first()) : 0.0;
  std::printf("the strips' removal: %s after %.3f s, %lld questions, %s, back %.3f s after the break\n",
              defeaturing.IsDone() && !defeaturing.HasErrors() ? "built" : "stopped or failed",
              seconds_of(back - start), breaker->asked(), said ? "a break asked" : "no break asked", after);
  CHECK(said);
  CHECK(!defeaturing.IsDone() || defeaturing.HasErrors());
  CHECK(mitcad::test_time::within(after, kReach, "the strips' removal after the break"));
}

MITCAD_PORT_TEST("3818", test_strips_removal_stopped_by_a_break);

} // namespace
