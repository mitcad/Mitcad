// SPDX-License-Identifier: MIT
// Extrusions of slanting outlines apart from each other (mitcad#6127): the
// box of a slanting edge is mostly empty, so two outlines that run beside
// each other have edges whose boxes meet though the outlines lie apart, and
// the grouping by edge boxes (mitcad#5889) still fused some 80 of a dense
// drawing's 271 regions. Straight edges are compared by their distance: such
// regions stay apart, regions that touch at an edge or a corner are fused.
//
// And the join of faces on one surface after it: of the parts of an
// extrusion only those that hold such faces go through it, with the same
// faces and names as the join over the whole body, and the others stay the
// shapes they were.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "../src/face_join.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// A closed outline of lines through the corners, named c<first>, ...
Loop outline(int first, const std::vector<gp_Pnt2d>& corners) {
  Loop loop;
  for (std::size_t i = 0; i < corners.size(); ++i) {
    Segment line;
    line.name = "c" + std::to_string(first + static_cast<int>(i));
    line.kind = SegmentKind::Line;
    line.start = corners[i];
    line.end = corners[(i + 1) % corners.size()];
    loop.segments.push_back(line);
  }
  return loop;
}

Region region_of(int first, std::vector<Loop> loops) {
  Region region;
  region.name = "r{c" + std::to_string(first) + "}";
  region.loops = std::move(loops);
  return region;
}

// A square standing on a corner, `r` from its middle (the origin) to each
// corner: four edges of 45 degrees, its area 2 r^2.
Loop diamond(int first, double r) {
  return outline(first, {gp_Pnt2d(r, 0), gp_Pnt2d(0, r), gp_Pnt2d(-r, 0), gp_Pnt2d(0, -r)});
}

// A square of side `size` with its lower left corner at (x, y).
Loop square(int first, double x, double y, double size) {
  return outline(first, {gp_Pnt2d(x, y), gp_Pnt2d(x + size, y), gp_Pnt2d(x + size, y + size), gp_Pnt2d(x, y + size)});
}

ExtrudeFeatureSpec spec_of(std::vector<Region> regions, double distance) {
  ExtrudeFeatureSpec spec;
  spec.feature = "F2";
  spec.regions = std::move(regions);
  spec.side1.distance = distance;
  return spec;
}

// Each region extruded alone: the parts an extrusion of them all joins.
std::vector<ShapePtr> parts_of(const std::vector<Region>& regions, double distance) {
  std::vector<ShapePtr> parts;
  for (const Region& region : regions) {
    parts.push_back(extrude_feature(spec_of({region}, distance)));
  }
  return parts;
}

std::size_t groups_of(const std::vector<Region>& regions) {
  return extrude_part_groups(parts_of(regions, 5.0), true).size();
}

// Every face's names, each face's joined with "|", sorted.
std::vector<std::string> face_names(const Shape& shape) {
  std::vector<std::string> all;
  for (int i = 0; i < shape.face_count(); ++i) {
    std::string names;
    for (const std::string& name : shape.face_names(i)) {
      names += name + "|";
    }
    all.push_back(names);
  }
  std::sort(all.begin(), all.end());
  return all;
}

std::vector<std::string> edge_names(const Shape& shape) {
  std::vector<std::string> all;
  for (int i = 0; i < shape.edge_count(); ++i) {
    all.push_back(shape.edge_name(i));
  }
  std::sort(all.begin(), all.end());
  return all;
}

void test_slanting_outlines_apart_are_not_one_group() {
  const Region ring = region_of(1, {diamond(1, 40), diamond(11, 35)});
  // An island a hundredth of a millimetre from the hole's edges all along,
  // each of its edges' boxes meeting the hole's edge's.
  CHECK(groups_of({ring, region_of(21, {diamond(21, 34.99)})}) == 2);
  // Filling the hole it touches it along every edge.
  CHECK(groups_of({ring, region_of(21, {diamond(21, 35)})}) == 1);
  // A square whose corner lies on the middle of the ring's slanting edge,
  // and the same square a hundredth away from it.
  CHECK(groups_of({ring, region_of(21, {square(21, 20, 20, 10)})}) == 1);
  CHECK(groups_of({ring, region_of(21, {square(21, 20.01, 20.01, 10)})}) == 2);
  // Two diamonds that share a corner, and one apart from both.
  const auto beside = [](int first, double x) {
    return region_of(first, {outline(first, {gp_Pnt2d(x + 5, 0), gp_Pnt2d(x, 5), gp_Pnt2d(x - 5, 0), gp_Pnt2d(x, -5)})});
  };
  CHECK(groups_of({beside(1, 0), beside(11, 10), beside(21, 20.01)}) == 2);
}

void test_slanting_outlines_extruded_together_as_alone() {
  // Seven diamonds round each other, solid and hollow by turns.
  std::vector<Region> regions;
  double area = 0.0;
  for (int k = 0; k < 4; ++k) {
    const double outer = 40.0 - 10.0 * k;
    const int first = 1 + 20 * k;
    std::vector<Loop> loops{diamond(first, outer)};
    area += 2.0 * outer * outer;
    if (k < 3) {
      const double inner = outer - 5.0;
      loops.push_back(diamond(first + 10, inner));
      area -= 2.0 * inner * inner;
    }
    regions.push_back(region_of(first, std::move(loops)));
  }
  const ShapePtr all = extrude_feature(spec_of(regions, 5.0));
  CHECK(BRepCheck_Analyzer(all->occt()).IsValid());
  CHECK(solids(*all).size() == 4);
  CHECK_NEAR(volume(*all), area * 5.0);
  std::vector<std::string> faces;
  std::vector<std::string> edges;
  for (const ShapePtr& part : parts_of(regions, 5.0)) {
    const std::vector<std::string> f = face_names(*part);
    const std::vector<std::string> e = edge_names(*part);
    faces.insert(faces.end(), f.begin(), f.end());
    edges.insert(edges.end(), e.begin(), e.end());
  }
  std::sort(faces.begin(), faces.end());
  std::sort(edges.begin(), edges.end());
  CHECK(face_names(*all) == faces);
  CHECK(edge_names(*all) == edges);
}

// The prism 5 high over a polygon, its faces named F1:<part>(<k>).
std::pair<TopoDS_Shape, std::vector<Shape::NamedFace>> prism(const std::string& part,
                                                             const std::vector<gp_Pnt>& corners) {
  BRepBuilderAPI_MakePolygon polygon;
  for (const gp_Pnt& corner : corners) {
    polygon.Add(corner);
  }
  polygon.Close();
  const TopoDS_Shape solid =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(polygon.Wire()).Face(), gp_Vec(0, 0, 5)).Shape();
  const Shape plain(solid);
  std::vector<Shape::NamedFace> names;
  for (int i = 0; i < plain.face_count(); ++i) {
    names.push_back({plain.face(i), {"F1:" + part + "(c" + std::to_string(i) + ")"}});
  }
  return {solid, names};
}

// The parts in one compound with their faces' names, checked.
ShapePtr together(const std::vector<std::pair<TopoDS_Shape, std::vector<Shape::NamedFace>>>& parts) {
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  std::vector<Shape::NamedFace> names;
  for (const auto& [solid, faces] : parts) {
    builder.Add(compound, solid);
    names.insert(names.end(), faces.begin(), faces.end());
  }
  const ShapePtr body = std::make_shared<Shape>(compound, names);
  body->set_checked_valid(BRepCheck_Analyzer(compound).IsValid());
  return body;
}

std::vector<TopoDS_Shape> children(const Shape& shape) {
  std::vector<TopoDS_Shape> all;
  for (TopoDS_Iterator it(shape.occt()); it.More(); it.Next()) {
    all.push_back(it.Value());
  }
  return all;
}

// A box from (x, 0) to (x + 10, 10), its side y = 0 in two walls where
// `split`.
std::pair<TopoDS_Shape, std::vector<Shape::NamedFace>> box_part(const std::string& part, double x, bool split) {
  std::vector<gp_Pnt> corners{gp_Pnt(x, 0, 0)};
  if (split) {
    corners.emplace_back(x + 4, 0, 0);
  }
  corners.emplace_back(x + 10, 0, 0);
  corners.emplace_back(x + 10, 10, 0);
  corners.emplace_back(x, 10, 0);
  return prism(part, corners);
}

void test_only_the_parts_with_faces_to_join_are_joined() {
  const ShapePtr body = together({box_part("a", 0, false), box_part("b", 20, true), box_part("c", 40, false)});
  CHECK(body->face_count() == 6 + 7 + 6);
  const ShapePtr joined = detail::join_same_surfaces_of_parts(body);
  const ShapePtr whole = detail::join_same_surfaces(body);
  // The input stays as it was.
  CHECK(body->face_count() == 6 + 7 + 6);
  CHECK(joined->face_count() == 6 + 6 + 6);
  CHECK(BRepCheck_Analyzer(joined->occt()).IsValid());
  CHECK(joined->checked_valid().value_or(false));
  CHECK_NEAR(volume(*joined), 1500.0);
  // As the join over the whole body.
  CHECK(face_names(*joined) == face_names(*whole));
  CHECK(edge_names(*joined) == edge_names(*whole));
  CHECK(joined->edge_count() == whole->edge_count());
  CHECK(joined->vertex_count() == whole->vertex_count());
  // In the parts' order, the parts without such faces the very shapes.
  const std::vector<TopoDS_Shape> before = children(*body);
  const std::vector<TopoDS_Shape> after = children(*joined);
  CHECK(after.size() == before.size());
  if (after.size() == 3 && before.size() == 3) {
    CHECK(after[0].IsSame(before[0]));
    CHECK(!after[1].IsSame(before[1]));
    CHECK(after[2].IsSame(before[2]));
  }

  // Nothing to join: the body itself. Every part with such faces: all
  // joined, as over the whole body.
  const ShapePtr plain = together({box_part("a", 0, false), box_part("c", 40, false)});
  CHECK(detail::join_same_surfaces_of_parts(plain) == plain);
  const ShapePtr both = detail::join_same_surfaces_of_parts(together({box_part("a", 0, true), box_part("b", 20, true)}));
  CHECK(both->face_count() == 6 + 6);
  CHECK(BRepCheck_Analyzer(both->occt()).IsValid());
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(extrude_slanted_apart) {
  test::guarded("test_slanting_outlines_apart_are_not_one_group", test::test_slanting_outlines_apart_are_not_one_group);
  test::guarded("test_slanting_outlines_extruded_together_as_alone",
                test::test_slanting_outlines_extruded_together_as_alone);
  test::guarded("test_only_the_parts_with_faces_to_join_are_joined",
                test::test_only_the_parts_with_faces_to_join_are_joined);
  if (test::failures == 0) {
    std::puts("test_extrude_slanted_apart: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
