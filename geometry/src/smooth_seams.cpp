// SPDX-License-Identifier: MIT
#include "mitcad/geometry/smooth_seams.hpp"

#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstddef>
#include <exception>
#include <numeric>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepLib.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAbs_Shape.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <OSD_Parallel.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp_Ax1.hxx>
#include <gp_Cone.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>
#include <gp_Sphere.hxx>
#include <gp_Torus.hxx>

namespace mitcad::geometry {

std::string unsplit_face_name(const std::string& name) {
  std::string whole;
  whole.reserve(name.size());
  std::size_t i = 0;
  while (i < name.size()) {
    if (name[i] == '#') {
      std::size_t digits = i + 1;
      while (digits < name.size() && std::isdigit(static_cast<unsigned char>(name[digits])) != 0) {
        ++digits;
      }
      // A piece number: digits after the '#' up to the end of the name or
      // a character that is no part of a word (`)`, `]`, `|`, another '#').
      const bool ends = digits == name.size() ||
                        (std::isalnum(static_cast<unsigned char>(name[digits])) == 0 && name[digits] != '_');
      if (digits > i + 1 && ends) {
        i = digits;
        continue;
      }
    }
    whole += name[i];
    ++i;
  }
  return whole;
}

bool has_surface(const TopoDS_Face& face) {
  if (face.IsNull()) {
    return false;
  }
  TopLoc_Location location;
  return !BRep_Tool::Surface(face, location).IsNull();
}

bool smooth_across(const TopoDS_Edge& edge, const TopoDS_Face& first, const TopoDS_Face& second) {
  if (edge.IsNull() || first.IsNull() || second.IsNull()) {
    return false;
  }
  try {
    if (BRep_Tool::Degenerated(edge) || !BRep_Tool::IsGeometric(edge)) {
      return false;
    }
    // A face without a surface (a mesh face, or one an operation left with
    // its triangulation only and its edges' p-curves stored on no surface,
    // mitcad#3047): no smoothness can be worked out, and OCCT's test reads
    // both surfaces without checking them (a crash, not an exception). The
    // edge stays drawn.
    if (!has_surface(first) || !has_surface(second)) {
      return false;
    }
    // A continuity the builder coded (a primitive's seam, a fillet's
    // boundary) is taken as it is.
    if (BRep_Tool::Continuity(edge, first, second) > GeomAbs_C0) {
      return true;
    }
    // Sampled along the edge: the surfaces' normals on both sides, and
    // their derivatives across it (a seam on a periodic elementary surface
    // is CN without sampling).
    return BRepLib::ContinuityOfFaces(edge, first, second, kSmoothSeamAngle) >= GeomAbs_G1;
  } catch (const Standard_Failure&) {
    return false;
  }
}

namespace {

constexpr double kPi = 3.14159265358979323846;

bool analytic(GeomAbs_SurfaceType type) {
  return type == GeomAbs_Plane || type == GeomAbs_Cylinder || type == GeomAbs_Cone || type == GeomAbs_Sphere ||
         type == GeomAbs_Torus;
}

bool same_length(double a, double b) { return std::abs(a - b) <= kOneSurfaceLength; }

// Two directions along one line, either way.
bool parallel(const gp_Dir& a, const gp_Dir& b) {
  const double angle = a.Angle(b);
  return angle <= kOneSurfaceAngle || kPi - angle <= kOneSurfaceAngle;
}

// Two axes as lines: parallel, and each one's origin on the other's line
// (wherever on the line the origins are).
bool same_line(const gp_Ax1& a, const gp_Ax1& b) {
  return parallel(a.Direction(), b.Direction()) && gp_Lin(a).Distance(b.Location()) <= kOneSurfaceLength &&
         gp_Lin(b).Distance(a.Location()) <= kOneSurfaceLength;
}

bool same_point(const gp_Pnt& a, const gp_Pnt& b) { return a.Distance(b) <= kOneSurfaceLength; }

// Two analytic surfaces of one type, placed: whether they are one surface.
bool same_surface(const BRepAdaptor_Surface& a, const BRepAdaptor_Surface& b) {
  switch (a.GetType()) {
  case GeomAbs_Plane: {
    const gp_Pln p = a.Plane();
    const gp_Pln q = b.Plane();
    return parallel(p.Axis().Direction(), q.Axis().Direction()) && p.Distance(q.Location()) <= kOneSurfaceLength &&
           q.Distance(p.Location()) <= kOneSurfaceLength;
  }
  case GeomAbs_Cylinder: {
    const gp_Cylinder p = a.Cylinder();
    const gp_Cylinder q = b.Cylinder();
    return same_line(p.Axis(), q.Axis()) && same_length(p.Radius(), q.Radius());
  }
  case GeomAbs_Cone: {
    // The whole cone through the apex: the half-angle's size, the axis
    // either way.
    const gp_Cone p = a.Cone();
    const gp_Cone q = b.Cone();
    return same_point(p.Apex(), q.Apex()) && parallel(p.Axis().Direction(), q.Axis().Direction()) &&
           std::abs(std::abs(p.SemiAngle()) - std::abs(q.SemiAngle())) <= kOneSurfaceAngle;
  }
  case GeomAbs_Sphere: {
    const gp_Sphere p = a.Sphere();
    const gp_Sphere q = b.Sphere();
    return same_point(p.Location(), q.Location()) && same_length(p.Radius(), q.Radius());
  }
  case GeomAbs_Torus: {
    const gp_Torus p = a.Torus();
    const gp_Torus q = b.Torus();
    return same_line(p.Axis(), q.Axis()) && same_point(p.Location(), q.Location()) &&
           same_length(p.MajorRadius(), q.MajorRadius()) && same_length(p.MinorRadius(), q.MinorRadius());
  }
  default:
    return true;
  }
}

// The names of a named shape's faces without their "#k" piece numbers, by
// face index, the empty ones left out (mitcad#5649): worked out once for
// all its edges, where one_surface worked them out again at each edge.
// Empty without `named`.
using WholeNames = std::vector<std::vector<std::string>>;

WholeNames whole_face_names(const Shape* named) {
  WholeNames whole;
  if (named == nullptr) {
    return whole;
  }
  whole.resize(static_cast<std::size_t>(named->face_count()));
  for (int i = 0; i < named->face_count(); ++i) {
    for (const std::string& name : named->face_names(i)) {
      std::string unsplit = unsplit_face_name(name);
      if (!unsplit.empty()) {
        whole[static_cast<std::size_t>(i)].push_back(std::move(unsplit));
      }
    }
  }
  return whole;
}

// Whether two different faces that meet at `edge` lie on one surface:
// OCCT's same surface at the same place, or two pieces of one named face
// (`whole`, its faces' names without their piece numbers) that are not on
// different surfaces (different_piece_surfaces). Only reads the faces and
// the names.
bool one_surface(const TopoDS_Edge& edge, const TopoDS_Face& first, const TopoDS_Face& second, const Shape* named,
                 const WholeNames& whole) {
  TopLoc_Location at_first;
  TopLoc_Location at_second;
  const occ::handle<Geom_Surface>& surface_first = BRep_Tool::Surface(first, at_first);
  const occ::handle<Geom_Surface>& surface_second = BRep_Tool::Surface(second, at_second);
  if (!surface_first.IsNull() && surface_first.get() == surface_second.get() && at_first.IsEqual(at_second)) {
    return true;
  }
  if (named == nullptr) {
    return false;
  }
  const int i = named->face_index(first);
  const int j = named->face_index(second);
  if (i < 0 || j < 0 || static_cast<std::size_t>(i) >= whole.size() || static_cast<std::size_t>(j) >= whole.size()) {
    return false;
  }
  bool pieces = false;
  for (const std::string& a : whole[static_cast<std::size_t>(i)]) {
    for (const std::string& b : whole[static_cast<std::size_t>(j)]) {
      if (a == b) {
        pieces = true;
        break;
      }
    }
    if (pieces) {
      break;
    }
  }
  return pieces && !different_piece_surfaces(edge, first, second);
}

// Whether the edge between two different faces is left out: one surface,
// smooth across.
bool hidden_between(const TopoDS_Edge& edge, const TopoDS_Face& first, const TopoDS_Face& second,
                    const Shape* named, const WholeNames& whole) {
  return one_surface(edge, first, second, named, whole) && smooth_across(edge, first, second);
}

// Points along an edge at which two free-form pieces' curvatures are
// compared (different_piece_surfaces): enough to meet the largest
// difference round a swept circle (it varies with the cosine of the angle
// round it) within a few per cent.
constexpr int kCurvatureSamples = 8;

// A surface's normal curvature across an edge at the edge's parameter `t`
// (different_piece_surfaces): at the edge's p-curve on `face`, in the
// direction in the tangent plane perpendicular to the edge, signed by the
// surface's own normal (Su x Sv), which is returned in `normal`. False
// where it cannot be worked out (no p-curve, a degenerate point).
bool curvature_across(const TopoDS_Edge& edge, const TopoDS_Face& face, const BRepAdaptor_Surface& surface, double t,
                      double& curvature, gp_Vec& normal) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
  if (pcurve.IsNull()) {
    return false;
  }
  gp_Pnt2d uv;
  gp_Vec2d dt; // the p-curve's derivative
  pcurve->D1(t, uv, dt);
  gp_Pnt point;
  gp_Vec du;
  gp_Vec dv;
  gp_Vec duu;
  gp_Vec dvv;
  gp_Vec duv;
  surface.D2(uv.X(), uv.Y(), point, du, dv, duu, dvv, duv);
  // Degenerate (a pole, parallel derivatives, the p-curve standing still):
  // relative to the derivatives' sizes, whatever the parameters' scale.
  constexpr double kDegenerate = 1.0e-9;
  normal = du.Crossed(dv);
  if (normal.Magnitude() <= kDegenerate * du.Magnitude() * dv.Magnitude()) {
    return false;
  }
  normal.Normalize();
  const gp_Vec along = du * dt.X() + dv * dt.Y();
  gp_Vec across = normal.Crossed(along);
  if (along.Magnitude() <= 0.0 ||
      across.Magnitude() <= kDegenerate * (std::abs(dt.X()) * du.Magnitude() + std::abs(dt.Y()) * dv.Magnitude())) {
    return false;
  }
  across.Normalize();
  // `across` in the surface's parameters, a du + b dv (it lies in the
  // tangent plane): the first fundamental form's system.
  const double e = du.Dot(du);
  const double f = du.Dot(dv);
  const double g = dv.Dot(dv);
  const double det = e * g - f * f;
  if (!(det > 0.0)) {
    return false;
  }
  const double pu = across.Dot(du);
  const double pv = across.Dot(dv);
  const double a = (g * pu - f * pv) / det;
  const double b = (e * pv - f * pu) / det;
  const double first_form = e * a * a + 2.0 * f * a * b + g * b * b;
  if (!(first_form > 0.0)) {
    return false;
  }
  // The second fundamental form over the first, in that direction.
  curvature = (duu.Dot(normal) * a * a + 2.0 * duv.Dot(normal) * a * b + dvv.Dot(normal) * b * b) / first_form;
  return std::isfinite(curvature);
}

// Whether two free-form pieces' curvatures across their edge differ
// (different_piece_surfaces): the largest difference at kCurvatureSamples
// points along the edge against the largest curvature there. False when
// no point can be read on both.
bool curvature_differs(const TopoDS_Edge& edge, const TopoDS_Face& first, const TopoDS_Face& second) {
  double from = 0.0;
  double to = 0.0;
  if (BRep_Tool::CurveOnSurface(edge, first, from, to).IsNull() || !(to > from)) {
    return false;
  }
  const BRepAdaptor_Surface a(first, false);
  const BRepAdaptor_Surface b(second, false);
  double jump = 0.0;
  double largest = 0.0;
  int read = 0;
  for (int k = 0; k < kCurvatureSamples; ++k) {
    const double t = from + (to - from) * (k + 0.5) / kCurvatureSamples;
    double on_first = 0.0;
    double on_second = 0.0;
    gp_Vec normal_first;
    gp_Vec normal_second;
    if (!curvature_across(edge, first, a, t, on_first, normal_first) ||
        !curvature_across(edge, second, b, t, on_second, normal_second)) {
      continue;
    }
    // Both signed by the first piece's normal.
    if (normal_first.Dot(normal_second) < 0.0) {
      on_second = -on_second;
    }
    jump = std::max(jump, std::abs(on_first - on_second));
    largest = std::max({largest, std::abs(on_first), std::abs(on_second)});
    ++read;
  }
  return read > 0 && jump > kOneSurfaceCurvature * largest + kOneSurfaceFlat;
}

// Below this many edges smooth_seams judges them one after another: the
// threads' start costs more than it spares.
constexpr int kSeamsInParallel = 64;

} // namespace

bool different_analytic_surfaces(const TopoDS_Face& first, const TopoDS_Face& second) {
  if (first.IsNull() || second.IsNull()) {
    return false;
  }
  try {
    // With the faces' locations; no bounds are needed.
    const BRepAdaptor_Surface a(first, false);
    const BRepAdaptor_Surface b(second, false);
    if (!analytic(a.GetType()) || !analytic(b.GetType())) {
      return false;
    }
    if (a.GetType() != b.GetType()) {
      return true;
    }
    return !same_surface(a, b);
  } catch (const Standard_Failure&) {
    return false;
  }
}

bool different_piece_surfaces(const TopoDS_Edge& edge, const TopoDS_Face& first, const TopoDS_Face& second) {
  if (edge.IsNull() || !has_surface(first) || !has_surface(second)) {
    return false;
  }
  try {
    const bool analytic_first = analytic(BRepAdaptor_Surface(first, false).GetType());
    const bool analytic_second = analytic(BRepAdaptor_Surface(second, false).GetType());
    if (analytic_first && analytic_second) {
      return different_analytic_surfaces(first, second);
    }
    if (analytic_first != analytic_second) {
      return true;
    }
    return curvature_differs(edge, first, second);
  } catch (const Standard_Failure&) {
    return false;
  }
}

ShapeMap smooth_seams(const TopoDS_Shape& shape, const Shape* named) {
  ShapeMap seams;
  if (shape.IsNull()) {
    return seams;
  }
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_at;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces_at);
  const WholeNames whole = whole_face_names(named);
  // Each edge judged on its own, on all cores (mitcad#5649: a dense
  // design's body of 1600 edges took 0.9 to 1 s for its edge copies, all
  // but the copies made, each time a state of it was drawn): the tasks only
  // read the shape and the names, each writes its own flag. The seams are
  // then added in the edges' order, as before.
  const auto& edges = faces_at; // read only by the tasks
  const int count = edges.Extent();
  std::vector<char> hidden(static_cast<std::size_t>(count), 0);
  OSD_Parallel::For(
      0, count,
      [&edges, &hidden, &whole, named](int k) {
        const int i = k + 1;
        const TopoDS_Edge& edge = TopoDS::Edge(edges.FindKey(i));
        const NCollection_List<TopoDS_Shape>& faces = edges.FindFromIndex(i);
        bool seam = false;
        try {
          if (faces.Extent() == 1) {
            // A seam: the face on both sides.
            const TopoDS_Face& face = TopoDS::Face(faces.First());
            seam = BRep_Tool::IsClosed(edge, face) && smooth_across(edge, face, face);
          } else if (faces.Extent() == 2) {
            const TopoDS_Face& first = TopoDS::Face(faces.First());
            const TopoDS_Face& second = TopoDS::Face(faces.Last());
            seam = hidden_between(edge, first, second, named, whole);
          }
        } catch (const Standard_Failure&) {
          seam = false; // drawn, as an edge that cannot be judged is
        } catch (const std::exception&) {
          seam = false;
        }
        hidden[static_cast<std::size_t>(k)] = seam ? 1 : 0;
      },
      count < kSeamsInParallel);
  for (int i = 1; i <= count; ++i) {
    if (hidden[static_cast<std::size_t>(i - 1)] != 0) {
      seams.Add(edges.FindKey(i));
    }
  }
  return seams;
}

std::vector<std::uint32_t> smooth_surface_groups(const Shape& shape) {
  const int count = shape.face_count();
  std::vector<int> root(static_cast<std::size_t>(count > 0 ? count : 0));
  std::iota(root.begin(), root.end(), 0);
  const auto find = [&root](int face) {
    while (root[static_cast<std::size_t>(face)] != face) {
      int& up = root[static_cast<std::size_t>(face)];
      up = root[static_cast<std::size_t>(up)];
      face = up;
    }
    return face;
  };
  if (count > 0 && !shape.occt().IsNull()) {
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_at;
    TopExp::MapShapesAndUniqueAncestors(shape.occt(), TopAbs_EDGE, TopAbs_FACE, faces_at);
    const WholeNames whole = whole_face_names(&shape);
    for (int i = 1; i <= faces_at.Extent(); ++i) {
      const NCollection_List<TopoDS_Shape>& faces = faces_at(i);
      if (faces.Extent() != 2) {
        continue;
      }
      const TopoDS_Face& first = TopoDS::Face(faces.First());
      const TopoDS_Face& second = TopoDS::Face(faces.Last());
      const int a = shape.face_index(first);
      const int b = shape.face_index(second);
      if (a < 0 || b < 0 || a == b) {
        continue;
      }
      if (hidden_between(TopoDS::Edge(faces_at.FindKey(i)), first, second, &shape, whole)) {
        const int ra = find(a);
        const int rb = find(b);
        root[static_cast<std::size_t>(ra > rb ? ra : rb)] = ra < rb ? ra : rb;
      }
    }
  }
  std::vector<std::uint32_t> groups(root.size());
  std::unordered_map<int, std::uint32_t> number;
  for (int face = 0; face < count; ++face) {
    const int top = find(face);
    const auto [at, added] = number.emplace(top, static_cast<std::uint32_t>(number.size()));
    (void)added;
    groups[static_cast<std::size_t>(face)] = at->second;
  }
  return groups;
}

} // namespace mitcad::geometry
