// SPDX-License-Identifier: MIT
// Port patch 6531 (mitcad#6531, follow-up of mitcad#6514): where two faces
// meet along several edges in a row, an edge at the corner shorter than the
// offset vanishes, and its corner belongs to the edge beside it.
//
// The offsets of the two faces have one section, which all the edges share.
// The vanishing edge went with the edge nearest to the section's middle: with
// three edges in a row that one ran over the whole image of the edge between
// them, up to the vanishing edge's corner. And of three crossings of two
// images a far one could stay beside the corner.
//
// What fails without the patch:
// - the images of a box's split edge, from BRepOffset_Inter3d alone: the
//   vanishing edges have the image of the edge beside them;
// - the corners on the images of a block's floor whose side waves, from
//   BRepOffset_Inter2d alone: two on each;
// - a quarter ellipse on a cone's flank turned 270 degrees, 0.5, 1 and 2
//   inside: two shells, invalid, without the patch.
// What holds with and without it (on these bodies a wrong image is trimmed
// back to its corner later on; they guard the new sharing), each body with an
// edge split at points, which is all that differs from the plain body, so that
// the offset is the plain body's, from the dimensions:
// - a box 40 x 30 x 20, 2 inside, an edge of 40 split so that one edge at the
//   corner vanishes, or two or three in a row; at the edge's other end; at both;
//   the split 1.99 and 2.01 from the corner; two edges only;
// - half a cylinder of radius 20 and height 20, 2 inside, the arc of its rim
//   split so (the section a circle, not a line);
// - a box with a pocket, 2 outside, an edge of the pocket's floor split so;
// - the wavy block's offset.
// Expected for each offset: done, one valid closed shell of the exact volume.
// All with sharp joins (BRepOffset_MakeOffset, Skin, tolerance 1e-6), as
// MitCad's Shell builds its cavity.
//
// The patch's other causes need a loft on a plate with rounded corners; the
// OCCT lab's case has them (opencascade-patch-tests.md, section 6531).
//
// Every offset has a body of its own: the offset writes into its input.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <map>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepAlgo_AsDes.hxx>
#include <BRepAlgo_Image.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepGProp.hxx>
#include <BRepOffset_Analyse.hxx>
#include <BRepOffset_Inter2d.hxx>
#include <BRepOffset_Inter3d.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepOffset_Offset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_JoinType.hxx>
#include <Geom_BezierCurve.hxx>
#include <Message_ProgressRange.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

const double kPi = std::acos(-1.0);

// The body with its edges split at the points on them; null where the split
// fails or splits less than asked.
TopoDS_Shape split_at(const TopoDS_Shape& body, const std::vector<gp_Pnt>& points) {
  if (points.empty()) {
    return body;
  }
  NCollection_List<TopoDS_Shape> objects;
  NCollection_List<TopoDS_Shape> tools;
  objects.Append(body);
  for (const gp_Pnt& point : points) {
    tools.Append(BRepBuilderAPI_MakeVertex(point).Shape());
  }
  BRepAlgoAPI_Splitter splitter;
  splitter.SetArguments(objects);
  splitter.SetTools(tools);
  splitter.Build();
  if (!splitter.IsDone() || splitter.HasErrors()) {
    return TopoDS_Shape();
  }
  const TopExp_Explorer solids(splitter.Shape(), TopAbs_SOLID);
  if (!solids.More()) {
    return TopoDS_Shape();
  }
  const int added = static_cast<int>(points.size());
  return port::count_of(solids.Current(), TopAbs_EDGE) == port::count_of(body, TopAbs_EDGE) + added
             ? solids.Current()
             : TopoDS_Shape();
}

// OCCT's plain integration. On the wavy side's offset the adaptive one
// (port::volume_of) is off by up to 0.3 percent, 9222 to 9275 with its error
// bound, and this one gives the polyline's 9253.65. On the turned body's it is
// the other way round: 9308.31 here, 9306.12 adaptive, 9306.114 exact.
double plain_volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, true);
  return props.Mass();
}

// The offset of the body split at the points is one valid closed shell of
// this volume, within `within` of it.
void check_offset(const char* what, const TopoDS_Shape& plain, const std::vector<gp_Pnt>& points, double distance,
                  double expected, double (*volume_of)(const TopoDS_Shape&) = plain_volume_of, double within = 1.0e-6) {
  std::printf("%s, offset %g\n", what, distance);
  const TopoDS_Shape body = split_at(plain, points);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  TopoDS_Shape result;
  try {
    OCC_CATCH_SIGNALS
    BRepOffset_MakeOffset maker;
    maker.Initialize(body, distance, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    maker.MakeOffsetShape();
    if (!maker.IsDone()) {
      std::printf("  not done (error %d)\n", static_cast<int>(maker.Error()));
    } else {
      result = maker.Shape();
    }
  } catch (const Standard_Failure& failure) {
    std::printf("  the offset raised: %s\n", failure.what());
  }
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  BRep_Builder builder;
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  int shells = 0;
  for (TopExp_Explorer it(result, TopAbs_SHELL); it.More(); it.Next()) {
    CHECK(it.Current().Closed());
    builder.Add(solid, it.Current());
    ++shells;
  }
  CHECK(shells == 1);
  CHECK(port::valid(solid));
  CHECK(port::count_of(solid, TopAbs_FACE) == port::count_of(plain, TopAbs_FACE));
  const double volume = std::abs(volume_of(solid));
  std::printf("  the volume %.5f, expected %.5f\n", volume, expected);
  CHECK(std::abs(volume - expected) < within * expected);
}

// The box, its edge along X at Y = 0 on top split at these X.
void check_box(const char* what, const std::vector<double>& at) {
  std::vector<gp_Pnt> points;
  for (const double x : at) {
    points.emplace_back(x, 0.0, 20.0);
  }
  check_offset(what, BRepPrimAPI_MakeBox(40.0, 30.0, 20.0).Shape(), points, -2.0, 36.0 * 26.0 * 16.0);
}

// Half a cylinder on the side Y > 0, its top arc split at these degrees.
void check_half_cylinder(const char* what, const std::vector<double>& at) {
  std::vector<gp_Pnt> points;
  for (const double degrees : at) {
    const double a = degrees * kPi / 180.0;
    points.emplace_back(20.0 * std::cos(a), 20.0 * std::sin(a), 20.0);
  }
  // the segment of the circle of radius 18 above Y = 2, 16 tall
  const double segment = 324.0 * std::acos(2.0 / 18.0) - 2.0 * std::sqrt(320.0);
  check_offset(what, BRepPrimAPI_MakeCylinder(20.0, 20.0, kPi).Shape(), points, -2.0, 16.0 * segment);
}

// What BRepOffset_MakeOffset's first step makes, sharp joins:
// the faces' offsets, their sections and the image of each edge.
struct Sections {
  Sections(const TopoDS_Shape& body, double distance)
      : analyse(body, 1.0e-6), found(new BRepAlgo_AsDes()) {
    NCollection_DataMap<TopoDS_Shape, TopoDS_Shape, TopTools_ShapeMapHasher> targets;
    for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
      const TopoDS_Face& face = TopoDS::Face(f.Current());
      offsets.Bind(face, BRepOffset_Offset(face, distance, targets, false, GeomAbs_Intersection));
    }
    NCollection_List<TopoDS_Shape> failed;
    BRepOffset_Inter3d sections(found, TopAbs_IN, 1.0e-6);
    sections.ConnexIntByInt(body, offsets, analyse, extended, images, failed, Message_ProgressRange());
    CHECK(failed.IsEmpty());
  }

  BRepOffset_Analyse analyse;
  occ::handle<BRepAlgo_AsDes> found;
  NCollection_DataMap<TopoDS_Shape, BRepOffset_Offset, TopTools_ShapeMapHasher> offsets;
  NCollection_DataMap<TopoDS_Shape, TopoDS_Shape, TopTools_ShapeMapHasher> extended;
  NCollection_DataMap<TopoDS_Shape, TopoDS_Shape, TopTools_ShapeMapHasher> images;
};

// The images the box's split edge gets from BRepOffset_Inter3d alone
// (BRepOffset_MakeOffset's step, sharp joins, 2 inside): `groups` has a number
// for each of its edges in order from X = 0. Two edges have one image, the same
// edge, where their numbers are the same, and images of their own where not.
void check_images(const char* what, const std::vector<double>& at, const std::vector<int>& groups) {
  std::printf("%s: the images\n", what);
  std::vector<gp_Pnt> points;
  for (const double x : at) {
    points.emplace_back(x, 0.0, 20.0);
  }
  const TopoDS_Shape body = split_at(BRepPrimAPI_MakeBox(40.0, 30.0, 20.0).Shape(), points);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  // the edges along the split one, by their middles
  std::map<double, TopoDS_Shape> along;
  for (TopExp_Explorer e(body, TopAbs_EDGE); e.More(); e.Next()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
    const gp_Pnt first = curve.Value(curve.FirstParameter());
    const gp_Pnt last = curve.Value(curve.LastParameter());
    if (std::abs(first.Y()) + std::abs(last.Y()) + std::abs(first.Z() - 20.0) + std::abs(last.Z() - 20.0) < 1.0e-6) {
      along[0.5 * (first.X() + last.X())] = e.Current();
    }
  }
  CHECK(along.size() == groups.size());

  const Sections made(body, -2.0);
  const auto& images = made.images;

  std::vector<TopoDS_Shape> pieces;
  for (const auto& edge : along) {
    CHECK(images.IsBound(edge.second));
    if (!images.IsBound(edge.second)) {
      return;
    }
    CHECK(port::count_of(images(edge.second), TopAbs_EDGE) == 1);
    const TopExp_Explorer piece(images(edge.second), TopAbs_EDGE);
    if (!piece.More()) {
      return;
    }
    pieces.push_back(piece.Current());
  }
  for (size_t i = 0; i < pieces.size() && i < groups.size(); ++i) {
    for (size_t j = 0; j < i; ++j) {
      const bool shared = pieces[i].IsSame(pieces[j]);
      if (shared != (groups[i] == groups[j])) {
        std::printf("  the edges %d and %d of the row: %s\n", static_cast<int>(j + 1), static_cast<int>(i + 1),
                    shared ? "one image" : "an image each");
      }
      CHECK(shared == (groups[i] == groups[j]));
    }
  }
}

void test_vanishing_edges_share_the_image_beside_them() {
  check_images("one at the end", {33.0, 39.0}, {1, 2, 2});
  check_images("one at the start", {1.0, 7.0}, {1, 1, 2});
  check_images("two at the end", {33.0, 38.5, 39.5}, {1, 2, 2, 2});
  check_images("two at the end, beside the long one", {38.5, 39.5}, {1, 1, 1});
  check_images("one at each end", {1.0, 7.0, 33.0, 39.0}, {1, 1, 2, 3, 3});
  check_images("none, the last 2.01 long", {33.0, 37.99}, {1, 2, 3});
}

// A block 10 tall whose side from (0, 0) to (-40, 10) waves: a Bezier curve
// that rises to 9 and falls to -4 on its way. The section of its offset with
// the floor's crosses that of the next side's, on Y = 2, three times, at
// X = 1.3, -22.1 and -34.5; the corner is the first.
TopoDS_Shape wavy_block() {
  NCollection_Array1<gp_Pnt> poles(1, 4);
  poles(1) = gp_Pnt(0, 0, 0);
  poles(2) = gp_Pnt(-13, 30, 0);
  poles(3) = gp_Pnt(-27, -30, 0);
  poles(4) = gp_Pnt(-40, 10, 0);
  BRepBuilderAPI_MakePolygon rest;
  rest.Add(poles(1));
  rest.Add(gp_Pnt(10, 0, 0));
  rest.Add(gp_Pnt(10, 40, 0));
  rest.Add(gp_Pnt(-40, 40, 0));
  rest.Add(poles(4));
  BRepBuilderAPI_MakeWire outline(rest.Wire());
  const occ::handle<Geom_BezierCurve> wave = new Geom_BezierCurve(poles);
  outline.Add(BRepBuilderAPI_MakeEdge(wave).Edge());
  CHECK(outline.IsDone());
  if (!outline.IsDone()) {
    return TopoDS_Shape();
  }
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(), gp_Vec(0, 0, 10)).Shape();
}

// BRepOffset_Inter2d alone on the wavy block's floor: the image of each of its
// five edges keeps two corners, one per end. A far crossing left on the
// images makes three on two of them.
void test_far_crossings_of_a_wavy_side_are_taken_off() {
  const TopoDS_Shape block = wavy_block();
  CHECK(!block.IsNull());
  if (block.IsNull()) {
    return;
  }
  const Sections made(block, -2.0);
  TopoDS_Face bottom;
  for (TopExp_Explorer f(block, TopAbs_FACE); f.More(); f.Next()) {
    bool is_bottom = true;
    for (TopExp_Explorer v(f.Current(), TopAbs_VERTEX); v.More(); v.Next()) {
      is_bottom = is_bottom && std::abs(BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Z()) < 1.0e-9;
    }
    if (is_bottom) {
      bottom = TopoDS::Face(f.Current());
    }
  }
  CHECK(!bottom.IsNull());
  if (bottom.IsNull()) {
    return;
  }
  const occ::handle<BRepAlgo_AsDes> corners = new BRepAlgo_AsDes();
  NCollection_DataMap<TopoDS_Shape, TopoDS_Shape, TopTools_ShapeMapHasher> extended = made.extended;
  BRepOffset_Offset bottom_offset = made.offsets(bottom);
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> with_vertices;
  BRepAlgo_Image fused;
  NCollection_DataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> crossing;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> to_fuse;
  CHECK(BRepOffset_Inter2d::ConnexIntByInt(bottom, bottom_offset, extended, made.images, made.found, corners, -2.0,
                                           BRep_Tool::Tolerance(bottom), made.analyse, with_vertices, fused, crossing,
                                           to_fuse, Message_ProgressRange()));
  int edges = 0;
  for (TopExp_Explorer e(bottom, TopAbs_EDGE); e.More(); e.Next()) {
    ++edges;
    CHECK(made.images.IsBound(e.Current()));
    if (!made.images.IsBound(e.Current())) {
      continue;
    }
    int kept = 0;
    for (TopExp_Explorer piece(made.images(e.Current()), TopAbs_EDGE); piece.More(); piece.Next()) {
      kept += static_cast<int>(corners->Descendant(piece.Current()).Extent());
    }
    if (kept != 2) {
      std::printf("  an image of the floor's edge %d has %d corners\n", edges, kept);
    }
    CHECK(kept == 2);
  }
  CHECK(edges == 5);
}

// The same block's offset.
void test_wavy_side_crossing_the_next_ones_offset_three_times() {
  const TopoDS_Shape block = wavy_block();
  CHECK(!block.IsNull());
  if (block.IsNull()) {
    return;
  }
  // The inner outline's area, 6 tall: the exact parallel of the curve as
  // 200000 chords, cut at its crossings with Y = 2 and X = -38.
  check_offset("the block with a wavy side", block, {}, -2.0, 6.0 * 1542.2748992);
}

// A quarter of an ellipse (15 by 10) on a cone's flank, turned 270 degrees
// about its axis. The images of the circle between the two turned faces and of
// an end face's edges cross more than once; without the patch a far crossing
// stayed, and the offset came out in two shells, invalid.
void test_turned_body_between_two_end_faces() {
  const gp_Elips ellipse(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, -1, 0), gp_Dir(1, 0, 0)), 15.0, 10.0);
  BRepBuilderAPI_MakePolygon rest;
  rest.Add(gp_Pnt(0, 0, 10));
  rest.Add(gp_Pnt(0, 0, -10));
  rest.Add(gp_Pnt(25, 0, -10));
  rest.Add(gp_Pnt(15, 0, 0));
  BRepBuilderAPI_MakeWire outline(rest.Wire());
  outline.Add(BRepBuilderAPI_MakeEdge(ellipse, 0.0, 0.5 * kPi).Edge());
  CHECK(outline.IsDone());
  if (!outline.IsDone()) {
    return;
  }
  const TopoDS_Shape body = BRepPrimAPI_MakeRevol(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(),
                                                  gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 1.5 * kPi)
                                .Shape();
  // By slices across the axis, each of the radius X: the integral over r of
  // r (3 pi / 2 - 2 asin(d / r)), from sqrt(2) d inwards that of the two end
  // faces' offsets crossing. X is the ellipse's parallel, straight below its
  // end (as the ellipsoid's surface is extended), then the cone's offset.
  // The ellipsoid's offset is an approximation: 1e-5, not 1e-6.
  check_offset("a turned body, 1 inside", body, {}, -1.0, 9306.1144475, port::volume_of, 1.0e-5);
  check_offset("a turned body, 0.5 inside", body, {}, -0.5, 11125.9595002, port::volume_of, 1.0e-5);
  check_offset("a turned body, 2 inside", body, {}, -2.0, 6253.5642805, port::volume_of, 1.0e-5);
}

void test_one_short_edge_vanishes_beside_a_longer_one() {
  check_box("a box's edge split 7 and 1 from its end", {33.0, 39.0});
  check_box("a box's edge split 7 and 1 from its start", {1.0, 7.0});
  check_box("a box's edge split 7 and 1 from both ends", {1.0, 7.0, 33.0, 39.0});
}

void test_edges_in_a_row_vanish() {
  check_box("two edges at the end", {33.0, 38.5, 39.5});
  check_box("three edges at the end", {30.0, 37.0, 38.5, 39.2, 39.6});
  check_box("two edges at the end, beside the long one", {38.5, 39.5});
}

void test_arcs_of_a_rim_vanish() {
  check_half_cylinder("an arc at the rim's start", {3.0, 20.0});
  check_half_cylinder("two arcs at the rim's start", {2.0, 5.0, 20.0});
  check_half_cylinder("an arc at the rim's end", {160.0, 177.0});
}

void test_an_edge_of_a_pocket_vanishes_outside() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(40.0, 30.0, 20.0).Shape();
  const TopoDS_Shape tool = BRepPrimAPI_MakeBox(gp_Pnt(10, 10, 12), gp_Pnt(30, 20, 25)).Shape();
  BRepAlgoAPI_Cut cut(box, tool);
  CHECK(cut.IsDone() && !cut.HasErrors());
  if (cut.IsDone() && !cut.HasErrors()) {
    check_offset("an edge of a pocket's floor", cut.Shape(), {gp_Pnt(29, 10, 12), gp_Pnt(24, 10, 12)}, 2.0,
                 44.0 * 34.0 * 24.0 - 16.0 * 6.0 * 8.0);
  }
}

void test_split_just_inside_and_outside_the_offset() {
  check_box("the last edge 1.99 long", {33.0, 38.01});
  check_box("the last edge 2.01 long", {33.0, 37.99});
}

void test_two_edges_built_as_before() {
  check_box("a box's edge split 1 from its end", {39.0});
  check_box("a box's edge split in its middle", {20.0});
}

} // namespace

MITCAD_PORT_TEST("6531", test_vanishing_edges_share_the_image_beside_them);
MITCAD_PORT_TEST("6531", test_far_crossings_of_a_wavy_side_are_taken_off);
MITCAD_PORT_TEST("6531", test_wavy_side_crossing_the_next_ones_offset_three_times);
MITCAD_PORT_TEST("6531", test_turned_body_between_two_end_faces);
MITCAD_PORT_TEST("6531", test_one_short_edge_vanishes_beside_a_longer_one);
MITCAD_PORT_TEST("6531", test_edges_in_a_row_vanish);
MITCAD_PORT_TEST("6531", test_arcs_of_a_rim_vanish);
MITCAD_PORT_TEST("6531", test_an_edge_of_a_pocket_vanishes_outside);
MITCAD_PORT_TEST("6531", test_split_just_inside_and_outside_the_offset);
MITCAD_PORT_TEST("6531", test_two_edges_built_as_before);
