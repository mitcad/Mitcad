// SPDX-License-Identifier: MIT
// A wedge's full round at its exact radius, its top and bottom faces
// rounded in two fillets and in one (mitcad#3708, a reported design; port
// patches 3578 and 3708).
//
// The reported design: a 60 degree wedge of radius 120 whose three corners
// are rounded with 10, extruded by 20 (from a sketch's profile, its faces
// named T:f0, ...). Its top face is rounded with 10 (every edge of the
// face, as the Fillet panel's face selection gives them), then the bottom
// face of that result with 10: the two roundings take the side faces away
// and meet at mid height, the corners' roundings quarter balls closing to a
// point. The second fillet failed in the kernel and MitCad's ways round a
// failure ran on (the 0.1 % smaller retry, the narrow faces continued);
// the preview never finished. Rounded as one fillet of both faces the
// kernel built it since port patch 3578. Also the same wedge at 0.7 (84,
// corners 7, 14 thick, rounded with 7), which the reporter rounded the same
// way before.
//
// Each way comes out as one valid closed solid with no note and no
// information (at its exact size, not 0.1 % smaller), every face named, no
// side face left (no plane but the flat top and bottom, no upright
// cylinder), the flat faces' outlines the sketch's moved in by the radius
// (each flat face's area the core's), the volume the core's prism plus the
// half disc swept along the core's outline (Pappus), within 1e-6 relative,
// each fillet within its time (20 s times MITCAD_TEST_TIME_SCALE; it takes
// well under a second).

#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeSegment.hxx>
#include <GProp_GProps.hxx>
#include <Geom_Circle.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "bundled_test.hpp"
#include "test_time_scale.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The time a fillet of these bodies may take (times the time scale).
constexpr double kSeconds = 20.0;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

double area_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape, props);
  return props.Mass();
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int n = 0;
  for (TopExp_Explorer ex(shape, type); ex.More(); ex.Next()) {
    ++n;
  }
  return n;
}

// Every edge of the shape between two faces (a seam: one face twice).
bool closed(const TopoDS_Shape& shape) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces);
  for (int i = 1; i <= faces.Extent(); ++i) {
    if (!BRep_Tool::Degenerated(TopoDS::Edge(faces.FindKey(i))) && faces(i).Extent() < 2) {
      return false;
    }
  }
  return true;
}

std::string notes_of(const Shape& shape) {
  std::string text;
  for (const std::string& note : shape.notes()) {
    text += (text.empty() ? "" : "; ") + note;
  }
  for (const std::string& info : shape.infos()) {
    text += (text.empty() ? "" : "; ") + info;
  }
  return text;
}

// The wedge of radius R, its sides at +-30 degrees from the apex at the
// origin, its corners rounded with c: the apex's rounding's centre on the
// x axis at 2c (the core's apex), the outer corners' centres (cx, +-cy)
// at R - c from the origin, their contacts on the sides at t from the
// origin and on the arc at +-phi.
struct Wedge {
  double R = 0.0, c = 0.0, t = 0.0, cx = 0.0, cy = 0.0, phi = 0.0;
};

Wedge wedge_of(double R, double c) {
  Wedge w;
  w.R = R;
  w.c = c;
  w.t = std::sqrt((R - c) * (R - c) - c * c);
  w.cx = w.t * std::cos(kPi / 6.0) + c * 0.5;
  w.cy = w.t * 0.5 - c * std::cos(kPi / 6.0);
  w.phi = std::atan2(w.cy, w.cx);
  return w;
}

TopoDS_Edge arc(double x, double y, double r, double from, double to) {
  const occ::handle<Geom_Circle> circle = new Geom_Circle(gp_Ax2(gp_Pnt(x, y, 0), gp::DZ(), gp::DX()), r);
  return BRepBuilderAPI_MakeEdge(circle, from, to).Edge();
}

TopoDS_Edge segment(const gp_Pnt& a, const gp_Pnt& b) {
  return BRepBuilderAPI_MakeEdge(GC_MakeSegment(a, b).Value()).Edge();
}

// The wedge's plate from z = 0 to 2c, its faces named T:f0, T:f1, ...
ShapePtr wedge(const Wedge& w) {
  const double c30 = std::cos(kPi / 6.0);
  const double deg = kPi / 180.0;
  // The apex's rounding: its contacts on the sides at c / tan 30.
  const double at = w.c * c30 / 0.5;
  BRepBuilderAPI_MakeWire wire;
  wire.Add(segment(gp_Pnt(at * c30, -at * 0.5, 0), gp_Pnt(w.t * c30, -w.t * 0.5, 0)));
  wire.Add(arc(w.cx, -w.cy, w.c, -120.0 * deg, -w.phi));
  wire.Add(arc(0, 0, w.R, -w.phi, w.phi));
  wire.Add(arc(w.cx, w.cy, w.c, w.phi, 120.0 * deg));
  wire.Add(segment(gp_Pnt(w.t * c30, w.t * 0.5, 0), gp_Pnt(at * c30, at * 0.5, 0)));
  wire.Add(arc(2.0 * w.c, 0, w.c, 120.0 * deg, 240.0 * deg));
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Shape solid = BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, 2.0 * w.c)).Shape();
  std::vector<Shape::NamedFace> named;
  int i = 0;
  for (TopExp_Explorer ex(solid, TopAbs_FACE); ex.More(); ex.Next()) {
    named.push_back({ex.Current(), {"T:f" + std::to_string(i++)}});
  }
  return std::make_shared<Shape>(solid, named);
}

// The core's area: a sector of radius R - c between the outer corners'
// centres less the two triangles between its rays and the core's sides
// from (2c, 0).
double core_area(const Wedge& w) { return (w.R - w.c) * (w.R - w.c) * w.phi - 2.0 * w.c * w.cy; }

// The full round's volume: the core times 2c, plus the half disc of c
// swept along the core's two sides and its arc, and turned about its three
// corners (its centroid 4c / (3 pi) from them, the arc's turn 2 phi less
// than a whole one).
double full_round_volume(const Wedge& w) {
  const double side = std::hypot(w.cx - 2.0 * w.c, w.cy);
  const double half = kPi * w.c * w.c / 2.0;
  const double g = 4.0 * w.c / (3.0 * kPi);
  return core_area(w) * 2.0 * w.c + 2.0 * side * half + half * (w.R - w.c + g) * 2.0 * w.phi +
         half * g * (2.0 * kPi - 2.0 * w.phi);
}

bool flat(const BRepAdaptor_Surface& surface) {
  return surface.GetType() == GeomAbs_Plane && surface.Plane().Axis().Direction().IsParallel(gp::DZ(), 1e-9);
}

// The name of the flat face at height z.
std::string flat_face_at(const Shape& body, double z) {
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(body.face(f));
    if (flat(surface) && std::abs(surface.Plane().Location().Z() - z) < 1e-7 && !body.face_names(f).empty()) {
      return body.face_names(f).front();
    }
  }
  return {};
}

// The area of the flat faces at height z.
double flat_area_at(const Shape& shape, double z) {
  double total = 0.0;
  for (int f = 0; f < shape.face_count(); ++f) {
    const BRepAdaptor_Surface surface(shape.face(f));
    if (flat(surface) && std::abs(surface.Plane().Location().Z() - z) < 1e-7) {
      total += area_of(shape.face(f));
    }
  }
  return total;
}

// The faces left of the side: planes that are not flat, and cylinders
// about upright axes (the corners' faces).
int sides_left(const Shape& shape) {
  int n = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    const BRepAdaptor_Surface surface(shape.face(f));
    if ((surface.GetType() == GeomAbs_Plane && !flat(surface)) ||
        (surface.GetType() == GeomAbs_Cylinder && surface.Cylinder().Axis().Direction().IsParallel(gp::DZ(), 1e-9))) {
      ++n;
    }
  }
  return n;
}

// The faces rounded with r by a fillet named `feature`, timed.
ShapePtr rounded(const char* what, const std::string& feature, const Shape& body, const std::vector<std::string>& faces,
                 double r) {
  FilletSet set;
  set.faces = faces;
  set.radius = r;
  const auto start = std::chrono::steady_clock::now();
  ShapePtr made;
  try {
    made = fillet(feature, body, {set});
  } catch (const std::exception& error) {
    std::printf("%s: failed: %s\n", what, error.what());
    made = nullptr;
  }
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  std::printf("%s: %.3f s\n", what, seconds);
  CHECK(mitcad::test_time::within(seconds, kSeconds, what));
  return made;
}

void check_full_round(const char* what, const ShapePtr& made, const Wedge& w) {
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  const double volume = volume_of(made->occt());
  const double core = core_area(w);
  const double height = 2.0 * w.c;
  std::printf("%s: %d faces, volume %.9f (exact %.9f), top %.9f, bottom %.9f (core %.9f)%s%s\n", what,
              count_of(made->occt(), TopAbs_FACE), volume, full_round_volume(w), flat_area_at(*made, height),
              flat_area_at(*made, 0.0), core, notes_of(*made).empty() ? "" : ", ", notes_of(*made).c_str());
  CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
  CHECK(count_of(made->occt(), TopAbs_SOLID) == 1);
  CHECK(closed(made->occt()));
  // At its exact size: nothing to tell (not 0.1 % smaller).
  CHECK(made->notes().empty() && made->infos().empty());
  for (int f = 0; f < made->face_count(); ++f) {
    CHECK(!made->face_names(f).empty());
  }
  CHECK(sides_left(*made) == 0);
  CHECK_NEAR_TOL(flat_area_at(*made, height), core, 1e-6);
  CHECK_NEAR_TOL(flat_area_at(*made, 0.0), core, 1e-6);
  CHECK_NEAR_TOL(volume, full_round_volume(w), 1e-6);
}

// The wedge's top face rounded with c, then the bottom face of that
// result: the reported steps.
void check_top_then_bottom(const char* what, const Wedge& w) {
  const ShapePtr body = wedge(w);
  const std::string top = flat_face_at(*body, 2.0 * w.c);
  CHECK(!top.empty());
  const ShapePtr first = rounded("the top face", "F2", *body, {top}, w.c);
  CHECK(first != nullptr);
  if (!first) {
    return;
  }
  CHECK(BRepCheck_Analyzer(first->occt()).IsValid());
  CHECK(first->notes().empty() && first->infos().empty());
  const std::string bottom = flat_face_at(*first, 0.0);
  CHECK(!bottom.empty());
  check_full_round(what, rounded("then the bottom face", "F3", *first, {bottom}, w.c), w);
}

// Both faces in one fillet.
void check_both_at_once(const char* what, const Wedge& w) {
  const ShapePtr body = wedge(w);
  const std::string top = flat_face_at(*body, 2.0 * w.c);
  const std::string bottom = flat_face_at(*body, 0.0);
  CHECK(!top.empty() && !bottom.empty());
  check_full_round(what, rounded("both faces at once", "F2", *body, {top, bottom}, w.c), w);
}

void test_wedge_top_then_bottom() { check_top_then_bottom("the wedge, top then bottom", wedge_of(120.0, 10.0)); }

void test_wedge_both_at_once() { check_both_at_once("the wedge, both at once", wedge_of(120.0, 10.0)); }

void test_small_wedge_top_then_bottom() {
  check_top_then_bottom("the wedge at 0.7, top then bottom", wedge_of(84.0, 7.0));
}

void test_small_wedge_both_at_once() { check_both_at_once("the wedge at 0.7, both at once", wedge_of(84.0, 7.0)); }

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_wedge_full_round) {
  test::guarded("test_wedge_top_then_bottom", test::test_wedge_top_then_bottom);
  test::guarded("test_wedge_both_at_once", test::test_wedge_both_at_once);
  test::guarded("test_small_wedge_top_then_bottom", test::test_small_wedge_top_then_bottom);
  test::guarded("test_small_wedge_both_at_once", test::test_small_wedge_both_at_once);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all tests passed\n");
  return 0;
}
