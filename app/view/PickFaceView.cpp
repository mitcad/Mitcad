// SPDX-License-Identifier: MIT
#include "PickFaceView.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <limits>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepGProp.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_OBB.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Poly_Triangulation.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Circ.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_XY.hxx>
#include <gp_XYZ.hxx>

#include "CameraHeight.hpp"
#include "mitcad/geometry/datum.hpp"

namespace mitcad {
namespace {

constexpr double kPi = 3.14159265358979323846;
// Faces within this share of the largest count as equally large.
constexpr double kEquallyLarge = 0.95;
// A mesh's area differs from the face's by the chords of its round edges:
// faces this near to the largest have their own area taken.
constexpr double kMeshNear = 0.8;
// Directions whose seen shares differ by less than this see equally much
// (one or two of the places tried).
constexpr double kEquallySeen = 0.02;
// Less of a face than this is not seen: it cannot be clicked.
constexpr double kLeastSeen = 0.02;
// How many faces are tried for one that is seen.
constexpr int kMostTries = 12;
// The places tried along the longer side of the face.
constexpr int kGrid = 32;
// A camera nearer than this to straight above or below has no upright view.
constexpr double kLeastFromVertical = 5.0 * kPi / 180.0;

struct MeshTriangle {
  std::array<gp_XYZ, 3> corners;
};

struct FaceMesh {
  TopoDS_Face face;
  double area = 0.0; // of its triangles
  std::vector<MeshTriangle> triangles;
};

FaceMesh meshOf(const TopoDS_Face& face) {
  FaceMesh out;
  out.face = face;
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation> mesh = BRep_Tool::Triangulation(face, location);
  if (mesh.IsNull()) {
    return out;
  }
  const gp_Trsf place = location.Transformation();
  out.triangles.reserve(static_cast<std::size_t>(mesh->NbTriangles()));
  for (int k = 1; k <= mesh->NbTriangles(); ++k) {
    int a = 0;
    int b = 0;
    int c = 0;
    mesh->Triangle(k).Get(a, b, c);
    const MeshTriangle triangle{{mesh->Node(a).Transformed(place).XYZ(), mesh->Node(b).Transformed(place).XYZ(),
                                 mesh->Node(c).Transformed(place).XYZ()}};
    out.area += 0.5 * (triangle.corners[1] - triangle.corners[0])
                          .Crossed(triangle.corners[2] - triangle.corners[0])
                          .Modulus();
    out.triangles.push_back(triangle);
  }
  return out;
}

// The shape with a mesh on every face: itself when it is drawn already, else
// a copy meshed coarsely (the shape itself stays as it is).
TopoDS_Shape withMeshes(const TopoDS_Shape& shape, double size) {
  bool missing = false;
  for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More() && !missing; faces.Next()) {
    TopLoc_Location location;
    missing = BRep_Tool::Triangulation(TopoDS::Face(faces.Current()), location).IsNull();
  }
  if (!missing) {
    return shape;
  }
  BRepBuilderAPI_Copy copy(shape, false, true);
  const TopoDS_Shape own = copy.Shape();
  const BRepMesh_IncrementalMesh mesher(own, std::max(size * 0.002, 1e-4), false, 0.35, false);
  return own;
}

using EdgeFaces = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// Whether what stands behind an edge of `face` rises from its plane: a
// boss's foot, not a hole's rim.
bool rises(const TopoDS_Edge& edge, const TopoDS_Face& face, const gp_Pln& plane, const EdgeFaces& edgeFaces,
           double tolerance) {
  const int at = edgeFaces.FindIndex(edge);
  if (at == 0) {
    return false;
  }
  const gp_XYZ normal = plane.Axis().Direction().XYZ();
  const double level = normal.Dot(plane.Location().XYZ());
  for (NCollection_List<TopoDS_Shape>::Iterator beside(edgeFaces.FindFromIndex(at)); beside.More(); beside.Next()) {
    if (beside.Value().IsSame(face)) {
      continue;
    }
    for (const MeshTriangle& triangle : meshOf(TopoDS::Face(beside.Value())).triangles) {
      for (const gp_XYZ& corner : triangle.corners) {
        if (normal.Dot(corner) - level > tolerance) {
          return true;
        }
      }
    }
  }
  return false;
}

// Whether a wire is one circle, or a slot: two arcs of one size joined by
// two parallel lines.
bool roundOrSlot(const TopoDS_Wire& wire, double tolerance) {
  std::vector<gp_Pnt> centres;
  std::vector<gp_Dir> lines;
  double radius = -1.0;
  bool any = false;
  for (TopExp_Explorer edges(wire, TopAbs_EDGE); edges.More(); edges.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(edges.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    any = true;
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() == GeomAbs_Circle) {
      const gp_Circ circle = curve.Circle();
      if (radius >= 0.0 && std::abs(circle.Radius() - radius) > tolerance) {
        return false;
      }
      radius = circle.Radius();
      const gp_Pnt centre = circle.Location();
      if (std::none_of(centres.begin(), centres.end(),
                       [&](const gp_Pnt& other) { return other.Distance(centre) <= tolerance; })) {
        centres.push_back(centre);
      }
    } else if (curve.GetType() == GeomAbs_Line) {
      lines.push_back(curve.Line().Direction());
    } else {
      return false;
    }
  }
  if (!any || radius < 0.0) {
    return false;
  }
  if (lines.empty()) {
    return centres.size() == 1;
  }
  if (centres.size() != 2 || lines.size() < 2) {
    return false;
  }
  const gp_Dir along(gp_Vec(centres[0], centres[1]));
  return std::all_of(lines.begin(), lines.end(), [&along](const gp_Dir& line) { return line.IsParallel(along, 1e-3); });
}

int holesOf(const TopoDS_Face& face, const gp_Pln& plane, const EdgeFaces& edgeFaces, double tolerance) {
  int count = 0;
  const TopoDS_Wire outer = BRepTools::OuterWire(face);
  for (TopExp_Explorer wires(face, TopAbs_WIRE); wires.More(); wires.Next()) {
    const TopoDS_Wire wire = TopoDS::Wire(wires.Current());
    bool hole = false;
    try {
      hole = !wire.IsSame(outer) && roundOrSlot(wire, tolerance);
    } catch (const Standard_Failure&) {
      hole = false; // an edge without a curve to read
    }
    if (!hole) {
      continue;
    }
    const TopExp_Explorer first(wire, TopAbs_EDGE);
    if (first.More() && !rises(TopoDS::Edge(first.Current()), face, plane, edgeFaces, tolerance)) {
      ++count;
    }
  }
  return count;
}

struct FlatFace {
  std::size_t mesh = 0; // which FaceMesh
  gp_Pln plane;
  double area = 0.0;
  int holes = -1; // not counted yet
  bool tried = false;
};

// The camera's up for a direction: the design's, square to it; the screen's
// own up now where the camera looks straight down or up.
gp_Dir upFor(const gp_Dir& toCamera, const gp_Dir& screenUp) {
  for (const gp_Dir& wanted : {gp_Dir(0.0, 0.0, 1.0), screenUp, gp_Dir(0.0, 1.0, 0.0), gp_Dir(1.0, 0.0, 0.0)}) {
    const gp_XYZ square = wanted.XYZ() - toCamera.XYZ() * wanted.XYZ().Dot(toCamera.XYZ());
    if (square.Modulus() > 1e-3) {
      return gp_Dir(square);
    }
  }
  return screenUp;
}

// A direction square to `normal`: towards where the camera is now. When the
// camera looks straight at the face, upwards for a face that stands, so that
// it is seen from above; for one that lies, the way that keeps the edge that
// is up on the screen up.
gp_Dir sideways(const gp_Dir& normal, const gp_Dir& present, const gp_Dir& screenUp) {
  const gp_XYZ upwards(0.0, 0.0, 1.0);
  const bool lies = std::abs(normal.Z()) > 0.7;
  const gp_XYZ straight = lies ? screenUp.XYZ() * (normal.Z() > 0.0 ? -1.0 : 1.0) : upwards;
  for (const gp_XYZ& wanted : {present.XYZ(), straight, upwards, gp_XYZ(0.0, -1.0, 0.0), gp_XYZ(1.0, 0.0, 0.0)}) {
    const gp_XYZ square = wanted - normal.XYZ() * wanted.Dot(normal.XYZ());
    if (square.Modulus() > 1e-3) {
      return gp_Dir(square);
    }
  }
  return gp_Dir(1.0, 0.0, 0.0);
}

// The places of a face that are tried: the middles of a grid's cells that
// lie on it, in the plane's own axes.
struct Places {
  gp_XYZ origin;
  gp_XYZ x;
  gp_XYZ y;
  gp_XYZ normal;
  double left = 0.0;
  double low = 0.0;
  double cell = 1.0;
  int columns = 0;
  int rows = 0;
  std::vector<char> on; // per cell
  int count = 0;

  std::size_t at(int column, int row) const {
    return static_cast<std::size_t>(row) * static_cast<std::size_t>(columns) + static_cast<std::size_t>(column);
  }
  gp_XY middle(int column, int row) const { return gp_XY(left + (column + 0.5) * cell, low + (row + 0.5) * cell); }
};

// Calls `take(cell)` for each cell whose middle lies in a convex polygon.
template <typename Take> void eachCellIn(const Places& places, const gp_XY* corners, int count, const Take& take) {
  double minX = std::numeric_limits<double>::infinity();
  double minY = minX;
  double maxX = -minX;
  double maxY = -minX;
  for (int k = 0; k < count; ++k) {
    minX = std::min(minX, corners[k].X());
    maxX = std::max(maxX, corners[k].X());
    minY = std::min(minY, corners[k].Y());
    maxY = std::max(maxY, corners[k].Y());
  }
  const auto index = [&places](double value, double start, int most) {
    return static_cast<int>(std::clamp(std::floor((value - start) / places.cell), -1.0, static_cast<double>(most)));
  };
  const int firstColumn = std::max(0, index(minX, places.left, places.columns));
  const int lastColumn = std::min(places.columns - 1, index(maxX, places.left, places.columns));
  const int firstRow = std::max(0, index(minY, places.low, places.rows));
  const int lastRow = std::min(places.rows - 1, index(maxY, places.low, places.rows));
  for (int row = firstRow; row <= lastRow; ++row) {
    for (int column = firstColumn; column <= lastColumn; ++column) {
      const gp_XY middle = places.middle(column, row);
      bool left = false;
      bool right = false;
      for (int k = 0; k < count; ++k) {
        const gp_XY side = corners[(k + 1) % count] - corners[k];
        const double turn = side.Crossed(middle - corners[k]);
        left = left || turn > 0.0;
        right = right || turn < 0.0;
      }
      if (!(left && right)) {
        take(places.at(column, row));
      }
    }
  }
}

Places placesOf(const FaceMesh& mesh, const gp_Pln& plane) {
  Places places;
  places.origin = plane.Location().XYZ();
  places.normal = plane.Axis().Direction().XYZ();
  // Any two axes square to the normal: the plane's own may be left-handed.
  const gp_Dir x = sideways(plane.Axis().Direction(), plane.XAxis().Direction(), gp_Dir(0.0, 0.0, 1.0));
  places.x = x.XYZ();
  places.y = places.normal.Crossed(places.x);
  double maxX = -std::numeric_limits<double>::infinity();
  double maxY = maxX;
  places.left = std::numeric_limits<double>::infinity();
  places.low = places.left;
  const auto flat = [&places](const gp_XYZ& corner) {
    const gp_XYZ from = corner - places.origin;
    return gp_XY(from.Dot(places.x), from.Dot(places.y));
  };
  for (const MeshTriangle& triangle : mesh.triangles) {
    for (const gp_XYZ& corner : triangle.corners) {
      const gp_XY at = flat(corner);
      places.left = std::min(places.left, at.X());
      places.low = std::min(places.low, at.Y());
      maxX = std::max(maxX, at.X());
      maxY = std::max(maxY, at.Y());
    }
  }
  const double longer = std::max(maxX - places.left, maxY - places.low);
  if (!(longer > 0.0) || !std::isfinite(longer)) {
    return places;
  }
  places.cell = longer / kGrid;
  // A narrow face still has three rows of places: its cells are smaller.
  const double shorter = std::min(maxX - places.left, maxY - places.low);
  places.cell = std::max(std::min(places.cell, shorter / 3.0), longer / 512.0);
  places.columns = std::max(1, static_cast<int>(std::ceil((maxX - places.left) / places.cell - 1e-9)));
  places.rows = std::max(1, static_cast<int>(std::ceil((maxY - places.low) / places.cell - 1e-9)));
  places.on.assign(static_cast<std::size_t>(places.columns) * static_cast<std::size_t>(places.rows), 0);
  for (const MeshTriangle& triangle : mesh.triangles) {
    const std::array<gp_XY, 3> corners{flat(triangle.corners[0]), flat(triangle.corners[1]), flat(triangle.corners[2])};
    eachCellIn(places, corners.data(), 3, [&places](std::size_t cell) { places.on[cell] = 1; });
  }
  places.count = static_cast<int>(std::count(places.on.begin(), places.on.end(), 1));
  return places;
}

// A triangle that stands over the face's plane: its corners in the plane's
// axes and their heights over it.
struct Blocker {
  std::array<gp_XY, 3> at;
  std::array<double, 3> height;
};

// The directions round `axis` at 45 degrees to it, the first towards where
// the camera is now; those with no upright view left out unless all are.
std::vector<gp_Dir> directionsRound(const gp_Dir& axis, const gp_Dir& present, const gp_Dir& screenUp, int count) {
  const gp_XYZ first = sideways(axis, present, screenUp).XYZ();
  const gp_XYZ second = axis.XYZ().Crossed(first);
  std::vector<gp_Dir> all;
  std::vector<gp_Dir> upright;
  for (int k = 0; k < count; ++k) {
    const double turn = 2.0 * kPi * k / count;
    const gp_Dir direction(axis.XYZ() + first * std::cos(turn) + second * std::sin(turn));
    all.push_back(direction);
    if (std::abs(direction.Z()) < std::cos(kLeastFromVertical)) {
      upright.push_back(direction);
    }
  }
  return upright.empty() ? all : upright;
}

// Of `directions`, the nearest to where the camera is now.
gp_Dir nearestTo(const std::vector<gp_Dir>& directions, const gp_Dir& present) {
  gp_Dir best = directions.front();
  for (const gp_Dir& direction : directions) {
    // The first of two as near, whatever the last digits say.
    if (direction.Dot(present) > best.Dot(present) + 1e-9) {
      best = direction;
    }
  }
  return best;
}

// The view of one flat face: the direction that sees most of it.
PickFaceView viewOfFace(const std::vector<FaceMesh>& meshes, const FlatFace& flat, const gp_Dir& present,
                        const gp_Dir& screenUp, double tolerance) {
  PickFaceView out;
  const gp_Dir normal = flat.plane.Axis().Direction();
  out.normal = normal;
  out.area = flat.area;
  out.holes = std::max(0, flat.holes);
  const Places places = placesOf(meshes[flat.mesh], flat.plane);
  std::vector<Blocker> blockers;
  for (std::size_t k = 0; k < meshes.size(); ++k) {
    if (k == flat.mesh) {
      continue;
    }
    for (const MeshTriangle& triangle : meshes[k].triangles) {
      Blocker blocker;
      double highest = -std::numeric_limits<double>::infinity();
      for (std::size_t c = 0; c < 3; ++c) {
        const gp_XYZ from = triangle.corners[c] - places.origin;
        blocker.at[c] = gp_XY(from.Dot(places.x), from.Dot(places.y));
        blocker.height[c] = from.Dot(places.normal);
        highest = std::max(highest, blocker.height[c]);
      }
      if (highest > tolerance) {
        blockers.push_back(blocker);
      }
    }
  }
  // Every 15 degrees; every 45 for a component of very many triangles, so
  // that the choice never holds the click up.
  const std::vector<gp_Dir> directions =
      directionsRound(normal, present, screenUp, blockers.size() > 200000 ? 8 : 24);
  if (places.count == 0) {
    out.toCamera = nearestTo(directions, present);
    out.up = upFor(out.toCamera, screenUp);
    return out;
  }
  std::vector<double> seen;
  std::vector<std::vector<char>> covered;
  for (const gp_Dir& direction : directions) {
    std::vector<char> hidden(places.on.size(), 0);
    // A point `height` over the plane hides the place its line of sight
    // comes from: that far back along the direction's slope.
    const double rise = direction.XYZ().Dot(places.normal);
    const gp_XY slope(direction.XYZ().Dot(places.x) / rise, direction.XYZ().Dot(places.y) / rise);
    for (const Blocker& blocker : blockers) {
      // The part over the plane: a triangle cut there has up to 4 corners.
      std::array<gp_XY, 4> corners;
      int count = 0;
      for (std::size_t c = 0; c < 3; ++c) {
        const std::size_t next = (c + 1) % 3;
        const double here = blocker.height[c];
        const double there = blocker.height[next];
        if (here >= 0.0) {
          corners[static_cast<std::size_t>(count++)] = blocker.at[c] - slope * here;
        }
        if ((here >= 0.0) != (there >= 0.0)) {
          const double part = here / (here - there);
          corners[static_cast<std::size_t>(count++)] = blocker.at[c] + (blocker.at[next] - blocker.at[c]) * part;
        }
      }
      if (count >= 3) {
        eachCellIn(places, corners.data(), count, [&hidden](std::size_t cell) { hidden[cell] = 1; });
      }
    }
    int inSight = 0;
    for (std::size_t cell = 0; cell < places.on.size(); ++cell) {
      inSight += places.on[cell] != 0 && hidden[cell] == 0 ? 1 : 0;
    }
    seen.push_back(static_cast<double>(inSight) / places.count);
    covered.push_back(std::move(hidden));
  }
  const double most = *std::max_element(seen.begin(), seen.end());
  std::vector<gp_Dir> equal;
  for (std::size_t k = 0; k < directions.size(); ++k) {
    if (seen[k] >= most - kEquallySeen) {
      equal.push_back(directions[k]);
    }
  }
  out.toCamera = nearestTo(equal, present);
  out.up = upFor(out.toCamera, screenUp);
  std::size_t taken = 0;
  for (std::size_t k = 0; k < directions.size(); ++k) {
    if (directions[k].IsEqual(out.toCamera, 1e-12)) {
      taken = k;
      break;
    }
  }
  out.seen = seen[taken];
  // A seen place near the middle of the face, off its edges (its eight
  // neighbours are on it and seen too) where there is one.
  const auto isSeen = [&](int column, int row) {
    return column >= 0 && row >= 0 && column < places.columns && row < places.rows &&
           places.on[places.at(column, row)] != 0 && covered[taken][places.at(column, row)] == 0;
  };
  const gp_XY middle(places.left + 0.5 * places.columns * places.cell, places.low + 0.5 * places.rows * places.cell);
  double nearest = std::numeric_limits<double>::infinity();
  bool inside = false;
  for (int row = 0; row < places.rows; ++row) {
    for (int column = 0; column < places.columns; ++column) {
      if (!isSeen(column, row)) {
        continue;
      }
      bool clear = true;
      for (int dy = -1; dy <= 1; ++dy) {
        for (int dx = -1; dx <= 1; ++dx) {
          clear = clear && isSeen(column + dx, row + dy);
        }
      }
      const gp_XY at = places.middle(column, row);
      const double away = (at - middle).Modulus();
      if ((clear && !inside) || (clear == inside && away < nearest)) {
        nearest = away;
        inside = clear;
        out.point = gp_Pnt(places.origin + places.x * at.X() + places.y * at.Y());
      }
    }
  }
  return out;
}

// The axis of a component without a flat face: its round faces' (the one
// with the most area on it), else its longest extent.
gp_Dir longestAxis(const std::vector<FaceMesh>& meshes, const TopoDS_Shape& shape) {
  std::vector<std::pair<gp_Dir, double>> axes;
  for (const FaceMesh& mesh : meshes) {
    TopLoc_Location location;
    if (BRep_Tool::Surface(mesh.face, location).IsNull()) {
      continue; // a mesh body's triangles
    }
    const BRepAdaptor_Surface surface(mesh.face, false);
    gp_Dir axis;
    switch (surface.GetType()) {
    case GeomAbs_Cylinder:
      axis = surface.Cylinder().Axis().Direction();
      break;
    case GeomAbs_Cone:
      axis = surface.Cone().Axis().Direction();
      break;
    case GeomAbs_Torus:
      axis = surface.Torus().Axis().Direction();
      break;
    case GeomAbs_SurfaceOfRevolution:
      axis = surface.AxeOfRevolution().Direction();
      break;
    default:
      continue;
    }
    const auto same = std::find_if(axes.begin(), axes.end(),
                                   [&axis](const auto& other) { return other.first.IsParallel(axis, 1e-4); });
    if (same == axes.end()) {
      axes.emplace_back(axis, mesh.area);
    } else {
      same->second += mesh.area;
    }
  }
  if (!axes.empty()) {
    return std::max_element(axes.begin(), axes.end(),
                            [](const auto& a, const auto& b) { return a.second < b.second; })
        ->first;
  }
  Bnd_OBB box;
  BRepBndLib::AddOBB(shape, box, true, false, false);
  if (box.IsVoid()) {
    return gp_Dir(0.0, 0.0, 1.0);
  }
  if (box.XHSize() >= box.YHSize() && box.XHSize() >= box.ZHSize()) {
    return gp_Dir(box.XDirection());
  }
  return box.YHSize() >= box.ZHSize() ? gp_Dir(box.YDirection()) : gp_Dir(box.ZDirection());
}

double diagonalOf(const Bnd_Box& box) { return std::sqrt(box.SquareExtent()); }

std::array<gp_Pnt, 8> cornersOf(const Bnd_Box& box) {
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  return {gp_Pnt(x0, y0, z0), gp_Pnt(x1, y0, z0), gp_Pnt(x0, y1, z0), gp_Pnt(x1, y1, z0),
          gp_Pnt(x0, y0, z1), gp_Pnt(x1, y0, z1), gp_Pnt(x0, y1, z1), gp_Pnt(x1, y1, z1)};
}

std::optional<PickFaceView> chooseView(const TopoDS_Shape& component, const gp_Dir& present, const gp_Dir& screenUp) {
  Bnd_Box box;
  BRepBndLib::Add(component, box);
  if (box.IsVoid() || box.IsWhole()) {
    return std::nullopt;
  }
  const double size = diagonalOf(box);
  const double tolerance = std::max(size * 1e-5, 1e-6);
  const TopoDS_Shape shape = withMeshes(component, size);
  std::vector<FaceMesh> meshes;
  for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
    meshes.push_back(meshOf(TopoDS::Face(faces.Current())));
  }
  if (meshes.empty()) {
    return std::nullopt;
  }
  // The largest first; the first of two as large stays first.
  std::stable_sort(meshes.begin(), meshes.end(),
                   [](const FaceMesh& a, const FaceMesh& b) { return a.area > b.area; });
  EdgeFaces edgeFaces;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, edgeFaces);

  std::vector<FlatFace> flats;
  std::size_t next = 0;
  // Reads the meshes on to those of `least` area; with none, to the first
  // flat one.
  const auto readTo = [&](std::optional<double> least) {
    while (next < meshes.size() && (!least || meshes[next].area >= *least)) {
      const std::size_t at = next++;
      const std::optional<gp_Pln> plane = geometry::face_plane(meshes[at].face);
      if (!plane || meshes[at].triangles.empty()) {
        continue;
      }
      GProp_GProps properties;
      BRepGProp::SurfaceProperties(meshes[at].face, properties);
      flats.push_back({at, *plane, std::abs(properties.Mass()), -1, false});
      if (!least) {
        return;
      }
    }
  };
  for (int tries = 0; tries < kMostTries; ++tries) {
    const auto largest = [&flats] {
      double most = -1.0;
      for (const FlatFace& flat : flats) {
        most = flat.tried ? most : std::max(most, flat.area);
      }
      return most;
    };
    if (largest() < 0.0) {
      readTo(std::nullopt);
    }
    if (largest() < 0.0) {
      break; // no flat face is left
    }
    readTo(largest() * kMeshNear);
    const double least = largest() * kEquallyLarge;
    FlatFace* chosen = nullptr;
    for (FlatFace& flat : flats) {
      if (flat.tried || flat.area < least) {
        continue;
      }
      if (flat.holes < 0) {
        flat.holes = holesOf(meshes[flat.mesh].face, flat.plane, edgeFaces, tolerance);
      }
      const auto towards = [&present](const FlatFace& of) { return of.plane.Axis().Direction().Dot(present); };
      if (chosen == nullptr || flat.holes > chosen->holes ||
          (flat.holes == chosen->holes && towards(flat) > towards(*chosen) + 1e-6)) {
        chosen = &flat;
      }
    }
    if (chosen == nullptr) {
      break;
    }
    chosen->tried = true;
    const PickFaceView view = viewOfFace(meshes, *chosen, present, screenUp, tolerance);
    if (view.seen >= kLeastSeen) {
      return view;
    }
  }
  // No flat face, or none that can be seen and so picked: 45 degrees to its
  // longest axis, from the end nearer to the camera.
  PickFaceView view;
  gp_Dir axis = longestAxis(meshes, shape);
  if (axis.Dot(present) < 0.0) {
    axis.Reverse();
  }
  view.axis = axis;
  view.toCamera = nearestTo(directionsRound(axis, present, screenUp, 24), present);
  view.up = upFor(view.toCamera, screenUp);
  return view;
}

} // namespace

std::optional<PickFaceView> pickFaceView(const TopoDS_Shape& component, const gp_Dir& present,
                                         const gp_Dir& screenUp) {
  if (component.IsNull()) {
    return std::nullopt;
  }
  try {
    return chooseView(component, present, screenUp);
  } catch (const Standard_Failure&) {
    return std::nullopt; // the camera then stays where it is
  }
}

QRectF boxInView(const Graphic3d_Camera& camera, const Bnd_Box& box, const QSizeF& view) {
  if (box.IsVoid()) {
    return {};
  }
  double left = std::numeric_limits<double>::infinity();
  double top = left;
  double right = -left;
  double bottom = -left;
  for (const gp_Pnt& corner : cornersOf(box)) {
    const gp_Pnt at = camera.Project(corner); // -1 to 1, up positive
    const double x = (at.X() + 1.0) * 0.5 * view.width();
    const double y = (1.0 - at.Y()) * 0.5 * view.height();
    left = std::min(left, x);
    right = std::max(right, x);
    top = std::min(top, y);
    bottom = std::max(bottom, y);
  }
  return QRectF(QPointF(left, top), QPointF(right, bottom));
}

double boxShare(const Graphic3d_Camera& camera, const Bnd_Box& box, const QSizeF& view, const QRectF& area) {
  const QRectF shown = boxInView(camera, box, view);
  if (area.isEmpty()) {
    return 0.0;
  }
  return std::max(shown.width() / area.width(), shown.height() / area.height());
}

bool frameBoxIn(Graphic3d_Camera& camera, const Bnd_Box& box, const QSizeF& view, const QRectF& area, double share) {
  if (box.IsVoid() || box.IsWhole() || view.isEmpty() || area.isEmpty() || !(share > 0.0)) {
    return false;
  }
  const double size = diagonalOf(box);
  if (!(size > Precision::Confusion()) || !std::isfinite(size)) {
    return false;
  }
  const gp_Pnt eyeBefore = camera.Eye();
  const gp_Pnt centreBefore = camera.Center();
  const double scaleBefore = camera.Scale();
  const gp_Dir direction = camera.Direction();
  const std::array<gp_Pnt, 8> corners = cornersOf(box);
  const gp_Pnt middle((corners.front().XYZ() + corners.back().XYZ()) * 0.5);
  const bool perspective = !camera.IsOrthographic();
  // From far away, where the size on the screen goes nearly as the height
  // shown; an orthographic camera's eye stays outside the box.
  camera.SetEyeAndCenter(middle.Translated(gp_Vec(direction) * (-4.0 * size)), middle);
  setVisibleHeight(camera, 4.0 * size);
  // The eye of a perspective camera of a very wide angle stays outside too.
  const double nearest = 0.6 * size;
  const auto shownShare = [&] { return boxShare(camera, box, view, area); };
  for (int step = 0; step < 40; ++step) {
    const double ratio = shownShare() / share;
    if (!std::isfinite(ratio) || !(ratio > 0.0)) {
      camera.SetEyeAndCenter(eyeBefore, centreBefore);
      camera.SetScale(scaleBefore);
      return false;
    }
    setVisibleHeight(camera, camera.ViewDimensions().Y() * ratio);
    if (perspective && camera.Distance() < nearest) {
      camera.SetDistance(nearest);
    }
    // Its middle to the area's: the camera goes the other way.
    const QPointF off = boxInView(camera, box, view).center() - area.center();
    const double perPixel = camera.ViewDimensions().Y() / view.height();
    const gp_XYZ right = camera.Direction().XYZ().Crossed(camera.Up().XYZ());
    const gp_Vec move(right * (off.x() * perPixel) - camera.Up().XYZ() * (off.y() * perPixel));
    camera.SetEyeAndCenter(camera.Eye().Translated(move), camera.Center().Translated(move));
    if (std::abs(ratio - 1.0) < 1e-6 && std::hypot(off.x(), off.y()) < 1e-3) {
      break;
    }
  }
  return true;
}

} // namespace mitcad
