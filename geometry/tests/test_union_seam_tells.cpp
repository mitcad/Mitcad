// SPDX-License-Identifier: MIT
// Two shapes of a union tell alone that a fuzzy union of all is wrong
// (mitcad#6112, detail::lone_seams and acquires_self_intersection), as the
// join of a ring's wrapped tiles asks them:
// - a block with a V-shaped slot 5e-4 mm wide at its top, a second block's
//   edge along the slot: at the fuzzy value 1e-3 mm the slot's two edges
//   meet through that edge, exactly they do not, and OCCT's union of the
//   two says the same, and so does its union of these and a third block
//   beside them, what the two tell holding in the union of all;
// - the few faces at the place where those edges met tell the same alone,
//   and exactly nothing (mitcad#7337, detail::meeting_faces), as a union of
//   two shapes or three asks them; the faces of the third block, away from
//   the place, are not among them, and where the faces there are most of the
//   shapes' none are given;
// - the union of a ring of six wrapped plates is one valid solid of the
//   closed ring's volume.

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
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Message_Alert.hxx>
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

// A block with a slot from (0, 5) up to 2.5e-4 on both sides of x = 0 at
// z = 10.
g::ShapePtr slotted_block() {
  BRepBuilderAPI_MakePolygon outline;
  for (const auto& [x, z] : std::vector<std::pair<double, double>>{
           {-10, 0}, {10, 0}, {10, 10}, {2.5e-4, 10}, {0, 5}, {-2.5e-4, 10}, {-10, 10}}) {
    outline.Add(gp_Pnt(x, 0, z));
  }
  outline.Close();
  return named(BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(), gp_Vec(0, 10, 0)).Shape(),
               "S");
}

void test_slot_edges_meet() {
  const g::ShapePtr slotted = slotted_block();
  // Its edge at x = 0, z = 10 runs along the slot.
  const g::ShapePtr block = named(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 10), 5.0, 10.0, 5.0).Shape(), "B");
  CHECK(!detail::acquires_self_intersection(*slotted, *block, 0.0));
  CHECK(detail::acquires_self_intersection(*slotted, *block, 1e-3));
  CHECK(union_is_wrong({slotted, block}, 1e-3));
  // A third block against the slotted one's far side: the seam of the two
  // stays theirs alone, and what they tell holds in the union of all three.
  const g::ShapePtr third = named(BRepPrimAPI_MakeBox(gp_Pnt(-20, 0, 0), 10.0, 10.0, 10.0).Shape(), "T");
  const std::vector<g::ShapePtr> all{slotted, block, third};
  CHECK(has_seam(detail::lone_seams(pointers(all), 1e-2), 0, 1));
  CHECK(union_is_wrong(all, 1e-3));
}

// Where the union of the shapes at the fuzzy value has sub-shapes of one of
// them meet.
std::vector<Bnd_Box> meeting_places(const std::vector<g::ShapePtr>& shapes, double fuzzy) {
  BRepAlgoAPI_Fuse fuse;
  NCollection_List<TopoDS_Shape> arguments;
  NCollection_List<TopoDS_Shape> tools;
  for (std::size_t i = 0; i < shapes.size(); ++i) {
    (i == 0 ? arguments : tools).Append(shapes[i]->occt());
  }
  fuse.SetArguments(arguments);
  fuse.SetTools(tools);
  fuse.SetNonDestructive(true);
  fuse.SetFuzzyValue(fuzzy);
  fuse.Build();
  std::vector<Bnd_Box> places;
  for (const occ::handle<Message_Alert>& alert : fuse.GetReport()->GetAlerts(Message_Warning)) {
    if (const Bnd_Box place = detail::meeting_place(alert, detail::kUnusedReach); !place.IsVoid()) {
      places.push_back(place);
    }
  }
  return places;
}

void test_faces_at_a_place_tell() {
  const g::ShapePtr slotted = slotted_block();
  const g::ShapePtr block = named(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 10), 5.0, 10.0, 5.0).Shape(), "B");
  const g::ShapePtr third = named(BRepPrimAPI_MakeBox(gp_Pnt(-20, 0, 0), 10.0, 10.0, 10.0).Shape(), "T");
  const std::vector<g::ShapePtr> all{slotted, block, third};
  const std::vector<Bnd_Box> places = meeting_places(all, 1e-3);
  CHECK(!places.empty());
  const std::vector<detail::MeetingFaces> meetings = detail::meeting_faces(pointers(all), places, 1e-2);
  CHECK(!meetings.empty());
  int told = 0;
  int told_exactly = 0;
  for (const detail::MeetingFaces& meeting : meetings) {
    // Faces of the slotted block and of the one on it, not of the third.
    CHECK(meeting.parts.size() == 2);
    CHECK(2 * meeting.faces <= 21);
    told += detail::acquires_self_intersection(meeting, 1e-3) ? 1 : 0;
    told_exactly += detail::acquires_self_intersection(meeting, 0.0) ? 1 : 0;
  }
  std::printf("union seam tells: %zu groups of faces at %zu places, %d tell at 1e-3, %d exactly\n", meetings.size(),
              places.size(), told, told_exactly);
  CHECK(told > 0);
  CHECK(told_exactly == 0);
  // Of one block beside the slotted one, the faces at the slot are most of
  // the two shapes' faces: the union itself costs no more.
  Bnd_Box slot;
  slot.Update(-1e-3, 0.0, 10.0 - 1e-3, 1e-3, 10.0, 10.0 + 1e-3);
  CHECK(detail::meeting_faces(pointers({slotted, block}), {slot}, 1e-2).empty());
  CHECK(detail::meeting_faces(pointers(all), {slot}, 1e-2).size() == 1);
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
  test::guarded("slot edges meet", test::test_slot_edges_meet);
  test::guarded("faces at a place tell", test::test_faces_at_a_place_tell);
  test::guarded("ring united", test::test_ring_united);
  if (test::failures == 0) {
    std::puts("test_union_seam_tells: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
