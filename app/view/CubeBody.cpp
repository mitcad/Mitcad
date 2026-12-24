// SPDX-License-Identifier: MIT
#include "CubeBody.hpp"

#include <algorithm>
#include <cmath>
#include <iterator>
#include <optional>
#include <utility>

#include <QRgb>

#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Poly_Triangulation.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Mat.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

namespace mitcad {

namespace {

// The 26 parts and their directions (unnormalised), in
// V3d_TypeOfOrientation's order.
struct TargetEntry {
  V3d_TypeOfOrientation target;
  double x;
  double y;
  double z;
};

constexpr TargetEntry kTargets[] = {
    {V3d_Xpos, 1, 0, 0},           {V3d_Ypos, 0, 1, 0},           {V3d_Zpos, 0, 0, 1},
    {V3d_Xneg, -1, 0, 0},          {V3d_Yneg, 0, -1, 0},          {V3d_Zneg, 0, 0, -1},
    {V3d_XposYpos, 1, 1, 0},       {V3d_XposZpos, 1, 0, 1},       {V3d_YposZpos, 0, 1, 1},
    {V3d_XnegYneg, -1, -1, 0},     {V3d_XnegYpos, -1, 1, 0},      {V3d_XnegZneg, -1, 0, -1},
    {V3d_XnegZpos, -1, 0, 1},      {V3d_YnegZneg, 0, -1, -1},     {V3d_YnegZpos, 0, -1, 1},
    {V3d_XposYneg, 1, -1, 0},      {V3d_XposZneg, 1, 0, -1},      {V3d_YposZneg, 0, 1, -1},
    {V3d_XposYposZpos, 1, 1, 1},   {V3d_XposYnegZpos, 1, -1, 1},  {V3d_XposYposZneg, 1, 1, -1},
    {V3d_XnegYposZpos, -1, 1, 1},  {V3d_XposYnegZneg, 1, -1, -1}, {V3d_XnegYposZneg, -1, 1, -1},
    {V3d_XnegYnegZpos, -1, -1, 1}, {V3d_XnegYnegZneg, -1, -1, -1},
};

// A triangle longer than this (the body scaled into the unit sphere) is
// cut before its regions are looked at, so that a region inside a large
// triangle (a corner's in the middle of a box's face) is not missed; a
// piece crossing regions is cut until it is this short.
constexpr double kLongestEdge = 0.15;
constexpr double kShortestEdge = 0.01;
constexpr int kMaxDepth = 9;

// The coarse mesh of the copy: its chordal error a share of the body's
// diagonal, and the angle between neighbouring facets. The cube is about a
// hundred pixels across: a finer mesh would not show.
constexpr double kDeviationShare = 0.004;
constexpr double kMeshAngle = 0.5;

double longestEdge(const std::array<gp_XYZ, 3>& c) {
  return std::max({(c[1] - c[0]).Modulus(), (c[2] - c[1]).Modulus(), (c[0] - c[2]).Modulus()});
}

void refine(const std::array<gp_XYZ, 3>& c, const gp_XYZ& normal, int face, int depth,
            std::vector<CubeBodyTriangle>& out) {
  const double longest = longestEdge(c);
  bool split = depth < kMaxDepth && longest > kLongestEdge;
  const gp_XYZ middle = (c[0] + c[1] + c[2]) / 3.0;
  const V3d_TypeOfOrientation target = nearestCubeTarget(middle);
  if (!split && depth < kMaxDepth && longest > kShortestEdge) {
    for (const gp_XYZ& corner : c) {
      split = split || nearestCubeTarget(corner) != target;
    }
  }
  if (!split) {
    out.push_back(CubeBodyTriangle{c, normal, target, face});
    return;
  }
  const gp_XYZ a = (c[0] + c[1]) * 0.5;
  const gp_XYZ b = (c[1] + c[2]) * 0.5;
  const gp_XYZ d = (c[2] + c[0]) * 0.5;
  refine({c[0], a, d}, normal, face, depth + 1, out);
  refine({a, c[1], b}, normal, face, depth + 1, out);
  refine({d, b, c[2]}, normal, face, depth + 1, out);
  refine({a, b, d}, normal, face, depth + 1, out);
}

// A placement's turn (mitcad#5886): its linear part without its scale, a
// rotation (or, for a mirroring placement, a rotation with a mirror).
gp_Mat turnOf(const gp_Trsf& placement) {
  const double scale = std::fabs(placement.ScaleFactor());
  const gp_Mat linear = placement.VectorialPart();
  return scale > 1e-12 ? linear.Divided(scale) : gp_Mat(1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0);
}

using FaceMap = NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>;

// The triangles a face's mesh holds, placed, counter-clockwise from outside,
// each with the face's `index`.
void addFaceTriangles(const TopoDS_Face& face, int index, std::vector<std::array<gp_XYZ, 3>>& out,
                      std::vector<int>& faces) {
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation> mesh = BRep_Tool::Triangulation(face, location);
  if (mesh.IsNull()) {
    return;
  }
  const gp_Trsf placement = location.Transformation();
  const bool reversed = face.Orientation() == TopAbs_REVERSED;
  for (int i = 1; i <= mesh->NbTriangles(); ++i) {
    int n1 = 0;
    int n2 = 0;
    int n3 = 0;
    mesh->Triangle(i).Get(n1, n2, n3);
    if (reversed) {
      std::swap(n2, n3);
    }
    out.push_back({mesh->Node(n1).Transformed(placement).XYZ(), mesh->Node(n2).Transformed(placement).XYZ(),
                   mesh->Node(n3).Transformed(placement).XYZ()});
    faces.push_back(index);
  }
}

} // namespace

const QColor& CubeBodyColors::of(int face) const {
  const auto own = faces.find(face);
  return own != faces.end() ? own->second : body;
}

std::vector<CubeBodyColorGroup> cubeBodyColorGroups(const CubeBodyMesh& mesh, const CubeBodyColors& colors) {
  std::vector<CubeBodyColorGroup> groups;
  // The group of each colour as drawn (opaque; none: the default look), and
  // of the face looked at last: a face's triangles follow one another.
  std::map<std::optional<QRgb>, std::size_t> byColor;
  int lastFace = 0;
  std::size_t lastGroup = 0;
  for (std::size_t i = 0; i < mesh.triangles.size(); ++i) {
    const int face = mesh.triangles[i].face;
    if (groups.empty() || face != lastFace) {
      const QColor& color = colors.of(face);
      const std::optional<QRgb> key = color.isValid() ? std::optional<QRgb>(color.rgb()) : std::nullopt;
      const auto [found, added] = byColor.emplace(key, groups.size());
      if (added) {
        groups.push_back(CubeBodyColorGroup{color, {}});
      }
      lastFace = face;
      lastGroup = found->second;
    }
    groups[lastGroup].triangles.push_back(i);
  }
  return groups;
}

int CubeBodyMesh::targetCount() const {
  bool seen[26] = {};
  for (const CubeBodyTriangle& triangle : triangles) {
    const int index = static_cast<int>(triangle.target);
    if (index >= 0 && index < 26) {
      seen[index] = true;
    }
  }
  return static_cast<int>(std::count(std::begin(seen), std::end(seen), true));
}

std::size_t CubeBodyMesh::trianglesOf(V3d_TypeOfOrientation target) const {
  return static_cast<std::size_t>(std::count_if(triangles.cbegin(), triangles.cend(),
                                                [target](const CubeBodyTriangle& t) { return t.target == target; }));
}

gp_XYZ cubeTargetDirection(V3d_TypeOfOrientation target) {
  for (const TargetEntry& entry : kTargets) {
    if (entry.target == target) {
      const gp_XYZ direction(entry.x, entry.y, entry.z);
      return direction / direction.Modulus();
    }
  }
  return gp_XYZ(1.0, 0.0, 0.0);
}

V3d_TypeOfOrientation nearestCubeTarget(const gp_XYZ& direction) {
  const double length = direction.Modulus();
  if (length < 1e-12) {
    return V3d_Xpos;
  }
  V3d_TypeOfOrientation best = V3d_Xpos;
  double bestCosine = -2.0;
  for (const TargetEntry& entry : kTargets) {
    const gp_XYZ toward(entry.x, entry.y, entry.z);
    const double cosine = direction.Dot(toward) / (length * toward.Modulus());
    if (cosine > bestCosine + 1e-12) {
      bestCosine = cosine;
      best = entry.target;
    }
  }
  return best;
}

gp_XYZ CubeBodyMesh::halfExtent() const {
  gp_XYZ reach(0.0, 0.0, 0.0);
  for (const CubeBodyTriangle& triangle : triangles) {
    for (const gp_XYZ& corner : triangle.corners) {
      reach.SetCoord(std::max(reach.X(), std::fabs(corner.X())), std::max(reach.Y(), std::fabs(corner.Y())),
                     std::max(reach.Z(), std::fabs(corner.Z())));
    }
  }
  return reach;
}

bool sameCubeBodyTurn(const gp_Trsf& a, const gp_Trsf& b) {
  const gp_Mat first = turnOf(a);
  const gp_Mat second = turnOf(b);
  for (int row = 1; row <= 3; ++row) {
    for (int column = 1; column <= 3; ++column) {
      if (std::fabs(first.Value(row, column) - second.Value(row, column)) > 1e-12) {
        return false;
      }
    }
  }
  return true;
}

CubeBodyMesh cubeBodyMeshOf(const std::vector<std::array<gp_XYZ, 3>>& shapeTriangles, const gp_Trsf& placement,
                            const std::vector<int>& faces) {
  CubeBodyMesh out;
  if (shapeTriangles.empty()) {
    return out;
  }
  // Into the design's axes by the occurrence's turn (mitcad#5886); a
  // mirroring placement keeps them counter-clockwise from outside.
  const gp_Mat turn = turnOf(placement);
  const bool mirrored = turn.Determinant() < 0.0;
  std::vector<std::array<gp_XYZ, 3>> triangles;
  triangles.reserve(shapeTriangles.size());
  for (const auto& triangle : shapeTriangles) {
    const gp_XYZ a = triangle[0].Multiplied(turn);
    const gp_XYZ b = triangle[1].Multiplied(turn);
    const gp_XYZ c = triangle[2].Multiplied(turn);
    triangles.push_back(mirrored ? std::array<gp_XYZ, 3>{a, c, b} : std::array<gp_XYZ, 3>{a, b, c});
  }
  gp_XYZ low = triangles.front()[0];
  gp_XYZ high = low;
  for (const auto& triangle : triangles) {
    for (const gp_XYZ& corner : triangle) {
      low.SetCoord(std::min(low.X(), corner.X()), std::min(low.Y(), corner.Y()), std::min(low.Z(), corner.Z()));
      high.SetCoord(std::max(high.X(), corner.X()), std::max(high.Y(), corner.Y()),
                    std::max(high.Z(), corner.Z()));
    }
  }
  const gp_XYZ middle = (low + high) * 0.5;
  double radius = 0.0;
  for (const auto& triangle : triangles) {
    for (const gp_XYZ& corner : triangle) {
      radius = std::max(radius, (corner - middle).Modulus());
    }
  }
  if (!(radius > 1e-9) || !std::isfinite(radius)) {
    return out;
  }
  for (std::size_t i = 0; i < triangles.size(); ++i) {
    const std::array<gp_XYZ, 3>& triangle = triangles[i];
    const std::array<gp_XYZ, 3> c{(triangle[0] - middle) / radius, (triangle[1] - middle) / radius,
                                  (triangle[2] - middle) / radius};
    const gp_XYZ cross = (c[1] - c[0]).Crossed(c[2] - c[0]);
    const double area = cross.Modulus();
    if (!(area > 1e-14)) {
      continue; // degenerate: nothing to draw or pick
    }
    refine(c, cross / area, i < faces.size() ? faces[i] : -1, 0, out.triangles);
  }
  return out;
}

CubeBodyMesh cubeBodyMesh(const TopoDS_Shape& shape, const gp_Trsf& placement) {
  if (shape.IsNull()) {
    return {};
  }
  std::vector<std::array<gp_XYZ, 3>> triangles;
  std::vector<int> triangleFaces;
  // The faces as geometry::Shape numbers them (mitcad#6379).
  FaceMap shapeFaces;
  TopExp::MapShapes(shape, TopAbs_FACE, shapeFaces);
  // The faces without a surface (a mesh body's): the triangles they carry,
  // read only.
  bool surfaces = false;
  for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
    const TopoDS_Face& face = TopoDS::Face(faces.Current());
    TopLoc_Location location;
    if (BRep_Tool::Surface(face, location).IsNull()) {
      addFaceTriangles(face, shapeFaces.FindIndex(face) - 1, triangles, triangleFaces);
    } else {
      surfaces = true;
    }
  }
  if (surfaces) {
    // A copy without the faces' meshes, meshed coarsely: the body's own
    // shape and its view's meshes stay as they are.
    BRepBuilderAPI_Copy copier(shape, true, false);
    const TopoDS_Shape copy = copier.Shape();
    // The copy is built part by part in the shape's own order, so its faces
    // have the same numbers.
    FaceMap copyFaces;
    TopExp::MapShapes(copy, TopAbs_FACE, copyFaces);
    const bool sameFaces = copyFaces.Extent() == shapeFaces.Extent();
    // The body's extent from its geometry (not from a mesh, which the copy
    // has none of): enough for the mesh's coarseness.
    Bnd_Box box;
    BRepBndLib::Add(copy, box, false);
    const double diagonal = box.IsVoid() ? 0.0 : std::sqrt(box.SquareExtent());
    const double deviation = diagonal > 1e-6 ? diagonal * kDeviationShare : 1.0;
    BRepMesh_IncrementalMesh mesher(copy, deviation, false, kMeshAngle, false);
    for (TopExp_Explorer faces(copy, TopAbs_FACE); faces.More(); faces.Next()) {
      const TopoDS_Face& face = TopoDS::Face(faces.Current());
      TopLoc_Location location;
      if (!BRep_Tool::Surface(face, location).IsNull()) {
        addFaceTriangles(face, sameFaces ? copyFaces.FindIndex(face) - 1 : -1, triangles, triangleFaces);
      }
    }
  }
  return cubeBodyMeshOf(triangles, placement, triangleFaces);
}

} // namespace mitcad
