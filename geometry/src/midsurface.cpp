// SPDX-License-Identifier: MIT
// Midsurface (mitcad#2643): the mid-surface of a thin-walled solid.
//
// 1. Walls: from points spread over each face a line runs into the material
//    against the face's normal; the face it first meets, facing back, is a
//    candidate opposite face. A candidate pair is a wall when its faces are
//    parallel planes, planes at a small angle, or offsets of each other at a
//    constant distance (checked by projecting points of each onto the
//    other's surface), the material lies between them, they face each other
//    over some region (the footprint: the region of the mid-surface both
//    project onto) and, found by the search, the wall is thinner than that
//    region is wide (a box's rim and its bottom face are no wall).
// 2. Each wall's mid-surface: the plane bisecting two planes, else the
//    first face's surface offset by half the thickness. Walls on the same
//    plane are one patch (a plate whose top a rib splits).
// 3. Each patch's slab is the material between its faces over its
//    footprint. Where walls meet, the material belongs to no slab: a patch
//    is its mid-surface cut by the solid less the other patches' slabs, so
//    that it runs on through the material where walls meet.
// 4. The patches are split where they cross each other, and of each patch
//    the pieces that contain part of its footprint are kept: the parts that
//    run on past the other patches' surfaces fall away. The pieces share
//    their edges where they meet.

#include "mitcad/geometry/midsurface.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <map>
#include <memory>
#include <optional>
#include <set>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BuilderAlgo.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepGProp.hxx>
#include <BRepOffset_MakeSimpleOffset.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Surface.hxx>
#include <IntCurvesFace_ShapeIntersector.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <TopAbs_State.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "face_select.hpp"
#include "history.hpp"
#include "mitcad/geometry/naming.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

constexpr double kTolerance = 1.0e-6;
// Planes at an angle of up to 20 degrees are a tapered wall.
constexpr double kMaxTaper = 0.3490658503988659;
// Planes whose normals differ by less are parallel (radians).
constexpr double kParallel = 1.0e-9;
// A line into the material starts this far past its own face (mm).
constexpr double kStart = 1.0e-4;
// A point lies on a surface within this distance (mm).
constexpr double kOn = 1.0e-5;
// Points per direction spread over a face for the search and the checks.
constexpr int kGrid = 5;
constexpr int kFineGrid = 11;

using AncestorMap = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;
using FaceSet = NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>;

std::vector<TopoDS_Face> faces_of(const TopoDS_Shape& shape) {
  std::vector<TopoDS_Face> faces;
  if (shape.IsNull()) {
    return faces;
  }
  for (TopExp_Explorer explorer(shape, TopAbs_FACE); explorer.More(); explorer.Next()) {
    faces.push_back(TopoDS::Face(explorer.Current()));
  }
  return faces;
}

double area_of(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    return 0.0;
  }
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape, props);
  return std::abs(props.Mass());
}

double length_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::LinearProperties(shape, props);
  return std::abs(props.Mass());
}

TopoDS_Compound compound_of(const std::vector<TopoDS_Shape>& shapes) {
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  for (const TopoDS_Shape& shape : shapes) {
    if (!shape.IsNull()) {
      builder.Add(compound, shape);
    }
  }
  return compound;
}

TopoDS_Compound compound_of(const std::vector<TopoDS_Face>& faces) {
  return compound_of(std::vector<TopoDS_Shape>(faces.begin(), faces.end()));
}

// The normal out of the material at (u, v) of the face; false where the
// surface has none.
bool outward(const BRepAdaptor_Surface& surface, const TopoDS_Face& face, double u, double v, gp_Pnt& at,
             gp_Dir& normal) {
  gp_Vec du;
  gp_Vec dv;
  surface.D1(u, v, at, du, dv);
  gp_Vec n = du.Crossed(dv);
  if (n.Magnitude() < 1.0e-12) {
    return false;
  }
  if (face.Orientation() == TopAbs_REVERSED) {
    n.Reverse();
  }
  normal = gp_Dir(n);
  return true;
}

struct Sample {
  gp_Pnt at;
  gp_Dir normal;
};

// Points inside the face on an n x n grid over its parameter box, with the
// normals out of the material there.
std::vector<Sample> samples_of(const TopoDS_Face& face, int n) {
  std::vector<Sample> samples;
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const BRepTopAdaptor_FClass2d in_face(face, Precision::PConfusion());
  const BRepAdaptor_Surface surface(face);
  for (int a = 0; a < n; ++a) {
    for (int b = 0; b < n; ++b) {
      const double u = u0 + (u1 - u0) * (a + 0.5) / n;
      const double v = v0 + (v1 - v0) * (b + 0.5) / n;
      if (in_face.Perform(gp_Pnt2d(u, v)) != TopAbs_IN) {
        continue;
      }
      Sample sample;
      if (outward(surface, face, u, v, sample.at, sample.normal)) {
        samples.push_back(sample);
      }
    }
  }
  return samples;
}

// Samples of a face: the coarse grid, a finer one for a narrow face.
std::vector<Sample> spread_over(const TopoDS_Face& face) {
  std::vector<Sample> samples = samples_of(face, kGrid);
  if (samples.size() < 3) {
    samples = samples_of(face, kFineGrid);
  }
  return samples;
}

std::vector<gp_Pnt> points_inside(const TopoDS_Face& face, int n) {
  std::vector<gp_Pnt> points;
  for (const Sample& sample : samples_of(face, n)) {
    points.push_back(sample.at);
  }
  return points;
}

// A point inside the face; `otherwise` when none is found.
gp_Pnt point_in(const TopoDS_Face& face, const gp_Pnt& otherwise) {
  const std::vector<Sample> samples = spread_over(face);
  return samples.empty() ? otherwise : samples[samples.size() / 2].at;
}

// True when the point lies on the face's surface inside the face (not on
// its boundary).
bool lies_in(const TopoDS_Face& face, const BRepTopAdaptor_FClass2d& in_face, const gp_Pnt& point) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  GeomAPI_ProjectPointOnSurf projector(point, surface);
  if (projector.NbPoints() == 0 || projector.LowerDistance() > kOn) {
    return false;
  }
  double u = 0.0;
  double v = 0.0;
  projector.LowerDistanceParameters(u, v);
  std::vector<double> us{u};
  std::vector<double> vs{v};
  if (surface->IsUPeriodic()) {
    us.push_back(u - surface->UPeriod());
    us.push_back(u + surface->UPeriod());
  }
  if (surface->IsVPeriodic()) {
    vs.push_back(v - surface->VPeriod());
    vs.push_back(v + surface->VPeriod());
  }
  for (const double pu : us) {
    for (const double pv : vs) {
      if (in_face.Perform(gp_Pnt2d(pu, pv)) == TopAbs_IN) {
        return true;
      }
    }
  }
  return false;
}

// True when the two sets of faces on one surface overlap: a point well
// inside one lies inside the other.
bool overlap(const std::vector<TopoDS_Face>& ones, const std::vector<TopoDS_Face>& others) {
  for (const TopoDS_Face& one : ones) {
    const BRepTopAdaptor_FClass2d in_one(one, Precision::PConfusion());
    for (const TopoDS_Face& other : others) {
      const BRepTopAdaptor_FClass2d in_other(other, Precision::PConfusion());
      for (const gp_Pnt& point : points_inside(one, 9)) {
        if (lies_in(other, in_other, point)) {
          return true;
        }
      }
      for (const gp_Pnt& point : points_inside(other, 9)) {
        if (lies_in(one, in_one, point)) {
          return true;
        }
      }
    }
  }
  return false;
}

template <class Operation>
TopoDS_Shape boolean_of(const TopoDS_Shape& object, const std::vector<TopoDS_Shape>& tools) {
  Operation operation;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(object);
  NCollection_List<TopoDS_Shape> with;
  for (const TopoDS_Shape& tool : tools) {
    with.Append(tool);
  }
  operation.SetArguments(arguments);
  operation.SetTools(with);
  operation.SetNonDestructive(true);
  operation.SetRunParallel(false);
  detail::build(operation);
  if (!operation.IsDone() || operation.HasErrors()) {
    throw std::runtime_error("midsurface: the walls could not be cut apart");
  }
  return operation.Shape();
}

TopoDS_Shape common_of(const TopoDS_Shape& object, const TopoDS_Shape& tool) {
  return boolean_of<BRepAlgoAPI_Common>(object, {tool});
}

TopoDS_Shape moved(const TopoDS_Shape& shape, const gp_Vec& by) {
  gp_Trsf move;
  move.SetTranslation(by);
  return BRepBuilderAPI_Transform(shape, move, true).Shape();
}

// The solid the planar face sweeps from `from` to `to` along `along`.
TopoDS_Shape prism_of(const TopoDS_Shape& face, const gp_Dir& along, double from, double to) {
  BRepPrimAPI_MakePrism prism(moved(face, gp_Vec(along) * from), gp_Vec(along) * (to - from), true);
  if (!prism.IsDone()) {
    throw std::runtime_error("midsurface: a wall's region could not be built");
  }
  return prism.Shape();
}

// The face (one face) moved `distance` along its normals by OCCT's simple
// offset, into the material (against the normals) when `into`, else out of
// it: with `solid` the solid between the face and its offset. The face is
// not changed.
TopoDS_Shape offset_of(const TopoDS_Shape& face, double distance, bool solid, bool into) {
  const TopoDS_Face original = faces_of(face).front();
  for (const double value : {into ? -distance : distance, into ? distance : -distance}) {
    BRepOffset_MakeSimpleOffset maker(BRepBuilderAPI_Copy(face).Shape(), value);
    maker.SetBuildSolidFlag(solid);
    maker.SetTolerance(kTolerance);
    maker.Perform();
    if (!maker.IsDone()) {
      continue;
    }
    TopoDS_Shape result = maker.GetResultShape();
    if (solid) {
      if (!TopExp_Explorer(result, TopAbs_SOLID).More()) {
        continue;
      }
      GProp_GProps props;
      BRepGProp::VolumeProperties(result, props);
      if (props.Mass() < 0.0) {
        result.Reverse();
      }
    }
    // On the side asked for: into the material a point of the offset face
    // lies against the original's normal. (Offsets along the face's normal
    // are positive; this keeps to the side asked for whatever the
    // convention.)
    bool inward = false;
    bool checked = false;
    for (const TopoDS_Face& made : faces_of(result)) {
      if (checked) {
        break;
      }
      const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(original);
      for (const gp_Pnt& point : points_inside(made, 3)) {
        GeomAPI_ProjectPointOnSurf projector(point, surface);
        if (projector.NbPoints() == 0) {
          continue;
        }
        const double gap = projector.LowerDistance();
        if (std::abs(gap - distance) > 1.0e-4 + 1.0e-3 * distance) {
          continue; // a wall of the solid, not the offset face
        }
        double u = 0.0;
        double v = 0.0;
        projector.LowerDistanceParameters(u, v);
        gp_Pnt foot;
        gp_Dir normal;
        if (!outward(BRepAdaptor_Surface(original), original, u, v, foot, normal)) {
          continue;
        }
        inward = gp_Vec(foot, point).Dot(gp_Vec(normal)) < 0.0;
        checked = true;
        break;
      }
    }
    if (checked && inward == into) {
      return result;
    }
  }
  throw std::runtime_error("midsurface: a curved wall's faces could not be offset (a face may curve more tightly "
                           "than the wall is thick)");
}

TopoDS_Shape inward_offset(const TopoDS_Shape& face, double distance, bool solid) {
  return offset_of(face, distance, solid, true);
}

// A face's plane with its normal out of the material.
gp_Pln oriented_plane(const TopoDS_Face& face) {
  gp_Pln plane = BRepAdaptor_Surface(face).Plane();
  if (face.Orientation() == TopAbs_REVERSED) {
    plane = gp_Pln(plane.Location(), plane.Axis().Direction().Reversed());
  }
  return plane;
}

bool is_plane(const TopoDS_Face& face) { return BRepAdaptor_Surface(face).GetType() == GeomAbs_Plane; }

// One wall: two opposite faces (indices of the body), `first` on the side
// the mid-surface's normal points to.
struct Wall {
  int first = -1;
  int second = -1;
  bool planar = false;
  bool tapered = false;
  // Planar walls: the mid plane, its normal out of `first`; the faces'
  // planes as n.x = c with the normals out of the material.
  gp_Pln plane;
  gp_Dir first_normal;
  gp_Dir second_normal;
  double first_c = 0.0;
  double second_c = 0.0;
  // Walls of offset faces: the first face moved half the thickness in.
  TopoDS_Face mid_face;
  double thickness = 0.0;
  double min_thickness = 0.0;
  double max_thickness = 0.0;
  // The region both faces project onto, on the mid-surface.
  std::vector<TopoDS_Face> footprint;
  double area = 0.0;

  // A tapered wall's thickness at a point of its mid plane, along its
  // normal.
  double thickness_at(const gp_Pnt& p) const {
    const gp_XYZ m = plane.Axis().Direction().XYZ();
    const double along_first = (first_c - first_normal.XYZ().Dot(p.XYZ())) / first_normal.XYZ().Dot(m);
    const double along_second = (second_c - second_normal.XYZ().Dot(p.XYZ())) / second_normal.XYZ().Dot(m);
    return along_first - along_second;
  }
};

class Search {
public:
  explicit Search(const Shape& copy) : m_copy(copy) {
    const Bnd_Box box = detail::box_of(copy.occt());
    double xmin = 0.0;
    double ymin = 0.0;
    double zmin = 0.0;
    double xmax = 0.0;
    double ymax = 0.0;
    double zmax = 0.0;
    box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
    m_reach = 2.0 * std::max(1.0, gp_Pnt(xmin, ymin, zmin).Distance(gp_Pnt(xmax, ymax, zmax)));
    m_box = box;
  }

  // The faces each face's lines into the material first meet, facing back.
  std::set<std::pair<int, int>> candidates() const {
    std::set<std::pair<int, int>> found;
    IntCurvesFace_ShapeIntersector shooter;
    shooter.Load(m_copy.occt(), Precision::Confusion());
    for (int i = 0; i < m_copy.face_count(); ++i) {
      for (const Sample& sample : spread_over(m_copy.face(i))) {
        shooter.PerformNearest(gp_Lin(sample.at, sample.normal.Reversed()), kStart, Precision::Infinite());
        if (!shooter.IsDone() || shooter.NbPnt() == 0) {
          continue;
        }
        const TopoDS_Face& hit = shooter.Face(1);
        const int j = m_copy.face_index(hit);
        if (j < 0 || j == i) {
          continue;
        }
        gp_Pnt at;
        gp_Dir normal;
        if (!outward(BRepAdaptor_Surface(hit), hit, shooter.UParameter(1), shooter.VParameter(1), at, normal)) {
          continue;
        }
        if (normal.Dot(sample.normal.Reversed()) < std::cos(kMaxTaper)) {
          continue;
        }
        found.insert({std::min(i, j), std::max(i, j)});
      }
    }
    return found;
  }

  // The wall the two faces bound, if they do.
  std::optional<Wall> wall(int a, int b) const {
    const TopoDS_Face& fa = m_copy.face(a);
    const TopoDS_Face& fb = m_copy.face(b);
    // The larger face is first: a shell's outer faces.
    const double area_a = area_of(fa);
    const double area_b = area_of(fb);
    if (area_b > area_a + 1.0e-9 || (std::abs(area_b - area_a) <= 1.0e-9 && b < a)) {
      std::swap(a, b);
    }
    const bool planes = is_plane(m_copy.face(a)) && is_plane(m_copy.face(b));
    if (planes) {
      return planar_wall(a, b);
    }
    if (is_plane(m_copy.face(a)) || is_plane(m_copy.face(b))) {
      return std::nullopt;
    }
    return offset_wall(a, b);
  }

  // A planar face spanning the body's box on the plane.
  TopoDS_Face plane_face(const gp_Pln& plane) const { return detail::plane_face(plane, m_box); }

  // The mid-surface of an offset wall as a face over its footprint and
  // `reach` mm around it (whole turns of a closed surface).
  TopoDS_Face offset_face(const Wall& wall, double reach) const {
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(wall.mid_face);
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    bool first = true;
    for (const TopoDS_Face& face : wall.footprint) {
      double a0 = 0.0;
      double a1 = 0.0;
      double b0 = 0.0;
      double b1 = 0.0;
      BRepTools::UVBounds(face, a0, a1, b0, b1);
      u0 = first ? a0 : std::min(u0, a0);
      u1 = first ? a1 : std::max(u1, a1);
      v0 = first ? b0 : std::min(v0, b0);
      v1 = first ? b1 : std::max(v1, b1);
      first = false;
    }
    // Parameters per millimetre in the middle.
    gp_Pnt middle;
    gp_Vec du;
    gp_Vec dv;
    surface->D1((u0 + u1) / 2, (v0 + v1) / 2, middle, du, dv);
    const double grow_u = du.Magnitude() > 1.0e-12 ? reach / du.Magnitude() : 0.0;
    const double grow_v = dv.Magnitude() > 1.0e-12 ? reach / dv.Magnitude() : 0.0;
    double su0 = 0.0;
    double su1 = 0.0;
    double sv0 = 0.0;
    double sv1 = 0.0;
    surface->Bounds(su0, su1, sv0, sv1);
    if (surface->IsUPeriodic()) {
      u1 = u0 + surface->UPeriod();
    } else {
      u0 = std::max(su0, u0 - grow_u);
      u1 = std::min(su1, u1 + grow_u);
    }
    if (surface->IsVPeriodic()) {
      v1 = v0 + surface->VPeriod();
    } else {
      v0 = std::max(sv0, v0 - grow_v);
      v1 = std::min(sv1, v1 + grow_v);
    }
    BRepBuilderAPI_MakeFace maker(surface, u0, u1, v0, v1, kTolerance);
    if (!maker.IsDone()) {
      throw std::runtime_error("midsurface: a curved wall's mid-surface could not be built");
    }
    TopoDS_Face face = maker.Face();
    if (wall.mid_face.Orientation() == TopAbs_REVERSED) {
      face.Reverse();
    }
    return face;
  }

  double reach() const { return m_reach; }

private:
  std::optional<Wall> planar_wall(int a, int b) const {
    Wall wall;
    wall.first = a;
    wall.second = b;
    wall.planar = true;
    const gp_Pln pa = oriented_plane(m_copy.face(a));
    const gp_Pln pb = oriented_plane(m_copy.face(b));
    const gp_Dir na = pa.Axis().Direction();
    const gp_Dir nb = pb.Axis().Direction();
    const double facing = -na.Dot(nb);
    if (facing < std::cos(kMaxTaper)) {
      return std::nullopt;
    }
    wall.first_normal = na;
    wall.second_normal = nb;
    wall.first_c = na.XYZ().Dot(pa.Location().XYZ());
    wall.second_c = nb.XYZ().Dot(pb.Location().XYZ());
    // Each face lies on the material's side of the other (points inside
    // the faces: planes at an angle cross somewhere).
    const gp_Pnt on_a = point_in(m_copy.face(a), pa.Location());
    const gp_Pnt on_b = point_in(m_copy.face(b), pb.Location());
    const double a_from_b = nb.XYZ().Dot(on_a.XYZ()) - wall.second_c;
    const double b_from_a = na.XYZ().Dot(on_b.XYZ()) - wall.first_c;
    if (a_from_b >= -kTolerance || b_from_a >= -kTolerance) {
      return std::nullopt;
    }
    // The plane halfway: the points as far from both planes.
    const gp_Vec difference(na.XYZ() - nb.XYZ());
    const gp_Dir m(difference);
    const double s = a_from_b / difference.Magnitude();
    const gp_Pnt origin = on_a.Translated(gp_Vec(m) * s);
    wall.plane = gp_Pln(origin, m);
    wall.tapered = gp_Vec(na).Crossed(gp_Vec(nb)).Magnitude() > kParallel;
    // The footprint: the mid plane where both faces' prisms along its
    // normal overlap.
    const TopoDS_Shape both = common_of(prism_of(m_copy.face(a), m, -m_reach, m_reach),
                                        prism_of(m_copy.face(b), m, -m_reach, m_reach));
    wall.footprint = faces_of(common_of(plane_face(wall.plane), both));
    wall.area = area_of(compound_of(wall.footprint));
    if (wall.area <= 1.0e-9) {
      return std::nullopt;
    }
    if (!wall.tapered) {
      wall.thickness = wall.first_c + wall.second_c;
      wall.min_thickness = wall.thickness;
      wall.max_thickness = wall.thickness;
    } else {
      // Linear over the plane: its extremes on the footprint's boundary,
      // its mean at the footprint's centre.
      wall.min_thickness = Precision::Infinite();
      wall.max_thickness = 0.0;
      for (const TopoDS_Face& face : wall.footprint) {
        for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
          const BRepAdaptor_Curve curve(TopoDS::Edge(edges.Current()));
          for (int k = 0; k <= 8; ++k) {
            const double t = curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / 8.0;
            const double here = wall.thickness_at(curve.Value(t));
            wall.min_thickness = std::min(wall.min_thickness, here);
            wall.max_thickness = std::max(wall.max_thickness, here);
          }
        }
      }
      GProp_GProps props;
      BRepGProp::SurfaceProperties(compound_of(wall.footprint), props);
      wall.thickness = wall.thickness_at(props.CentreOfMass());
    }
    if (wall.min_thickness <= kTolerance) {
      return std::nullopt;
    }
    return wall;
  }

  std::optional<Wall> offset_wall(int a, int b) const {
    const TopoDS_Face& fa = m_copy.face(a);
    const TopoDS_Face& fb = m_copy.face(b);
    // Each face's points projected onto the other's surface: the same
    // distance into the material everywhere, the normals facing back.
    double least = Precision::Infinite();
    double most = 0.0;
    double sum = 0.0;
    int count = 0;
    const std::array<std::pair<TopoDS_Face, TopoDS_Face>, 2> ways{{{fa, fb}, {fb, fa}}};
    for (const auto& [from, to] : ways) {
      const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(to);
      const BRepAdaptor_Surface target(to);
      for (const Sample& sample : spread_over(from)) {
        GeomAPI_ProjectPointOnSurf projector(sample.at, surface);
        if (projector.NbPoints() == 0) {
          return std::nullopt;
        }
        const gp_Pnt foot = projector.NearestPoint();
        const double d = projector.LowerDistance();
        if (d <= kTolerance) {
          return std::nullopt;
        }
        if (gp_Vec(sample.at, foot).Normalized().Dot(gp_Vec(sample.normal)) > -(1.0 - 1.0e-6)) {
          return std::nullopt;
        }
        double u = 0.0;
        double v = 0.0;
        projector.LowerDistanceParameters(u, v);
        gp_Pnt at;
        gp_Dir normal;
        if (!outward(target, to, u, v, at, normal) || normal.Dot(sample.normal) > -(1.0 - 1.0e-6)) {
          return std::nullopt;
        }
        least = std::min(least, d);
        most = std::max(most, d);
        sum += d;
        ++count;
      }
    }
    if (count == 0 || most - least > 1.0e-5 + 1.0e-5 * most) {
      return std::nullopt;
    }
    Wall wall;
    wall.first = a;
    wall.second = b;
    wall.thickness = sum / count;
    wall.min_thickness = wall.thickness;
    wall.max_thickness = wall.thickness;
    // The first face moved halfway in, cut to where the second face's
    // solid of the wall's thickness reaches.
    const std::vector<TopoDS_Face> half = faces_of(inward_offset(fa, wall.thickness / 2.0, false));
    if (half.empty()) {
      return std::nullopt;
    }
    wall.mid_face = half.front();
    const TopoDS_Shape reach = inward_offset(fb, wall.thickness, true);
    wall.footprint = faces_of(common_of(compound_of(half), reach));
    wall.area = area_of(compound_of(wall.footprint));
    if (wall.area <= 1.0e-9) {
      return std::nullopt;
    }
    return wall;
  }

  const Shape& m_copy;
  double m_reach = 0.0;
  Bnd_Box m_box;
};

// Walls on one mid-surface: one patch.
struct Patch {
  std::vector<Wall> walls;
  TopoDS_Face surface; // the mid-surface spanning the body around the footprint
  std::vector<TopoDS_Shape> slabs;
  std::vector<TopoDS_Face> footprint;
  std::vector<TopoDS_Shape> pieces;
};

// True when the planar wall lies on the patch's plane (turned over when it
// faces the other way).
bool same_plane(const Wall& one, Wall& other) {
  const gp_Dir m = one.plane.Axis().Direction();
  const gp_Dir n = other.plane.Axis().Direction();
  if (std::abs(m.Dot(n)) < 1.0 - 1.0e-12) {
    return false;
  }
  if (std::abs(gp_Vec(one.plane.Location(), other.plane.Location()).Dot(gp_Vec(m))) > 1.0e-7) {
    return false;
  }
  if (m.Dot(n) < 0.0) {
    std::swap(other.first, other.second);
    std::swap(other.first_normal, other.second_normal);
    std::swap(other.first_c, other.second_c);
    other.plane = gp_Pln(other.plane.Location(), m);
  }
  return true;
}

// The material between a wall's faces over its footprint.
std::vector<TopoDS_Shape> slabs_of(const Wall& wall, const TopoDS_Shape& body) {
  std::vector<TopoDS_Shape> slabs;
  for (const TopoDS_Face& face : wall.footprint) {
    if (wall.planar) {
      const gp_Dir m = wall.plane.Axis().Direction();
      if (!wall.tapered) {
        slabs.push_back(prism_of(face, m, -wall.thickness / 2.0, wall.thickness / 2.0));
      } else {
        const double half = wall.max_thickness / 2.0 * (1.0 + 1.0e-3) + kTolerance;
        slabs.push_back(common_of(prism_of(face, m, -half, half), body));
      }
    } else {
      // From the second face's surface out through the first's.
      const TopoDS_Shape low = inward_offset(face, wall.thickness / 2.0, false);
      slabs.push_back(offset_of(low, wall.thickness, true, false));
    }
  }
  return slabs;
}

std::vector<std::string> names_of(const Shape& body, const std::vector<int>& faces) {
  std::vector<std::string> names;
  for (const int face : faces) {
    const std::string name = detail::primary_name(body, face);
    if (!name.empty() && std::find(names.begin(), names.end(), name) == names.end()) {
      names.push_back(name);
    }
  }
  return names;
}

} // namespace

MidsurfaceResult midsurface(const std::string& feature, const Shape& body,
                            const std::vector<std::pair<std::string, std::string>>& pairs) {
  detail::require_surfaces(body.occt(), "midsurface");
  if (!TopExp_Explorer(body.occt(), TopAbs_SOLID).More()) {
    throw std::invalid_argument(placed_error("Midsurface needs a solid body; the body picked has no solid",
                                             "midsurface: the body has no solid", {}));
  }
  // The pairs' faces before any work: a name that finds nothing is refused.
  std::vector<std::pair<std::vector<int>, std::vector<int>>> asked;
  for (const auto& [one, other] : pairs) {
    asked.emplace_back(detail::resolve_faces(body, {one}, "face"), detail::resolve_faces(body, {other}, "face"));
  }
  return detail::run("midsurface", [&] {
    const ShapePtr copy = detail::working_copy(body);
    const Search search(*copy);
    MidsurfaceResult result;

    // 1. The walls.
    std::vector<Wall> walls;
    std::set<int> paired;
    if (asked.empty()) {
      for (const auto& [a, b] : search.candidates()) {
        std::optional<Wall> wall = search.wall(a, b);
        if (!wall) {
          continue;
        }
        // Thinner than the region where the faces face each other is wide.
        double perimeter = 0.0;
        for (const TopoDS_Face& face : wall->footprint) {
          perimeter += length_of(face);
        }
        const double width = perimeter > 0.0 ? 2.0 * wall->area / perimeter : 0.0;
        if (wall->max_thickness >= width) {
          continue;
        }
        paired.insert(wall->first);
        paired.insert(wall->second);
        walls.push_back(std::move(*wall));
      }
    } else {
      std::set<std::pair<int, int>> taken;
      for (const auto& [ones, others] : asked) {
        bool found = false;
        for (const int a : ones) {
          for (const int b : others) {
            if (a == b || !taken.insert({std::min(a, b), std::max(a, b)}).second) {
              continue;
            }
            std::optional<Wall> wall = search.wall(a, b);
            if (wall) {
              found = true;
              paired.insert(wall->first);
              paired.insert(wall->second);
              walls.push_back(std::move(*wall));
            }
          }
        }
        if (!found) {
          ++result.unmatched_pairs;
          std::vector<int> both = ones;
          both.insert(both.end(), others.begin(), others.end());
          for (const std::string& name : names_of(body, both)) {
            if (std::find(result.unmatched.begin(), result.unmatched.end(), name) == result.unmatched.end()) {
              result.unmatched.push_back(name);
            }
          }
        }
      }
    }
    if (walls.empty()) {
      if (asked.empty()) {
        throw std::invalid_argument(placed_error(
            "No thin wall was found in the body: no face has an opposite face, parallel or at a constant "
            "distance, that is closer than the wall is wide",
            "midsurface: no wall found", {}));
      }
      std::vector<ErrorPlace> places;
      for (const std::string& name : result.unmatched) {
        places.push_back(face_place(name));
      }
      throw std::invalid_argument(placed_error(
          "None of the picked face pairs are the two opposite faces of a wall",
          "midsurface: no picked pair is a wall", places));
    }

    // 2. Walls on one plane are one patch.
    std::vector<Patch> patches;
    for (Wall& wall : walls) {
      Patch* home = nullptr;
      if (wall.planar) {
        for (Patch& patch : patches) {
          if (patch.walls.front().planar && same_plane(patch.walls.front(), wall)) {
            home = &patch;
            break;
          }
        }
      }
      if (home == nullptr) {
        patches.emplace_back();
        home = &patches.back();
      }
      home->footprint.insert(home->footprint.end(), wall.footprint.begin(), wall.footprint.end());
      home->walls.push_back(std::move(wall));
    }

    // 3. Each patch through the material that is no other wall's.
    double thickest = 0.0;
    for (const Patch& patch : patches) {
      for (const Wall& wall : patch.walls) {
        thickest = std::max(thickest, wall.max_thickness);
      }
    }
    for (Patch& patch : patches) {
      for (const Wall& wall : patch.walls) {
        const std::vector<TopoDS_Shape> slabs = slabs_of(wall, copy->occt());
        patch.slabs.insert(patch.slabs.end(), slabs.begin(), slabs.end());
      }
      const Wall& lead = patch.walls.front();
      patch.surface = lead.planar ? search.plane_face(lead.plane) : search.offset_face(lead, 3.0 * thickest);
    }
    std::vector<TopoDS_Shape> extended;
    for (std::size_t p = 0; p < patches.size(); ++p) {
      std::vector<TopoDS_Shape> others;
      for (std::size_t q = 0; q < patches.size(); ++q) {
        if (q != p) {
          others.insert(others.end(), patches[q].slabs.begin(), patches[q].slabs.end());
        }
      }
      const TopoDS_Shape room = others.empty() ? copy->occt() : boolean_of<BRepAlgoAPI_Cut>(copy->occt(), others);
      extended.push_back(compound_of(faces_of(common_of(patches[p].surface, room))));
    }

    // 4. The patches split where they cross; the pieces with part of
    // their footprint kept. One patch crosses nothing: OCCT's general
    // fuse refuses a single argument (too few to intersect), and its
    // faces are the pieces as they are.
    const bool several = extended.size() > 1;
    BRepAlgoAPI_BuilderAlgo split;
    if (several) {
      NCollection_List<TopoDS_Shape> arguments;
      for (const TopoDS_Shape& shape : extended) {
        arguments.Append(shape);
      }
      split.SetArguments(arguments);
      split.SetNonDestructive(true);
      split.SetRunParallel(false);
      detail::build(split);
      if (!split.IsDone() || split.HasErrors()) {
        throw std::runtime_error("midsurface: the walls' mid-surfaces could not be trimmed where they meet");
      }
    }
    FaceSet kept;
    std::vector<TopoDS_Shape> faces;
    for (std::size_t p = 0; p < patches.size(); ++p) {
      for (const TopoDS_Face& face : faces_of(extended[p])) {
        std::vector<TopoDS_Face> images;
        if (several) {
          for (const TopoDS_Shape& image : split.Modified(face)) {
            images.push_back(TopoDS::Face(image));
          }
        }
        if (images.empty() && (!several || !split.IsDeleted(face))) {
          images.push_back(face);
        }
        for (const TopoDS_Face& image : images) {
          if (kept.Contains(image) || !overlap({image}, patches[p].footprint)) {
            continue;
          }
          kept.Add(image);
          faces.push_back(image);
          patches[p].pieces.push_back(image);
        }
      }
    }
    if (faces.empty()) {
      throw std::runtime_error("midsurface: no piece of the walls' mid-surfaces was left");
    }

    // One shell where every edge has at most two faces, else a compound.
    const TopoDS_Compound all = compound_of(faces);
    AncestorMap edge_faces;
    TopExp::MapShapesAndAncestors(all, TopAbs_EDGE, TopAbs_FACE, edge_faces);
    bool manifold = true;
    for (int i = 1; i <= edge_faces.Extent(); ++i) {
      FaceSet distinct;
      for (const TopoDS_Shape& face : edge_faces.FindFromIndex(i)) {
        distinct.Add(face);
      }
      manifold = manifold && distinct.Extent() <= 2;
    }
    TopoDS_Shape made = all;
    if (manifold) {
      BRep_Builder builder;
      TopoDS_Shell shell;
      builder.MakeShell(shell);
      for (const TopoDS_Shape& face : faces) {
        builder.Add(shell, face);
      }
      made = shell;
    }

    // The patches in a geometric order, named by a face of their first
    // side.
    std::vector<std::size_t> order;
    std::vector<detail::ShapeKey> keys(patches.size());
    for (std::size_t p = 0; p < patches.size(); ++p) {
      if (!patches[p].pieces.empty()) {
        keys[p] = detail::shape_key(compound_of(patches[p].pieces));
        order.push_back(p);
      }
    }
    std::sort(order.begin(), order.end(), [&](std::size_t x, std::size_t y) { return keys[x] < keys[y]; });
    detail::FaceNamer namer(made);
    for (std::size_t k = 0; k < order.size(); ++k) {
      const Patch& patch = patches[order[k]];
      std::vector<int> firsts;
      std::vector<int> seconds;
      double weighted = 0.0;
      double footprint = 0.0;
      MidsurfacePatch out;
      out.min_thickness = Precision::Infinite();
      for (const Wall& wall : patch.walls) {
        firsts.push_back(wall.first);
        seconds.push_back(wall.second);
        weighted += wall.thickness * wall.area;
        footprint += wall.area;
        out.min_thickness = std::min(out.min_thickness, wall.min_thickness);
        out.max_thickness = std::max(out.max_thickness, wall.max_thickness);
      }
      out.first = names_of(body, firsts);
      out.second = names_of(body, seconds);
      out.thickness = footprint > 0.0 ? weighted / footprint : patch.walls.front().thickness;
      out.area = area_of(compound_of(patch.pieces));
      out.face = out.first.empty() ? face_name(feature, "mid", std::to_string(k + 1))
                                   : face_name(feature, "mid", out.first.front());
      for (const TopoDS_Shape& piece : patch.pieces) {
        if (namer.contains(piece) && !namer.named(piece)) {
          namer.add(piece, out.face);
        }
      }
      result.patches.push_back(std::move(out));
    }
    namer.finish();
    result.shape = namer.shape();

    // Faces left out: neither paired nor along a wall's edge or where
    // walls meet (a face touching two paired faces: a rim, a rib's top, a
    // fillet between walls).
    if (asked.empty()) {
      for (int i = 0; i < body.face_count(); ++i) {
        if (paired.count(i) != 0) {
          continue;
        }
        std::set<int> beside;
        for (int e = 0; e < body.edge_count(); ++e) {
          const std::array<int, 2> sides = body.edge_faces(e);
          if (sides[0] == i && sides[1] >= 0 && paired.count(sides[1]) != 0) {
            beside.insert(sides[1]);
          } else if (sides[1] == i && sides[0] >= 0 && paired.count(sides[0]) != 0) {
            beside.insert(sides[0]);
          }
        }
        if (beside.size() < 2) {
          const std::string name = detail::primary_name(body, i);
          if (!name.empty()) {
            result.unmatched.push_back(name);
          }
        }
      }
    }
    return result;
  });
}

} // namespace mitcad::geometry
