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
// - the box as a body of a turned and moved component (mitcad#5886): its
//   extent and every region as on the same box as the design shows it, its
//   right region on its own front side; a translation alone changes
//   nothing; an oblique turn still fitted, a mirror still outwards;
// - a shape without faces, and a null one: nothing (the standard cube);
// - every triangle names the face of the shape it lies on, through the cuts
//   at the regions' borders, on the box, the L and the turned box
//   (mitcad#6379);
// - a body in one colour with one face in its own: that colour on exactly
//   that face's triangles; a face with the body's colour makes no group of
//   its own, no appearance is the default look;
// - the copy kept for every design (view/CubeBodyKeep.hpp): written and read
//   back the same triangles, targets, faces, colours and origin; damaged
//   bytes give nothing; kept, it is there after a start, told once for
//   several changes, and gone after clear.
#include "UnitTests.hpp"

#include <array>
#include <cmath>
#include <cstdio>
#include <memory>
#include <optional>
#include <vector>

#include <QByteArray>
#include <QColor>
#include <QFile>
#include <QObject>
#include <QString>
#include <QTemporaryDir>
#include <QtGlobal>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Poly_Triangulation.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "view/CubeBody.hpp"
#include "view/CubeBodyKeep.hpp"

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

// The area of one target's region.
double regionArea(const CubeBodyMesh& mesh, V3d_TypeOfOrientation target) {
  double sum = 0.0;
  for (const CubeBodyTriangle& t : mesh.triangles) {
    if (t.target == target) {
      sum += 0.5 * (t.corners[1] - t.corners[0]).Crossed(t.corners[2] - t.corners[0]).Modulus();
    }
  }
  return sum;
}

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
  // (Its unit is the half diagonal, some 20 mm: 1e-7 of it is over 1e-6 mm.)
  check(farthest <= 1.0 + 1e-7, "fitted: no corner outside the unit sphere", line);
  check(farthest > 1.0 - 1e-7, "fitted: the farthest corner on the unit sphere", line);
  check(targetsMatch, "each triangle given the part nearest the direction to its middle", line);
  check(normalsUnit, "unit normals", line);
  check(volume(mesh) > 0.0, "the triangles face outwards", line);
}

// Every triangle's face (mitcad#6379), by geometry::Shape's face numbers:
// the triangle's middle, put back into the shape's coordinates (`middle` and
// `radius` as the fit took them, the placement's turn undone), lies in that
// planar face's plane and the normals are parallel; every face has
// triangles.
void checkFaces(const TopoDS_Shape& shape, const CubeBodyMesh& mesh, const gp_XYZ& middle, double radius,
                const gp_Trsf& turn, int line) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(shape, TopAbs_FACE, faces);
  std::vector<bool> seen(static_cast<std::size_t>(faces.Extent()), false);
  const gp_Trsf back = turn.Inverted();
  bool known = true;
  bool onFace = true;
  for (const CubeBodyTriangle& t : mesh.triangles) {
    if (t.face < 0 || t.face >= faces.Extent()) {
      known = false;
      continue;
    }
    seen[static_cast<std::size_t>(t.face)] = true;
    const BRepAdaptor_Surface surface(TopoDS::Face(faces.FindKey(t.face + 1)));
    const gp_Pnt at(gp_Pnt(middleOf(t) * radius).Transformed(back).XYZ() + middle);
    const gp_Dir normal = gp_Dir(t.normal).Transformed(back);
    onFace = onFace && surface.GetType() == GeomAbs_Plane && surface.Plane().Distance(at) < 1e-6 &&
             surface.Plane().Axis().Direction().IsParallel(normal, 1e-6);
  }
  bool all = true;
  for (const bool face : seen) {
    all = all && face;
  }
  check(known, "every triangle names a face of the shape", line);
  check(onFace, "every triangle lies on the face it names", line);
  check(all, "every face has triangles", line);
}

// To the last bit: the file holds whole doubles. Not gp_XYZ::IsEqual, which
// wants a difference below its tolerance, so that 0 equals nothing.
bool sameNumbers(const gp_XYZ& a, const gp_XYZ& b) { return a.X() == b.X() && a.Y() == b.Y() && a.Z() == b.Z(); }

bool sameTriangles(const CubeBodyMesh& a, const CubeBodyMesh& b) {
  if (a.triangles.size() != b.triangles.size()) {
    return false;
  }
  for (std::size_t i = 0; i < a.triangles.size(); ++i) {
    const CubeBodyTriangle& x = a.triangles[i];
    const CubeBodyTriangle& y = b.triangles[i];
    for (std::size_t k = 0; k < x.corners.size(); ++k) {
      if (!sameNumbers(x.corners[k], y.corners[k])) {
        return false;
      }
    }
    if (!sameNumbers(x.normal, y.normal) || x.target != y.target || x.face != y.face) {
      return false;
    }
  }
  return true;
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
  const gp_XYZ boxMiddle(120.0, 60.0, -15.0);
  checkFaces(box, boxMesh, boxMiddle, halfDiagonal, gp_Trsf(), __LINE__);
  // The regions go by the direction from the middle: with the long side
  // along X the right region is most of the box's end, the top region a
  // small part around the top's middle (about a tenth of it).
  CHECK(regionArea(boxMesh, V3d_Xpos) > 5.0 * regionArea(boxMesh, V3d_Zpos),
        "the right region much larger than the top one");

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
    checkFaces(ell, ellMesh, gp_XYZ(0.0, 20.0, 30.0), std::sqrt(30.0 * 30.0 + 10.0 * 10.0 + 25.0 * 25.0), gp_Trsf(),
               __LINE__);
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

  // A body of a turned component (mitcad#5886): the box above in its
  // component's coordinates, the component turned 90° about Z and moved.
  // In the corner it lies as the design shows it, the same box with its long
  // side along Y, so that each of its regions lies where the standard
  // cube's part of that direction does.
  {
    gp_Trsf turn;
    constexpr double kQuarterTurn = 1.5707963267948966;
    turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), kQuarterTurn);
    gp_Trsf move;
    move.SetTranslation(gp_Vec(5.0, -300.0, 7.0));
    const gp_Trsf placement = move * turn;
    const CubeBodyMesh turned = cubeBodyMesh(box, placement);
    CHECK(!turned.empty(), "the turned component's box gives triangles");
    checkFitted(turned, __LINE__);
    checkFaces(box, turned, boxMiddle, halfDiagonal, turn, __LINE__);
    CHECK(!hasMeshes(box), "the box itself is left without meshes (turned)");
    const TopoDS_Shape shown = BRepPrimAPI_MakeBox(gp_Pnt(-7.0, 3.0, 1.0), 20.0, 40.0, 10.0).Shape();
    const CubeBodyMesh designAxes = cubeBodyMesh(shown);
    const gp_XYZ reach = turned.halfExtent();
    CHECK(reach.IsEqual(designAxes.halfExtent(), 1e-7), "turned: its extent along the design's axes");
    CHECK(reach.Y() > 1.9 * reach.X() && reach.X() > 1.9 * reach.Z(), "turned: its long side along Y");
    CHECK(boxMesh.halfExtent().X() > 1.9 * boxMesh.halfExtent().Y(), "not turned: its long side along X");
    for (int part = V3d_Xpos; part <= int(V3d_XnegYnegZneg); ++part) {
      const auto target = static_cast<V3d_TypeOfOrientation>(part);
      const double got = regionArea(turned, target);
      const double wanted = regionArea(designAxes, target);
      CHECK(std::fabs(got - wanted) <= 0.02 + 0.05 * std::fmax(got, wanted),
            "turned: each region as large as on the box as the design shows it");
    }
    // Its right region on the side the design shows facing right (the box's
    // own -Y side, near the middle: a small region), its back region on the
    // box's own +X end; unturned, the right region would be that end.
    const auto similar = [](double a, double b) { return std::fabs(a - b) <= 0.02 + 0.05 * std::fmax(a, b); };
    CHECK(similar(regionArea(turned, V3d_Xpos), regionArea(boxMesh, V3d_Yneg)), "turned: right is its own front side");
    CHECK(similar(regionArea(turned, V3d_Ypos), regionArea(boxMesh, V3d_Xpos)), "turned: back is its own right end");
    CHECK(regionArea(turned, V3d_Xpos) < 0.6 * regionArea(boxMesh, V3d_Xpos),
          "turned: the right region not on its own right end");
    // A translation alone changes nothing; the same turn is the same mesh.
    const CubeBodyMesh moved = cubeBodyMesh(box, move);
    CHECK(moved.triangles.size() == boxMesh.triangles.size(), "moved only: the same triangles");
    CHECK(moved.halfExtent().IsEqual(boxMesh.halfExtent(), 1e-7), "moved only: the same extent");
    CHECK(sameCubeBodyTurn(placement, turn), "the same turn, moved: the same mesh");
    CHECK(sameCubeBodyTurn(move, gp_Trsf()), "a translation alone: no turn");
    CHECK(!sameCubeBodyTurn(placement, gp_Trsf()), "a turn differs from none");
    // An oblique turn: still centred, fitted and outwards.
    gp_Trsf oblique;
    oblique.SetRotation(gp_Ax1(gp_Pnt(3.0, 4.0, 5.0), gp_Dir(1.0, 2.0, 3.0)), 0.7);
    checkFitted(cubeBodyMesh(box, oblique), __LINE__);
    // A mirroring placement keeps the triangles facing out.
    gp_Trsf mirror;
    mirror.SetMirror(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0)));
    const CubeBodyMesh mirrored = cubeBodyMesh(box, mirror);
    checkFitted(mirrored, __LINE__);
    CHECK(mirrored.halfExtent().IsEqual(boxMesh.halfExtent(), 1e-7), "mirrored: the same extent");
  }

  // The colours (mitcad#6379): a red body with one blue face, by its number.
  const QColor red(200, 40, 40);
  const QColor blue(42, 92, 192);
  constexpr int kBlueFace = 3;
  const CubeBodyColors colors{red, {{kBlueFace, blue}}};
  {
    const std::vector<CubeBodyColorGroup> groups = cubeBodyColorGroups(boxMesh, colors);
    CHECK(groups.size() == 2, "a red body with a blue face: two colours");
    std::size_t blueWanted = 0;
    for (const CubeBodyTriangle& t : boxMesh.triangles) {
      blueWanted += t.face == kBlueFace ? 1 : 0;
    }
    CHECK(blueWanted > 2, "the blue face is cut at the regions' borders");
    std::size_t drawn = 0;
    bool right = true;
    for (const CubeBodyColorGroup& group : groups) {
      drawn += group.triangles.size();
      for (const std::size_t i : group.triangles) {
        right = right && group.color == (boxMesh.triangles[i].face == kBlueFace ? blue : red);
      }
      CHECK(group.color != blue || group.triangles.size() == blueWanted, "all of the blue face's triangles are blue");
    }
    CHECK(right, "blue on exactly the blue face's triangles, red on the others");
    CHECK(drawn == boxMesh.triangles.size(), "every triangle in one colour");
    CHECK(cubeBodyColorGroups(boxMesh, CubeBodyColors{red, {{kBlueFace, red}}}).size() == 1,
          "a face in the body's colour: one colour");
    const std::vector<CubeBodyColorGroup> plain = cubeBodyColorGroups(boxMesh, CubeBodyColors());
    CHECK(plain.size() == 1 && !plain.front().color.isValid(), "no appearance: the default look alone");
    CHECK(cubeBodyColorGroups(boxMesh, CubeBodyColors{QColor(), {{kBlueFace, blue}}}).size() == 2,
          "a blue face on a body without an appearance: the default look and blue");
    CHECK(cubeBodyColorGroups(CubeBodyMesh(), colors).empty(), "no triangles: no colours");
  }

  // The copy kept for every design, as its file holds it.
  const KeptCubeBody kept{std::make_shared<CubeBodyMesh>(boxMesh), colors, QStringLiteral("F1.b0"),
                          QStringLiteral("0123456789abcdef0123"), QStringLiteral("this run")};
  {
    const QByteArray bytes = cubeBodyBytes(kept);
    const std::optional<KeptCubeBody> read = cubeBodyFromBytes(bytes);
    CHECK(read && read->mesh, "the kept copy is read back");
    if (read && read->mesh) {
      CHECK(sameTriangles(*read->mesh, boxMesh), "read back: the same triangles, normals, targets and faces");
      CHECK(read->colors == colors, "read back: the same colours");
      CHECK(cubeBodyColorGroups(*read->mesh, read->colors).size() == 2, "read back: drawn in the two colours");
      CHECK(read->body == kept.body && read->file == kept.file, "read back: the body and its design's file");
      CHECK(read->design.isEmpty(), "the open design is this run's only");
    }
    CHECK(!cubeBodyFromBytes(QByteArray()), "no bytes: no body");
    CHECK(!cubeBodyFromBytes(bytes.left(bytes.size() - 1)), "cut short: no body");
    CHECK(!cubeBodyFromBytes(bytes + 'x'), "too long: no body");
    QByteArray otherFormat = bytes;
    otherFormat[0] = static_cast<char>(otherFormat.at(0) ^ 1);
    CHECK(!cubeBodyFromBytes(otherFormat), "another format: no body");
    QByteArray otherTarget = bytes;
    otherTarget[bytes.size() - 5] = 26; // the last triangle's target, before its face
    CHECK(!cubeBodyFromBytes(otherTarget), "a target the cube does not have: no body");
    CHECK(cubeBodyBytes(KeptCubeBody()).isEmpty(), "nothing kept: no bytes");
  }

  // The keeper, over starts of the application, with a folder of its own.
  {
    const QTemporaryDir folder;
    CHECK(folder.isValid(), "a folder for the kept copy");
    const bool hadFolder = qEnvironmentVariableIsSet("MITCAD_SETTINGS_DIR");
    const QByteArray folderBefore = qgetenv("MITCAD_SETTINGS_DIR");
    qputenv("MITCAD_SETTINGS_DIR", QFile::encodeName(folder.path()));
    CubeBodyKeeper& keeper = CubeBodyKeeper::instance();
    keeper.reload();
    int told = 0;
    const QMetaObject::Connection telling =
        QObject::connect(&keeper, &CubeBodyKeeper::changed, &keeper, [&told] { ++told; });
    CHECK(keeper.kept() == nullptr, "nothing kept: the standard cube");
    keeper.keep(KeptCubeBody());
    CHECK(keeper.kept() == nullptr, "a body without triangles is not kept");
    KeptCubeBody plain = kept;
    plain.colors = CubeBodyColors();
    keeper.keep(plain);
    keeper.keep(kept);
    CHECK(keeper.kept() != nullptr && keeper.kept()->colors == colors, "kept at once in this run");
    CHECK(told == 0 && !QFile::exists(keptCubeBodyFile()), "written a moment later");
    keeper.flush();
    CHECK(told == 1 && QFile::exists(keptCubeBodyFile()), "two changes: written and told once");
    keeper.keep(kept);
    keeper.flush();
    CHECK(told == 1, "the same body again: nothing written or told");
    keeper.reload(); // MitCad started again
    const KeptCubeBody* again = keeper.kept();
    CHECK(again != nullptr && sameTriangles(*again->mesh, boxMesh) && again->colors == colors,
          "after a start the same body in the same colours");
    keeper.clear();
    CHECK(told == 2 && keeper.kept() == nullptr && !QFile::exists(keptCubeBodyFile()),
          "restored: told, and the file gone");
    keeper.reload();
    CHECK(keeper.kept() == nullptr, "restored: the standard cube after a start too");
    keeper.keep(kept);
    keeper.clear();
    keeper.flush();
    CHECK(!QFile::exists(keptCubeBodyFile()), "restored before the copy was written: it is not written later");
    QObject::disconnect(telling);
    if (hadFolder) {
      qputenv("MITCAD_SETTINGS_DIR", folderBefore);
    } else {
      qunsetenv("MITCAD_SETTINGS_DIR");
    }
    keeper.reload();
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
