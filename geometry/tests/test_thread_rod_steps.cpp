// SPDX-License-Identifier: MIT
// Steps after a modelled thread on the threaded body (mitcad#3167): a rod
// threaded over a metre has about 16 000 faces, and a hole cut into it
// went through the whole body (OCCT's operation, its face merge, its
// checks and a volume of every face), far past the time the thread itself
// took. A small tool's cut now splits only the body's faces near it
// (local_boolean_named): here a rod threaded over 60 mm (about a thousand
// faces, the local cut's threshold lowered to it) with a hole that breaks
// into the thread's grooves near its end, and three such holes at once as a
// pattern of the hole cuts them, each against the cut on the whole body:
// the same material removed, the tool's own face names on its faces, the
// faces away from the holes the body's own; and a cross hole into the
// cavity of a hollow threaded rod, whose two shells the local cut joins
// into one (the last batch of a thread on a hollow body that opens its
// cavity took the ordinary boolean for that). The face merge after a local
// cut joins only what the cut changed (mitcad#3628): a foot's two bottoms
// at the rod's other end stay apart. A translation of the
// threaded body keeps its edges' and vertices' names as they were, the
// names a shape worked them out anew would have. The thread itself works
// its edges' and vertices' names out once, at its end (its batches and its
// numbering of the turns carry the faces' names only): the result's are
// those a shape worked out anew gives, and a piece's place and legacy key
// come from one measure.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <limits>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Builder.hxx>
#include <GProp_GProps.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Ax2.hxx>

#include "../src/local_boolean.hpp"
#include "../src/thread_options.hpp"
#include "../src/util.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/thread.hpp"
#include "mitcad/geometry/transform.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kH = 0.8660254037844386; // H / P
constexpr double kPitch = 0.25;
constexpr double kLength = 60.0;

// A rod of 1 mm diameter standing on XY, kLength long, its side named
// R:side(c1); `hollow`: with a cavity of 0.4 mm diameter from 5 mm to
// kLength - 5 mm along its axis (one solid of two shells), its faces named
// R:cavity and R:cavity_end<k>.
ShapePtr rod(bool hollow) {
  TopoDS_Shape body = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 0.5, kLength).Shape();
  if (hollow) {
    const TopoDS_Shape inner =
        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 5.0), gp_Dir(0, 0, 1)), 0.2, kLength - 10.0).Shape();
    body = BRepAlgoAPI_Cut(body, inner).Shape();
  }
  std::vector<Shape::NamedFace> names;
  int caps = 0;
  int ends = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    std::string name;
    if (surface.GetType() == GeomAbs_Cylinder) {
      name = surface.Cylinder().Radius() > 0.3 ? "R:side(c1)" : "R:cavity";
    } else {
      const double z = surface.Plane().Location().Z();
      name = z < 1.0 || z > kLength - 1.0 ? "R:cap" + std::to_string(caps++) : "R:cavity_end" + std::to_string(ends++);
    }
    names.push_back({f.Current(), {name}});
  }
  return std::make_shared<Shape>(body, names);
}

// The rod with an M1x0.25 thread over its whole side (the basic profile
// moved 0.01 mm into the rod, as in test_thread_batches).
ShapePtr threaded_rod(bool hollow = false) {
  const double shift = 0.02;
  ThreadSpec spec;
  spec.feature = "T";
  spec.faces = {"R:side(c1)"};
  spec.pitch = kPitch;
  spec.major = 1.0 - shift;
  spec.minor = 1.0 - 1.25 * kH * kPitch - shift;
  spec.pitch_diameter = 1.0 - 0.75 * kH * kPitch - shift;
  return modeled_thread(*rod(hollow), spec);
}

// A cross hole of 0.2 mm diameter along X at z = kLength / 2, from 0.6 mm
// toward -X to the rod's axis: through the thread and the hollow rod's
// wall into its cavity. Its faces named X:side and X:end.
Shape cross_hole() {
  const TopoDS_Shape hole =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(-0.6, 0, kLength / 2.0), gp_Dir(1, 0, 0)), 0.1, 0.6).Shape();
  std::vector<Shape::NamedFace> names;
  for (TopExp_Explorer f(hole, TopAbs_FACE); f.More(); f.Next()) {
    const bool side = BRepAdaptor_Surface(TopoDS::Face(f.Current())).GetType() == GeomAbs_Cylinder;
    names.push_back({f.Current(), {side ? "X:side" : "X:end"}});
  }
  return Shape(hole, names);
}

int shell_count(const Shape& shape) {
  int count = 0;
  for (TopExp_Explorer s(shape.occt(), TopAbs_SHELL); s.More(); s.Next()) {
    ++count;
  }
  return count;
}

// Holes of 0.1 mm diameter, 0.4 mm deep, from z = kLength - 10 up, their
// axes 0.4 mm from the rod's toward -X at each of `ys`: each reaches 0.477
// mm from the rod's axis, into the thread's grooves (as the stress items'
// holes do near the end of a rod threaded over a metre). One solid each,
// in a compound where there are several (a pattern's tool), their faces
// named H:side, H:bottom and H:top.
Shape holes(const std::vector<double>& ys) {
  const double z0 = kLength - 10.0;
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  std::vector<Shape::NamedFace> names;
  for (const double y : ys) {
    const TopoDS_Shape hole =
        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(-0.4, y, z0), gp_Dir(0, 0, 1)), 0.05, 0.4).Shape();
    for (TopExp_Explorer f(hole, TopAbs_FACE); f.More(); f.Next()) {
      const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
      std::string name = "H:side";
      if (surface.GetType() == GeomAbs_Plane) {
        name = surface.Plane().Location().Z() < z0 + 0.2 ? "H:bottom" : "H:top";
      }
      names.push_back({f.Current(), {name}});
    }
    if (ys.size() == 1) {
      return Shape(hole, names);
    }
    builder.Add(compound, hole);
  }
  return Shape(compound, names);
}

int solid_count(const Shape& shape) {
  int count = 0;
  for (TopExp_Explorer s(shape.occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++count;
  }
  return count;
}

// The faces of `before` that `after` still has as they were.
int kept_faces(const Shape& before, const Shape& after) {
  ShapeMap faces;
  TopExp::MapShapes(after.occt(), TopAbs_FACE, faces);
  int kept = 0;
  for (int i = 0; i < before.face_count(); ++i) {
    kept += faces.Contains(before.face(i)) ? 1 : 0;
  }
  return kept;
}

// The cut of `tool` from `body` with the local cut from `local_from`
// faces on.
ShapePtr cut(const Shape& body, const Shape& tool, int local_from) {
  const int was = detail::set_local_cut_faces(local_from);
  BooleanResult made;
  try {
    made = boolean(BooleanOp::Cut, {&body}, tool);
  } catch (...) {
    detail::set_local_cut_faces(was);
    throw;
  }
  detail::set_local_cut_faces(was);
  CHECK(made.touched.size() == 1 && made.touched[0]);
  CHECK(made.pieces.size() == 1);
  return made.pieces.empty() ? nullptr : made.pieces.front().shape;
}

// The cut of `tool` (`solids` solids of `cylinder` mm3 together, faces
// named `side` and `end`) from `body`, locally and on the whole body: made
// locally once (the solids' boxes apart, in one local boolean), the same
// material removed (at least a quarter of the cylinders: parts of them lie
// in the grooves or the cavity), one solid of `shells` shells, the tool's
// names on its faces and the faces away from it the body's own.
void check_cut(const char* what, const Shape& body, const Shape& tool, int solids, double cylinder, int shells,
               const char* side, const char* end) {
  const detail::LocalCounts before = detail::local_counts();
  const ShapePtr local = cut(body, tool, 200);
  const detail::LocalCounts after = detail::local_counts();
  const ShapePtr whole = cut(body, tool, std::numeric_limits<int>::max());
  const detail::LocalCounts after_whole = detail::local_counts();
  CHECK(local != nullptr && whole != nullptr);
  if (local == nullptr || whole == nullptr) {
    return;
  }
  const double removed_local = volume(body) - volume(*local);
  const double removed_whole = volume(body) - volume(*whole);
  std::printf("thread rod steps: %s in a body of %d faces and %d shells: %d faces and %d shells locally, %d and %d "
              "on the whole body; %.6g and %.6g mm3 removed\n",
              what, body.face_count(), shell_count(body), local->face_count(), shell_count(*local),
              whole->face_count(), shell_count(*whole), removed_local, removed_whole);
  CHECK(after.named == before.named + 1);
  CHECK(after_whole.named == after.named);
  CHECK(solid_count(*local) == 1);
  CHECK(shell_count(*local) == shells);
  CHECK(shell_count(*whole) == shells);
  CHECK(BRepCheck_Analyzer(local->occt()).IsValid());
  CHECK(removed_local > cylinder / 4.0 && removed_local < cylinder);
  CHECK(std::abs(removed_local - removed_whole) < 1e-3 * cylinder);
  CHECK(!local->find_faces(side).empty());
  CHECK(!local->find_faces(end).empty());
  CHECK(!local->find_faces("T:thread(R:side(c1))").empty());
  CHECK(kept_faces(body, *local) > body.face_count() - 40 * solids);
}

void test_hole_cuts() {
  const ShapePtr body = threaded_rod();
  CHECK(body->face_count() > 500);
  const double hole = kPi * 0.05 * 0.05 * 0.4;
  check_cut("a hole", *body, holes({-0.15}), 1, hole, 1, "H:side", "H:bottom");
  // A rectangular pattern of three along Y at 0.15 mm pitch.
  check_cut("three holes", *body, holes({-0.15, 0.0, 0.15}), 3, 3.0 * hole, 1, "H:side", "H:bottom");
}

void test_cavity_opened() {
  // A cross hole through the thread into a hollow rod's cavity joins the
  // rod's two shells into one: made locally too (the last batch of a
  // thread on a hollow body that opens its cavity went through the whole
  // body for that).
  const ShapePtr body = threaded_rod(true);
  CHECK(shell_count(*body) == 2);
  check_cut("a cross hole into the cavity", *body, cross_hole(), 1, kPi * 0.1 * 0.1 * 0.6, 1, "X:side", "R:cavity");
}

// The threaded rod with a foot under its lower cap: two boxes side by side
// fused to it by OCCT alone (no face merge after it), so that the foot's
// bottom and its two long sides are each two faces on one plane meeting
// along an edge, as faces the merge would join. Its faces named F:foot<k>,
// the rod's keep theirs.
ShapePtr rod_with_split_foot() {
  const ShapePtr rod = threaded_rod();
  const TopoDS_Shape a = BRepPrimAPI_MakeBox(gp_Pnt(-0.2, -0.2, -1.0), gp_Pnt(0.0, 0.2, 0.0)).Shape();
  const TopoDS_Shape b = BRepPrimAPI_MakeBox(gp_Pnt(0.0, -0.2, -1.0), gp_Pnt(0.2, 0.2, 0.0)).Shape();
  BRepAlgoAPI_Fuse foot(a, b);
  CHECK(foot.IsDone());
  BRepAlgoAPI_Fuse fuse(rod->occt(), foot.Shape());
  CHECK(fuse.IsDone());
  std::vector<Shape::NamedFace> names;
  ShapeMap named;
  for (int i = 0; i < rod->face_count(); ++i) {
    const TopoDS_Shape& face = rod->face(i);
    if (fuse.IsDeleted(face)) {
      continue;
    }
    const NCollection_List<TopoDS_Shape>& images = fuse.Modified(face);
    if (images.IsEmpty()) {
      names.push_back({face, rod->face_names(i)});
      named.Add(face);
    }
    for (const TopoDS_Shape& image : images) {
      names.push_back({image, rod->face_names(i)});
      named.Add(image);
    }
  }
  int k = 0;
  for (TopExp_Explorer f(fuse.Shape(), TopAbs_FACE); f.More(); f.Next()) {
    if (!named.Contains(f.Current())) {
      names.push_back({f.Current(), {"F:foot" + std::to_string(k++)}});
    }
  }
  return std::make_shared<Shape>(fuse.Shape(), names);
}

// The faces of `shape` on the plane z = -1 (the foot's bottom).
int foot_bottoms(const Shape& shape) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    const BRepAdaptor_Surface surface(shape.face(i));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Location().Z() + 1.0) < 1e-9 &&
        std::abs(std::abs(surface.Plane().Axis().Direction().Z()) - 1.0) < 1e-9) {
      ++count;
    }
  }
  return count;
}

void test_far_faces_not_merged() {
  // The face merge after a local cut goes through the faces the cut
  // changed only (mitcad#3628: over the whole body it took 18 to 24 s
  // after every hole of a pattern into a rod threaded over a metre): the
  // foot's two bottoms at the other end of the rod stay apart, as the body
  // had them, where the cut on the whole body joins them.
  const ShapePtr body = rod_with_split_foot();
  CHECK(foot_bottoms(*body) == 2);
  const detail::LocalCounts before = detail::local_counts();
  const ShapePtr local = cut(*body, holes({-0.15}), 200);
  const detail::LocalCounts after = detail::local_counts();
  const ShapePtr whole = cut(*body, holes({-0.15}), std::numeric_limits<int>::max());
  CHECK(local != nullptr && whole != nullptr);
  if (local == nullptr || whole == nullptr) {
    return;
  }
  std::printf("thread rod steps: a hole in a body of %d faces with a foot of two bottoms: %d bottoms locally, %d on "
              "the whole body\n",
              body->face_count(), foot_bottoms(*local), foot_bottoms(*whole));
  CHECK(after.named == before.named + 1);
  CHECK(foot_bottoms(*local) == 2);
  CHECK(foot_bottoms(*whole) == 1);
  CHECK(BRepCheck_Analyzer(local->occt()).IsValid());
  CHECK(!local->find_faces("H:side").empty());
  CHECK(!local->find_faces("F:foot0").empty());
}

void test_translation_keeps_names() {
  const ShapePtr body = threaded_rod();
  Affine along;
  along.translation = {10000.0, 0.0, 0.0};
  const ShapePtr moved = move_shape(*body, along);
  CHECK(moved->face_count() == body->face_count());
  CHECK(moved->edge_count() == body->edge_count());
  CHECK(moved->vertex_count() == body->vertex_count());
  // The names worked out anew for the moved shape and its faces' names.
  std::vector<Shape::NamedFace> faces;
  for (int i = 0; i < moved->face_count(); ++i) {
    faces.push_back({moved->face(i), moved->face_names(i)});
  }
  const Shape anew(moved->occt(), faces);
  int differ = 0;
  for (int i = 0; i < body->face_count(); ++i) {
    differ += moved->face_names(i) == body->face_names(i) ? 0 : 1;
  }
  for (int i = 0; i < body->edge_count() && i < anew.edge_count(); ++i) {
    differ += moved->edge_name(i) == body->edge_name(i) && anew.edge_name(i) == body->edge_name(i) ? 0 : 1;
  }
  for (int i = 0; i < body->vertex_count() && i < anew.vertex_count(); ++i) {
    differ += moved->vertex_name(i) == body->vertex_name(i) && anew.vertex_name(i) == body->vertex_name(i) ? 0 : 1;
  }
  std::printf("thread rod steps: moved %d faces, %d edges, %d names differ\n", moved->face_count(),
              moved->edge_count(), differ);
  CHECK(differ == 0);
  CHECK_NEAR(volume(*moved), volume(*body));
}

// How many of `shape`'s edges' and vertices' names differ from those a
// shape worked out anew from its faces' names gives (1 more where their
// counts differ), and how many of its edges have a name.
std::pair<int, int> names_against_anew(const Shape& shape) {
  std::vector<Shape::NamedFace> faces;
  for (int i = 0; i < shape.face_count(); ++i) {
    faces.push_back({shape.face(i), shape.face_names(i)});
  }
  const Shape anew(shape.occt(), faces);
  int differ = anew.edge_count() == shape.edge_count() && anew.vertex_count() == shape.vertex_count() ? 0 : 1;
  int named = 0;
  for (int i = 0; i < shape.edge_count() && i < anew.edge_count(); ++i) {
    differ += shape.edge_name(i) == anew.edge_name(i) ? 0 : 1;
    named += shape.edge_name(i).empty() ? 0 : 1;
  }
  for (int i = 0; i < shape.vertex_count() && i < anew.vertex_count(); ++i) {
    differ += shape.vertex_name(i) == anew.vertex_name(i) ? 0 : 1;
  }
  return {differ, named};
}

void test_thread_names_once() {
  // The thread's batches and its numbering of the turns carry the faces'
  // names only; the thread's result has its edges' and vertices' names
  // worked out once at the end (the edges' and vertices' names of a thread
  // a metre long took 2 to 5 s each time, three times over, mitcad#3167):
  // the names a shape worked out anew gives, planned and face by face, in
  // four batches.
  for (const bool planned : {true, false}) {
    detail::ThreadOptions options;
    options.planned = planned;
    options.batch_turns = 64;
    const detail::ThreadOptionsScope scope(options);
    const std::size_t batched = detail::thread_counts().batched_cuts;
    const ShapePtr body = threaded_rod();
    const std::size_t later = detail::thread_counts().batched_cuts - batched;
    const auto [differ, named] = names_against_anew(*body);
    std::printf("thread rod steps: thread %s in %zu later batches: %d faces, %d edges, %d named, %d names differ\n",
                planned ? "planned" : "face by face", later, body->face_count(), body->edge_count(), named, differ);
    CHECK(later >= 3);
    CHECK(differ == 0);
    CHECK(named > body->edge_count() / 2);
    CHECK(!body->find_faces("T:thread(R:side(c1))").empty());
    if (!planned) {
      continue;
    }
    // The pieces' places from one measure (mitcad#3167): shape_key's and
    // the faces' own properties.
    int places = 0;
    int unlike = 0;
    for (int i = 0; i < body->face_count(); i += 17) {
      const detail::ShapePlace place = detail::shape_place(body->face(i));
      GProp_GProps properties;
      BRepGProp::SurfaceProperties(body->face(i), properties);
      const bool same = place.key == detail::shape_key(body->face(i)) &&
                        place.centre.Distance(properties.CentreOfMass()) <= 0.0 &&
                        std::abs(place.size - properties.Mass()) <= 0.0;
      unlike += same ? 0 : 1;
      ++places;
    }
    std::printf("thread rod steps: %d faces measured once, %d unlike\n", places, unlike);
    CHECK(places > 10);
    CHECK(unlike == 0);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(thread_rod_steps) {
  test::guarded("test_hole_cuts", test::test_hole_cuts);
  test::guarded("test_cavity_opened", test::test_cavity_opened);
  test::guarded("test_far_faces_not_merged", test::test_far_faces_not_merged);
  test::guarded("test_translation_keeps_names", test::test_translation_keeps_names);
  test::guarded("test_thread_names_once", test::test_thread_names_once);
  if (test::failures == 0) {
    std::puts("test_thread_rod_steps: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
