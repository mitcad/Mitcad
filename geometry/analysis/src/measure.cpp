// SPDX-License-Identifier: MIT
#include "mitcad/analysis/measure.hpp"

#include <algorithm>
#include <cmath>
#include <limits>
#include <optional>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepClass3d_SolidExplorer.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepGProp_Face.hxx>
#include <BRepTools.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Builder.hxx>
#include <BRep_CurveRepresentation.hxx>
#include <BRep_GCurve.hxx>
#include <BRep_TEdge.hxx>
#include <BRep_Tool.hxx>
#include <BVH_Tools.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_OffsetCurve.hxx>
#include <Geom2d_TrimmedCurve.hxx>
#include <GeomLib_IsPlanarSurface.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_OffsetCurve.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_SweptSurface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <Message_ProgressScope.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Poly_Triangulation.hxx>
#include <Precision.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Circ.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Sphere.hxx>
#include <gp_Trsf.hxx>
#include <gp_XY.hxx>
#include <string>

#include "convert.hpp"

namespace mitcad::analysis {

namespace {

constexpr double kPi = 3.14159265358979323846;

void require(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    throw Error("cannot measure a null shape");
  }
}

// Outward normal of a planar face.
std::optional<gp_Dir> plane_normal(const TopoDS_Shape& shape) {
  if (shape.ShapeType() != TopAbs_FACE) {
    return std::nullopt;
  }
  const TopoDS_Face& face = TopoDS::Face(shape);
  if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Plane) {
    return std::nullopt;
  }
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  // BRepGProp_Face gives the normal with the face orientation applied.
  gp_Pnt point;
  gp_Vec normal;
  BRepGProp_Face(face).Normal(0.5 * (u0 + u1), 0.5 * (v0 + v1), point, normal);
  if (normal.Magnitude() <= gp::Resolution()) {
    return std::nullopt;
  }
  return gp_Dir(normal);
}

// Direction of a linear edge, along its orientation.
std::optional<gp_Dir> line_direction(const TopoDS_Shape& shape) {
  if (shape.ShapeType() != TopAbs_EDGE) {
    return std::nullopt;
  }
  const TopoDS_Edge& edge = TopoDS::Edge(shape);
  if (BRep_Tool::Degenerated(edge)) {
    return std::nullopt;
  }
  const BRepAdaptor_Curve curve(edge);
  if (curve.GetType() != GeomAbs_Line) {
    return std::nullopt;
  }
  gp_Dir direction = curve.Line().Direction();
  if (edge.Orientation() == TopAbs_REVERSED) {
    direction.Reverse();
  }
  return direction;
}

// The vertex two edges share, if any.
std::optional<gp_Pnt> common_vertex(const TopoDS_Edge& a, const TopoDS_Edge& b, gp_Pnt& far_a,
                                    gp_Pnt& far_b) {
  TopoDS_Vertex a0;
  TopoDS_Vertex a1;
  TopoDS_Vertex b0;
  TopoDS_Vertex b1;
  TopExp::Vertices(a, a0, a1);
  TopExp::Vertices(b, b0, b1);
  const TopoDS_Vertex as[2] = {a0, a1};
  const TopoDS_Vertex bs[2] = {b0, b1};
  for (int i = 0; i < 2; ++i) {
    for (int j = 0; j < 2; ++j) {
      if (!as[i].IsNull() && as[i].IsSame(bs[j])) {
        far_a = BRep_Tool::Pnt(as[1 - i]);
        far_b = BRep_Tool::Pnt(bs[1 - j]);
        return BRep_Tool::Pnt(as[i]);
      }
    }
  }
  return std::nullopt;
}

double acute(double angle) { return angle > 0.5 * kPi ? kPi - angle : angle; }

// The plane of a planar face (its location applied).
std::optional<gp_Pln> face_plane(const TopoDS_Shape& shape) {
  if (shape.ShapeType() != TopAbs_FACE) {
    return std::nullopt;
  }
  const BRepAdaptor_Surface surface(TopoDS::Face(shape));
  if (surface.GetType() != GeomAbs_Plane) {
    return std::nullopt;
  }
  return surface.Plane();
}

// Whether a point of a face's plane lies in the face or on its boundary.
bool in_face(const TopoDS_Face& face, const gp_Pnt& point) {
  const double tolerance = std::max(BRep_Tool::Tolerance(face), Precision::Confusion());
  const BRepClass_FaceClassifier classifier(face, point, tolerance);
  const TopAbs_State state = classifier.State();
  return state == TopAbs_IN || state == TopAbs_ON;
}

// Points of a face to measure from (mitcad#716): a point inside it, then
// its vertices.
std::vector<gp_Pnt> points_of(const TopoDS_Face& face) {
  std::vector<gp_Pnt> points;
  gp_Pnt inner;
  if (BRepClass3d_SolidExplorer::FindAPointInTheFace(face, inner) && in_face(face, inner)) {
    points.push_back(inner);
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
  TopExp::MapShapes(face, TopAbs_VERTEX, vertices);
  for (int i = 1; i <= vertices.Extent(); ++i) {
    points.push_back(BRep_Tool::Pnt(TopoDS::Vertex(vertices.FindKey(i))));
  }
  return points;
}

// A point of `from` whose foot on the plane of `to` lies in `to`: the
// point and its foot.
std::optional<std::pair<gp_Pnt, gp_Pnt>> over(const TopoDS_Face& from, const TopoDS_Face& to,
                                               const gp_Pln& plane) {
  const gp_Vec normal(plane.Axis().Direction());
  for (const gp_Pnt& from_point : points_of(from)) {
    const double height = gp_Vec(plane.Location(), from_point).Dot(normal);
    const gp_Pnt foot = from_point.Translated(normal * -height);
    if (in_face(to, foot)) {
      return std::make_pair(from_point, foot);
    }
  }
  return std::nullopt;
}

// Two planar faces in parallel planes (mitcad#716): every point of one is
// at least the planes' gap from the other, so a point of one whose foot on
// the other's plane lies in the other gives the minimum, with that point
// and its foot as the closest points. BRepExtrema_DistShapeShape would
// instead pair every edge and vertex of the two faces, as its bounding
// boxes rule none of them out at the same gap: seconds for two walls with
// rows of holes. None when the faces are not such or no such point is
// found (faces side by side, or overlapping only away from the points
// tried). Parallel within Precision::Angular(): over faces of a few metres
// the planes then differ by nanometres at most.
std::optional<Distance> parallel_faces(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  const std::optional<gp_Pln> plane_a = face_plane(a);
  const std::optional<gp_Pln> plane_b = face_plane(b);
  if (!plane_a || !plane_b ||
      !plane_a->Axis().Direction().IsParallel(plane_b->Axis().Direction(), Precision::Angular())) {
    return std::nullopt;
  }
  const TopoDS_Face& face_a = TopoDS::Face(a);
  const TopoDS_Face& face_b = TopoDS::Face(b);
  gp_Pnt on_a;
  gp_Pnt on_b;
  if (const auto from_a = over(face_a, face_b, *plane_b)) {
    on_a = from_a->first;
    on_b = from_a->second;
  } else if (const auto from_b = over(face_b, face_a, *plane_a)) {
    on_a = from_b->second;
    on_b = from_b->first;
  } else {
    return std::nullopt;
  }
  Distance result;
  result.value = on_a.Distance(on_b);
  result.on_a = detail::vec(on_a);
  result.on_b = detail::vec(on_b);
  result.parallel_faces = true;
  return result;
}

// The spline definitions require_evaluable reads (mitcad#4095): what is
// wrong with one, in words, or nullptr.

constexpr const char* kKnotsOutOfOrder = "has knots that are not finite and increasing";
constexpr const char* kTooFewKnots = "has a number of knots that does not fit its degree and control points";
constexpr const char* kPointNotFinite = "has a control point that is not finite";
constexpr const char* kWeightNotPositive = "has a weight that is not positive and finite";

bool finite(const gp_Pnt& point) {
  return std::isfinite(point.X()) && std::isfinite(point.Y()) && std::isfinite(point.Z());
}

bool finite(const gp_Pnt2d& point) { return std::isfinite(point.X()) && std::isfinite(point.Y()); }

// The knots of one direction of a spline: `knot(i)` and `multiplicity(i)`
// for i in 1..count, and the knot sequence with repetitions that the
// evaluation searches (BSplCLib::Hunt).
template <class Knot, class Multiplicity>
const char* knots_problem(int count, int degree, int poles, bool periodic, Knot knot, Multiplicity multiplicity,
                          const NCollection_Array1<double>& sequence) {
  if (degree < 1 || count < 2 || poles < 2) {
    return kTooFewKnots;
  }
  int sum = 0;
  for (int i = 1; i <= count; ++i) {
    const double value = knot(i);
    if (!std::isfinite(value) || (i > 1 && !(value > knot(i - 1))) || multiplicity(i) < 1) {
      return kKnotsOutOfOrder;
    }
    sum += multiplicity(i);
  }
  // A periodic spline's last knot repeats its first.
  if ((periodic ? sum - multiplicity(count) : sum - degree - 1) != poles) {
    return kTooFewKnots;
  }
  if (sequence.Length() < 2 || (!periodic && sequence.Length() != sum)) {
    return kTooFewKnots;
  }
  for (int i = sequence.Lower(); i <= sequence.Upper(); ++i) {
    if (!std::isfinite(sequence(i)) || (i > sequence.Lower() && sequence(i) < sequence(i - 1))) {
      return kKnotsOutOfOrder;
    }
  }
  return nullptr;
}

template <class Spline>
const char* spline_curve_problem(const Spline& curve) {
  if (const char* problem =
          knots_problem(curve.NbKnots(), curve.Degree(), curve.NbPoles(), curve.IsPeriodic(),
                        [&curve](int i) { return curve.Knot(i); },
                        [&curve](int i) { return curve.Multiplicity(i); }, curve.KnotSequence())) {
    return problem;
  }
  const bool rational = curve.IsRational();
  for (int i = 1; i <= curve.NbPoles(); ++i) {
    if (!finite(curve.Pole(i))) {
      return kPointNotFinite;
    }
    if (rational && !(std::isfinite(curve.Weight(i)) && curve.Weight(i) > 0.0)) {
      return kWeightNotPositive;
    }
  }
  return nullptr;
}

const char* curve_problem(occ::handle<Geom_Curve> curve) {
  while (!curve.IsNull()) {
    if (const auto trimmed = occ::handle<Geom_TrimmedCurve>::DownCast(curve)) {
      curve = trimmed->BasisCurve();
    } else if (const auto offset = occ::handle<Geom_OffsetCurve>::DownCast(curve)) {
      curve = offset->BasisCurve();
    } else if (const auto spline = occ::handle<Geom_BSplineCurve>::DownCast(curve)) {
      return spline_curve_problem(*spline);
    } else {
      return nullptr;
    }
  }
  return nullptr;
}

const char* curve_problem(occ::handle<Geom2d_Curve> curve) {
  while (!curve.IsNull()) {
    if (const auto trimmed = occ::handle<Geom2d_TrimmedCurve>::DownCast(curve)) {
      curve = trimmed->BasisCurve();
    } else if (const auto offset = occ::handle<Geom2d_OffsetCurve>::DownCast(curve)) {
      curve = offset->BasisCurve();
    } else if (const auto spline = occ::handle<Geom2d_BSplineCurve>::DownCast(curve)) {
      return spline_curve_problem(*spline);
    } else {
      return nullptr;
    }
  }
  return nullptr;
}

const char* spline_surface_problem(const Geom_BSplineSurface& surface) {
  if (const char* problem = knots_problem(
          surface.NbUKnots(), surface.UDegree(), surface.NbUPoles(), surface.IsUPeriodic(),
          [&surface](int i) { return surface.UKnot(i); }, [&surface](int i) { return surface.UMultiplicity(i); },
          surface.UKnotSequence())) {
    return problem;
  }
  if (const char* problem = knots_problem(
          surface.NbVKnots(), surface.VDegree(), surface.NbVPoles(), surface.IsVPeriodic(),
          [&surface](int i) { return surface.VKnot(i); }, [&surface](int i) { return surface.VMultiplicity(i); },
          surface.VKnotSequence())) {
    return problem;
  }
  const bool rational = surface.IsURational() || surface.IsVRational();
  for (int u = 1; u <= surface.NbUPoles(); ++u) {
    for (int v = 1; v <= surface.NbVPoles(); ++v) {
      if (!finite(surface.Pole(u, v))) {
        return kPointNotFinite;
      }
      if (rational && !(std::isfinite(surface.Weight(u, v)) && surface.Weight(u, v) > 0.0)) {
        return kWeightNotPositive;
      }
    }
  }
  return nullptr;
}

// What is wrong with a face's surface, and whether it is the curve a swept
// surface is made of.
const char* surface_problem(occ::handle<Geom_Surface> surface, bool& of_curve) {
  of_curve = false;
  while (!surface.IsNull()) {
    if (const auto trimmed = occ::handle<Geom_RectangularTrimmedSurface>::DownCast(surface)) {
      surface = trimmed->BasisSurface();
    } else if (const auto offset = occ::handle<Geom_OffsetSurface>::DownCast(surface)) {
      surface = offset->BasisSurface();
    } else if (const auto swept = occ::handle<Geom_SweptSurface>::DownCast(surface)) {
      of_curve = true;
      return curve_problem(swept->BasisCurve());
    } else if (const auto spline = occ::handle<Geom_BSplineSurface>::DownCast(surface)) {
      return spline_surface_problem(*spline);
    } else {
      return nullptr;
    }
  }
  return nullptr;
}

// Whether OCCT's extrema look for the other shape's vertices inside this one.
bool is_solid(const TopoDS_Shape& shape) {
  return shape.ShapeType() == TopAbs_SOLID || shape.ShapeType() == TopAbs_COMPSOLID;
}

// The tolerance (mm) at which a vertex on a solid's boundary is not inside
// it, as OCCT's extrema take it.
constexpr double kInsideTolerance = 0.001;

// (mitcad#6055) The first vertex of `other` that lies inside `solid`, as
// OCCT's extrema between two shapes look for it first, but only among the
// vertices in the solid's box: one outside it is not inside the solid.
// OCCT's extrema classify every vertex of each solid in the other, wherever
// it lies, each by a line met with the solid's faces: between two bent
// panels of 440 faces, 232 mm apart, that was all but the whole of 22 s.
// The box is of the surfaces, not of the triangles shown, so that it holds
// the whole solid.
std::optional<gp_Pnt> vertex_inside(const TopoDS_Shape& solid, const TopoDS_Shape& other,
                                    const Message_ProgressScope& scope) {
  Bnd_Box box;
  BRepBndLib::Add(solid, box, false);
  if (box.IsVoid()) {
    return std::nullopt;
  }
  box.Enlarge(kInsideTolerance);
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
  TopExp::MapShapes(other, TopAbs_VERTEX, vertices);
  std::optional<BRepClass3d_SolidClassifier> classifier;
  for (int i = 1; i <= vertices.Extent(); ++i) {
    const gp_Pnt point = BRep_Tool::Pnt(TopoDS::Vertex(vertices(i)));
    if (box.IsOut(point)) {
      continue;
    }
    if (scope.UserBreak()) {
      return std::nullopt;
    }
    if (!classifier) {
      classifier.emplace(solid);
    }
    classifier->Perform(point, kInsideTolerance);
    if (classifier->State() == TopAbs_IN) {
      return point;
    }
  }
  return std::nullopt;
}

// A solid's shells (a compsolid's solids) as a compound: the same vertices,
// edges and faces, in which OCCT's extrema look for no vertex inside.
TopoDS_Shape boundary_of(const TopoDS_Shape& shape) {
  if (!is_solid(shape)) {
    return shape;
  }
  TopoDS_Compound boundary;
  BRep_Builder builder;
  builder.MakeCompound(boundary);
  for (TopoDS_Iterator it(shape); it.More(); it.Next()) {
    builder.Add(boundary, it.Value());
  }
  return boundary;
}

} // namespace

void require_evaluable(const TopoDS_Shape& shape, const char* measurement) {
  if (shape.IsNull()) {
    return;
  }
  const auto refuse = [measurement](const char* part, const char* problem) {
    throw Error(std::string(measurement) + " cannot be measured: " + part + " " + problem);
  };
  // The curves the edges store, read as they are: none is computed here.
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    const auto edge = occ::handle<BRep_TEdge>::DownCast(edges(i).TShape());
    if (edge.IsNull()) {
      continue;
    }
    for (const occ::handle<BRep_CurveRepresentation>& representation : edge->Curves()) {
      if (const auto curve = occ::handle<BRep_GCurve>::DownCast(representation)) {
        if (!std::isfinite(curve->First()) || !std::isfinite(curve->Last())) {
          refuse("an edge's", "parameter range is not finite");
        }
      }
      if (representation->IsCurve3D()) {
        if (const char* problem = curve_problem(representation->Curve3D())) {
          refuse("an edge's curve", problem);
        }
      }
      if (representation->IsCurveOnSurface()) {
        const char* problem = curve_problem(representation->PCurve());
        if (problem == nullptr && representation->IsCurveOnClosedSurface()) {
          problem = curve_problem(representation->PCurve2());
        }
        if (problem != nullptr) {
          refuse("an edge's curve on a face", problem);
        }
      }
    }
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(shape, TopAbs_FACE, faces);
  for (int i = 1; i <= faces.Extent(); ++i) {
    TopLoc_Location location;
    bool of_curve = false;
    if (const char* problem = surface_problem(BRep_Tool::Surface(TopoDS::Face(faces(i)), location), of_curve)) {
      refuse(of_curve ? "a face's surface is made of a curve that" : "a face's surface", problem);
    }
  }
}

Distance min_distance(const TopoDS_Shape& a, const TopoDS_Shape& b, const Message_ProgressRange& range) {
  require(a);
  require(b);
  if (std::optional<Distance> gap = parallel_faces(a, b)) {
    return *gap;
  }
  // The extrema stop at the range's user break (mitcad#2577); without one
  // the range is empty and stops nothing.
  Message_ProgressScope scope(range, "Distance", 1.0);
  // A vertex of one inside a solid of the other: the distance is 0, at it
  // (looked for here and not by the extrema, vertex_inside).
  for (const auto& [solid, other] : {std::pair(&a, &b), std::pair(&b, &a)}) {
    if (!is_solid(*solid)) {
      continue;
    }
    if (const std::optional<gp_Pnt> point = vertex_inside(*solid, *other, scope)) {
      Distance result;
      result.on_a = detail::vec(*point);
      result.on_b = result.on_a;
      result.inside = true;
      return result;
    }
  }
  if (scope.UserBreak()) {
    throw Error("the distance measurement was canceled");
  }
  BRepExtrema_DistShapeShape distance(boundary_of(a), boundary_of(b), Extrema_ExtFlag_MINMAX, Extrema_ExtAlgo_Grad,
                                      scope.Next());
  if (scope.UserBreak()) {
    throw Error("the distance measurement was canceled");
  }
  if (!distance.IsDone() || distance.NbSolution() == 0) {
    throw Error("the distance could not be computed");
  }
  Distance result;
  result.value = distance.Value();
  result.on_a = detail::vec(distance.PointOnShape1(1));
  result.on_b = detail::vec(distance.PointOnShape2(1));
  return result;
}

namespace {

// The point of a mesh face's triangles nearest `to` (mitcad#6849); none
// without triangles.
std::optional<gp_Pnt> nearest_on_triangles(const TopoDS_Face& face, const gp_Pnt& to) {
  using Triangles = BVH_Tools<double, 3>;
  using Point = Triangles::BVH_VecNt;
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation> mesh = BRep_Tool::Triangulation(face, location);
  if (mesh.IsNull()) {
    return std::nullopt;
  }
  const gp_Trsf placement = location.Transformation();
  const bool moved = !location.IsIdentity();
  const auto node = [&](int index) {
    gp_Pnt p = mesh->Node(index);
    if (moved) {
      p.Transform(placement);
    }
    return Point(p.X(), p.Y(), p.Z());
  };
  const Point from(to.X(), to.Y(), to.Z());
  std::optional<gp_Pnt> nearest;
  double least = std::numeric_limits<double>::infinity();
  for (int i = 1; i <= mesh->NbTriangles(); ++i) {
    int a = 0;
    int b = 0;
    int c = 0;
    mesh->Triangle(i).Get(a, b, c);
    const Point on = Triangles::PointTriangleProjection(from, node(a), node(b), node(c));
    const Point off = on - from;
    const double square = off.Dot(off);
    if (square < least) { // not of a node that is no number
      least = square;
      nearest = gp_Pnt(on.x(), on.y(), on.z());
    }
  }
  return nearest;
}

// The point of a shape with mesh faces nearest `to`: on their triangles, on
// its other faces as those of a surface.
Vec3 nearest_on_mesh(const TopoDS_Shape& shape, const Vec3& to) {
  const gp_Pnt from = detail::pnt(to);
  std::optional<gp_Pnt> nearest;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    const std::optional<gp_Pnt> on = detail::has_mesh_faces(face)
                                         ? nearest_on_triangles(face, from)
                                         : std::optional<gp_Pnt>(detail::pnt(nearest_point(face, to)));
    if (on && (!nearest || from.SquareDistance(*on) < from.SquareDistance(*nearest))) {
      nearest = on;
    }
  }
  if (!nearest) {
    throw Error("the mesh has no triangles to find the nearest point on");
  }
  return detail::vec(*nearest);
}

} // namespace

Vec3 nearest_point(const TopoDS_Shape& shape, const Vec3& to) {
  require(shape);
  if (detail::has_mesh_faces(shape)) {
    return nearest_on_mesh(shape, to);
  }
  const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(detail::pnt(to)).Vertex();
  // A solid by its shells: a point inside it is brought onto its faces.
  BRepExtrema_DistShapeShape distance(vertex, boundary_of(shape));
  if (!distance.IsDone() || distance.NbSolution() == 0) {
    throw Error("the nearest point could not be computed");
  }
  return detail::vec(distance.PointOnShape2(1));
}

double angle(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  require(a);
  require(b);
  const std::optional<gp_Dir> normal_a = plane_normal(a);
  const std::optional<gp_Dir> normal_b = plane_normal(b);
  const std::optional<gp_Dir> line_a = line_direction(a);
  const std::optional<gp_Dir> line_b = line_direction(b);
  if (normal_a && normal_b) {
    return normal_a->Angle(*normal_b);
  }
  if (line_a && line_b) {
    gp_Pnt far_a;
    gp_Pnt far_b;
    if (const std::optional<gp_Pnt> corner =
            common_vertex(TopoDS::Edge(a), TopoDS::Edge(b), far_a, far_b)) {
      const gp_Vec to_a(*corner, far_a);
      const gp_Vec to_b(*corner, far_b);
      if (to_a.Magnitude() > gp::Resolution() && to_b.Magnitude() > gp::Resolution()) {
        return to_a.Angle(to_b);
      }
    }
    return acute(line_a->Angle(*line_b));
  }
  const std::optional<gp_Dir> normal = normal_a ? normal_a : normal_b;
  const std::optional<gp_Dir> line = line_a ? line_a : line_b;
  if (normal && line) {
    return std::abs(0.5 * kPi - normal->Angle(*line));
  }
  throw Error("an angle needs planar faces or linear edges");
}

double length(const TopoDS_Shape& shape) {
  require(shape);
  GProp_GProps props;
  BRepGProp::LinearProperties(shape, props, true);
  return props.Mass();
}

double area(const TopoDS_Shape& shape, const StopAsked& stop) {
  require(shape);
  return surface_properties(shape, true, stop).Mass();
}

double boundary_length(const TopoDS_Shape& shape) {
  require(shape);
  if (shape.ShapeType() != TopAbs_FACE) {
    throw Error("a boundary length needs a face");
  }
  const TopoDS_Face& face = TopoDS::Face(shape);
  // Each edge once: a seam is in its wire twice, once each way.
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(face, TopAbs_EDGE, edges);
  double total = 0.0;
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges.FindKey(i));
    if (BRep_Tool::Degenerated(edge) || BRep_Tool::IsClosed(edge, face)) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::LinearProperties(edge, props, true);
    total += props.Mass();
  }
  return total;
}

namespace {

// Whether a face lies in a plane: a plane, or a spline (an imported face,
// a sheet body's wall) that is flat; analytic curved surfaces never.
bool planar_face(const TopoDS_Face& face) {
  TopLoc_Location location;
  const Handle(Geom_Surface) surface = BRep_Tool::Surface(face, location);
  if (surface.IsNull()) {
    return false; // a mesh body's triangles
  }
  switch (BRepAdaptor_Surface(face, false).GetType()) {
  case GeomAbs_Plane:
    return true;
  case GeomAbs_Cylinder:
  case GeomAbs_Cone:
  case GeomAbs_Sphere:
  case GeomAbs_Torus:
    return false;
  default:
    return GeomLib_IsPlanarSurface(surface, Precision::Confusion()).IsPlanar();
  }
}

using EdgeSet = NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>;

// An edge that bounds nothing on the face, as boundary_length leaves it
// out: a seam (where a closed surface meets itself, in the face's wire
// once each way) or a degenerated edge (a pole, a cone's apex).
bool bounds_nothing(const TopoDS_Edge& edge, const TopoDS_Face& face) {
  return BRep_Tool::Degenerated(edge) || BRep_Tool::IsClosed(edge, face);
}

// A curved face's boundary as closed loops (mitcad#4688): each wire's edges
// in the order the face runs them, cut where an edge bounds nothing (a seam
// through a hole puts the hole's halves into the wire of the band's rims),
// the pieces joined end to start again into loops. None when the wires do
// not close into loops so (an edge inside the face, a broken wire).
std::optional<std::vector<std::vector<TopoDS_Edge>>> boundary_loops(const TopoDS_Face& face) {
  struct Piece {
    std::vector<TopoDS_Edge> edges;
    TopoDS_Vertex first;
    TopoDS_Vertex last;
  };
  std::vector<Piece> pieces;
  for (TopExp_Explorer wires(face, TopAbs_WIRE); wires.More(); wires.Next()) {
    std::vector<TopoDS_Edge> run;
    for (BRepTools_WireExplorer it(TopoDS::Wire(wires.Current()), face); it.More(); it.Next()) {
      const TopoDS_Edge& edge = it.Current();
      if (edge.Orientation() != TopAbs_FORWARD && edge.Orientation() != TopAbs_REVERSED) {
        return std::nullopt; // an edge inside the face bounds neither side
      }
      run.push_back(edge);
    }
    // Start after an edge that bounds nothing, so that no piece is cut in
    // two where the wire happens to begin.
    std::size_t start = 0;
    for (std::size_t i = 0; i < run.size(); ++i) {
      if (bounds_nothing(run[i], face)) {
        start = i + 1;
        break;
      }
    }
    Piece piece;
    const auto end_piece = [&] {
      if (!piece.edges.empty()) {
        piece.first = TopExp::FirstVertex(piece.edges.front(), true);
        piece.last = TopExp::LastVertex(piece.edges.back(), true);
        pieces.push_back(piece);
        piece = Piece();
      }
    };
    for (std::size_t k = 0; k < run.size(); ++k) {
      const TopoDS_Edge& edge = run[(start + k) % run.size()];
      if (bounds_nothing(edge, face)) {
        end_piece();
      } else {
        piece.edges.push_back(edge);
      }
    }
    end_piece();
  }
  std::vector<std::vector<TopoDS_Edge>> loops;
  std::vector<bool> used(pieces.size(), false);
  for (std::size_t i = 0; i < pieces.size(); ++i) {
    if (used[i]) {
      continue;
    }
    used[i] = true;
    std::vector<TopoDS_Edge> loop = pieces[i].edges;
    TopoDS_Vertex end = pieces[i].last;
    while (!end.IsSame(pieces[i].first)) {
      std::size_t next = pieces.size();
      for (std::size_t j = 0; j < pieces.size(); ++j) {
        if (!used[j] && pieces[j].first.IsSame(end)) {
          next = j;
          break;
        }
      }
      if (next == pieces.size()) {
        return std::nullopt;
      }
      used[next] = true;
      loop.insert(loop.end(), pieces[next].edges.begin(), pieces[next].edges.end());
      end = pieces[next].last;
    }
    loops.push_back(std::move(loop));
  }
  return loops;
}

// The period of one parameter of a face's surface for unrolling its loops:
// the period of a periodic surface, the parameter's range where a surface
// closes on itself without being periodic (a closed spline), else zero.
double unroll_period(bool periodic, double period, bool closed, double first, double last) {
  if (periodic) {
    return period;
  }
  if (closed && !Precision::IsInfinite(first) && !Precision::IsInfinite(last)) {
    return last - first;
  }
  return 0.0;
}

// Whether a loop of a curved face's boundary (boundary_loops) is part of
// its outline (mitcad#4688). The loop is followed in the surface's
// parameters, each edge's piece moved by whole periods to go on where the
// one before it ended. A loop that ends whole periods from where it began
// runs round the surface (a band's rim, a ring round a pole): it goes
// through, the outline. A loop that closes on itself there is the outline
// when the face lies inside it (it runs anticlockwise, the face on its
// left, as the face's own orientation runs its wires) and a cutout's rim
// when the face lies outside it. None without the edge's curve on the face.
std::optional<bool> outline_loop(const std::vector<TopoDS_Edge>& loop, const TopoDS_Face& face, double u_period,
                                 double v_period) {
  constexpr int kSamples = 32;
  std::vector<gp_XY> points;
  points.reserve(loop.size() * (kSamples + 1));
  for (const TopoDS_Edge& edge : loop) {
    double first = 0.0;
    double last = 0.0;
    const Handle(Geom2d_Curve) curve = BRep_Tool::CurveOnSurface(edge, face, first, last);
    if (curve.IsNull() || Precision::IsInfinite(first) || Precision::IsInfinite(last)) {
      return std::nullopt;
    }
    const bool reversed = edge.Orientation() == TopAbs_REVERSED;
    gp_XY shift(0.0, 0.0);
    for (int k = 0; k <= kSamples; ++k) {
      const double s = static_cast<double>(k) / kSamples;
      const double t = reversed ? last - s * (last - first) : first + s * (last - first);
      const gp_XY p = curve->Value(t).XY();
      if (k == 0 && !points.empty()) {
        const gp_XY gap = points.back() - p;
        if (u_period > 0.0) {
          shift.SetX(u_period * std::round(gap.X() / u_period));
        }
        if (v_period > 0.0) {
          shift.SetY(v_period * std::round(gap.Y() / v_period));
        }
      }
      points.push_back(p + shift);
    }
  }
  if (points.size() < 3) {
    return std::nullopt;
  }
  const gp_XY run = points.back() - points.front();
  const bool round_u = u_period > 0.0 && std::round(run.X() / u_period) != 0.0;
  const bool round_v = v_period > 0.0 && std::round(run.Y() / v_period) != 0.0;
  if (round_u || round_v) {
    return true;
  }
  double twice_area = 0.0;
  for (std::size_t i = 0; i < points.size(); ++i) {
    const gp_XY& a = points[i];
    const gp_XY& b = points[(i + 1) % points.size()];
    twice_area += a.X() * b.Y() - b.X() * a.Y();
  }
  return twice_area > 0.0;
}

// A curved face's outline edges and every edge of its loops (mitcad#4688):
// false when its boundary cannot be told apart so (boundary_loops,
// outline_loop).
bool curved_outline(const TopoDS_Face& face, EdgeSet& outline, EdgeSet& traced) {
  TopLoc_Location location;
  if (BRep_Tool::Surface(face, location).IsNull()) {
    return false; // a mesh body's triangles
  }
  const std::optional<std::vector<std::vector<TopoDS_Edge>>> loops = boundary_loops(face);
  if (!loops) {
    return false;
  }
  const BRepAdaptor_Surface surface(face, false);
  const double u_period =
      unroll_period(surface.IsUPeriodic(), surface.IsUPeriodic() ? surface.UPeriod() : 0.0, surface.IsUClosed(),
                    surface.FirstUParameter(), surface.LastUParameter());
  const double v_period =
      unroll_period(surface.IsVPeriodic(), surface.IsVPeriodic() ? surface.VPeriod() : 0.0, surface.IsVClosed(),
                    surface.FirstVParameter(), surface.LastVParameter());
  for (const std::vector<TopoDS_Edge>& loop : *loops) {
    const std::optional<bool> outer = outline_loop(loop, face, u_period, v_period);
    if (!outer) {
      return false;
    }
    for (const TopoDS_Edge& edge : loop) {
      traced.Add(edge);
      if (*outer) {
        outline.Add(edge);
      }
    }
  }
  return true;
}

// The circle of a face on a cylinder or a sphere: `surface`, in the face's
// place.
std::optional<Circle> round_face(const TopoDS_Face& face, const Adaptor3d_Surface& surface) {
  if (surface.GetType() == GeomAbs_Sphere) {
    const gp_Sphere sphere = surface.Sphere();
    Circle result;
    result.center = detail::vec(sphere.Location());
    result.radius = sphere.Radius();
    return result;
  }
  if (surface.GetType() == GeomAbs_Cylinder) {
    const gp_Cylinder cylinder = surface.Cylinder();
    const GProp_GProps props = surface_properties(face);
    const gp_Ax1 axis = cylinder.Axis();
    const gp_Vec offset(axis.Location(), props.CentreOfMass());
    const gp_Pnt center =
        axis.Location().Translated(gp_Vec(axis.Direction()) * offset.Dot(gp_Vec(axis.Direction())));
    Circle result;
    result.center = detail::vec(center);
    result.axis = detail::vec(axis.Direction());
    result.radius = cylinder.Radius();
    return result;
  }
  return std::nullopt;
}

} // namespace

std::optional<BoundarySplit> boundary_split(const TopoDS_Shape& shape) {
  require(shape);
  if (shape.ShapeType() != TopAbs_FACE) {
    throw Error("a boundary length needs a face");
  }
  const TopoDS_Face face = TopoDS::Face(shape.Oriented(TopAbs_FORWARD));
  EdgeSet outer_edges;
  EdgeSet traced_edges;
  const bool planar = planar_face(face);
  if (planar) {
    // A planar face (mitcad#4132): the outer wire is the outline, every
    // other wire a hole.
    EdgeSet wires;
    TopExp::MapShapes(face, TopAbs_WIRE, wires);
    if (wires.Extent() < 2) {
      return std::nullopt;
    }
    const TopoDS_Wire outer_wire = BRepTools::OuterWire(face);
    if (outer_wire.IsNull()) {
      return std::nullopt;
    }
    TopExp::MapShapes(outer_wire, TopAbs_EDGE, outer_edges);
  } else if (!curved_outline(face, outer_edges, traced_edges)) {
    // A curved face (mitcad#4688): its loops' runs on the surface.
    return std::nullopt;
  }
  // The same edges and rules as boundary_length, each edge once.
  EdgeSet edges;
  TopExp::MapShapes(face, TopAbs_EDGE, edges);
  BoundarySplit split;
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges.FindKey(i));
    if (bounds_nothing(edge, face)) {
      continue;
    }
    if (!planar && !traced_edges.Contains(edge)) {
      return std::nullopt; // an edge of no loop: not told apart
    }
    GProp_GProps props;
    BRepGProp::LinearProperties(edge, props, true);
    (outer_edges.Contains(edge) ? split.outer : split.inner) += props.Mass();
  }
  if (split.inner <= 0.0) {
    return std::nullopt;
  }
  return split;
}

std::optional<Circle> circle(const TopoDS_Shape& shape) {
  require(shape);
  if (shape.ShapeType() == TopAbs_EDGE) {
    const TopoDS_Edge& edge = TopoDS::Edge(shape);
    if (BRep_Tool::Degenerated(edge)) {
      return std::nullopt;
    }
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() != GeomAbs_Circle) {
      return std::nullopt;
    }
    const gp_Circ c = curve.Circle();
    Circle result;
    result.center = detail::vec(c.Location());
    result.axis = detail::vec(c.Axis().Direction());
    result.radius = c.Radius();
    result.sweep = std::min(2.0 * kPi, curve.LastParameter() - curve.FirstParameter());
    return result;
  }
  if (shape.ShapeType() != TopAbs_FACE) {
    return std::nullopt;
  }
  const TopoDS_Face& face = TopoDS::Face(shape);
  return round_face(face, BRepAdaptor_Surface(face));
}

std::optional<Circle> circle(const TopoDS_Face& face, const occ::handle<Geom_Surface>& surface) {
  require(face);
  if (surface.IsNull()) {
    return std::nullopt;
  }
  return round_face(face, GeomAdaptor_Surface(surface));
}

Vec3 point(const TopoDS_Shape& vertex) {
  require(vertex);
  if (vertex.ShapeType() != TopAbs_VERTEX) {
    throw Error("a point needs a vertex");
  }
  return detail::vec(BRep_Tool::Pnt(TopoDS::Vertex(vertex)));
}

} // namespace mitcad::analysis
