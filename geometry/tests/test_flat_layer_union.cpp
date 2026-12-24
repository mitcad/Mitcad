// SPDX-License-Identifier: MIT
// Flat layers united in their plane (mitcad#5994): a board's copper as
// pads, tracks and zones swept through the layer's thickness, united by
// unite_flat_layer (the caps united in the plane, swept once) into the same
// material as the union of the solids (unite), one solid per island; the
// inputs left as they were; a zone whose hole is joined to its outline by a
// cut of no width (one edge its face runs along both ways) united without
// the cut, alone and with tracks across it; a zone in many pieces with pads
// in its clearances; tracks with round ends, one far shorter than wide in
// their bend, and a ring of short ones, one of them a nanometre long, alone
// and inside a pour; a solid that is no straight prism through the layer
// refused, so that the caller unites the solids instead.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <memory>
#include <stdexcept>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/flat_union.hpp"
#include "mitcad/geometry/pattern.hpp"
#include "mitcad/geometry/query.hpp"
#include "bundled_test.hpp"

namespace {

using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

// The copper's thickness (mm), its bottom on z = 0.
constexpr double kCopper = 0.035;

int count(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int n = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps properties;
  BRepGProp::VolumeProperties(shape, properties);
  return properties.Mass();
}

ShapePtr shape_of(const TopoDS_Shape& shape) {
  return std::make_shared<Shape>(shape);
}

// A round pad of radius r at (x, y).
ShapePtr round_pad(double x, double y, double r) {
  return shape_of(BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, 0.0), gp::DZ()), r, kCopper).Shape());
}

// A rectangle from (x, y) along the direction (dx, dy), `length` long and
// `width` wide, its middle line on that direction (a track without its
// round ends, or a square pad).
ShapePtr strip(double x, double y, double dx, double dy, double length, double width) {
  const gp_Dir along(dx, dy, 0.0);
  const gp_Dir across(-along.Y(), along.X(), 0.0);
  const gp_Pnt corner(x - across.X() * width / 2.0, y - across.Y() * width / 2.0, 0.0);
  return shape_of(BRepPrimAPI_MakeBox(gp_Ax2(corner, gp::DZ(), along), length, width, kCopper).Shape());
}

std::vector<const Shape*> raw(const std::vector<ShapePtr>& shapes) {
  std::vector<const Shape*> out;
  for (const ShapePtr& shape : shapes) {
    out.push_back(shape.get());
  }
  return out;
}

// Three islands: two round pads joined by a slanted track with round
// ends; a pad with a drilled hole, a track half across the hole and a
// square pad beside it along a whole side; a lone pad.
std::vector<ShapePtr> layer() {
  std::vector<ShapePtr> parts;
  parts.push_back(round_pad(0.0, 0.0, 1.0));
  parts.push_back(strip(0.0, 0.0, 4.0, 3.0, 5.0, 0.5));
  parts.push_back(round_pad(0.0, 0.0, 0.25));
  parts.push_back(round_pad(4.0, 3.0, 0.25));
  parts.push_back(round_pad(4.0, 3.0, 0.8));
  const TopoDS_Shape holed = BRepAlgoAPI_Cut(
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(10.0, 0.0, 0.0), gp::DZ()), 1.5, kCopper).Shape(),
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(10.0, 0.0, -1.0), gp::DZ()), 0.4, 2.0).Shape());
  parts.push_back(shape_of(holed));
  parts.push_back(strip(10.0, 0.0, 1.0, 0.0, 3.0, 0.3));
  // A square pad whose side lies on the next one's: they meet along a
  // whole side, as a zone's pieces do.
  parts.push_back(strip(11.5, 0.0, 1.0, 0.0, 2.0, 2.0));
  parts.push_back(strip(13.5, 0.0, 1.0, 0.0, 1.0, 2.0));
  parts.push_back(round_pad(20.0, 0.0, 1.0));
  return parts;
}

void test_the_same_material_as_the_union_of_the_solids() {
  const std::vector<ShapePtr> parts = layer();
  std::vector<int> faces_before;
  for (const ShapePtr& part : parts) {
    faces_before.push_back(count(part->occt(), TopAbs_FACE));
  }
  const ShapePtr flat = mitcad::geometry::unite_flat_layer(raw(parts), 0.0, kCopper);
  const ShapePtr solids = mitcad::geometry::unite(raw(parts));
  const double flat_volume = mitcad::geometry::volume(*flat);
  const double solids_volume = mitcad::geometry::volume(*solids);
  std::printf("  in the plane %.9f mm3 in %d solids, of the solids %.9f mm3 in %d\n", flat_volume,
              count(flat->occt(), TopAbs_SOLID), solids_volume, count(solids->occt(), TopAbs_SOLID));
  CHECK(BRepCheck_Analyzer(flat->occt()).IsValid());
  CHECK_NEAR_TOL(flat_volume, solids_volume, 1e-7);
  CHECK(count(flat->occt(), TopAbs_SOLID) == 3);
  CHECK(count(flat->occt(), TopAbs_SOLID) == count(solids->occt(), TopAbs_SOLID));
  // The same places: neither holds material outside the other (where the
  // track crosses the hole, copper; the rest of the hole empty).
  const double only_flat = volume_of(BRepAlgoAPI_Cut(flat->occt(), solids->occt()).Shape());
  const double only_solids = volume_of(BRepAlgoAPI_Cut(solids->occt(), flat->occt()).Shape());
  std::printf("  only in the plane's %.3g mm3, only in the solids' %.3g mm3\n", only_flat, only_solids);
  CHECK(only_flat < 1e-9);
  CHECK(only_solids < 1e-9);
  // The inputs as they were.
  for (std::size_t i = 0; i < parts.size(); ++i) {
    CHECK(count(parts[i]->occt(), TopAbs_FACE) == faces_before[i]);
  }
}

void test_one_part_alone() {
  const std::vector<ShapePtr> parts{round_pad(0.0, 0.0, 1.0)};
  const ShapePtr flat = mitcad::geometry::unite_flat_layer(raw(parts), 0.0, kCopper);
  CHECK(BRepCheck_Analyzer(flat->occt()).IsValid());
  CHECK(count(flat->occt(), TopAbs_SOLID) == 1);
  CHECK_NEAR(mitcad::geometry::volume(*flat), mitcad::geometry::volume(*parts.front()));
}

// A zone from (x, y), `size` square, with a square hole of `hole` in its
// middle joined to its outline by a cut of no width: one wire, out of the
// outline's first corner along the cut, round the hole and back along the
// same edge.
ShapePtr zone_with_a_cut(double x, double y, double size, double hole) {
  const double in = (size - hole) / 2.0;
  const double out = (size + hole) / 2.0;
  const auto vertex = [&](double dx, double dy) {
    return BRepBuilderAPI_MakeVertex(gp_Pnt(x + dx, y + dy, 0.0)).Vertex();
  };
  const TopoDS_Vertex outer[] = {vertex(0.0, 0.0), vertex(size, 0.0), vertex(size, size), vertex(0.0, size)};
  const TopoDS_Vertex inner[] = {vertex(in, in), vertex(in, out), vertex(out, out), vertex(out, in)};
  BRep_Builder builder;
  TopoDS_Wire wire;
  builder.MakeWire(wire);
  for (int i = 0; i < 4; ++i) {
    builder.Add(wire, BRepBuilderAPI_MakeEdge(outer[i], outer[(i + 1) % 4]).Edge());
  }
  const TopoDS_Edge cut = BRepBuilderAPI_MakeEdge(outer[0], inner[0]).Edge();
  builder.Add(wire, cut);
  for (int i = 0; i < 4; ++i) {
    builder.Add(wire, BRepBuilderAPI_MakeEdge(inner[i], inner[(i + 1) % 4]).Edge());
  }
  builder.Add(wire, cut.Reversed());
  wire.Closed(true);
  const gp_Pln plane(gp_Ax3(gp_Pnt(0.0, 0.0, 0.0), gp::DZ(), gp::DX()));
  const BRepBuilderAPI_MakeFace face(plane, wire);
  return shape_of(BRepPrimAPI_MakePrism(face.Face(), gp_Vec(0.0, 0.0, kCopper)).Shape());
}

void test_a_cut_of_no_width_goes() {
  // Alone: the zone's area less its hole's, the hole closed all round (a
  // box in a box: 4 + 4 sides and 2 caps).
  const std::vector<ShapePtr> alone{zone_with_a_cut(0.0, 0.0, 4.0, 1.0)};
  const ShapePtr zone = mitcad::geometry::unite_flat_layer(raw(alone), 0.0, kCopper);
  std::printf("  the zone alone: %d faces, %.9f mm3\n", count(zone->occt(), TopAbs_FACE),
              mitcad::geometry::volume(*zone));
  CHECK(BRepCheck_Analyzer(zone->occt()).IsValid());
  CHECK(count(zone->occt(), TopAbs_SOLID) == 1);
  CHECK(count(zone->occt(), TopAbs_FACE) == 10);
  CHECK_NEAR_TOL(mitcad::geometry::volume(*zone), 15.0 * kCopper, 1e-9);
  // With a track over the cut, one from the hole out through the zone's
  // side, and a pad in the hole that touches nothing: the zone with the
  // second track (0.75 in the hole and 1 outside, 0.2 wide) and the pad.
  const std::vector<ShapePtr> parts{zone_with_a_cut(0.0, 0.0, 4.0, 1.0),
                                    strip(0.25, 1.0, 1.0, 0.0, 1.0, 0.2),
                                    strip(2.0 - 0.25, 2.0, 1.0, 0.0, 3.25, 0.2),
                                    strip(1.55, 1.6, 1.0, 0.0, 0.1, 0.1)};
  const ShapePtr united = mitcad::geometry::unite_flat_layer(raw(parts), 0.0, kCopper);
  std::printf("  with tracks: %d solids, %.9f mm3\n", count(united->occt(), TopAbs_SOLID),
              mitcad::geometry::volume(*united));
  CHECK(BRepCheck_Analyzer(united->occt()).IsValid());
  CHECK(count(united->occt(), TopAbs_SOLID) == 2);
  CHECK_NEAR_TOL(mitcad::geometry::volume(*united), (15.0 + 0.75 * 0.2 + 1.0 * 0.2 + 0.1 * 0.1) * kCopper, 1e-7);
}

// A pour as strips that meet along whole sides, with a round clearance in
// each of its squares, a pad in every clearance and a track from every
// other pad across its clearance into the pour: one island and the pads
// left alone.
void test_a_pour_in_pieces_with_pads_in_its_clearances() {
  constexpr int kSide = 6;
  constexpr double kPi = 3.14159265358979323846;
  std::vector<ShapePtr> parts;
  int alone = 0;
  for (int i = 0; i < kSide; ++i) {
    for (int j = 0; j < kSide; ++j) {
      const double x = 2.0 * i + 1.0;
      const double y = 2.0 * j + 1.0;
      parts.push_back(shape_of(
          BRepAlgoAPI_Cut(BRepPrimAPI_MakeBox(gp_Pnt(x - 1.0, y - 1.0, 0.0), 2.0, 2.0, kCopper).Shape(),
                          BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, -1.0), gp::DZ()), 0.6, 2.0).Shape())
              .Shape()));
      parts.push_back(round_pad(x, y, 0.4));
      if ((i + j) % 2 == 0) {
        parts.push_back(strip(x, y, 1.0, 1.0, 0.9, 0.2));
      } else {
        ++alone;
      }
    }
  }
  const ShapePtr flat = mitcad::geometry::unite_flat_layer(raw(parts), 0.0, kCopper);
  const ShapePtr solids = mitcad::geometry::unite(raw(parts));
  const double volume = mitcad::geometry::volume(*flat);
  std::printf("  the pour: %d parts, %d solids, %.9f mm3 (of the solids %.9f mm3 in %d)\n",
              static_cast<int>(parts.size()), count(flat->occt(), TopAbs_SOLID), volume,
              mitcad::geometry::volume(*solids), count(solids->occt(), TopAbs_SOLID));
  CHECK(BRepCheck_Analyzer(flat->occt()).IsValid());
  CHECK(count(flat->occt(), TopAbs_SOLID) == 1 + alone);
  CHECK_NEAR_TOL(volume, mitcad::geometry::volume(*solids), 1e-6);
  // More than the pour and the pads alone, less than with every whole track.
  const double least = kSide * kSide * (4.0 - kPi * 0.6 * 0.6 + kPi * 0.4 * 0.4) * kCopper;
  CHECK(volume > least);
  CHECK(volume < least + (kSide * kSide - alone) * 0.9 * 0.2 * kCopper);
}

// A track from (x0, y0) to (x1, y1) as a board has it: two sides and two
// round ends that go on from them at a tangent.
ShapePtr track(double x0, double y0, double x1, double y1, double width) {
  const gp_Vec along = gp_Vec(gp_Pnt(x0, y0, 0.0), gp_Pnt(x1, y1, 0.0)).Normalized() * (width / 2.0);
  const gp_Vec across(-along.Y(), along.X(), 0.0);
  const gp_Pnt from(x0, y0, 0.0);
  const gp_Pnt to(x1, y1, 0.0);
  const gp_Pnt right_from = from.Translated(across.Reversed());
  const gp_Pnt right_to = to.Translated(across.Reversed());
  const gp_Pnt left_to = to.Translated(across);
  const gp_Pnt left_from = from.Translated(across);
  const TopoDS_Edge right = BRepBuilderAPI_MakeEdge(right_from, right_to).Edge();
  const TopoDS_Edge end =
      BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(right_to, to.Translated(along), left_to).Value()).Edge();
  const TopoDS_Edge left = BRepBuilderAPI_MakeEdge(left_to, left_from).Edge();
  const TopoDS_Edge start =
      BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(left_from, from.Translated(along.Reversed()), right_from).Value())
          .Edge();
  BRepBuilderAPI_MakeWire wire(right, end, left, start);
  const gp_Pln plane(gp_Ax3(gp_Pnt(0.0, 0.0, 0.0), gp::DZ(), gp::DX()));
  const BRepBuilderAPI_MakeFace face(plane, wire.Wire());
  return shape_of(BRepPrimAPI_MakePrism(face.Face(), gp_Vec(0.0, 0.0, kCopper)).Shape());
}

// A bend of four tracks 0.15 wide, the second 0.032 long: its round ends lie
// on its neighbours' own, whose sides leave them at a tangent (a corner of
// no angle in the split), and the last track's side crosses them. A reported
// board has such a bend within a pour, where the split's faces lay on one
// another.
void test_a_track_far_shorter_than_wide_in_a_bend() {
  constexpr double kWidth = 0.15;
  const std::vector<ShapePtr> bend{track(0.55, 0.582, 0.0, 0.032, kWidth), track(0.0, 0.032, 0.0, 0.0, kWidth),
                                   track(0.0, 0.0, -0.08, -0.08, kWidth), track(-0.08, -0.08, -0.08, -0.626, kWidth)};
  const ShapePtr alone = mitcad::geometry::unite_flat_layer(raw(bend), 0.0, kCopper);
  const ShapePtr solids = mitcad::geometry::unite(raw(bend));
  std::printf("  the bend alone: %d solids, %.9f mm3 (of the solids %.9f mm3)\n", count(alone->occt(), TopAbs_SOLID),
              mitcad::geometry::volume(*alone), mitcad::geometry::volume(*solids));
  CHECK(BRepCheck_Analyzer(alone->occt()).IsValid());
  CHECK(count(alone->occt(), TopAbs_SOLID) == 1);
  CHECK_NEAR_TOL(mitcad::geometry::volume(*alone), mitcad::geometry::volume(*solids), 1e-7);
  // Within a pour 2 square nothing of the bend is left: the pour's box.
  std::vector<ShapePtr> poured = bend;
  poured.push_back(strip(-1.0, 0.0, 1.0, 0.0, 2.0, 2.0));
  const ShapePtr pour = mitcad::geometry::unite_flat_layer(raw(poured), 0.0, kCopper);
  std::printf("  within a pour: %d solids, %d faces, %.9f mm3\n", count(pour->occt(), TopAbs_SOLID),
              count(pour->occt(), TopAbs_FACE), mitcad::geometry::volume(*pour));
  CHECK(BRepCheck_Analyzer(pour->occt()).IsValid());
  CHECK(count(pour->occt(), TopAbs_SOLID) == 1);
  CHECK(count(pour->occt(), TopAbs_FACE) == 6);
  CHECK_NEAR_TOL(mitcad::geometry::volume(*pour), 4.0 * kCopper, 1e-9);
}

// A ring of 28 tracks 0.15 wide between the corners of a polygon in a circle
// of 0.15, its corners given to 0.000001 as a board file gives them, and one
// more track 0.000001 long where the corner before it and the one after it
// were rounded apart. Each round end lies some micrometres within the next
// tracks, and those of the shortest track cross the others' 0.0000004 apart.
// A reported board has such rings, where a part of a round end was missing
// from the split's records of every track that holds it.
void test_a_ring_of_short_tracks_with_one_a_nanometre_long() {
  constexpr int kCorners = 28;
  constexpr int kStep = 17; // the corner at 225 degrees
  constexpr double kPi = 3.14159265358979323846;
  constexpr double kRadius = 0.15;
  constexpr double kWidth = 0.15;
  const auto rounded = [](double value) { return std::round(value * 1.0e6) / 1.0e6; };
  std::vector<gp_Pnt> corners;
  for (int i = 0; i < kCorners; ++i) {
    const double angle = 2.0 * kPi * (i + 0.5) / kCorners;
    corners.emplace_back(rounded(kRadius * std::cos(angle)), rounded(kRadius * std::sin(angle)), 0.0);
    if (i == kStep) {
      corners.emplace_back(corners.back().X(), corners.back().Y() + 1.0e-6, 0.0);
    }
  }
  std::vector<ShapePtr> ring;
  for (std::size_t i = 0; i < corners.size(); ++i) {
    const gp_Pnt& from = corners[i];
    const gp_Pnt& to = corners[(i + 1) % corners.size()];
    ring.push_back(track(from.X(), from.Y(), to.X(), to.Y(), kWidth));
  }
  // Half a width beyond the polygon with round corners, and half a width
  // within it a smaller polygon left empty.
  const double half = kWidth / 2.0;
  const double turn = kPi / kCorners;
  const double side = 2.0 * kRadius * std::sin(turn);
  const double apothem = kRadius * std::cos(turn);
  const double area = kCorners * side * half + kPi * half * half +
                      kCorners * std::tan(turn) * (apothem * apothem - (apothem - half) * (apothem - half));
  const ShapePtr alone = mitcad::geometry::unite_flat_layer(raw(ring), 0.0, kCopper);
  std::printf("  the ring alone: %d solids, %.9f mm3 (%.9f mm3 by its measures)\n",
              count(alone->occt(), TopAbs_SOLID), mitcad::geometry::volume(*alone), area * kCopper);
  CHECK(BRepCheck_Analyzer(alone->occt()).IsValid());
  CHECK(count(alone->occt(), TopAbs_SOLID) == 1);
  CHECK_NEAR_TOL(mitcad::geometry::volume(*alone), area * kCopper, 1e-7);
  // Within a pour 2 square nothing of the ring is left: the pour's box.
  std::vector<ShapePtr> poured = ring;
  poured.push_back(strip(-1.0, 0.0, 1.0, 0.0, 2.0, 2.0));
  const ShapePtr pour = mitcad::geometry::unite_flat_layer(raw(poured), 0.0, kCopper);
  std::printf("  within a pour: %d solids, %d faces, %.9f mm3\n", count(pour->occt(), TopAbs_SOLID),
              count(pour->occt(), TopAbs_FACE), mitcad::geometry::volume(*pour));
  CHECK(BRepCheck_Analyzer(pour->occt()).IsValid());
  CHECK(count(pour->occt(), TopAbs_SOLID) == 1);
  CHECK(count(pour->occt(), TopAbs_FACE) == 6);
  CHECK_NEAR_TOL(mitcad::geometry::volume(*pour), 4.0 * kCopper, 1e-9);
}

// Whether unite_flat_layer refuses the parts with std::invalid_argument.
bool refused(const std::vector<ShapePtr>& parts) {
  try {
    mitcad::geometry::unite_flat_layer(raw(parts), 0.0, kCopper);
  } catch (const std::invalid_argument& error) {
    std::printf("  refused: %s\n", error.what());
    return true;
  }
  return false;
}

void test_what_is_no_straight_prism_through_the_layer_is_refused() {
  // A cone's side leans.
  CHECK(refused({round_pad(0.0, 0.0, 1.0),
                 shape_of(BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(1.0, 0.0, 0.0), gp::DZ()), 1.0, 0.8, kCopper).Shape())}));
  // A pad thicker than the layer.
  CHECK(refused({round_pad(0.0, 0.0, 1.0),
                 shape_of(BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(1.0, 0.0, 0.0), gp::DZ()), 1.0, 1.0).Shape())}));
  // A pad on another layer.
  CHECK(refused({round_pad(0.0, 0.0, 1.0),
                 shape_of(BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(1.0, 0.0, 1.6), gp::DZ()), 1.0, kCopper).Shape())}));
}

} // namespace

MITCAD_BUNDLED_TEST(flat_layer_union) {
  test::guarded("the same material as the union of the solids", test_the_same_material_as_the_union_of_the_solids);
  test::guarded("one part alone", test_one_part_alone);
  test::guarded("a cut of no width goes", test_a_cut_of_no_width_goes);
  test::guarded("a pour in pieces with pads in its clearances", test_a_pour_in_pieces_with_pads_in_its_clearances);
  test::guarded("a track far shorter than wide in a bend", test_a_track_far_shorter_than_wide_in_a_bend);
  test::guarded("a ring of short tracks with one a nanometre long",
                test_a_ring_of_short_tracks_with_one_a_nanometre_long);
  test::guarded("what is no straight prism through the layer is refused",
                test_what_is_no_straight_prism_through_the_layer_is_refused);
  if (test::failures == 0) {
    std::puts("test_flat_layer_union: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
