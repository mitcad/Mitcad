// SPDX-License-Identifier: MIT
// Symmetry Check (mitcad#3867): the classes of a body's faces about a plane
// (symmetry_check.hpp says how they are decided).
#include "mitcad/geometry/symmetry_check.hpp"

#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstddef>
#include <iomanip>
#include <iterator>
#include <limits>
#include <optional>
#include <sstream>
#include <stdexcept>
#include <string>
#include <thread>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Curve2d.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BSplCLib.hxx>
#include <BndLib_Add2dCurve.hxx>
#include <Bnd_Box.hxx>
#include <Bnd_Box2d.hxx>
#include <GProp_GProps.hxx>
#include <Geom2dAdaptor_Curve.hxx>
#include <Geom2dConvert.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_TrimmedCurve.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <OSD_Chronometer.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <NCollection_List.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Cone.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Sphere.hxx>
#include <gp_Torus.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/guard.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kInfinity = std::numeric_limits<double>::infinity();
// Rounding allowance at the tolerance, relative to it: a distance equal to
// the tolerance matches.
constexpr double kAllowance = 1e-9;
// Surfaces closer than this (mm) are the same surface.
constexpr double kSame = 1e-7;
// Directions whose cross product is shorter than this are parallel.
constexpr double kParallel = 1e-9;
// The fuzzy value of the Boolean that takes the coincident faces away (mm),
// well under kSymmetryMinTolerance.
constexpr double kFuzzy = 1e-6;
// Cells one leftover piece of a mirror image may be cut into before its
// class is given up as undecided.
constexpr int kCellsPerPiece = 20000;
// What the yes-or-no test counts for its kernel calls (SymmetryLimit::work):
// a distance from a point is 1 on a small body and grows with the faces.
constexpr double kBooleanWork = 30.0;
constexpr double kFacesPerWork = 400.0;
// Knots of two nets closer than this, relative to their parameter range,
// are one knot: the rounding of knots scaled onto another range, far below
// any distance the tolerance can tell.
constexpr double kKnotMerge = 1e-12;

const char* const kUndecided =
    "the check could not establish whether a face's mirror image lies within the tolerance of the body: "
    "its geometry could not be bounded closely enough";

// What the check ends with where one of OCCT's failures left it undecided. One
// OCCT made of an allocation that failed, since the thread's count of those
// was `before`, is that failure (run() says so).
[[noreturn]] void undecided(std::size_t before) {
  detail::throw_if_allocation_failed(before);
  throw std::runtime_error(kUndecided);
}

// ---------------------------------------------------------------------------
// Convex parts of the body: the largest distance from a convex set over a
// convex hull of points is at one of the points (the distance from a convex
// set is a convex function), so a cell whose control net lies within the
// tolerance of one of them matches as a whole.

struct ConvexPiece {
  enum class Kind { Point, Segment, Polygon, Disk };
  Kind kind = Kind::Point;
  gp_Pnt a; // the point, a segment's start, a disk's centre
  gp_Pnt b; // a segment's end
  gp_Dir normal; // a polygon's (its corners turn left about it), a disk's
  double radius = 0.0; // a disk's
  std::vector<gp_Pnt> corners; // a polygon's, in order
};

double segmentDistance(const gp_Pnt& p, const gp_Pnt& a, const gp_Pnt& b) {
  const gp_Vec ab(a, b);
  const double length2 = ab.SquareMagnitude();
  if (length2 <= 0.0) {
    return p.Distance(a);
  }
  const double t = std::clamp(gp_Vec(a, p).Dot(ab) / length2, 0.0, 1.0);
  return p.Distance(a.Translated(ab * t));
}

double distanceTo(const ConvexPiece& piece, const gp_Pnt& p) {
  switch (piece.kind) {
  case ConvexPiece::Kind::Point:
    return p.Distance(piece.a);
  case ConvexPiece::Kind::Segment:
    return segmentDistance(p, piece.a, piece.b);
  case ConvexPiece::Kind::Disk: {
    const gp_Vec n(piece.normal);
    const gp_Vec fromCentre(piece.a, p);
    const double height = fromCentre.Dot(n);
    const double across = (fromCentre - n * height).Magnitude();
    return std::hypot(height, std::max(0.0, across - piece.radius));
  }
  case ConvexPiece::Kind::Polygon: {
    const gp_Vec n(piece.normal);
    const double height = gp_Vec(piece.corners.front(), p).Dot(n);
    const gp_Pnt foot = p.Translated(n * -height);
    const std::size_t count = piece.corners.size();
    bool inside = true;
    for (std::size_t i = 0; i < count && inside; ++i) {
      const gp_Pnt& from = piece.corners[i];
      const gp_Pnt& to = piece.corners[(i + 1) % count];
      inside = gp_Vec(from, to).Crossed(gp_Vec(from, foot)).Dot(n) >= 0.0;
    }
    if (inside) {
      return std::abs(height);
    }
    double nearest = kInfinity;
    for (std::size_t i = 0; i < count; ++i) {
      nearest = std::min(nearest, segmentDistance(p, piece.corners[i], piece.corners[(i + 1) % count]));
    }
    return nearest;
  }
  }
  return kInfinity;
}

bool parallel(const gp_Dir& a, const gp_Dir& b) {
  return gp_Vec(a).Crossed(gp_Vec(b)).Magnitude() <= kParallel;
}

// A planar face of one loop that is a convex polygon of straight edges, or
// a disk bounded by arcs of one circle; none for any other face.
std::optional<ConvexPiece> convexFace(const TopoDS_Face& face) {
  const BRepAdaptor_Surface surface(face, false);
  if (surface.GetType() != GeomAbs_Plane) {
    return std::nullopt;
  }
  TopoDS_Wire wire;
  int wires = 0;
  for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next()) {
    ++wires;
    wire = TopoDS::Wire(w.Current());
  }
  if (wires != 1) {
    return std::nullopt;
  }
  std::vector<TopoDS_Edge> edges;
  std::vector<gp_Pnt> corners;
  for (BRepTools_WireExplorer e(wire, face); e.More(); e.Next()) {
    edges.push_back(e.Current());
    corners.push_back(BRep_Tool::Pnt(e.CurrentVertex()));
  }
  if (edges.empty()) {
    return std::nullopt;
  }
  const gp_Dir planeNormal = surface.Plane().Axis().Direction();
  // A disk: every edge an arc of the same circle.
  std::optional<gp_Circ> circle;
  bool arcs = true;
  for (const TopoDS_Edge& edge : edges) {
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() != GeomAbs_Circle) {
      arcs = false;
      break;
    }
    const gp_Circ c = curve.Circle();
    if (!circle) {
      circle = c;
    } else if (c.Location().Distance(circle->Location()) > kSame || std::abs(c.Radius() - circle->Radius()) > kSame) {
      arcs = false;
      break;
    }
  }
  if (arcs && circle && parallel(circle->Axis().Direction(), planeNormal)) {
    ConvexPiece disk;
    disk.kind = ConvexPiece::Kind::Disk;
    disk.a = circle->Location();
    disk.normal = planeNormal;
    disk.radius = circle->Radius();
    return disk;
  }
  // A convex polygon: straight edges whose corners all turn the same way,
  // once round.
  for (const TopoDS_Edge& edge : edges) {
    if (BRepAdaptor_Curve(edge).GetType() != GeomAbs_Line) {
      return std::nullopt;
    }
  }
  const std::size_t count = corners.size();
  if (count < 3) {
    return std::nullopt;
  }
  gp_XYZ newell(0.0, 0.0, 0.0);
  for (std::size_t i = 0; i < count; ++i) {
    const gp_XYZ& a = corners[i].XYZ();
    const gp_XYZ& b = corners[(i + 1) % count].XYZ();
    newell += gp_XYZ((a.Y() - b.Y()) * (a.Z() + b.Z()), (a.Z() - b.Z()) * (a.X() + b.X()),
                     (a.X() - b.X()) * (a.Y() + b.Y()));
  }
  if (newell.Modulus() <= 0.0) {
    return std::nullopt;
  }
  const gp_Dir normal(newell);
  double turned = 0.0;
  for (std::size_t i = 0; i < count; ++i) {
    const gp_Vec in(corners[i], corners[(i + 1) % count]);
    const gp_Vec out(corners[(i + 1) % count], corners[(i + 2) % count]);
    const double size = in.Magnitude() * out.Magnitude();
    if (size <= 0.0) {
      return std::nullopt;
    }
    const double turn = in.Crossed(out).Dot(gp_Vec(normal));
    if (turn < -1e-12 * size) {
      return std::nullopt;
    }
    turned += std::atan2(turn, in.Dot(out));
  }
  if (std::abs(turned - 2.0 * kPi) > 1e-6) {
    return std::nullopt;
  }
  ConvexPiece polygon;
  polygon.kind = ConvexPiece::Kind::Polygon;
  polygon.normal = normal;
  polygon.corners = std::move(corners);
  return polygon;
}

// The body's vertices, straight edges and convex planar faces.
std::vector<ConvexPiece> convexPieces(const Shape& body) {
  std::vector<ConvexPiece> pieces;
  for (int v = 0; v < body.vertex_count(); ++v) {
    ConvexPiece point;
    point.a = BRep_Tool::Pnt(body.vertex(v));
    pieces.push_back(point);
  }
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = body.edge(e);
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() != GeomAbs_Line) {
      continue;
    }
    ConvexPiece segment;
    segment.kind = ConvexPiece::Kind::Segment;
    segment.a = curve.Value(curve.FirstParameter());
    segment.b = curve.Value(curve.LastParameter());
    pieces.push_back(segment);
  }
  for (int f = 0; f < body.face_count(); ++f) {
    if (std::optional<ConvexPiece> piece = convexFace(body.face(f))) {
      pieces.push_back(std::move(*piece));
    }
  }
  return pieces;
}

// ---------------------------------------------------------------------------
// Distances from the body's faces: to their surfaces, edges and vertices,
// never to a solid's inside (a point inside the material is as far from the
// body as from its faces).

TopoDS_Compound facesOf(const Shape& body) {
  BRep_Builder builder;
  TopoDS_Compound faces;
  builder.MakeCompound(faces);
  for (int f = 0; f < body.face_count(); ++f) {
    builder.Add(faces, body.face(f));
  }
  return faces;
}

class BoundaryDistance {
public:
  explicit BoundaryDistance(const TopoDS_Shape& faces) {
    // The faces' boxes are set up once and kept for every point.
    m_distance.LoadS2(faces);
  }

  double at(const gp_Pnt& p) { return of(BRepBuilderAPI_MakeVertex(p).Vertex()); }

  // The least distance between a shape and the faces.
  double of(const TopoDS_Shape& shape) {
    m_distance.LoadS1(shape);
    if (!m_distance.Perform() || !m_distance.IsDone() || m_distance.NbSolution() < 1) {
      throw std::runtime_error(kUndecided);
    }
    return m_distance.Value();
  }

private:
  BRepExtrema_DistShapeShape m_distance;
};

// ---------------------------------------------------------------------------
// Faces of the body on the mirror image's surface.

// A body face's plane against the image's: its signed offset along the
// image's normal when the two are parallel.
std::optional<double> planeOffset(const gp_Pln& image, const gp_Pln& face) {
  const gp_Dir normal = image.Axis().Direction();
  if (!parallel(normal, face.Axis().Direction())) {
    return std::nullopt;
  }
  return gp_Vec(image.Location(), face.Location()).Dot(gp_Vec(normal));
}

// Whether two curved surfaces are the same surface: quadrics and tori by
// their numbers; other kinds (free-form ones) when their boxes meet, the
// Boolean then telling whether they coincide.
bool sameSurface(const BRepAdaptor_Surface& a, const BRepAdaptor_Surface& b, const Bnd_Box& aBox,
                 const Bnd_Box& bBox) {
  if (a.GetType() != b.GetType()) {
    return false;
  }
  switch (a.GetType()) {
  case GeomAbs_Plane:
    return false; // planes go by planeOffset
  case GeomAbs_Cylinder: {
    const gp_Cylinder ca = a.Cylinder();
    const gp_Cylinder cb = b.Cylinder();
    return parallel(ca.Axis().Direction(), cb.Axis().Direction()) &&
           gp_Lin(ca.Axis()).Distance(cb.Location()) <= kSame && std::abs(ca.Radius() - cb.Radius()) <= kSame;
  }
  case GeomAbs_Cone: {
    const gp_Cone ca = a.Cone();
    const gp_Cone cb = b.Cone();
    return ca.Apex().Distance(cb.Apex()) <= kSame && parallel(ca.Axis().Direction(), cb.Axis().Direction()) &&
           std::abs(std::abs(ca.SemiAngle()) - std::abs(cb.SemiAngle())) <= kParallel;
  }
  case GeomAbs_Sphere: {
    const gp_Sphere sa = a.Sphere();
    const gp_Sphere sb = b.Sphere();
    return sa.Location().Distance(sb.Location()) <= kSame && std::abs(sa.Radius() - sb.Radius()) <= kSame;
  }
  case GeomAbs_Torus: {
    const gp_Torus ta = a.Torus();
    const gp_Torus tb = b.Torus();
    return ta.Location().Distance(tb.Location()) <= kSame &&
           parallel(ta.Axis().Direction(), tb.Axis().Direction()) &&
           std::abs(ta.MajorRadius() - tb.MajorRadius()) <= kSame &&
           std::abs(ta.MinorRadius() - tb.MinorRadius()) <= kSame;
  }
  default:
    return !aBox.IsOut(bBox);
  }
}

// Whether a face of `area` on a closed surface covers all of it (a whole
// sphere or torus): then every mirror image on that surface lies on it.
bool coversWholeSurface(const BRepAdaptor_Surface& surface, double area) {
  double whole = 0.0;
  if (surface.GetType() == GeomAbs_Sphere) {
    const double r = surface.Sphere().Radius();
    whole = 4.0 * kPi * r * r;
  } else if (surface.GetType() == GeomAbs_Torus) {
    const gp_Torus torus = surface.Torus();
    whole = 4.0 * kPi * kPi * torus.MajorRadius() * torus.MinorRadius();
  } else {
    return false;
  }
  return whole > 0.0 && area >= whole * (1.0 - 1e-9);
}

bool hasFaces(const TopoDS_Shape& shape) {
  return !shape.IsNull() && TopExp_Explorer(shape, TopAbs_FACE).More();
}

TopoDS_Shape moved(const TopoDS_Shape& shape, const gp_Vec& by) {
  gp_Trsf move;
  move.SetTranslation(by);
  return BRepBuilderAPI_Transform(shape, move, true).Shape();
}

// The parts of `object`'s faces that no face of `tools` covers (the
// coincident parts taken away), the inputs left as they are.
TopoDS_Shape cutAway(const TopoDS_Shape& object, const NCollection_List<TopoDS_Shape>& tools) {
  NCollection_List<TopoDS_Shape> objects;
  objects.Append(object);
  BRepAlgoAPI_Cut cut;
  cut.SetArguments(objects);
  cut.SetTools(tools);
  cut.SetFuzzyValue(kFuzzy);
  cut.SetNonDestructive(true);
  CancelRange range;
  cut.Build(range.range());
  throw_if_cancelled();
  if (!cut.IsDone() || cut.HasErrors()) {
    throw std::runtime_error(kUndecided);
  }
  return cut.Shape();
}

// ---------------------------------------------------------------------------
// The leftover of a mirror image cut into parameter cells.

struct Cell {
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
};

// The control points of the surface's patch over the cell (rational ones
// with positive weights: the patch lies in their convex hull); empty when
// the patch cannot be made (the cell outside a bounded surface's domain).
std::vector<gp_Pnt> patchPoles(const Handle(Geom_Surface)& surface, const Cell& cell) {
  double su0 = 0.0;
  double su1 = 0.0;
  double sv0 = 0.0;
  double sv1 = 0.0;
  surface->Bounds(su0, su1, sv0, sv1);
  double u0 = cell.u0;
  double u1 = cell.u1;
  double v0 = cell.v0;
  double v1 = cell.v1;
  if (!surface->IsUPeriodic()) {
    u0 = std::max(u0, su0);
    u1 = std::min(u1, su1);
  }
  if (!surface->IsVPeriodic()) {
    v0 = std::max(v0, sv0);
    v1 = std::min(v1, sv1);
  }
  std::vector<gp_Pnt> poles;
  if (!(u1 > u0) || !(v1 > v0)) {
    return poles;
  }
  const Handle(Geom_RectangularTrimmedSurface) patch = new Geom_RectangularTrimmedSurface(surface, u0, u1, v0, v1);
  const Handle(Geom_BSplineSurface) net = GeomConvert::SurfaceToBSplineSurface(patch);
  if (net.IsNull()) {
    return poles;
  }
  const bool rational = net->IsURational() || net->IsVRational();
  for (int i = 1; i <= net->NbUPoles(); ++i) {
    for (int j = 1; j <= net->NbVPoles(); ++j) {
      if (rational && !(net->Weight(i, j) > 0.0)) {
        return {};
      }
      poles.push_back(net->Pole(i, j));
    }
  }
  return poles;
}

// ---------------------------------------------------------------------------
// Free-form faces matched by their control nets (mitcad#3950). The mirror
// image of a B-spline face of a mirrored or symmetric design lies on a body
// face whose surface has the same control net, its parameters in another
// order. The two surfaces brought to one form (the image's parameters
// exchanged or reversed and scaled onto the body face's, the degrees raised
// and the knots merged) differ at equal parameters by at most the largest
// distance between their control points, plus a term for weights that
// differ: a rational patch is a weighted mean of its control points. What
// the image's boundary encloses then lies on the body face as well when the
// face spans its surface's whole parameter rectangle, or when the two
// faces' boundary curves match the same way.

// A face on a linear extrusion of a B-spline or Bezier curve (mitcad#5459:
// the curved sides of an extruded sketch, lettering among them) as the
// B-spline of the part of the extrusion over the face's parameter box, not
// periodic: exact, a row of the curve's poles at each end of the box's V
// range. Its parameters are those of the face's own surface, so that the
// face's boundary curves stay valid on it: the conversion keeps a B-spline
// curve's and the box's V range, and starts a Bezier curve's piece at 0,
// so the U knots are scaled back onto the box (a linear change). None for
// any other surface or a box without extent.
Handle(Geom_BSplineSurface) extrusionSpline(const TopoDS_Face& face) {
  Handle(Geom_Surface) surface = BRep_Tool::Surface(face);
  if (surface.IsNull()) {
    return {};
  }
  if (const Handle(Geom_RectangularTrimmedSurface) trimmed = occ::down_cast<Geom_RectangularTrimmedSurface>(surface);
      !trimmed.IsNull()) {
    surface = trimmed->BasisSurface();
  }
  const Handle(Geom_SurfaceOfLinearExtrusion) extrusion = occ::down_cast<Geom_SurfaceOfLinearExtrusion>(surface);
  if (extrusion.IsNull()) {
    return {};
  }
  Handle(Geom_Curve) curve = extrusion->BasisCurve();
  if (const Handle(Geom_TrimmedCurve) trimmedCurve = occ::down_cast<Geom_TrimmedCurve>(curve);
      !trimmedCurve.IsNull()) {
    curve = trimmedCurve->BasisCurve();
  }
  if (occ::down_cast<Geom_BSplineCurve>(curve).IsNull() && occ::down_cast<Geom_BezierCurve>(curve).IsNull()) {
    return {};
  }
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  if (!std::isfinite(u0) || !std::isfinite(u1) || !std::isfinite(v0) || !std::isfinite(v1)) {
    return {};
  }
  if (!extrusion->IsUPeriodic()) {
    double su0 = 0.0;
    double su1 = 0.0;
    double sv0 = 0.0;
    double sv1 = 0.0;
    extrusion->Bounds(su0, su1, sv0, sv1);
    u0 = std::max(u0, su0);
    u1 = std::min(u1, su1);
  }
  if (!(u1 > u0) || !(v1 > v0)) {
    return {};
  }
  const Handle(Geom_BSplineSurface) converted =
      GeomConvert::SurfaceToBSplineSurface(new Geom_RectangularTrimmedSurface(extrusion, u0, u1, v0, v1));
  if (converted.IsNull()) {
    return {};
  }
  // A copy of its own: the face's surface is never modified.
  const Handle(Geom_BSplineSurface) spline = occ::down_cast<Geom_BSplineSurface>(converted->Copy());
  if (spline.IsNull()) {
    return {};
  }
  if (spline->IsUPeriodic()) {
    spline->SetUNotPeriodic();
  }
  if (spline->IsVPeriodic()) {
    spline->SetVNotPeriodic();
  }
  NCollection_Array1<double> uKnots(spline->UKnots());
  BSplCLib::Reparametrize(u0, u1, uKnots);
  spline->SetUKnots(uKnots);
  NCollection_Array1<double> vKnots(spline->VKnots());
  BSplCLib::Reparametrize(v0, v1, vKnots);
  spline->SetVKnots(vKnots);
  return spline;
}

// A face's surface as a B-spline that is not periodic, when that is exact
// (B-spline and Bezier surfaces, and over the face's parameter box a linear
// extrusion of a B-spline or Bezier curve, extrusionSpline); none for any
// other surface.
Handle(Geom_BSplineSurface) exactSpline(const TopoDS_Face& face) {
  const GeomAbs_SurfaceType type = BRepAdaptor_Surface(face, false).GetType();
  if (type == GeomAbs_SurfaceOfExtrusion) {
    return extrusionSpline(face);
  }
  if (type != GeomAbs_BSplineSurface && type != GeomAbs_BezierSurface) {
    return {};
  }
  const Handle(Geom_Surface) surface = BRep_Tool::Surface(face);
  if (surface.IsNull()) {
    return {};
  }
  const Handle(Geom_BSplineSurface) converted = GeomConvert::SurfaceToBSplineSurface(surface);
  if (converted.IsNull()) {
    return {};
  }
  // A copy of its own: the face's surface is never modified.
  const Handle(Geom_BSplineSurface) spline = occ::down_cast<Geom_BSplineSurface>(converted->Copy());
  if (spline.IsNull()) {
    return {};
  }
  if (spline->IsUPeriodic()) {
    spline->SetUNotPeriodic();
  }
  if (spline->IsVPeriodic()) {
    spline->SetVNotPeriodic();
  }
  return spline;
}

// A boundary curve of a face in its surface's parameters as a B-spline that
// is not periodic, when that is exact (lines, circles, ellipses, B-spline
// and Bezier curves); none otherwise.
Handle(Geom2d_BSplineCurve) exactPcurve(const TopoDS_Edge& edge, const TopoDS_Face& face) {
  double first = 0.0;
  double last = 0.0;
  const Handle(Geom2d_Curve) curve = BRep_Tool::CurveOnSurface(edge, face, first, last);
  if (curve.IsNull() || !std::isfinite(first) || !std::isfinite(last) || !(last > first)) {
    return {};
  }
  const GeomAbs_CurveType type = Geom2dAdaptor_Curve(curve).GetType();
  if (type != GeomAbs_Line && type != GeomAbs_Circle && type != GeomAbs_Ellipse && type != GeomAbs_BSplineCurve &&
      type != GeomAbs_BezierCurve) {
    return {};
  }
  const Handle(Geom2d_BSplineCurve) converted =
      Geom2dConvert::CurveToBSplineCurve(new Geom2d_TrimmedCurve(curve, first, last));
  if (converted.IsNull()) {
    return {};
  }
  const Handle(Geom2d_BSplineCurve) spline = occ::down_cast<Geom2d_BSplineCurve>(converted->Copy());
  if (spline.IsNull()) {
    return {};
  }
  if (spline->IsPeriodic()) {
    spline->SetNotPeriodic();
  }
  return spline;
}

// The image surface's parameters (u, v) onto the body face's: exchanged,
// reversed in either direction within their rectangle `from` (after the
// exchange), and scaled onto the rectangle `to`. Rectangles are u0, u1,
// v0, v1.
struct ParamMap {
  bool swap = false;
  bool flipU = false;
  bool flipV = false;
  double from[4] = {0.0, 1.0, 0.0, 1.0};
  double to[4] = {0.0, 1.0, 0.0, 1.0};

  gp_Pnt2d operator()(const gp_Pnt2d& x) const {
    double p = swap ? x.Y() : x.X();
    double q = swap ? x.X() : x.Y();
    if (flipU) {
      p = from[0] + from[1] - p;
    }
    if (flipV) {
      q = from[2] + from[3] - q;
    }
    return gp_Pnt2d(to[0] + (p - from[0]) * (to[1] - to[0]) / (from[1] - from[0]),
                    to[2] + (q - from[2]) * (to[3] - to[2]) / (from[3] - from[2]));
  }
};

bool sameKnots(const NCollection_Array1<double>& a, const NCollection_Array1<int>& aMults,
               const NCollection_Array1<double>& b, const NCollection_Array1<int>& bMults, double merge) {
  if (a.Length() != b.Length() || aMults.Length() != bMults.Length() || a.Length() != aMults.Length()) {
    return false;
  }
  for (int i = 0; i < a.Length(); ++i) {
    if (std::abs(a.Value(a.Lower() + i) - b.Value(b.Lower() + i)) > merge ||
        aMults.Value(aMults.Lower() + i) != bMults.Value(bMults.Lower() + i)) {
      return false;
    }
  }
  return true;
}

// The ratio of the largest to the smallest weight ratio of two nets (1 for
// equal weights up to a common factor); none for a weight that is not
// positive.
struct WeightSpread {
  double low = kInfinity;
  double high = 0.0;

  bool add(double a, double b) {
    if (!(a > 0.0) || !(b > 0.0)) {
      return false;
    }
    low = std::min(low, a / b);
    high = std::max(high, a / b);
    return true;
  }
  double excess() const { return high / low - 1.0; }
};

// The largest distance between the image's surface, its parameters mapped
// by `map` (whose rectangles are filled in here), and the body face's
// surface at the same parameters, over the whole rectangle; none when the
// two cannot be brought to one form. For weighted means a and b of the
// control points P' and P with weight ratios between r and R, a - b is a
// mean of P' - P plus a sum of (a_i - b_i)(P_i - c) whose coefficients
// total at most R / r - 1.
std::optional<double> netGap(const Handle(Geom_BSplineSurface)& image, const Handle(Geom_BSplineSurface)& face,
                             ParamMap& map) {
  const Handle(Geom_BSplineSurface) a = occ::down_cast<Geom_BSplineSurface>(image->Copy());
  const Handle(Geom_BSplineSurface) b = occ::down_cast<Geom_BSplineSurface>(face->Copy());
  if (a.IsNull() || b.IsNull()) {
    return std::nullopt;
  }
  if (map.swap) {
    a->ExchangeUV();
  }
  a->Bounds(map.from[0], map.from[1], map.from[2], map.from[3]);
  b->Bounds(map.to[0], map.to[1], map.to[2], map.to[3]);
  for (int k = 0; k < 4; k += 2) {
    if (!(map.from[k + 1] > map.from[k]) || !(map.to[k + 1] > map.to[k])) {
      return std::nullopt;
    }
  }
  if (map.flipU) {
    a->UReverse();
  }
  if (map.flipV) {
    a->VReverse();
  }
  NCollection_Array1<double> uKnots(a->UKnots());
  BSplCLib::Reparametrize(map.to[0], map.to[1], uKnots);
  a->SetUKnots(uKnots);
  NCollection_Array1<double> vKnots(a->VKnots());
  BSplCLib::Reparametrize(map.to[2], map.to[3], vKnots);
  a->SetVKnots(vKnots);
  const int uDegree = std::max(a->UDegree(), b->UDegree());
  const int vDegree = std::max(a->VDegree(), b->VDegree());
  a->IncreaseDegree(uDegree, vDegree);
  b->IncreaseDegree(uDegree, vDegree);
  const double uMerge = kKnotMerge * (map.to[1] - map.to[0]);
  const double vMerge = kKnotMerge * (map.to[3] - map.to[2]);
  a->InsertUKnots(b->UKnots(), b->UMultiplicities(), uMerge, false);
  b->InsertUKnots(a->UKnots(), a->UMultiplicities(), uMerge, false);
  a->InsertVKnots(b->VKnots(), b->VMultiplicities(), vMerge, false);
  b->InsertVKnots(a->VKnots(), a->VMultiplicities(), vMerge, false);
  if (a->NbUPoles() != b->NbUPoles() || a->NbVPoles() != b->NbVPoles() ||
      !sameKnots(a->UKnots(), a->UMultiplicities(), b->UKnots(), b->UMultiplicities(), uMerge) ||
      !sameKnots(a->VKnots(), a->VMultiplicities(), b->VKnots(), b->VMultiplicities(), vMerge)) {
    return std::nullopt;
  }
  Bnd_Box net;
  for (int i = 1; i <= b->NbUPoles(); ++i) {
    for (int j = 1; j <= b->NbVPoles(); ++j) {
      net.Add(b->Pole(i, j));
    }
  }
  const gp_Pnt middle((net.CornerMin().XYZ() + net.CornerMax().XYZ()) * 0.5);
  double poles = 0.0;
  double spread = 0.0;
  WeightSpread weights;
  for (int i = 1; i <= b->NbUPoles(); ++i) {
    for (int j = 1; j <= b->NbVPoles(); ++j) {
      poles = std::max(poles, a->Pole(i, j).Distance(b->Pole(i, j)));
      spread = std::max(spread, b->Pole(i, j).Distance(middle));
      if (!weights.add(a->Weight(i, j), b->Weight(i, j))) {
        return std::nullopt;
      }
    }
  }
  return poles + weights.excess() * spread;
}

// How far apart (in each parameter) two boundary curves are at equal
// parameters, both scaled onto [0, 1] and `face` taken either way round;
// none when they cannot be brought to one form. The bound per coordinate
// is the one of netGap.
struct Gap2d {
  double u = kInfinity;
  double v = kInfinity;
};

std::optional<Gap2d> curveGap(const Handle(Geom2d_BSplineCurve)& image, const Handle(Geom2d_BSplineCurve)& face,
                              bool reversed) {
  const Handle(Geom2d_BSplineCurve) a = occ::down_cast<Geom2d_BSplineCurve>(image->Copy());
  const Handle(Geom2d_BSplineCurve) b = occ::down_cast<Geom2d_BSplineCurve>(face->Copy());
  if (a.IsNull() || b.IsNull()) {
    return std::nullopt;
  }
  if (reversed) {
    b->Reverse();
  }
  for (const Handle(Geom2d_BSplineCurve)& curve : {a, b}) {
    NCollection_Array1<double> knots(curve->Knots());
    BSplCLib::Reparametrize(0.0, 1.0, knots);
    curve->SetKnots(knots);
  }
  const int degree = std::max(a->Degree(), b->Degree());
  a->IncreaseDegree(degree);
  b->IncreaseDegree(degree);
  a->InsertKnots(b->Knots(), b->Multiplicities(), kKnotMerge, false);
  b->InsertKnots(a->Knots(), a->Multiplicities(), kKnotMerge, false);
  if (a->NbPoles() != b->NbPoles() || !sameKnots(a->Knots(), a->Multiplicities(), b->Knots(), b->Multiplicities(), kKnotMerge)) {
    return std::nullopt;
  }
  Bnd_Box2d net;
  for (int i = 1; i <= b->NbPoles(); ++i) {
    net.Add(b->Pole(i));
  }
  double uMin = 0.0;
  double vMin = 0.0;
  double uMax = 0.0;
  double vMax = 0.0;
  net.Get(uMin, vMin, uMax, vMax);
  const double uMiddle = 0.5 * (uMin + uMax);
  const double vMiddle = 0.5 * (vMin + vMax);
  Gap2d gap;
  gap.u = 0.0;
  gap.v = 0.0;
  double uSpread = 0.0;
  double vSpread = 0.0;
  WeightSpread weights;
  for (int i = 1; i <= b->NbPoles(); ++i) {
    const gp_Pnt2d& p = a->Pole(i);
    const gp_Pnt2d& q = b->Pole(i);
    gap.u = std::max(gap.u, std::abs(p.X() - q.X()));
    gap.v = std::max(gap.v, std::abs(p.Y() - q.Y()));
    uSpread = std::max(uSpread, std::abs(q.X() - uMiddle));
    vSpread = std::max(vSpread, std::abs(q.Y() - vMiddle));
    if (!weights.add(a->Weight(i), b->Weight(i))) {
      return std::nullopt;
    }
  }
  gap.u += weights.excess() * uSpread;
  gap.v += weights.excess() * vSpread;
  return gap;
}

// A parameter offset as a distance (mm) on a surface whose parameters move a
// point by less than 1 mm within (uPerMm, vPerMm) (the kernel's guaranteed
// resolution).
double asDistance(double du, double dv, double uPerMm, double vPerMm) {
  return std::max(du / uPerMm, dv / vPerMm);
}

// When every boundary curve of `face` runs along a side of its surface's
// parameter rectangle (one wire): how far (mm) the curves lie inside it at
// most. The face then holds all of the rectangle but for that strip, and a
// point of the strip lies within that distance of the face. None otherwise.
std::optional<double> wholeRectangleSlack(const TopoDS_Face& face, const double (&rect)[4], double uPerMm,
                                          double vPerMm) {
  int wires = 0;
  for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next()) {
    ++wires;
  }
  if (wires != 1) {
    return std::nullopt;
  }
  double uOff = 0.0;
  double vOff = 0.0;
  int curves = 0;
  for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
    const Handle(Geom2d_BSplineCurve) curve = exactPcurve(TopoDS::Edge(e.Current()), face);
    if (curve.IsNull()) {
      return std::nullopt;
    }
    ++curves;
    // The curve lies in its poles' hull: its farthest pole from each side.
    double off[4] = {0.0, 0.0, 0.0, 0.0};
    for (int i = 1; i <= curve->NbPoles(); ++i) {
      const gp_Pnt2d& p = curve->Pole(i);
      off[0] = std::max(off[0], std::abs(p.X() - rect[0]));
      off[1] = std::max(off[1], std::abs(p.X() - rect[1]));
      off[2] = std::max(off[2], std::abs(p.Y() - rect[2]));
      off[3] = std::max(off[3], std::abs(p.Y() - rect[3]));
    }
    const double uSide = std::min(off[0], off[1]);
    const double vSide = std::min(off[2], off[3]);
    if (uSide / uPerMm <= vSide / vPerMm) {
      uOff = std::max(uOff, uSide);
    } else {
      vOff = std::max(vOff, vSide);
    }
  }
  if (curves == 0) {
    return std::nullopt;
  }
  // The rectangle's middle inside the face: the face is the rectangle, not
  // what lies outside it.
  const BRepTopAdaptor_FClass2d inside(face, BRep_Tool::Tolerance(face));
  if (inside.Perform(gp_Pnt2d(0.5 * (rect[0] + rect[1]), 0.5 * (rect[2] + rect[3]))) != TopAbs_IN) {
    return std::nullopt;
  }
  return asDistance(uOff, vOff, uPerMm, vPerMm);
}

// When the image's boundary curves, mapped onto the body face's parameters,
// and the body face's boundary curves match one to one (each of either
// within a small offset of one of the other at equal parameters): how far
// (mm) a point of the image's region can lie from the face's. The regions
// then differ only within the curves' offset of their boundaries (twice it,
// counting both sides), given one point inside both (sampleInBoth). None
// otherwise.
std::optional<double> boundarySlack(const TopoDS_Face& image, const TopoDS_Face& face, const ParamMap& map,
                                    double uPerMm, double vPerMm) {
  std::vector<Handle(Geom2d_BSplineCurve)> mine;
  for (TopExp_Explorer e(image, TopAbs_EDGE); e.More(); e.Next()) {
    const Handle(Geom2d_BSplineCurve) curve = exactPcurve(TopoDS::Edge(e.Current()), image);
    if (curve.IsNull()) {
      return std::nullopt;
    }
    // The map is affine: it maps a B-spline by its poles.
    for (int i = 1; i <= curve->NbPoles(); ++i) {
      curve->SetPole(i, map(curve->Pole(i)));
    }
    mine.push_back(curve);
  }
  std::vector<Handle(Geom2d_BSplineCurve)> theirs;
  for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
    const Handle(Geom2d_BSplineCurve) curve = exactPcurve(TopoDS::Edge(e.Current()), face);
    if (curve.IsNull()) {
      return std::nullopt;
    }
    theirs.push_back(curve);
  }
  if (mine.empty() || mine.size() != theirs.size()) {
    return std::nullopt;
  }
  std::vector<double> bestMine(mine.size(), kInfinity);
  std::vector<double> bestTheirs(theirs.size(), kInfinity);
  for (std::size_t i = 0; i < mine.size(); ++i) {
    for (std::size_t j = 0; j < theirs.size(); ++j) {
      for (const bool reversed : {false, true}) {
        if (const std::optional<Gap2d> gap = curveGap(mine[i], theirs[j], reversed)) {
          const double distance = asDistance(2.0 * gap->u, 2.0 * gap->v, uPerMm, vPerMm);
          bestMine[i] = std::min(bestMine[i], distance);
          bestTheirs[j] = std::min(bestTheirs[j], distance);
        }
      }
    }
  }
  double slack = 0.0;
  for (const double distance : bestMine) {
    slack = std::max(slack, distance);
  }
  for (const double distance : bestTheirs) {
    slack = std::max(slack, distance);
  }
  return std::isfinite(slack) ? std::optional<double>(slack) : std::nullopt;
}

// Whether a point inside the image's region maps inside the body face's
// region (the first of a grid over the image's parameter box found inside
// it).
bool sampleInBoth(const TopoDS_Face& image, const TopoDS_Face& face, const ParamMap& map) {
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(image, u0, u1, v0, v1);
  const BRepTopAdaptor_FClass2d inImage(image, BRep_Tool::Tolerance(image));
  constexpr int kSteps = 7;
  for (int k = -1; k < kSteps * kSteps; ++k) {
    // The middle first, then the grid.
    const double s = k < 0 ? 0.5 : (0.5 + k % kSteps) / kSteps;
    const double t = k < 0 ? 0.5 : (0.5 + k / kSteps) / kSteps;
    const gp_Pnt2d x(u0 + s * (u1 - u0), v0 + t * (v1 - v0));
    if (inImage.Perform(x) == TopAbs_IN) {
      const BRepTopAdaptor_FClass2d inFace(face, BRep_Tool::Tolerance(face));
      return inFace.Perform(map(x)) == TopAbs_IN;
    }
  }
  return false;
}

// ---------------------------------------------------------------------------
// The limit of the yes-or-no test (mitcad#6117): it asks the operations
// under it to stop as a cancel request does, once the work or the time
// allowed for a plane is used, or when the caller's own source asks.

class WorkLimit final : public CancelSource {
public:
  explicit WorkLimit(const SymmetryLimit& limit)
      : m_caller(cancel_source()), m_thread(std::this_thread::get_id()), m_left(limit.work),
        m_end(threadSeconds() + limit.seconds) {
    share(1);
  }

  // Allows the next plane an even share of what is left for `planes` planes.
  void share(std::size_t planes) {
    const double count = static_cast<double>(std::max<std::size_t>(planes, 1));
    const double now = threadSeconds();
    m_floor = m_left - m_left / count;
    m_until = now + (m_end - now) / count;
    m_out.store(m_left <= 0.0 || now >= m_end);
  }

  // Counts work about to be done; throws Cancelled when none is left for it.
  void charge(double work) {
    m_left -= work;
    m_done += work;
    if (m_left < m_floor) {
      m_out.store(true);
    }
    throw_if_cancelled();
  }

  double done() const noexcept { return m_done; }

  // Whether the caller asked to stop, not the limit.
  bool caller_cancelled() const noexcept { return m_caller != nullptr && m_caller->cancel_requested(); }

  bool cancel_requested() const noexcept override {
    if (caller_cancelled() || m_out.load()) {
      return true;
    }
    // (Processor time of this thread only: another one's is no measure.)
    if (std::this_thread::get_id() == m_thread && threadSeconds() > m_until) {
      m_out.store(true);
      return true;
    }
    return false;
  }

  void progressed() const noexcept override {
    if (m_caller != nullptr) {
      m_caller->progressed();
    }
  }

private:
  static double threadSeconds() noexcept {
    double user = 0.0;
    double system = 0.0;
    OSD_Chronometer::GetThreadCPU(user, system);
    return user + system;
  }

  const CancelSource* m_caller;
  std::thread::id m_thread;
  double m_left;
  double m_end;
  double m_done = 0.0;
  double m_floor = 0.0; // what must stay for the planes after this one
  double m_until = 0.0;
  mutable std::atomic<bool> m_out{false};
};

// The body's vertices by their X, to tell whether one lies near a point
// without asking a distance to every face.
class VertexIndex {
public:
  explicit VertexIndex(const Shape& body) {
    for (int v = 0; v < body.vertex_count(); ++v) {
      m_points.push_back(BRep_Tool::Pnt(body.vertex(v)));
    }
    std::sort(m_points.begin(), m_points.end(), [](const gp_Pnt& a, const gp_Pnt& b) { return a.X() < b.X(); });
  }

  bool hasWithin(const gp_Pnt& p, double distance) const {
    auto it = std::lower_bound(m_points.begin(), m_points.end(), p.X() - distance,
                               [](const gp_Pnt& a, double x) { return a.X() < x; });
    for (; it != m_points.end() && it->X() <= p.X() + distance; ++it) {
      if (it->Distance(p) <= distance) {
        return true;
      }
    }
    return false;
  }

  const std::vector<gp_Pnt>& points() const { return m_points; }

private:
  std::vector<gp_Pnt> m_points;
};

// What the yes-or-no test says of one plane.
enum class PlaneAnswer { Symmetric, NotSymmetric, Open };

class Checker {
public:
  // With `limit`, what it asks of the kernel is counted there.
  Checker(const Shape& body, double tolerance, WorkLimit* limit = nullptr)
      : m_body(body), m_tolerance(tolerance), m_limit(tolerance + kAllowance * std::max(1.0, tolerance)),
        m_faces(facesOf(body)), m_distance(m_faces), m_work(limit),
        m_distanceWork(1.0 + static_cast<double>(body.face_count()) / kFacesPerWork) {
    for (int f = 0; f < body.face_count(); ++f) {
      Bnd_Box box;
      BRepBndLib::Add(body.face(f), box, false);
      m_boxes.push_back(box);
    }
  }

  // The plane what follows is about, by its reflection.
  void about(const gp_Trsf& mirror) { m_mirror = mirror; }

  SymmetryClass classify(int f);

  // Whether the mirror image of a vertex of the body lies past the
  // tolerance (the plane is none of symmetry then).
  bool vertexPastTolerance(const VertexIndex& vertices);
  // Whether every face is Symmetric, given up at the first that is not.
  PlaneAnswer wholeSymmetric();

private:
  bool pastTolerance(const TopoDS_Face& piece);
  bool liesOnBody(const TopoDS_Face& image);
  TopoDS_Face imageOf(int f) const;
  std::optional<gp_Pnt> middleOf(const TopoDS_Face& face) const;
  bool witnessPastTolerance(const TopoDS_Face& image);
  bool coveredByMatch(const TopoDS_Face& image, const Bnd_Box& imageBox);
  bool coveredBy(const TopoDS_Face& image, const Handle(Geom_BSplineSurface)& imageSpline, bool withinRectangle,
                 const TopoDS_Face& face);
  double convexBound(const std::vector<gp_Pnt>& poles);
  double distanceAt(const gp_Pnt& p);
  void charge(double work) {
    if (m_work != nullptr) {
      m_work->charge(work);
    }
  }
  double area(int f);

  const Shape& m_body;
  gp_Trsf m_mirror;
  double m_tolerance;
  double m_limit; // the tolerance with its rounding allowance
  TopoDS_Compound m_faces;
  std::optional<std::vector<ConvexPiece>> m_pieces; // made when first asked for
  BoundaryDistance m_distance;
  WorkLimit* m_work;
  double m_distanceWork;
  std::vector<Bnd_Box> m_boxes;
};

TopoDS_Face Checker::imageOf(int f) const {
  return TopoDS::Face(BRepBuilderAPI_Transform(m_body.face(f), m_mirror, true).Shape());
}

double Checker::distanceAt(const gp_Pnt& p) {
  charge(m_distanceWork);
  return m_distance.at(p);
}

double Checker::area(int f) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(m_body.face(f), props);
  return props.Mass();
}

SymmetryClass Checker::classify(int f) {
  const TopoDS_Face image = imageOf(f);
  // No point of the image within the tolerance of the body: Unique. (A face
  // touching or crossing the plane meets its own image: never Unique.)
  if (m_distance.of(image) > m_limit) {
    return SymmetryClass::Unique;
  }
  // A vertex of the image or its middle past the tolerance: Asymmetric
  // without the Boolean or the cells.
  if (witnessPastTolerance(image)) {
    return SymmetryClass::Asymmetric;
  }
  return liesOnBody(image) ? SymmetryClass::Symmetric : SymmetryClass::Asymmetric;
}

// Whether every point of a mirror image lies within the tolerance of the
// body's faces.
bool Checker::liesOnBody(const TopoDS_Face& image) {
  // The faces of the body on the image's own surface, and for a plane the
  // parallel planes within the tolerance (each group moved onto in turn).
  const BRepAdaptor_Surface imageSurface(image, false);
  Bnd_Box imageBox;
  BRepBndLib::Add(image, imageBox, false);
  imageBox.Enlarge(m_tolerance);
  // A free-form image on a body face of the same control net (mitcad#3950):
  // the Boolean of coincident faces cannot be relied on for these surfaces,
  // and cells of a coincident image would have to be as small as the
  // tolerance. The same for an image on a linear extrusion of a free-form
  // curve (mitcad#5459, an extruded sketch's curved sides), by the net of
  // the extrusion over its face.
  if ((imageSurface.GetType() == GeomAbs_BSplineSurface || imageSurface.GetType() == GeomAbs_BezierSurface ||
       imageSurface.GetType() == GeomAbs_SurfaceOfExtrusion) &&
      coveredByMatch(image, imageBox)) {
    return true;
  }
  NCollection_List<TopoDS_Shape> same;
  std::vector<std::pair<double, NCollection_List<TopoDS_Shape>>> offsets;
  const bool planar = imageSurface.GetType() == GeomAbs_Plane;
  for (int g = 0; g < m_body.face_count(); ++g) {
    if (imageBox.IsOut(m_boxes[static_cast<std::size_t>(g)])) {
      continue;
    }
    const TopoDS_Face& other = m_body.face(g);
    const BRepAdaptor_Surface otherSurface(other, false);
    if (planar) {
      if (otherSurface.GetType() != GeomAbs_Plane) {
        continue;
      }
      const std::optional<double> offset = planeOffset(imageSurface.Plane(), otherSurface.Plane());
      if (!offset || std::abs(*offset) > m_limit) {
        continue;
      }
      if (std::abs(*offset) <= kSame) {
        same.Append(other);
        continue;
      }
      auto group = std::find_if(offsets.begin(), offsets.end(),
                                [&](const auto& entry) { return std::abs(entry.first - *offset) <= kSame; });
      if (group == offsets.end()) {
        offsets.emplace_back(*offset, NCollection_List<TopoDS_Shape>());
        group = std::prev(offsets.end());
      }
      group->second.Append(other);
      continue;
    }
    if (sameSurface(imageSurface, otherSurface, imageBox, m_boxes[static_cast<std::size_t>(g)])) {
      if ((otherSurface.GetType() == GeomAbs_Sphere || otherSurface.GetType() == GeomAbs_Torus) &&
          coversWholeSurface(otherSurface, area(g))) {
        return true;
      }
      same.Append(other);
    }
  }
  // What no coincident face covers. The covered part lies within its
  // group's offset (at most the tolerance) of the body.
  TopoDS_Shape left = image;
  if (!same.IsEmpty()) {
    charge(kBooleanWork);
    left = cutAway(left, same);
  }
  std::sort(offsets.begin(), offsets.end(),
            [](const auto& a, const auto& b) { return std::abs(a.first) < std::abs(b.first); });
  if (planar) {
    const gp_Vec normal(imageSurface.Plane().Axis().Direction());
    for (const auto& [offset, faces] : offsets) {
      if (!hasFaces(left)) {
        break;
      }
      throw_if_cancelled();
      charge(kBooleanWork);
      const gp_Vec shift = normal * offset;
      left = moved(cutAway(moved(left, shift), faces), -shift);
    }
  }
  // The rest is certified cell by cell, or a point past the tolerance found.
  for (TopExp_Explorer piece(left, TopAbs_FACE); piece.More(); piece.Next()) {
    if (pastTolerance(TopoDS::Face(piece.Current()))) {
      return false;
    }
  }
  return true;
}

// The point at the middle of a face's parameter box, when it is on the face.
std::optional<gp_Pnt> Checker::middleOf(const TopoDS_Face& face) const {
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  if (!std::isfinite(u0) || !std::isfinite(u1) || !std::isfinite(v0) || !std::isfinite(v1)) {
    return std::nullopt;
  }
  const gp_Pnt2d middle(0.5 * (u0 + u1), 0.5 * (v0 + v1));
  const BRepTopAdaptor_FClass2d inside(face, BRep_Tool::Tolerance(face));
  if (inside.Perform(middle) != TopAbs_IN) {
    return std::nullopt;
  }
  const Handle(Geom_Surface) surface = BRep_Tool::Surface(face);
  if (surface.IsNull()) {
    return std::nullopt;
  }
  return surface->Value(middle.X(), middle.Y());
}

bool Checker::vertexPastTolerance(const VertexIndex& vertices) {
  for (const gp_Pnt& vertex : vertices.points()) {
    throw_if_cancelled();
    const gp_Pnt image = vertex.Transformed(m_mirror);
    if (!vertices.hasWithin(image, m_limit) && distanceAt(image) > m_limit) {
      return true;
    }
  }
  return false;
}

PlaneAnswer Checker::wholeSymmetric() {
  // A face it cannot tell about leaves the answer open, unless another one
  // is found not symmetric.
  bool open = false;
  const auto told = [&open](const auto& notSymmetric) {
    try {
      return notSymmetric();
    } catch (const Cancelled&) {
      throw;
    } catch (const Standard_Failure&) {
      open = true;
    } catch (const std::runtime_error&) {
      open = true;
    }
    return false;
  };
  // The middles of the faces: a distance each. (One that cannot be measured
  // decides nothing: the whole image is looked at below.)
  std::vector<int> order;
  std::vector<int> freeForm;
  for (int f = 0; f < m_body.face_count(); ++f) {
    const TopoDS_Face& face = m_body.face(f);
    if (told([&] {
          const std::optional<gp_Pnt> middle = middleOf(face);
          return middle && distanceAt(middle->Transformed(m_mirror)) > m_limit;
        })) {
      return PlaneAnswer::NotSymmetric;
    }
    switch (BRepAdaptor_Surface(face, false).GetType()) {
    case GeomAbs_Plane:
    case GeomAbs_Cylinder:
    case GeomAbs_Cone:
    case GeomAbs_Sphere:
    case GeomAbs_Torus:
      order.push_back(f);
      break;
    default:
      freeForm.push_back(f);
      break;
    }
  }
  open = false;
  order.insert(order.end(), freeForm.begin(), freeForm.end());
  for (const int f : order) {
    throw_if_cancelled();
    if (told([&] { return !liesOnBody(imageOf(f)); })) {
      return PlaneAnswer::NotSymmetric;
    }
  }
  return open ? PlaneAnswer::Open : PlaneAnswer::Symmetric;
}

bool Checker::witnessPastTolerance(const TopoDS_Face& image) {
  for (TopExp_Explorer v(image, TopAbs_VERTEX); v.More(); v.Next()) {
    if (distanceAt(BRep_Tool::Pnt(TopoDS::Vertex(v.Current()))) > m_limit) {
      return true;
    }
  }
  const std::optional<gp_Pnt> middle = middleOf(image);
  return middle && distanceAt(*middle) > m_limit;
}

// Whether the whole image lies within the tolerance of one body face whose
// surface has the image surface's control net in some order of its
// parameters (the section above says why that bounds every point).
// A pair the kernel cannot bring to one form (a degree past its limit, a
// boundary curve outside its range) is no match; the image then goes the
// general way.
bool Checker::coveredByMatch(const TopoDS_Face& image, const Bnd_Box& imageBox) {
  Handle(Geom_BSplineSurface) imageSpline;
  try {
    imageSpline = exactSpline(image);
  } catch (const Standard_Failure&) {
    return false;
  }
  if (imageSpline.IsNull()) {
    return false;
  }
  // The boundary route needs the image's region inside its surface's
  // rectangle (the net's bound holds there).
  double rect[4] = {0.0, 0.0, 0.0, 0.0};
  imageSpline->Bounds(rect[0], rect[1], rect[2], rect[3]);
  double box[4] = {0.0, 0.0, 0.0, 0.0};
  BRepTools::UVBounds(image, box[0], box[1], box[2], box[3]);
  const double uSlop = 1e-9 * std::max(1.0, rect[1] - rect[0]);
  const double vSlop = 1e-9 * std::max(1.0, rect[3] - rect[2]);
  const bool withinRectangle = box[0] >= rect[0] - uSlop && box[1] <= rect[1] + uSlop &&
                               box[2] >= rect[2] - vSlop && box[3] <= rect[3] + vSlop;
  for (int g = 0; g < m_body.face_count(); ++g) {
    if (imageBox.IsOut(m_boxes[static_cast<std::size_t>(g)])) {
      continue;
    }
    const TopoDS_Face& face = m_body.face(g);
    if (coveredBy(image, imageSpline, withinRectangle, face)) {
      return true;
    }
  }
  return false;
}

bool Checker::coveredBy(const TopoDS_Face& image, const Handle(Geom_BSplineSurface)& imageSpline,
                        bool withinRectangle, const TopoDS_Face& face) {
  try {
    const Handle(Geom_BSplineSurface) faceSpline = exactSpline(face);
    if (faceSpline.IsNull()) {
      return false;
    }
    double uPerMm = 0.0;
    double vPerMm = 0.0;
    faceSpline->Resolution(1.0, uPerMm, vPerMm);
    if (!(uPerMm > 0.0) || !(vPerMm > 0.0)) {
      return false;
    }
    bool wholeTried = false;
    std::optional<double> whole;
    for (int orientation = 0; orientation < 8; ++orientation) {
      throw_if_cancelled();
      charge(1.0);
      ParamMap map;
      map.flipU = (orientation & 1) != 0;
      map.flipV = (orientation & 2) != 0;
      map.swap = (orientation & 4) != 0;
      const std::optional<double> gap = netGap(imageSpline, faceSpline, map);
      if (!gap || *gap > m_limit) {
        continue;
      }
      // The face holds its whole rectangle: every image point, wherever its
      // region lies, is within the gap of a point of the face.
      if (!wholeTried) {
        whole = wholeRectangleSlack(face, map.to, uPerMm, vPerMm);
        wholeTried = true;
      }
      if (whole && *gap + *whole <= m_limit) {
        return true;
      }
      // The two regions bounded by matching curves.
      if (withinRectangle) {
        const std::optional<double> slack = boundarySlack(image, face, map, uPerMm, vPerMm);
        if (slack && *gap + *slack <= m_limit && sampleInBoth(image, face, map)) {
          return true;
        }
      }
    }
  } catch (const Standard_Failure&) {
    return false;
  }
  return false;
}

double Checker::convexBound(const std::vector<gp_Pnt>& poles) {
  if (!m_pieces) {
    m_pieces = convexPieces(m_body);
  }
  double best = kInfinity;
  for (const ConvexPiece& piece : *m_pieces) {
    double farthest = 0.0;
    for (const gp_Pnt& pole : poles) {
      farthest = std::max(farthest, distanceTo(piece, pole));
      if (farthest >= best) {
        break;
      }
    }
    best = std::min(best, farthest);
    if (best <= m_limit) {
      break;
    }
  }
  return best;
}

// Whether a point of the piece (part of a mirror image) lies past the
// tolerance from the body; false once every cell of it is certified within.
bool Checker::pastTolerance(const TopoDS_Face& piece) {
  const Handle(Geom_Surface) surface = BRep_Tool::Surface(piece);
  if (surface.IsNull()) {
    throw std::runtime_error(kUndecided);
  }
  Cell whole;
  BRepTools::UVBounds(piece, whole.u0, whole.u1, whole.v0, whole.v1);
  if (!std::isfinite(whole.u0) || !std::isfinite(whole.u1) || !std::isfinite(whole.v0) ||
      !std::isfinite(whole.v1)) {
    throw std::runtime_error(kUndecided);
  }
  BRepTopAdaptor_FClass2d inside(piece, BRep_Tool::Tolerance(piece));
  const auto in = [&inside](double u, double v) {
    const TopAbs_State state = inside.Perform(gp_Pnt2d(u, v));
    return state == TopAbs_IN || state == TopAbs_ON;
  };
  // The boxes of the piece's boundary in its parameters: a cell none of
  // them meets is wholly inside the piece or wholly outside it.
  std::vector<Bnd_Box2d> boundary;
  const double margin = 1e-9 * std::max({1.0, whole.u1 - whole.u0, whole.v1 - whole.v0});
  for (TopExp_Explorer e(piece, TopAbs_EDGE); e.More(); e.Next()) {
    const BRepAdaptor_Curve2d curve(TopoDS::Edge(e.Current()), piece);
    Bnd_Box2d box;
    BndLib_Add2dCurve::Add(curve, margin, box);
    boundary.push_back(box);
  }
  std::vector<Cell> cells{whole};
  int count = 0;
  while (!cells.empty()) {
    throw_if_cancelled();
    if (++count > kCellsPerPiece) {
      throw std::runtime_error(kUndecided);
    }
    const Cell cell = cells.back();
    cells.pop_back();
    Bnd_Box2d cellBox;
    cellBox.Update(cell.u0, cell.v0, cell.u1, cell.v1);
    const bool crossed =
        std::any_of(boundary.begin(), boundary.end(), [&cellBox](const Bnd_Box2d& box) { return !box.IsOut(cellBox); });
    const double um = 0.5 * (cell.u0 + cell.u1);
    const double vm = 0.5 * (cell.v0 + cell.v1);
    const bool centreIn = in(um, vm);
    if (!crossed && !centreIn) {
      continue; // wholly outside the piece
    }
    const gp_Pnt centre = surface->Value(um, vm);
    const double centreDistance = distanceAt(centre);
    if (centreIn && centreDistance > m_limit) {
      return true;
    }
    if (crossed) {
      for (const auto& [u, v] : {std::pair(cell.u0, cell.v0), std::pair(cell.u1, cell.v0), std::pair(cell.u0, cell.v1),
                                 std::pair(cell.u1, cell.v1)}) {
        if (in(u, v) && distanceAt(surface->Value(u, v)) > m_limit) {
          return true;
        }
      }
    }
    // Within the tolerance as a whole: by the net's radius about the centre
    // (the distance changes no faster than the point moves), or by one
    // convex part of the body.
    const std::vector<gp_Pnt> poles = patchPoles(surface, cell);
    if (!poles.empty()) {
      double radius = 0.0;
      for (const gp_Pnt& pole : poles) {
        radius = std::max(radius, centre.Distance(pole));
      }
      if (centreDistance + radius <= m_limit || convexBound(poles) <= m_limit) {
        continue;
      }
    }
    // Cut across its longer way, or both ways when they are alike.
    const double uLength =
        surface->Value(cell.u0, vm).Distance(centre) + centre.Distance(surface->Value(cell.u1, vm));
    const double vLength =
        surface->Value(um, cell.v0).Distance(centre) + centre.Distance(surface->Value(um, cell.v1));
    const bool acrossU = uLength >= 0.5 * vLength;
    const bool acrossV = vLength >= 0.5 * uLength;
    if (acrossU && acrossV) {
      cells.push_back({cell.u0, um, cell.v0, vm});
      cells.push_back({um, cell.u1, cell.v0, vm});
      cells.push_back({cell.u0, um, vm, cell.v1});
      cells.push_back({um, cell.u1, vm, cell.v1});
    } else if (acrossU) {
      cells.push_back({cell.u0, um, cell.v0, cell.v1});
      cells.push_back({um, cell.u1, cell.v0, cell.v1});
    } else {
      cells.push_back({cell.u0, cell.u1, cell.v0, vm});
      cells.push_back({cell.u0, cell.u1, vm, cell.v1});
    }
  }
  return false;
}

// The largest tolerance of the body's edges and vertices (mm).
double bodyAccuracy(const TopoDS_Shape& shape) {
  double worst = 0.0;
  for (TopExp_Explorer e(shape, TopAbs_EDGE); e.More(); e.Next()) {
    worst = std::max(worst, BRep_Tool::Tolerance(TopoDS::Edge(e.Current())));
  }
  for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
    worst = std::max(worst, BRep_Tool::Tolerance(TopoDS::Vertex(v.Current())));
  }
  return worst;
}

std::string millimetres(double value) {
  std::ostringstream text;
  text << std::setprecision(3) << value << " mm";
  return text.str();
}

// Refuses a tolerance the check cannot take.
void checkTolerance(const Shape& body, double tolerance) {
  if (!(tolerance > 0.0) || !std::isfinite(tolerance)) {
    throw std::invalid_argument("the tolerance must be a length greater than zero");
  }
  const double finest = std::max(kSymmetryMinTolerance, 2.0 * bodyAccuracy(body.occt()));
  if (tolerance < finest) {
    throw std::invalid_argument("the tolerance is finer than distances on this body can be told apart: "
                                "it must be at least " +
                                millimetres(finest));
  }
}

gp_Trsf reflection(const gp_Pnt& origin, const gp_Dir& normal) {
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(origin, normal));
  return mirror;
}

} // namespace

std::vector<FaceSymmetry> symmetry_check(const Shape& body, const gp_Pnt& origin, const gp_Dir& normal,
                                         double tolerance) {
  // (W-1030) In run(): the steps take a Standard_Failure for "no match", so a
  // failed allocation would pass for a class of the face.
  return detail::run("symmetry check", [&] {
    const std::size_t failed = failed_allocations_in_thread();
    checkTolerance(body, tolerance);
    std::vector<FaceSymmetry> found;
    try {
      Checker checker(body, tolerance);
      checker.about(reflection(origin, normal));
      found.reserve(static_cast<std::size_t>(body.face_count()));
      for (int f = 0; f < body.face_count(); ++f) {
        throw_if_cancelled();
        found.push_back(FaceSymmetry{f, checker.classify(f)});
      }
    } catch (const Standard_Failure&) {
      undecided(failed);
    }
    return found;
  });
}

SymmetricPlane symmetric_plane(const Shape& body, const gp_Pnt& origin, const std::vector<gp_Dir>& normals,
                               double tolerance, const SymmetryLimit& limit) {
  // (W-1030) In run(), round the limit's scope: the steps take a
  // Standard_Failure for "no match" or leave the plane open, so a failed
  // allocation would pass for an answer. run() tells the caller's own source of
  // it, which the limit does not pass on.
  return detail::run("symmetry test", [&] {
    const std::size_t failed = failed_allocations_in_thread();
    checkTolerance(body, tolerance);
    SymmetricPlane found;
    WorkLimit work(limit);
    const CancelScope scope(work);
    // Runs a step about one plane; false when the limit stopped it.
    const auto within = [&work](const auto& step) {
      try {
        step();
        return true;
      } catch (const Cancelled&) {
        if (work.caller_cancelled()) {
          throw;
        }
        return false;
      }
    };
    try {
      // (A crash comes back to here and not to run(), which would leave the
      // thread with the source of a scope that is gone.)
      OCC_CATCH_SIGNALS
      const VertexIndex vertices(body);
      Checker checker(body, tolerance, &work);
      // The vertices about every plane, which gives up most planes at once.
      std::vector<std::size_t> left;
      for (std::size_t i = 0; i < normals.size(); ++i) {
        bool past = false;
        checker.about(reflection(origin, normals[i]));
        within([&] {
          try {
            past = checker.vertexPastTolerance(vertices);
          } catch (const Cancelled&) {
            throw;
          } catch (const std::runtime_error&) {
            // A distance that cannot be measured decides nothing here.
          }
        });
        if (past) {
          found.tested = true;
        } else {
          left.push_back(i);
        }
      }
      for (std::size_t k = 0; k < left.size(); ++k) {
        work.share(left.size() - k);
        checker.about(reflection(origin, normals[left[k]]));
        PlaneAnswer answer = PlaneAnswer::Open;
        if (!within([&] { answer = checker.wholeSymmetric(); })) {
          found.ran_out = true;
          continue;
        }
        if (answer == PlaneAnswer::Open) {
          continue;
        }
        found.tested = true;
        if (answer == PlaneAnswer::Symmetric) {
          found.plane = static_cast<int>(left[k]);
          break;
        }
      }
    } catch (const Standard_Failure&) {
      undecided(failed);
    }
    found.work = work.done();
    return found;
  });
}

gp_Pnt faces_centroid(const Shape& body, const std::vector<int>& faces) {
  if (faces.empty()) {
    throw std::invalid_argument("there is no face to take the centroid of");
  }
  GProp_GProps all;
  for (const int f : faces) {
    GProp_GProps one;
    BRepGProp::SurfaceProperties(body.face(f), one);
    all.Add(one);
  }
  if (!(all.Mass() > 0.0)) {
    throw std::invalid_argument("the face has no area");
  }
  return all.CentreOfMass();
}

} // namespace mitcad::geometry
