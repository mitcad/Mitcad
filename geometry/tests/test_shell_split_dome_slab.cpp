// SPDX-License-Identifier: MIT
// Shell and Offset Face on a revolved dome cut to a slab (mitcad#4498,
// GitHub mitcad/Mitcad#1574).
//
// The body: a profile in the y-z plane (a cylinder's side of radius 21.2
// from z = 0 to 24.8, a quarter circle round (0, 0, 24.8) up to the axis)
// revolved a whole turn about z, kept where |y| <= 10, x <= 12.8 and
// z >= 5. Its dome face holds the sphere's pole and the piece of its seam
// (at +y) from the pole down to the cut at y = 10, which is split where
// the seam ends on it; the dome meets the cylinder tangentially at z = 24.8.
// The geometry kernel's offset of the body has to move that pole and seam
// with the dome. The dome turned on its sphere (its pole and seam off the
// face) is offset as a plain face.
//
// Checked, against the exact volumes (the sections across z integrated):
//   - the dome holds the pole or the seam (the case is still the case);
//   - Shell with the faces at x = 12.8 and z = 5 removed, 3 mm inside,
//     sharp: one valid solid of the body's volume less the cavity's (the
//     cylinder and dome of radius 18.2, |y| <= 7, open at both removed
//     faces), the openings clear, the walls 3 mm;
//   - Offset Face of the dome by +1 and -1 with Tangent Chain (the cylinder
//     moves with it): one valid solid of the exact volume, the dome's name
//     on a sphere of the moved radius.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Sphere.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kRadius = 21.2;
constexpr double kShoulder = 24.8;
constexpr double kFloor = 5.0;
constexpr double kCut = 12.8;
constexpr double kHalf = 10.0;
constexpr double kWall = 3.0;
// Volumes within a thousandth of a cubic millimetre.
constexpr double kVolume = 1.0e-3;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

int solids_of(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

// The integral of sqrt(rho^2 - t^2) from 0 to y (0 <= y <= rho).
double segment(double rho, double y) {
  return 0.5 * (y * std::sqrt(std::max(0.0, rho * rho - y * y)) + rho * rho * std::asin(std::min(1.0, y / rho)));
}

// The area of {|y| <= half, x <= cut, x^2 + y^2 <= rho^2}, cut >= 0.
double section(double rho, double half, double cut) {
  if (!(rho > 0.0)) {
    return 0.0;
  }
  const double c = std::min(half, rho);
  const double left = 2.0 * segment(rho, c);
  if (rho <= cut) {
    return 2.0 * left;
  }
  const double yb = std::sqrt(rho * rho - cut * cut);
  const double right = yb >= c ? 2.0 * cut * c : 2.0 * cut * yb + 2.0 * (segment(rho, c) - segment(rho, yb));
  return left + right;
}

// The volume of the slab |y| <= half, x <= kCut, z >= kFloor of a cylinder
// of radius rc up to kShoulder with a hemisphere of radius rs on it
// (Simpson's rule between the heights where the section changes shape).
double slab_volume(double rc, double rs, double half) {
  std::vector<double> kinks = {0.0, rs};
  for (const double r : {half, kCut, std::hypot(half, kCut)}) {
    if (r < rs) {
      kinks.push_back(std::sqrt(rs * rs - r * r));
    }
  }
  std::sort(kinks.begin(), kinks.end());
  double dome = 0.0;
  for (std::size_t k = 0; k + 1 < kinks.size(); ++k) {
    const double a = kinks[k];
    const double b = kinks[k + 1];
    if (!(b > a)) {
      continue;
    }
    constexpr int n = 4000;
    const double h = (b - a) / n;
    double sum = 0.0;
    for (int i = 0; i <= n; ++i) {
      const double t = a + i * h;
      const double weight = (i == 0 || i == n) ? 1.0 : (i % 2 == 1 ? 4.0 : 2.0);
      sum += weight * section(std::sqrt(std::max(0.0, rs * rs - t * t)), half, kCut);
    }
    dome += sum * h / 3.0;
  }
  return (kShoulder - kFloor) * section(rc, half, kCut) + dome;
}

// The body, its faces named f0, f1, ... in their order.
ShapePtr split_dome_slab() {
  const gp_Pnt origin(0.0, 0.0, 0.0);
  const gp_Pnt foot(0.0, kRadius, 0.0);
  const gp_Pnt shoulder(0.0, kRadius, kShoulder);
  const double diagonal = kRadius / std::sqrt(2.0);
  const gp_Pnt middle(0.0, diagonal, kShoulder + diagonal);
  const gp_Pnt pole(0.0, 0.0, kShoulder + kRadius);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(origin, foot).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(foot, shoulder).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(shoulder, middle, pole).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(pole, origin).Edge());
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  BRepPrimAPI_MakeRevol revolve(profile, gp_Ax1(origin, gp_Dir(0.0, 0.0, 1.0)));
  const TopoDS_Shape turned = revolve.Shape();
  const TopoDS_Shape box =
      BRepPrimAPI_MakeBox(gp_Pnt(-30.0, -kHalf, kFloor), gp_Pnt(kCut, kHalf, 60.0)).Shape();
  BRepAlgoAPI_Common common(turned, box);
  if (!common.IsDone()) {
    return nullptr;
  }
  TopoDS_Shape solid;
  for (TopExp_Explorer it(common.Shape(), TopAbs_SOLID); it.More(); it.Next()) {
    solid = it.Current();
    break;
  }
  if (solid.IsNull()) {
    return nullptr;
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(solid, TopAbs_FACE, faces);
  std::vector<Shape::NamedFace> named;
  for (int i = 1; i <= faces.Extent(); ++i) {
    named.push_back({faces(i), {"f" + std::to_string(i - 1)}});
  }
  return std::make_shared<Shape>(solid, named);
}

// The plane faces at x = kCut and z = kFloor, and the dome.
struct Faces {
  std::vector<std::string> removed;
  std::string dome;
  bool dome_has_pole_or_seam = false;
};

Faces faces_of(const Shape& body) {
  Faces out;
  for (int i = 0; i < body.face_count(); ++i) {
    const TopoDS_Face& face = body.face(i);
    const BRepAdaptor_Surface surface(face, false);
    if (surface.GetType() == GeomAbs_Plane) {
      const gp_Pln plane = surface.Plane();
      const gp_Dir axis = plane.Axis().Direction();
      const gp_Pnt at = plane.Location();
      if ((std::abs(std::abs(axis.X()) - 1.0) < 1e-9 && std::abs(at.X() - kCut) < 1e-6) ||
          (std::abs(std::abs(axis.Z()) - 1.0) < 1e-9 && std::abs(at.Z() - kFloor) < 1e-6)) {
        out.removed.push_back("f" + std::to_string(i));
      }
    } else if (surface.GetType() == GeomAbs_Sphere) {
      out.dome = "f" + std::to_string(i);
      for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
        out.dome_has_pole_or_seam =
            out.dome_has_pole_or_seam || BRep_Tool::Degenerated(edge) || BRep_Tool::IsClosed(edge, face);
      }
    }
  }
  return out;
}

void test_split_dome_slab_body() {
  const ShapePtr body = split_dome_slab();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  CHECK(std::abs(volume_of(body->occt()) - slab_volume(kRadius, kRadius, kHalf)) < kVolume);
  const Faces faces = faces_of(*body);
  CHECK(faces.removed.size() == 2);
  CHECK(!faces.dome.empty());
  CHECK(faces.dome_has_pole_or_seam);
}

void test_split_dome_slab_shell() {
  const ShapePtr body = split_dome_slab();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const Faces faces = faces_of(*body);
  CHECK(faces.removed.size() == 2);
  ShellSpec spec;
  spec.faces = faces.removed;
  spec.inside = kWall;
  spec.tangent_chain = true;
  spec.rounded = false;
  ShapePtr result;
  try {
    result = shell("F14", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "shell failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(solids_of(wall) == 1);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  const double exact = slab_volume(kRadius, kRadius, kHalf) - slab_volume(kRadius - kWall, kRadius - kWall, kHalf - kWall);
  std::printf("shell: volume %.6f, exact %.6f\n", volume_of(wall), exact);
  CHECK(std::abs(volume_of(wall) - exact) < kVolume);
  // The openings clear: under the cut and the floor, the cavity.
  CHECK(!in_solid(wall, gp_Pnt(kCut - 0.5, 0.0, 20.0)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, kFloor + 0.5)));
  CHECK(!in_solid(wall, gp_Pnt(-10.0, 0.0, kFloor + 0.5)));
  // The walls 3 mm: under the pole, beside the slab's sides, in the
  // cylinder's side.
  const double top = kShoulder + kRadius;
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.0, top - 0.5 * kWall)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, top - kWall - 0.5)));
  CHECK(in_solid(wall, gp_Pnt(0.0, kHalf - 0.5 * kWall, 20.0)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, kHalf - kWall - 0.5, 20.0)));
  CHECK(in_solid(wall, gp_Pnt(-(kRadius - 0.5 * kWall), 0.0, 15.0)));
  CHECK(!in_solid(wall, gp_Pnt(-(kRadius - kWall - 0.5), 0.0, 15.0)));
}

void test_split_dome_slab_offset() {
  const ShapePtr body = split_dome_slab();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const Faces faces = faces_of(*body);
  CHECK(!faces.dome.empty());
  if (faces.dome.empty()) {
    return;
  }
  // Tangent Chain on (the cylinder moves with the dome) and off (the dome
  // alone, the cylinder kept: the tangent edge becomes a step; the slab's
  // planes trim the moved dome, which came out as a whole half ball before,
  // mitcad#4498).
  const std::pair<bool, double> cases[] = {{true, 1.0}, {true, -1.0}, {false, 1.0}, {false, -1.0}};
  for (const auto& [chain, distance] : cases) {
    ShapePtr result;
    try {
      result = offset_faces("F15", *body, {faces.dome}, distance, chain);
    } catch (const std::exception& error) {
      std::fprintf(stderr, "offset by %g (chain %d) failed: %s\n", distance, chain ? 1 : 0, error.what());
      CHECK(false);
      continue;
    }
    CHECK(result != nullptr);
    if (!result) {
      continue;
    }
    CHECK(solids_of(result->occt()) == 1);
    CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
    const double exact = slab_volume(chain ? kRadius + distance : kRadius, kRadius + distance, kHalf);
    std::printf("offset by %g (chain %d): volume %.6f, exact %.6f\n", distance, chain ? 1 : 0,
                volume_of(result->occt()), exact);
    CHECK(std::abs(volume_of(result->occt()) - exact) < kVolume);
    const std::vector<int> domes = result->find_faces(faces.dome);
    CHECK(!domes.empty());
    for (const int f : domes) {
      const BRepAdaptor_Surface surface(result->face(f), false);
      CHECK(surface.GetType() == GeomAbs_Sphere);
      if (surface.GetType() == GeomAbs_Sphere) {
        CHECK(std::abs(surface.Sphere().Radius() - (kRadius + distance)) < 1e-6);
      }
    }
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_split_dome_slab) {
  test::guarded("test_split_dome_slab_body", test::test_split_dome_slab_body);
  test::guarded("test_split_dome_slab_shell", test::test_split_dome_slab_shell);
  test::guarded("test_split_dome_slab_offset", test::test_split_dome_slab_offset);
  if (test::failures == 0) {
    std::puts("test_shell_split_dome_slab: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
