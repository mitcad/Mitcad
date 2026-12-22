// SPDX-License-Identifier: MIT
// A body in the orientation cube's place (mitcad#5825, view/CubeBody.hpp):
// - nearestCubeTarget: each of the 26 directions gives its own part, a
//   direction near one gives that one, a null direction V3d_Xpos;
// - cubeBodyMesh on an asymmetric box placed away from the origin: centred
//   (its extent symmetric about the origin), fitted (no corner farther than
//   1, one at 1), undistorted (its area the box's, scaled), outwards, every
//   one of the 26 parts present, each triangle given the part nearest the
//   direction to its middle, and the box itself left without meshes;
// - a concave body (an L of two boxes): outwards, regions only where it has
//   surface (its middle lies outside it), the
//   triangles of the inner corner given the part of their direction from
//   the middle, not of their face's normal;
// - a shape without faces, and a null one: nothing (the standard cube).
#include "UnitTests.hpp"

#include <array>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Tool.hxx>
#include <Poly_Triangulation.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_XYZ.hxx>

#include "view/CubeBody.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* message, int line) {
  if (!condition) {
    std::fprintf(stderr, "cube_body.cpp:%d: check failed: %s\n", line, message);
    ++failures;
  }
}

#define CHECK(condition, message) check((condition), (message), __LINE__)

using namespace mitcad;

bool hasMeshes(const TopoDS_Shape& shape) {
  for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
    TopLoc_Location location;
    if (!BRep_Tool::Triangulation(TopoDS::Face(faces.Current()), location).IsNull()) {
      return true;
    }
  }
  return false;
}

double area(const CubeBodyMesh& mesh) {
  double sum = 0.0;
  for (const CubeBodyTriangle& t : mesh.triangles) {
    sum += 0.5 * (t.corners[1] - t.corners[0]).Crossed(t.corners[2] - t.corners[0]).Modulus();
  }
  return sum;
}

// Six times the volume the triangles enclose: positive when they face out.
double volume(const CubeBodyMesh& mesh) {
  double sum = 0.0;
  for (const CubeBodyTriangle& t : mesh.triangles) {
    sum += t.corners[0].Dot(t.corners[1].Crossed(t.corners[2]));
  }
  return sum;
}

gp_XYZ middleOf(const CubeBodyTriangle& t) { return (t.corners[0] + t.corners[1] + t.corners[2]) / 3.0; }

void checkFitted(const CubeBodyMesh& mesh, int line) {
  gp_XYZ low(1e9, 1e9, 1e9);
  gp_XYZ high(-1e9, -1e9, -1e9);
  double farthest = 0.0;
  bool targetsMatch = true;
  bool normalsUnit = true;
  for (const CubeBodyTriangle& t : mesh.triangles) {
    for (const gp_XYZ& c : t.corners) {
      low.SetCoord(std::fmin(low.X(), c.X()), std::fmin(low.Y(), c.Y()), std::fmin(low.Z(), c.Z()));
      high.SetCoord(std::fmax(high.X(), c.X()), std::fmax(high.Y(), c.Y()), std::fmax(high.Z(), c.Z()));
      farthest = std::fmax(farthest, c.Modulus());
    }
    targetsMatch = targetsMatch && t.target == nearestCubeTarget(middleOf(t));
    normalsUnit = normalsUnit && std::fabs(t.normal.Modulus() - 1.0) < 1e-9;
  }
  check((low + high).Modulus() < 1e-6, "centred: the extent symmetric about the middle", line);
  check(farthest <= 1.0 + 1e-9, "fitted: no corner outside the unit sphere", line);
  check(farthest > 1.0 - 1e-9, "fitted: the farthest corner on the unit sphere", line);
  check(targetsMatch, "each triangle given the part nearest the direction to its middle", line);
  check(normalsUnit, "unit normals", line);
  check(volume(mesh) > 0.0, "the triangles face outwards", line);
}

} // namespace

int cubeBodyTests() {
  failures = 0;

  // The 26 directions.
  for (int part = V3d_Xpos; part <= int(V3d_XnegYnegZneg); ++part) {
    const auto target = static_cast<V3d_TypeOfOrientation>(part);
    const gp_XYZ direction = cubeTargetDirection(target);
    CHECK(std::fabs(direction.Modulus() - 1.0) < 1e-12, "a part's direction is a unit vector");
    CHECK(nearestCubeTarget(direction) == target, "a part's own direction gives the part");
    CHECK(nearestCubeTarget(direction * 37.0) == target, "the length does not matter");
  }
  CHECK(nearestCubeTarget(gp_XYZ(1.0, 0.1, -0.05)) == V3d_Xpos, "near +X: the right face");
  CHECK(nearestCubeTarget(gp_XYZ(1.0, -0.9, 0.05)) == V3d_XposYneg, "near (1, -1, 0): that edge");
  CHECK(nearestCubeTarget(gp_XYZ(-0.9, 1.0, 1.1)) == V3d_XnegYposZpos, "near (-1, 1, 1): that corner");
  CHECK(nearestCubeTarget(gp_XYZ(0.0, 0.0, 0.0)) == V3d_Xpos, "a null direction: V3d_Xpos");
  CHECK(cubeTargetDirection(V3d_Yneg).IsEqual(gp_XYZ(0.0, -1.0, 0.0), 1e-12), "V3d_Yneg is -Y (the front)");

  // An asymmetric box away from the origin.
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(100.0, 50.0, -20.0), 40.0, 20.0, 10.0).Shape();
  CHECK(!hasMeshes(box), "the box starts without meshes");
  const CubeBodyMesh boxMesh = cubeBodyMesh(box);
  CHECK(!boxMesh.empty(), "the box gives triangles");
  CHECK(!hasMeshes(box), "the box itself is left without meshes (a copy is meshed)");
  checkFitted(boxMesh, __LINE__);
  CHECK(boxMesh.targetCount() == 26, "every face, edge and corner of the cube has a region on the box");
  // Scaled, not distorted: the box's area over the square of its half
  // diagonal (the farthest corner from its middle).
  const double halfDiagonal = std::sqrt(20.0 * 20.0 + 10.0 * 10.0 + 5.0 * 5.0);
  const double expected = 2.0 * (40.0 * 20.0 + 40.0 * 10.0 + 20.0 * 10.0) / (halfDiagonal * halfDiagonal);
  CHECK(std::fabs(area(boxMesh) - expected) < 1e-6 * expected, "the box's area, scaled: no distortion");
  // The long side lies along X: the right and left faces' regions are the
  // box's ends, the top's region the larger part of its top.
  CHECK(boxMesh.trianglesOf(V3d_Zpos) > 0 && boxMesh.trianglesOf(V3d_Xpos) > 0, "top and right regions");

  // A concave body: an L of two boxes, off the origin.
  const TopoDS_Shape foot = BRepPrimAPI_MakeBox(gp_Pnt(-30.0, 10.0, 5.0), 60.0, 20.0, 10.0).Shape();
  const TopoDS_Shape leg = BRepPrimAPI_MakeBox(gp_Pnt(-30.0, 10.0, 5.0), 10.0, 20.0, 50.0).Shape();
  BRepAlgoAPI_Fuse fuse(foot, leg);
  CHECK(fuse.IsDone(), "the L is made");
  if (fuse.IsDone()) {
    const TopoDS_Shape ell = fuse.Shape();
    const CubeBodyMesh ellMesh = cubeBodyMesh(ell);
    CHECK(!ellMesh.empty(), "the L gives triangles");
    checkFitted(ellMesh, __LINE__);
    // Not every direction: the L's middle lies outside it, and no part of
    // it lies up, right and back from there (a direction without surface
    // has no region; the body's other regions still turn).
    CHECK(ellMesh.targetCount() >= 6 && ellMesh.targetCount() < 26, "the L's regions: only where it has surface");
    // The inner faces (the foot's top beside the leg faces +Z, the leg's
    // right side faces +X): by direction from the middle, not by normal.
    bool innerByDirection = false;
    for (const CubeBodyTriangle& t : ellMesh.triangles) {
      if (t.normal.IsEqual(gp_XYZ(1.0, 0.0, 0.0), 1e-9) && middleOf(t).X() < 0.0) {
        innerByDirection = innerByDirection || t.target != V3d_Xpos;
      }
    }
    CHECK(innerByDirection, "a concave face's region follows its direction from the middle");
  }

  // Nothing to draw: the standard cube.
  CHECK(cubeBodyMesh(TopoDS_Shape()).empty(), "a null shape gives nothing");
  const TopoDS_Shape edge = BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(10.0, 0.0, 0.0)).Shape();
  CHECK(cubeBodyMesh(edge).empty(), "a shape without faces gives nothing");
  CHECK(cubeBodyMeshOf({}).empty(), "no triangles give nothing");
  const std::vector<std::array<gp_XYZ, 3>> degenerate{
      {gp_XYZ(1.0, 1.0, 1.0), gp_XYZ(1.0, 1.0, 1.0), gp_XYZ(1.0, 1.0, 1.0)}};
  CHECK(cubeBodyMeshOf(degenerate).empty(), "a point gives nothing");
  return failures;
}
MITCAD_UNIT_TEST(cubeBodyTests);
