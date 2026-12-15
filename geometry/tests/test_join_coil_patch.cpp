// SPDX-License-Identifier: MIT
// Pieces on one cylinder of which one winds round the axis, tiling a patch
// of it that does not close round the axis, are one face after the join of
// faces on one surface (mitcad#4692): a square coil's groove cut into a
// rod, its sides on the cylinders of radius 7.75 and 10.75, then a pocket
// of the ring between those radii over part of a turn, where the groove
// crosses it once. On each radius the groove's side (a face of three turns)
// runs into the pocket's wall, and the bodies stored in files have them as
// one face that is not closed round the axis. The face merge after a
// boolean leaves faces winding round their axis apart (a thread's turns),
// and the join of a band (mitcad#4611, geometry.join_coil_band) needs the
// pieces' outer loops to go round the axis; here none does, and the face is
// made anew from them without a seam (detail::join_same_surfaces,
// joined_bands in geometry/src/face_join.cpp).
//
// The rod: radius 12.5, z = 0 to 12. The groove: a square of side 3
// outside the diameter 15.5, 6 turns of pitch 5 from z = -10 up (as
// geometry.coil_exact_sides). The pocket: the ring from 7.75 to 10.75
// inside a box 5 wide along the x axis, from 0.8 below the groove's
// crossing of the x axis to 0.8 above it (the next crossings 2 away, the
// groove rising at most 0.27 over the box's angles).

#include <cmath>
#include <cstdio>
#include <memory>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>

#include "../src/face_join.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kInner = 7.75;  // the groove's inner side
constexpr double kOuter = 10.75; // the groove's bottom (outer side)
constexpr double kRod = 12.5;
constexpr double kHeight = 12.0;
constexpr double kMargin = 0.8; // the pocket past the groove's crossing

bool valid(const Shape& shape) { return BRepCheck_Analyzer(shape.occt()).IsValid(); }

// Whether the face is closed round its surface: an edge of it is its seam.
bool closed_round(const TopoDS_Face& face) {
  for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
    if (BRep_Tool::IsClosed(TopoDS::Edge(x.Current()), face)) {
      return true;
    }
  }
  return false;
}

// How many turns of its surface's parameters a face spans.
double turns_of(const TopoDS_Face& face) {
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  return (u1 - u0) / (2.0 * kPi);
}

double face_area(const TopoDS_Face& face) {
  GProp_GProps area;
  BRepGProp::SurfaceProperties(face, area);
  return area.Mass();
}

// The faces on the cylinder of `radius` about the z axis (exact cylinders),
// each printed under `label`.
std::vector<int> on_radius(const Shape& shape, double radius, const char* label) {
  std::vector<int> found;
  for (int i = 0; i < shape.face_count(); ++i) {
    const TopoDS_Face& face = shape.face(i);
    const BRepAdaptor_Surface surface(face, false);
    if (surface.GetType() != GeomAbs_Cylinder) {
      continue;
    }
    const gp_Cylinder cylinder = surface.Cylinder();
    if (std::abs(cylinder.Radius() - radius) > 1e-6 || !cylinder.Axis().Direction().IsParallel(gp::DZ(), 1e-9) ||
        gp_Lin(gp::OZ()).Distance(cylinder.Location()) > 1e-6) {
      continue;
    }
    found.push_back(i);
    std::printf("%s: radius %.2f, face %d, %.4f turns of parameters, %s, area %.6f\n", label, radius, i,
                turns_of(face), closed_round(face) ? "closed" : "open", face_area(face));
  }
  return found;
}

double area_of(const Shape& shape, const std::vector<int>& faces) {
  double area = 0.0;
  for (const int f : faces) {
    area += face_area(shape.face(f));
  }
  return area;
}

// Whether a face among `faces` winds round the axis: a turn or more of
// parameters without a seam.
bool one_winds(const Shape& shape, const std::vector<int>& faces) {
  for (const int f : faces) {
    if (turns_of(shape.face(f)) > 1.0 - 1e-6 && !closed_round(shape.face(f))) {
      return true;
    }
  }
  return false;
}

bool has_name_from(const Shape& shape, int face, const std::string& prefix) {
  for (const std::string& name : shape.face_names(face)) {
    if (name.rfind(prefix, 0) == 0) {
      return true;
    }
  }
  return false;
}

CoilSpec groove() {
  CoilSpec spec;
  spec.feature = "F3";
  spec.frame.origin = gp_Pnt(0, 0, -10);
  spec.diameter = 2 * kInner;
  spec.revolutions = 6;
  spec.pitch = 5;
  spec.size = 3;
  spec.section = CoilSection::Square;
  spec.position = CoilPosition::Outside;
  return spec;
}

ShapePtr cylinder(const std::string& feature, double z, double radius, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.frame.origin = gp_Pnt(0, 0, z);
  spec.kind = PrimitiveKind::Cylinder;
  spec.a = radius;
  spec.c = height;
  return primitive(spec);
}

ShapePtr box(const std::string& feature, const gp_Pnt& corner, double a, double b, double c) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.frame.origin = corner;
  spec.kind = PrimitiveKind::Box;
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return primitive(spec);
}

ShapePtr operated(BooleanOp op, const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(op, {&target}, tool);
  CHECK(result.pieces.size() == 1);
  return result.pieces.empty() ? nullptr : result.pieces.front().shape;
}

// The groove's crossing of the x axis inside the rod: the heights between
// which the point at the groove's middle radius on the x axis is outside
// the grooved rod, the first such run lying 1.5 or more inside the rod's
// ends (one does: they come every 5). Nothing where none is found.
std::optional<std::pair<double, double>> crossing(const Shape& grooved) {
  const double radius = 0.5 * (kInner + kOuter);
  std::optional<double> from;
  for (int i = 1; i < 600; ++i) {
    const double z = 0.02 * i;
    BRepClass3d_SolidClassifier classifier(grooved.occt(), gp_Pnt(radius, 0, z), 1e-7);
    const bool out = classifier.State() == TopAbs_OUT;
    if (out && !from) {
      from = z;
    } else if (!out && from) {
      if (*from >= 1.5 && z <= kHeight - 1.5) {
        return std::make_pair(*from, z);
      }
      from.reset();
    }
  }
  return std::nullopt;
}

struct Pocketed {
  ShapePtr grooved; // the rod with the groove
  ShapePtr pocket;  // the pocket's tool
};

Pocketed grooved_and_pocket() {
  Pocketed made;
  const ShapePtr rod = cylinder("F1", 0, kRod, kHeight);
  made.grooved = rod ? operated(BooleanOp::Cut, *rod, *coil(groove())) : nullptr;
  if (!made.grooved) {
    return made;
  }
  CHECK(valid(*made.grooved));
  const std::optional<std::pair<double, double>> at = crossing(*made.grooved);
  CHECK(at.has_value());
  if (!at) {
    return made;
  }
  std::printf("the groove crosses the x axis from z = %.2f to %.2f\n", at->first, at->second);
  CHECK_NEAR_TOL(at->second - at->first, 3.0, 0.05);
  const double z0 = at->first - kMargin;
  const double height = at->second - at->first + 2 * kMargin;
  const ShapePtr outer = cylinder("F4", z0, kOuter, height);
  const ShapePtr width = box("F5", gp_Pnt(0, -2.5, z0 - 1), kRod + 1, 5, height + 2);
  const ShapePtr sector = outer && width ? operated(BooleanOp::Intersect, *outer, *width) : nullptr;
  const ShapePtr inner = cylinder("F6", z0 - 1, kInner, height + 2);
  made.pocket = sector && inner ? operated(BooleanOp::Cut, *sector, *inner) : nullptr;
  return made;
}

// The pocket cut by OCCT's boolean alone leaves each radius in pieces, one
// of them winding round the axis; the join makes each one face that is not
// closed round the axis, with the pieces' area, the body valid and its
// volume as it was.
void test_join_makes_each_patch_one_face() {
  const Pocketed made = grooved_and_pocket();
  if (!made.grooved || !made.pocket) {
    CHECK(made.grooved && made.pocket);
    return;
  }
  BRepAlgoAPI_Cut raw(made.grooved->occt(), made.pocket->occt());
  CHECK(raw.IsDone());
  if (!raw.IsDone()) {
    return;
  }
  const ShapePtr pieces = std::make_shared<Shape>(raw.Shape());
  CHECK(valid(*pieces));
  std::printf("raw cut: %d faces\n", pieces->face_count());
  const ShapePtr joined = detail::join_same_surfaces(pieces);
  CHECK(joined != nullptr);
  if (!joined) {
    return;
  }
  CHECK(valid(*joined));
  CHECK_NEAR_TOL(volume(*joined), volume(*pieces), 1e-9);
  CHECK(volume(*joined) < volume(*made.grooved) - 1.0);
  std::printf("joined: %d faces\n", joined->face_count());
  for (const double radius : {kOuter, kInner}) {
    const std::vector<int> before = on_radius(*pieces, radius, "raw cut");
    CHECK(before.size() > 1);
    CHECK(one_winds(*pieces, before));
    const double area = area_of(*pieces, before);
    const std::vector<int> after = on_radius(*joined, radius, "joined");
    CHECK(after.size() == 1);
    if (after.size() == 1) {
      const TopoDS_Face& face = joined->face(after.front());
      CHECK(!closed_round(face));
      CHECK(turns_of(face) > 1.0);
      CHECK_NEAR_TOL(face_area(face), area, 1e-6 * area);
    }
  }
}

// Through the boolean (whose result is joined so): one face on each radius,
// holding the names of the groove's side and of the pocket's wall.
void test_pocketed_has_one_face_on_each_radius() {
  const Pocketed made = grooved_and_pocket();
  if (!made.grooved || !made.pocket) {
    CHECK(made.grooved && made.pocket);
    return;
  }
  const ShapePtr pocketed = operated(BooleanOp::Cut, *made.grooved, *made.pocket);
  if (!pocketed) {
    return;
  }
  CHECK(valid(*pocketed));
  // (Each radius with the groove's side and the pocket's wall on it.)
  struct Radius {
    double radius;
    const char* side;
    const char* wall;
  };
  const Radius radii[] = {{kOuter, "F3:side3", "F4:"}, {kInner, "F3:side1", "F6:"}};
  for (const auto& [radius, side, wall] : radii) {
    const std::vector<int> faces = on_radius(*pocketed, radius, "pocketed");
    CHECK(faces.size() == 1);
    if (faces.size() == 1) {
      const int face = faces.front();
      CHECK(!closed_round(pocketed->face(face)));
      CHECK(has_name_from(*pocketed, face, side));
      CHECK(has_name_from(*pocketed, face, wall));
    }
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(join_coil_patch) {
  test::guarded("test_join_makes_each_patch_one_face", test::test_join_makes_each_patch_one_face);
  test::guarded("test_pocketed_has_one_face_on_each_radius", test::test_pocketed_has_one_face_on_each_radius);
  if (test::failures == 0) {
    std::puts("test_join_coil_patch: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
