// SPDX-License-Identifier: MIT
// An extrusion started on a wall, joined within an importer's tolerance
// (mitcad#5072). A reported enclosure's extrusion stands in the corner of a
// wall and a side block: its side lies on the block's face, its start face
// on the wall 3.9e-7 mm off it (the replay's wall and the file's sketch
// plane differ by that noise). The exact join merged the side with the
// block's face but kept the start face and the whole wall inside the body,
// 3.9e-7 mm apart, where the file's wall loses the start face's area; the
// history then took the item's result as not the file's. Within the
// tolerance the join takes the two faces in: no two planar faces of the
// result lie on each other, and the volume is the parts' added up.
//
// The bodies as in the design, rebuilt here: the target a wall (x -120 to
// 120, y -30 to -20.25, z -260 to 0) with a side block on it (x -120 to
// -109, y -20.25 to 19.75); the tool (x -109 to -5.5, y from 3.9e-7 above
// the wall to -0.25, z -254 to -171).
//
// The same tool turned by 2e-8 rad about its corner edge on the wall (the
// start face's far end 2.1e-6 mm farther off the wall): a sketch solved
// within the file's noise leaves its plane that much out of the wall's,
// and the slit is taken in all the same. And a tool of an outline 0.9 mm
// wide, as the design's is, turned the same way: its start face is a ring
// whose middle lies in the hole.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepGProp.hxx>
#include <BRepGProp_Face.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepTools.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"

using namespace mitcad::geometry;

namespace {

// The import's geometric tolerance (mitcad#224).
constexpr double kWithin = 0.01;

// How far the tool's start face lies off the wall.
constexpr double kOff = 3.9e-7;

// The turned tool's angle to the wall (radians).
constexpr double kTilt = 2.0e-8;

double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// The pairs of planar faces of `shape` that lie on each other: outward
// normals opposite (within 1e-5 rad), planes within 1e-5 mm, overlapping
// by more than 1e-3 mm across.
int faces_on_each_other(const TopoDS_Shape& shape) {
  struct Planar {
    gp_Pnt point;
    gp_Vec normal;
    Bnd_Box box;
  };
  std::vector<Planar> planar;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Plane) {
      continue;
    }
    double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
    BRepTools::UVBounds(face, u1, u2, v1, v2);
    Planar entry;
    BRepGProp_Face(face).Normal(0.5 * (u1 + u2), 0.5 * (v1 + v2), entry.point, entry.normal);
    if (entry.normal.Magnitude() < 1.0e-12) {
      continue;
    }
    entry.normal.Normalize();
    BRepBndLib::Add(face, entry.box);
    planar.push_back(entry);
  }
  int pairs = 0;
  for (std::size_t i = 0; i < planar.size(); ++i) {
    for (std::size_t j = i + 1; j < planar.size(); ++j) {
      const Planar& a = planar[i];
      const Planar& b = planar[j];
      if (a.normal.Dot(b.normal) > 0.0 || a.normal.Crossed(b.normal).Magnitude() > 1.0e-5 ||
          std::abs(gp_Vec(a.point, b.point).Dot(a.normal)) > 1.0e-5) {
        continue;
      }
      double a_min[3], a_max[3], b_min[3], b_max[3];
      a.box.Get(a_min[0], a_min[1], a_min[2], a_max[0], a_max[1], a_max[2]);
      b.box.Get(b_min[0], b_min[1], b_min[2], b_max[0], b_max[1], b_max[2]);
      int across = 0;
      for (int k = 0; k < 3; ++k) {
        if (std::min(a_max[k], b_max[k]) - std::max(a_min[k], b_min[k]) > 1.0e-3) {
          ++across;
        }
      }
      if (across >= 2) {
        ++pairs;
      }
    }
  }
  return pairs;
}

// `shape` with each face named `prefix`:f<k>.
ShapePtr named(const TopoDS_Shape& shape, const char* prefix) {
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    names.push_back({it.Current(), {std::string(prefix) + ":f" + std::to_string(k++)}});
  }
  return std::make_shared<Shape>(shape, names);
}

// The wall with the side block on it.
ShapePtr target() {
  const TopoDS_Shape wall = BRepPrimAPI_MakeBox(gp_Pnt(-120.0, -30.0, -260.0), gp_Pnt(120.0, -20.25, 0.0)).Shape();
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-120.0, -20.25, -260.0), gp_Pnt(-109.0, 19.75, 0.0)).Shape();
  BRepAlgoAPI_Fuse fused(wall, block);
  CHECK(fused.IsDone());
  ShapeUpgrade_UnifySameDomain unify(fused.Shape());
  unify.Build();
  return named(unify.Shape(), "T");
}

// The extrusion in the corner, its start face kOff off the wall, turned by
// `tilt` about its corner edge on the wall (away from the wall); with
// `ring`, of an outline 0.9 mm wide (the box with its inside taken out
// along y), as the design's is: its start face's middle and every point of
// a 4 x 4 grid over it lie in the hole.
ShapePtr tool(double tilt = 0.0, bool ring = false) {
  TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-109.0, -20.25 + kOff, -254.0), gp_Pnt(-5.5, -0.25, -171.0)).Shape();
  if (ring) {
    const TopoDS_Shape inside =
        BRepPrimAPI_MakeBox(gp_Pnt(-108.1, -21.0, -253.1), gp_Pnt(-6.4, 1.0, -171.9)).Shape();
    BRepAlgoAPI_Cut cut(box, inside);
    CHECK(cut.IsDone());
    box = cut.Shape();
  }
  if (tilt == 0.0) {
    return named(box, "S");
  }
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(-109.0, -20.25 + kOff, 0.0), gp_Dir(0.0, 0.0, 1.0)), tilt);
  BRepBuilderAPI_Transform turned(box, turn, true);
  CHECK(turned.IsDone());
  return named(turned.Shape(), "S");
}

// The one piece of the join of `added` with `body` within `within`, or
// none.
ShapePtr joined(const ShapePtr& body, const ShapePtr& added, double within) {
  const BooleanResult result = boolean(BooleanOp::Join, {body.get()}, *added, within);
  std::printf("start face on wall join: within %g mm: %zu pieces\n", within, result.pieces.size());
  CHECK(result.pieces.size() == 1);
  CHECK(!result.touched.empty() && result.touched.front());
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

void test_start_face_on_a_wall_is_taken_in() {
  const ShapePtr body = target();
  const ShapePtr added = tool();
  const ShapePtr exact = joined(body, added, 0.0);
  const ShapePtr within = joined(body, added, kWithin);
  if (!exact || !within) {
    return;
  }
  const double parts = volume(body->occt()) + volume(added->occt());
  std::printf("start face on wall join: exact %d faces (%d pairs on each other, volume %.6f), within %g mm %d "
              "faces (%d pairs, volume %.6f), the parts' volume %.6f\n",
              exact->face_count(), faces_on_each_other(exact->occt()), volume(exact->occt()), kWithin,
              within->face_count(), faces_on_each_other(within->occt()), volume(within->occt()), parts);
  // No face of the result lies on another; the join holds the parts'
  // material (the gap of 3.9e-7 mm under the start face is 0.0034 mm³).
  CHECK(faces_on_each_other(within->occt()) == 0);
  CHECK(within->face_count() <= exact->face_count());
  CHECK_NEAR_TOL(volume(within->occt()), parts, 0.01);
}

// The tool turned by kTilt: only the join within the tolerance is made
// (the exact one of faces 4e-7 mm into each other is not what is tested).
void test_start_face_turned_off_a_wall_is_taken_in() {
  const ShapePtr body = target();
  const ShapePtr added = tool(kTilt);
  const ShapePtr within = joined(body, added, kWithin);
  if (!within) {
    return;
  }
  const double parts = volume(body->occt()) + volume(added->occt());
  std::printf("start face turned on wall join: within %g mm %d faces (%d pairs on each other, volume %.6f), the "
              "parts' volume %.6f\n",
              kWithin, within->face_count(), faces_on_each_other(within->occt()), volume(within->occt()), parts);
  CHECK(faces_on_each_other(within->occt()) == 0);
  CHECK_NEAR_TOL(volume(within->occt()), parts, 0.01);
}

// The tool of a narrow outline, turned by kTilt: its start face, a ring
// 0.9 mm wide, has no point at its middle or on a 4 x 4 grid; the slit is
// found from points just inside its edges.
void test_ring_start_face_on_a_wall_is_taken_in() {
  const ShapePtr body = target();
  const ShapePtr added = tool(kTilt, true);
  const ShapePtr within = joined(body, added, kWithin);
  if (!within) {
    return;
  }
  const double parts = volume(body->occt()) + volume(added->occt());
  std::printf("ring start face on wall join: within %g mm %d faces (%d pairs on each other, volume %.6f), the "
              "parts' volume %.6f\n",
              kWithin, within->face_count(), faces_on_each_other(within->occt()), volume(within->occt()), parts);
  CHECK(faces_on_each_other(within->occt()) == 0);
  CHECK_NEAR_TOL(volume(within->occt()), parts, 0.01);
}

} // namespace

MITCAD_BUNDLED_TEST(start_face_on_wall_join) {
  test::guarded("test_start_face_on_a_wall_is_taken_in", test_start_face_on_a_wall_is_taken_in);
  test::guarded("test_start_face_turned_off_a_wall_is_taken_in", test_start_face_turned_off_a_wall_is_taken_in);
  test::guarded("test_ring_start_face_on_a_wall_is_taken_in", test_ring_start_face_on_a_wall_is_taken_in);
  return test::failures == 0 ? 0 : 1;
}
