// SPDX-License-Identifier: MIT
// Two shapes of a union tell alone that a fuzzy union of all is wrong
// (mitcad#6112, detail::lone_seams and acquires_self_intersection), as the
// join of a ring's wrapped tiles asks them:
// - a ring of six wrapped plates has six lone seams, each of two plates
//   beside each other; a block set over one seam takes that one away;
// - a block with a V-shaped slot 5e-4 mm wide at its top, a second block's
//   edge along the slot: at the fuzzy value 1e-3 mm the slot's two edges
//   meet through that edge, exactly they do not, and OCCT's union of the
//   two says the same;
// - in a ring whose plates overlap by a thin wedge, what two plates tell
//   at a fuzzy value holds in OCCT's union of all six at it;
// - the ring's union is one valid solid of the closed ring's volume.

#include <algorithm>
#include <cstddef>
#include <cstdio>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <BOPAlgo_Alerts.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GProp_GProps.hxx>
#include <Message_Report.hxx>
#include <NCollection_List.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../src/union_groups.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/pattern.hpp"
#include "mitcad/geometry/wrap_body.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;
namespace detail = mitcad::geometry::detail;

constexpr double kPi = 3.14159265358979323846;
constexpr std::size_t kPlates = 6;

// The shape, its faces named `name`:0, `name`:1, ...
g::ShapePtr named(const TopoDS_Shape& shape, const std::string& name) {
  std::vector<g::Shape::NamedFace> names;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    names.push_back({f.Current(), {name + ":" + std::to_string(names.size())}});
  }
  return std::make_shared<g::Shape>(shape, names);
}

std::vector<const g::Shape*> pointers(const std::vector<g::ShapePtr>& shapes) {
  std::vector<const g::Shape*> out;
  for (const g::ShapePtr& shape : shapes) {
    out.push_back(shape.get());
  }
  return out;
}

double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// The radius of the ring's inside: a plate 20 wide bent to a sixth of a
// turn and `overlap` (rad) more.
double radius_of(double overlap) { return 20.0 / (kPi / 3.0 + overlap); }

// Six plates 20 x 10 x 2 bent round the axis along y through (0, 0, -R),
// each turned a sixth of a turn from the one before it.
std::vector<g::ShapePtr> ring(double overlap) {
  const double radius = radius_of(overlap);
  g::WrapBodySpec spec;
  spec.origin = {0, 0, 0};
  spec.along = {0, 1, 0};
  spec.away = {0, 0, 1};
  spec.radius = radius;
  const g::ShapePtr tile =
      g::wrap_body(*named(BRepPrimAPI_MakeBox(gp_Pnt(-10, 0, 0), 20.0, 10.0, 2.0).Shape(), "P"), spec);
  std::vector<g::ShapePtr> plates;
  for (std::size_t k = 0; tile && k < kPlates; ++k) {
    gp_Trsf turn;
    turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, -radius), gp::DY()), static_cast<double>(k) * kPi / 3.0);
    plates.push_back(named(BRepBuilderAPI_Transform(tile->occt(), turn, true).Shape(), "P" + std::to_string(k)));
  }
  return plates;
}

// Whether OCCT's union of the shapes at the fuzzy value fails or warns of
// an acquired self-intersection: united() (pattern.cpp) then passes it by.
bool union_is_wrong(const std::vector<g::ShapePtr>& shapes, double fuzzy) {
  BRepAlgoAPI_Fuse fuse;
  NCollection_List<TopoDS_Shape> arguments;
  NCollection_List<TopoDS_Shape> tools;
  for (std::size_t i = 0; i < shapes.size(); ++i) {
    (i == 0 ? arguments : tools).Append(shapes[i]->occt());
  }
  fuse.SetArguments(arguments);
  fuse.SetTools(tools);
  fuse.SetNonDestructive(true);
  fuse.SetRunParallel(true);
  fuse.SetFuzzyValue(fuzzy);
  fuse.Build();
  if (!fuse.IsDone() || fuse.HasErrors()) {
    return true;
  }
  for (const occ::handle<Message_Alert>& alert : fuse.GetReport()->GetAlerts(Message_Warning)) {
    if (alert->IsKind(STANDARD_TYPE(BOPAlgo_AlertAcquiredSelfIntersection))) {
      return true;
    }
  }
  return false;
}

bool has_seam(const std::vector<detail::LoneSeam>& seams, std::size_t first, std::size_t second) {
  return std::any_of(seams.begin(), seams.end(),
                     [&](const detail::LoneSeam& seam) { return seam.first == first && seam.second == second; });
}

void test_lone_seams() {
  std::vector<g::ShapePtr> plates = ring(0.0);
  CHECK(plates.size() == kPlates);
  if (plates.size() != kPlates) {
    return;
  }
  const std::vector<detail::LoneSeam> seams = detail::lone_seams(pointers(plates), 1e-2);
  std::printf("union seam tells: %zu lone seams of six plates\n", seams.size());
  CHECK(seams.size() == 6);
  for (std::size_t k = 0; k + 1 < plates.size(); ++k) {
    CHECK(has_seam(seams, k, k + 1));
  }
  CHECK(has_seam(seams, 0, 5));
  // A block over the seam of the first two, half a plate's turn from the
  // first's middle: that seam is no longer theirs alone, those on the
  // other side of the ring are as they were.
  const double radius = radius_of(0.0);
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, -radius), gp::DY()), kPi / 6.0);
  plates.push_back(named(
      BRepBuilderAPI_Transform(BRepPrimAPI_MakeBox(gp_Pnt(-1, 4, -1), 2.0, 2.0, 4.0).Shape(), turn, true).Shape(), "B"));
  const std::vector<detail::LoneSeam> blocked = detail::lone_seams(pointers(plates), 1e-2);
  CHECK(!has_seam(blocked, 0, 1));
  CHECK(has_seam(blocked, 2, 3));
  CHECK(has_seam(blocked, 3, 4));
}

void test_slot_edges_meet() {
  // The slot from (0, 5) up to 2.5e-4 on both sides of x = 0 at z = 10.
  BRepBuilderAPI_MakePolygon outline;
  for (const auto& [x, z] : std::vector<std::pair<double, double>>{
           {-10, 0}, {10, 0}, {10, 10}, {2.5e-4, 10}, {0, 5}, {-2.5e-4, 10}, {-10, 10}}) {
    outline.Add(gp_Pnt(x, 0, z));
  }
  outline.Close();
  const g::ShapePtr slotted = named(
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(), gp_Vec(0, 10, 0)).Shape(), "S");
  // Its edge at x = 0, z = 10 runs along the slot.
  const g::ShapePtr block = named(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 10), 5.0, 10.0, 5.0).Shape(), "B");
  CHECK(!detail::acquires_self_intersection(*slotted, *block, 0.0));
  CHECK(detail::acquires_self_intersection(*slotted, *block, 1e-3));
  CHECK(union_is_wrong({slotted, block}, 1e-3));
}

void test_two_tell_of_all() {
  // The wedge of mitcad#5744's copies, and none.
  for (const double overlap : {7.6e-5, 0.0}) {
    const std::vector<g::ShapePtr> plates = ring(overlap);
    CHECK(plates.size() == kPlates);
    if (plates.size() != kPlates) {
      return;
    }
    const std::vector<detail::LoneSeam> seams = detail::lone_seams(pointers(plates), 1e-2);
    CHECK(!seams.empty());
    for (const double fuzzy : {1e-4, 3e-4, 1e-3}) {
      const bool all = union_is_wrong(plates, fuzzy);
      int told = 0;
      for (const detail::LoneSeam& seam : seams) {
        told += detail::acquires_self_intersection(*plates[seam.first], *plates[seam.second], fuzzy) ? 1 : 0;
      }
      std::printf("union seam tells: overlap %.1e rad, fuzzy %.1e: told by %d of %zu seams, the union of all %s\n",
                  overlap, fuzzy, told, seams.size(), all ? "wrong" : "not wrong");
      CHECK(told == 0 || all);
    }
  }
}

void test_ring_united() {
  const std::vector<g::ShapePtr> plates = ring(0.02);
  CHECK(plates.size() == kPlates);
  if (plates.size() != kPlates) {
    return;
  }
  const g::ShapePtr joined = g::unite(pointers(plates));
  CHECK(joined != nullptr);
  if (!joined) {
    return;
  }
  int solids = 0;
  for (TopExp_Explorer it(joined->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  CHECK(BRepCheck_Analyzer(joined->occt()).IsValid());
  const double inside = radius_of(0.02);
  const double outside = inside + 2.0;
  CHECK_NEAR_TOL(volume(joined->occt()), kPi * (outside * outside - inside * inside) * 10.0, 1e-3);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(union_seam_tells) {
  test::guarded("lone seams", test::test_lone_seams);
  test::guarded("slot edges meet", test::test_slot_edges_meet);
  test::guarded("two tell of all", test::test_two_tell_of_all);
  test::guarded("ring united", test::test_ring_united);
  if (test::failures == 0) {
    std::puts("test_union_seam_tells: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
