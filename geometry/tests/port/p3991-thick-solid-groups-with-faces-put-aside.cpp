// SPDX-License-Identifier: MIT
// Port patch 3991 (mitcad#2968, follow-up mitcad#3991): the thick solid's
// faces put aside (BRepOffset_MakeOffset::AddFaceApart), removed as closing
// faces are but no caps.
//
// Where the faces left of a body fall apart into groups once the removed
// faces are gone (blind holes cut into the removed top), MitCad's Shell
// builds each group's wall on its own, the faces of the other groups put
// aside. Without the patch those faces were caps: a cap no face left meets
// gave an image of its own, and the edges between a real cap and it were
// taken into the real cap's image, so the block's wall got a hole in its
// end where a hole's rim crossed it, and the hole's wall, meeting the top
// past the top's own bounds, found no section there: neither was done.
//
// A block 60 x 40 x 25 with a blind hole 4.8 across, 12.5 deep, its side
// 0.00001 from the block's side (the rim crossing the block's wall end),
// walls 2, the top removed: the block's group (the hole's faces put aside)
// is the open box of walls 2, 60 * 40 * 25 - 56 * 36 * 23 = 13 632 mm3; the
// hole's group (the block's sides and bottom put aside) the tube round it,
// pi (4.4^2 - 2.4^2) 12.5 + pi 4.4^2 2 mm3. The same with the hole in the
// middle of the top (its rim inside the top), and a block 2400 x 1600 x
// 1000 with three such holes 160 across, 400 deep, 240 apart, walls 80, the
// holes' walls reaching past the block's side (the hole's group meets the
// top past the top's edge): the open box 3 840 000 000 - 2240 * 1440 * 920,
// each hole's wall pi (160^2 - 80^2) 400 + pi 160^2 80. Each valid, one
// solid, within 1e-6 of its volume.

#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <string>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepGProp.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <GProp_GProps.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

using test::kPi;

// A block (corner, sizes) less blind holes of `radius` and `depth` from its
// top at the given (x, y): its one solid.
TopoDS_Shape block_with_holes(const gp_Pnt& corner, double dx, double dy, double dz, double radius, double depth,
                              const std::vector<std::pair<double, double>>& holes) {
  TopoDS_Shape body = BRepPrimAPI_MakeBox(corner, dx, dy, dz).Shape();
  const double top = corner.Z() + dz;
  for (const auto& [x, y] : holes) {
    const TopoDS_Shape hole =
        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, top - depth), gp::DZ()), radius, depth).Shape();
    BRepAlgoAPI_Cut cut(body, hole);
    CHECK(cut.IsDone());
    body = cut.Shape();
  }
  const TopExp_Explorer solid(body, TopAbs_SOLID);
  return solid.More() ? solid.Current() : body;
}

// The centre of a face's area.
gp_Pnt middle_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.CentreOfMass();
}

// The wall of `body`, `wall` thick inside, the faces `removed` open and
// `apart` put aside; a null shape when it is not done.
TopoDS_Shape wall_of(const char* what, const TopoDS_Shape& body, double wall,
                     const std::vector<TopoDS_Face>& removed, const std::vector<TopoDS_Face>& apart) {
  BRepOffset_MakeOffset maker;
  try {
    OCC_CATCH_SIGNALS
    maker.Initialize(body, -wall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    for (const TopoDS_Face& face : removed) {
      maker.AddFace(face);
    }
    for (const TopoDS_Face& face : apart) {
      maker.AddFaceApart(face);
    }
    maker.MakeThickSolid();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: %s\n", what, failure.what());
    return TopoDS_Shape();
  }
  if (!maker.IsDone()) {
    std::fprintf(stderr, "%s: not done (error %d)\n", what, static_cast<int>(maker.Error()));
    return TopoDS_Shape();
  }
  return maker.Shape();
}

void check_wall(const char* what, const TopoDS_Shape& wall, double expected) {
  CHECK(!wall.IsNull());
  if (wall.IsNull()) {
    return;
  }
  const double volume = std::abs(port::volume_of(wall));
  std::printf("%s: %.4f mm3 (expected %.4f), %d faces\n", what, volume, expected, port::count_of(wall, TopAbs_FACE));
  CHECK(port::valid(wall));
  CHECK(port::count_of(wall, TopAbs_SOLID) == 1);
  CHECK(std::abs(volume - expected) <= 1e-6 * expected);
}

// The faces of the block (sides and bottom), of the holes (their middle
// within half the radius of a hole's axis, no deeper than the hole), and
// its top at `top`.
struct Faces {
  std::vector<TopoDS_Face> top;
  std::vector<TopoDS_Face> block;
  std::vector<std::vector<TopoDS_Face>> holes;
};

Faces faces_of(const TopoDS_Shape& body, double top, double radius, double depth,
               const std::vector<std::pair<double, double>>& holes) {
  Faces faces;
  faces.holes.resize(holes.size());
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face face = TopoDS::Face(it.Current());
    const gp_Pnt m = middle_of(face);
    if (std::abs(m.Z() - top) < 1e-6) {
      faces.top.push_back(face);
      continue;
    }
    bool hole = false;
    for (std::size_t h = 0; h < holes.size(); ++h) {
      if (m.Z() > top - depth - 1e-6 &&
          std::hypot(m.X() - holes[h].first, m.Y() - holes[h].second) < radius * 0.5) {
        faces.holes[h].push_back(face);
        hole = true;
      }
    }
    if (!hole) {
      faces.block.push_back(face);
    }
  }
  return faces;
}

void test_block_and_hole_walls_built_apart() {
  for (const double x : {27.59999, 0.0}) {
    const std::vector<std::pair<double, double>> holes{{x, 0.0}};
    const TopoDS_Shape body = block_with_holes(gp_Pnt(-30.0, -20.0, 0.0), 60.0, 40.0, 25.0, 2.4, 12.5, holes);
    const Faces faces = faces_of(body, 25.0, 2.4, 12.5, holes);
    CHECK(faces.top.size() == 1);
    CHECK(faces.block.size() == 5);
    CHECK(faces.holes.front().size() == 2);
    const std::string at = " (the hole at x " + std::to_string(x) + ")";
    check_wall(("the block's walls" + at).c_str(),
               wall_of("the block's walls", body, 2.0, faces.top, faces.holes.front()), 13632.0);
    check_wall(("the hole's wall" + at).c_str(), wall_of("the hole's wall", body, 2.0, faces.top, faces.block),
               kPi * (4.4 * 4.4 - 2.4 * 2.4) * 12.5 + kPi * 4.4 * 4.4 * 2.0);
  }
}

void test_three_holes_reaching_past_the_side() {
  const std::vector<std::pair<double, double>> holes{{-1040.0, -240.0}, {-1040.0, 0.0}, {-1040.0, 240.0}};
  const TopoDS_Shape body = block_with_holes(gp_Pnt(-1200.0, -800.0, 0.0), 2400.0, 1600.0, 1000.0, 80.0, 400.0, holes);
  const Faces faces = faces_of(body, 1000.0, 80.0, 400.0, holes);
  CHECK(faces.top.size() == 1);
  CHECK(faces.block.size() == 5);
  std::vector<TopoDS_Face> all_holes;
  for (const std::vector<TopoDS_Face>& hole : faces.holes) {
    CHECK(hole.size() == 2);
    all_holes.insert(all_holes.end(), hole.begin(), hole.end());
  }
  check_wall("the block's walls", wall_of("the block's walls", body, 80.0, faces.top, all_holes),
             2400.0 * 1600.0 * 1000.0 - 2240.0 * 1440.0 * 920.0);
  for (std::size_t h = 0; h < holes.size(); ++h) {
    std::vector<TopoDS_Face> apart = faces.block;
    for (std::size_t other = 0; other < holes.size(); ++other) {
      if (other != h) {
        apart.insert(apart.end(), faces.holes[other].begin(), faces.holes[other].end());
      }
    }
    check_wall("a hole's wall", wall_of("a hole's wall", body, 80.0, faces.top, apart),
               kPi * (160.0 * 160.0 - 80.0 * 80.0) * 400.0 + kPi * 160.0 * 160.0 * 80.0);
  }
}

// The faces of a body split at the height `top` of its removed face: the
// face there (the removed face), those whose middle lies above it and those
// below.
struct Split {
  std::vector<TopoDS_Face> removed;
  std::vector<TopoDS_Face> above;
  std::vector<TopoDS_Face> below;
};

Split split_at(const TopoDS_Shape& body, double top) {
  Split split;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face face = TopoDS::Face(it.Current());
    const double z = middle_of(face).Z();
    if (std::abs(z - top) < 1e-6) {
      split.removed.push_back(face);
    } else if (z > top) {
      split.above.push_back(face);
    } else {
      split.below.push_back(face);
    }
  }
  return split;
}

// The one solid of a fuse.
TopoDS_Shape fused(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Fuse fuse(a, b);
  CHECK(fuse.IsDone());
  const TopExp_Explorer solid(fuse.Shape(), TopAbs_SOLID);
  return solid.More() ? solid.Current() : fuse.Shape();
}

// A boss standing on a removed face (mitcad#3991): the boss's faces are a
// group of their own, its rim a hole of the removed face, concave between
// that face and the boss. The boss's wall (the other faces put aside) ends
// on the removed face's plane inside the rim, on the other side of the rim
// from the removed face: before, the offsets of the boss's faces were cut
// on the removed face's side (the pin's inner side unbounded), and the end
// inside the rim was not built: not done.
//
// A block 60 x 40 x 25 with a pin 4.8 across, 10 tall on its top, beside
// its side and in the middle, walls 2, the top removed: the pin's wall
// pi (2.4^2 10 - 0.4^2 8); the block's (the pin's faces put aside) the open
// box, 13 632. A square boss 10 x 8, 5 tall: 10 * 8 * 5 - 6 * 4 * 3.
void test_pin_walls_end_inside_the_rim() {
  for (const double x : {27.59999, 0.0}) {
    const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-30.0, -20.0, 0.0), 60.0, 40.0, 25.0).Shape();
    const TopoDS_Shape pin = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, 0.0, 25.0), gp::DZ()), 2.4, 10.0).Shape();
    const TopoDS_Shape body = fused(block, pin);
    const Split faces = split_at(body, 25.0);
    CHECK(faces.removed.size() == 1);
    CHECK(faces.above.size() == 2);
    CHECK(faces.below.size() == 5);
    const std::string at = " (the pin at x " + std::to_string(x) + ")";
    check_wall(("the pin's wall" + at).c_str(), wall_of("the pin's wall", body, 2.0, faces.removed, faces.below),
               kPi * (2.4 * 2.4 * 10.0 - 0.4 * 0.4 * 8.0));
    check_wall(("the block's walls beside a pin" + at).c_str(),
               wall_of("the block's walls", body, 2.0, faces.removed, faces.above), 13632.0);
  }
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-30.0, -20.0, 0.0), 60.0, 40.0, 25.0).Shape();
  const TopoDS_Shape boss = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -4.0, 25.0), 10.0, 8.0, 5.0).Shape();
  const TopoDS_Shape body = fused(block, boss);
  const Split faces = split_at(body, 25.0);
  CHECK(faces.removed.size() == 1);
  CHECK(faces.above.size() == 5);
  check_wall("a square boss's wall", wall_of("a square boss's wall", body, 2.0, faces.removed, faces.below),
             10.0 * 8.0 * 5.0 - 6.0 * 4.0 * 3.0);
}

// The upper half of a torus 3000 across its centre circle, tube 800 across,
// with a boss 96 across, 96 tall, hanging from its flat face 0.0001 inside
// the face's outer edge (the stress corpus's item), walls 40, the flat face
// removed: the boss's wall pi (48^2 96 - 8^2 56) (the torus's faces put
// aside) and the half torus's pi^2 1500 (400^2 - 360^2) (the boss's faces
// put aside).
void test_boss_under_a_half_torus() {
  const TopoDS_Shape ring = BRepPrimAPI_MakeTorus(1500.0, 400.0).Shape();
  const TopoDS_Shape lower = BRepPrimAPI_MakeBox(gp_Pnt(-1901.0, -1901.0, -401.0), 3802.0, 3802.0, 401.0).Shape();
  BRepAlgoAPI_Cut cut(ring, lower);
  CHECK(cut.IsDone());
  const TopoDS_Shape boss =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(1851.9999, 0.0, -96.0), gp::DZ()), 48.0, 96.0).Shape();
  const TopoDS_Shape body = fused(cut.Shape(), boss);
  const Split faces = split_at(body, 0.0);
  CHECK(faces.removed.size() == 1);
  CHECK(!faces.above.empty());
  CHECK(faces.below.size() == 2);
  check_wall("the boss's wall under the half torus",
             wall_of("the boss's wall", body, 40.0, faces.removed, faces.above),
             kPi * (48.0 * 48.0 * 96.0 - 8.0 * 8.0 * 56.0));
  check_wall("the half torus's wall beside the boss",
             wall_of("the half torus's wall", body, 40.0, faces.removed, faces.below),
             kPi * kPi * 1500.0 * (400.0 * 400.0 - 360.0 * 360.0));
}

// A notch across the edge of the removed top beside holes put aside
// (mitcad#4139, the stress corpus's "holes and a notch" items): a cap with
// edges toward faces put aside was met by the offsets on its surface
// enlarged past all its bounds, so the section of the notched side's offset
// ran on across the notch instead of stopping where the outline turns, the
// cap's image closed on its own and the thick solid was not done. Now only
// the cap's wires holding such edges (the holes' rims) are left out; its
// outer bound stays.
//
// A block 60 x 40 x 25, holes 4 across, 10 deep at x -26, y -6 0 6, a notch
// 4.8 x 4.8, 12.5 deep, centred on the top's edge at y 20, walls 2: the
// block's group (the holes' faces put aside) is the notched open box, the
// body (60 * 40 * 25 - 4.8 * 2.4 * 12.5) less the void inside it
// (56 * 36 * 23 less the notch grown by 2 there, 8.8 * 2.4 * 14.5); each
// hole's group (the block's faces and the other holes' put aside) the tube
// round it, pi (4^2 - 2^2) 10 + pi 4^2 2.
void test_notch_across_the_edge_beside_holes_apart() {
  const std::vector<std::pair<double, double>> holes{{-26.0, -6.0}, {-26.0, 0.0}, {-26.0, 6.0}};
  const TopoDS_Shape holed = block_with_holes(gp_Pnt(-30.0, -20.0, 0.0), 60.0, 40.0, 25.0, 2.0, 10.0, holes);
  const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(-2.4, 17.6, 12.5), 4.8, 4.8, 12.5).Shape();
  BRepAlgoAPI_Cut cut(holed, notch);
  CHECK(cut.IsDone());
  const TopExp_Explorer solid(cut.Shape(), TopAbs_SOLID);
  const TopoDS_Shape body = solid.More() ? solid.Current() : cut.Shape();
  const Faces faces = faces_of(body, 25.0, 2.0, 10.0, holes);
  CHECK(faces.top.size() == 1);
  CHECK(faces.block.size() == 9);
  std::vector<TopoDS_Face> all_holes;
  for (const std::vector<TopoDS_Face>& hole : faces.holes) {
    CHECK(hole.size() == 2);
    all_holes.insert(all_holes.end(), hole.begin(), hole.end());
  }
  check_wall("the notched block's walls", wall_of("the notched block's walls", body, 2.0, faces.top, all_holes),
             (60.0 * 40.0 * 25.0 - 4.8 * 2.4 * 12.5) - (56.0 * 36.0 * 23.0 - 8.8 * 2.4 * 14.5));
  for (std::size_t h = 0; h < holes.size(); ++h) {
    std::vector<TopoDS_Face> apart = faces.block;
    for (std::size_t other = 0; other < holes.size(); ++other) {
      if (other != h) {
        apart.insert(apart.end(), faces.holes[other].begin(), faces.holes[other].end());
      }
    }
    check_wall("a hole's wall beside the notch", wall_of("a hole's wall", body, 2.0, faces.top, apart),
               kPi * (4.0 * 4.0 - 2.0 * 2.0) * 10.0 + kPi * 4.0 * 4.0 * 2.0);
  }
}

} // namespace

MITCAD_PORT_TEST("3991", test_block_and_hole_walls_built_apart);
MITCAD_PORT_TEST("3991", test_three_holes_reaching_past_the_side);
MITCAD_PORT_TEST("3991", test_pin_walls_end_inside_the_rim);
MITCAD_PORT_TEST("3991", test_boss_under_a_half_torus);
MITCAD_PORT_TEST("3991", test_notch_across_the_edge_beside_holes_apart);
