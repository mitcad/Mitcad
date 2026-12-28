// SPDX-License-Identifier: MIT
// A groove's floor narrower than the ball, rounded in one face from tip to
// tip, and the groove's outline rounded along it in one face (mitcad#6284).
//
// A handle (a cylinder of radius 8, z 1 to 30) with a crescent groove cut
// down to z = 5: the inside of a circle of radius 5.5 whose centre lies 12
// from the axis, its floor a lens at most 1.5 wide. The floor's edge with
// the groove's wall rounded with 2: the ball rolls on the floor's outer
// rim, and past the groove's lips on until it touches the handle's side.
// The geometry kernel makes that in three pieces, the rounding between the
// lips and one past each (port patch 4776). They came out on surfaces of
// other forms (rational and quasi-angular sections), the middle one's
// running on past the lips, so that they stayed three faces where the
// bodies the files store have one. With port patch 6284 the three surfaces
// go on from one another, and the join takes them as one face: at a lip
// the wall and the handle's side meet, but the rounding runs beside the
// side on both pieces already and is only cut by it there, so its contact
// does not pass onto another face (mitcad#4542).
//
// Then the groove's outline on the handle's side (both lips, the rim and
// the edge from each end of the rim up to a lip) rounded with 0.8: along
// the rim it is one face, where it was one per piece it passed.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/analysis/common.hpp"
#include "mitcad/analysis/properties.hpp"
#include "mitcad/geometry/dressup.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The volume within the edges' curves in space (OCCT's adaptive integral
// with port patch 2284). At the pinched tips, where the rounding runs out
// along the handle's side, the edges' curves on the two faces lie up to
// 0.0018 mm (the edges' tolerance) off their curve in space, differently
// from platform to platform. An integral over the faces alone leaves out the
// strip between them, which counts by its distance from the point it is
// taken about: the floored body read 0.013 mm3 less on Windows than on
// Linux where the groove was made upwards (mitcad#6493).
// Patch 2284 adds that strip.
double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props, 1e-9, true);
  return props.Mass();
}

// The integral over the faces alone, about a point on the handle's axis: how
// far it moves with the point tells how far the faces' own curves are from
// closing the body. Printed only.
double faces_volume_about(const Shape& shape, double z) {
  std::vector<TopoDS_Face> faces;
  for (TopExp_Explorer f(shape.occt(), TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back(TopoDS::Face(f.Current()));
  }
  return mitcad::analysis::faces_volume(faces, gp_Pnt(0.0, 0.0, z)).Mass();
}

// The volume within the edges' curves, printed beside the one over the faces.
double measured(const char* which, const char* what, const Shape& shape) {
  const double volume = volume_of(shape);
  std::printf("%s: %s: volume %.6f within the edges' curves; over the faces alone %.6f, about z = 5 %.6f, "
              "about z = 105 %.6f\n",
              which, what, volume, mitcad::analysis::physical_properties(shape.occt()).volume,
              faces_volume_about(shape, 5.0), faces_volume_about(shape, 105.0));
  return volume;
}

bool one_valid_solid(const Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer solid(shape.occt(), TopAbs_SOLID); solid.More(); solid.Next()) {
    ++solids;
  }
  return solids == 1 && BRepCheck_Analyzer(shape.occt()).IsValid();
}

// The handle with its groove, the groove's cylinder with its axis up or
// down (a cut extruded down from the top makes it so), its faces N1, N2...
ShapePtr handle(bool downwards) {
  const gp_Dir up(0.0, 0.0, 1.0);
  const TopoDS_Shape body = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 1.0), up), 8.0, 29.0).Shape();
  const gp_Ax2 axis = downwards ? gp_Ax2(gp_Pnt(0.0, 12.0, 40.0), up.Reversed(), gp_Dir(-1.0, 0.0, 0.0))
                                : gp_Ax2(gp_Pnt(0.0, 12.0, 5.0), up, gp_Dir(1.0, 0.0, 0.0));
  const TopoDS_Shape cut = BRepAlgoAPI_Cut(body, BRepPrimAPI_MakeCylinder(axis, 5.5, 35.0).Shape()).Shape();
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(cut, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(cut, faces);
}

gp_Pnt middle_of(const Shape& shape, int edge) {
  const BRepAdaptor_Curve curve(shape.edge(edge));
  return curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
}

// The faces with a name that starts with `prefix`.
std::vector<int> faces_named(const Shape& shape, const std::string& prefix) {
  std::vector<int> found;
  for (int f = 0; f < shape.face_count(); ++f) {
    const NameList& names = shape.face_names(f);
    if (std::any_of(names.begin(), names.end(),
                    [&prefix](const std::string& n) { return n.compare(0, prefix.size(), prefix) == 0; })) {
      found.push_back(f);
    }
  }
  return found;
}

// The edges of the handle's side (radius 8) that bound the groove: all of
// them but the seam and the bottom's and the top's circles.
std::vector<std::string> outline_of(const Shape& shape) {
  std::vector<std::string> names;
  for (int f = 0; f < shape.face_count(); ++f) {
    const BRepAdaptor_Surface surface(shape.face(f), false);
    if (surface.GetType() != GeomAbs_Cylinder || std::abs(surface.Cylinder().Radius() - 8.0) > 1e-9) {
      continue;
    }
    for (TopExp_Explorer x(shape.face(f), TopAbs_EDGE); x.More(); x.Next()) {
      const int e = shape.edge_index(x.Current());
      const gp_Pnt middle = middle_of(shape, e);
      // (The groove opens towards +y, between x = -5 and 5; the seam and the
      // circles' other parts lie elsewhere.)
      if (middle.Y() < 5.5 || middle.Z() < 4.0 || middle.Z() > 29.9) {
        continue;
      }
      const std::string& name = shape.edge_name(e);
      if (std::find(names.begin(), names.end(), name) == names.end()) {
        names.push_back(name);
      }
    }
  }
  return names;
}

void test_groove(bool downwards) {
  const char* which = downwards ? "the groove made downwards" : "the groove made upwards";
  const ShapePtr body = handle(downwards);
  CHECK(one_valid_solid(*body));
  int floor_edge = -1;
  for (int e = 0; e < body->edge_count(); ++e) {
    if (middle_of(*body, e).Distance(gp_Pnt(0.0, 6.5, 5.0)) < 1e-4) {
      floor_edge = e;
    }
  }
  CHECK(floor_edge >= 0);
  if (floor_edge < 0) {
    return;
  }
  const ShapePtr floored = fillet("F2", *body, std::vector<std::string>{body->edge_name(floor_edge)}, 2.0);
  CHECK(floored != nullptr);
  if (floored == nullptr) {
    return;
  }
  const std::vector<int> floor = faces_named(*floored, "F2:fillet(");
  std::printf("%s: the floor's rounding in %d faces, %d faces in all\n", which, static_cast<int>(floor.size()),
              floored->face_count());
  const double with_floor = measured(which, "the floor rounded", *floored);
  CHECK(one_valid_solid(*floored));
  // The exact volume, by sections of the rolled ball (geometry.port.4776).
  // With a fixed number of points along a joint at the rounding's tips it was
  // 0.0145 off, and 0.0016 with none there (mitcad#6854).
  CHECK(std::abs(with_floor - 5680.955452) < 1e-3);
  // The side, the bottom, the top, the wall and the floor's rounding.
  CHECK(floor.size() == 1);
  CHECK(floored->face_count() == 5);

  const std::vector<std::string> outline = outline_of(*floored);
  std::printf("%s: %d edges of the outline\n", which, static_cast<int>(outline.size()));
  // Both lips, an edge from each end of the rim up to a lip, and the rim
  // (one edge, or one per piece the rounding was walked in).
  CHECK(outline.size() >= 5 && outline.size() <= 7);
  const ShapePtr rounded = fillet("F3", *floored, outline, 0.8);
  CHECK(rounded != nullptr);
  if (rounded == nullptr) {
    return;
  }
  const std::vector<int> made = faces_named(*rounded, "F3:");
  std::printf("%s: the outline's rounding in %d faces, %d faces in all\n", which, static_cast<int>(made.size()),
              rounded->face_count());
  const double with_outline = measured(which, "the outline rounded", *rounded);
  CHECK(one_valid_solid(*rounded));
  // One along each lip and one along the floor's rounding from lip to lip
  // (five on the floor's three pieces, 14 faces in all).
  CHECK(made.size() == 3);
  CHECK(rounded->face_count() == 8);
  // (1.4144 to 1.4160 in OCCT alone, the integration over the rounding's
  // pinched places at the rim's ends included.)
  const double removed = with_floor - with_outline;
  std::printf("%s: %.5f mm3 removed\n", which, removed);
  CHECK(std::abs(removed - 1.415) < 0.005);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_groove_floor_one_face) {
  test::test_groove(false);
  return test::failures == 0 ? 0 : 1;
}
