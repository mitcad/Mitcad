// SPDX-License-Identifier: MIT
// Roundings that run over cut-outs of their faces (mitcad#311): the
// cut-outs filled back to the faces' surfaces and cut out again after the
// rounding; chamfers wider than a narrow face beside their edges
// (mitcad#1232), the space past its far edge filled likewise (cutouts.hpp).
#include "cutouts.hpp"

#include <algorithm>
#include <array>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <map>
#include <memory>
#include <optional>
#include <sstream>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRepTools.hxx>
#include <BRepTools_History.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ChFi3d.hxx>
#include <ElSLib.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomLib.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BoundedSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <Precision.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Elips.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>

#include "mitcad/geometry/user_error.hpp"

#include "content_cache.hpp"
#include "face_select.hpp"
#include "history.hpp"
#include "proximity.hpp"
#include "surface_ends.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

constexpr double kHalfPi = 1.5707963267948966;

using ShapeList = NCollection_List<TopoDS_Shape>;
using ShapeSet = NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>;

// An axis-aligned box: min x, y, z, max x, y, z.
using Box = std::array<double, 6>;

Box bounds_of(const TopoDS_Shape& shape) {
  Bnd_Box b;
  BRepBndLib::Add(shape, b, false);
  Box out{};
  b.Get(out[0], out[1], out[2], out[3], out[4], out[5]);
  return out;
}

Box grown(Box b, double d) {
  for (int i = 0; i < 3; ++i) {
    b[static_cast<std::size_t>(i)] -= d;
    b[static_cast<std::size_t>(i + 3)] += d;
  }
  return b;
}

Box meet(const Box& a, const Box& b) {
  Box out{};
  for (std::size_t i = 0; i < 3; ++i) {
    out[i] = std::max(a[i], b[i]);
    out[i + 3] = std::min(a[i + 3], b[i + 3]);
  }
  return out;
}

// Whether `outer` holds the whole of `inner`.
bool holds_box(const Box& outer, const Box& inner) {
  for (std::size_t i = 0; i < 3; ++i) {
    if (inner[i] < outer[i] || inner[i + 3] > outer[i + 3]) {
      return false;
    }
  }
  return true;
}

bool empty(const Box& b) { return !(b[0] < b[3] && b[1] < b[4] && b[2] < b[5]); }

double diagonal(const Box& b) { return std::hypot(b[3] - b[0], b[4] - b[1], b[5] - b[2]); }

TopoDS_Shape solid_of(const Box& b) {
  return BRepPrimAPI_MakeBox(gp_Pnt(b[0], b[1], b[2]), gp_Pnt(b[3], b[4], b[5])).Shape();
}

// The size of a shape's volume, whichever way a solid is turned.
double absolute_volume_of(const TopoDS_Shape& shape) { return std::abs(volume_of(shape)); }

// Runs `make`; what the geometry kernel fails at gives nothing (the
// fallback then does not apply).
template <class Make>
auto occt_guarded(Make&& make) -> decltype(make()) {
  try {
    OCC_CATCH_SIGNALS
    return make();
  } catch (const Standard_Failure&) {
    return {};
  }
}

// The time from its making to its end into `step` (none where null), also
// where the step ends by an exception.
class StepTime {
public:
  explicit StepTime(double* step) : step_(step) {}
  StepTime(const StepTime&) = delete;
  StepTime& operator=(const StepTime&) = delete;
  ~StepTime() {
    if (step_ != nullptr) {
      *step_ += std::chrono::duration<double>(std::chrono::steady_clock::now() - from_).count();
    }
  }

private:
  double* step_;
  std::chrono::steady_clock::time_point from_ = std::chrono::steady_clock::now();
};

// A boolean of solids that leaves its inputs as they are.
template <class Operation>
TopoDS_Shape boolean(const TopoDS_Shape& object, const ShapeList& tools, Operation& operation) {
  ShapeList objects;
  objects.Append(object);
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  operation.SetRunParallel(true);
  operation.Build();
  if (!operation.IsDone() || operation.HasErrors()) {
    throw Standard_Failure("a boolean of the cut-outs failed");
  }
  return operation.Shape();
}

template <class Operation>
TopoDS_Shape boolean(const TopoDS_Shape& object, const TopoDS_Shape& tool) {
  Operation operation;
  ShapeList tools;
  tools.Append(tool);
  return boolean(object, tools, operation);
}

// A point of the face's surface and the surface's normal there, pointing
// out of the face's material (the face's orientation applied).
std::pair<gp_Pnt, gp_Dir> point_and_normal(const TopoDS_Face& face) {
  const BRepAdaptor_Surface surface(face, false);
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  gp_Pnt p;
  gp_Vec du, dv;
  surface.D1(0.5 * (u0 + u1), 0.5 * (v0 + v1), p, du, dv);
  gp_Vec n = du.Crossed(dv);
  if (n.Magnitude() < gp::Resolution()) {
    throw Standard_Failure("a cut-out's face has no normal");
  }
  if (face.Orientation() == TopAbs_REVERSED) {
    n.Reverse();
  }
  return {p, gp_Dir(n)};
}

// Whether the plane of a planar face of `body` (`f`) parts two boxes
// (fill_overflow's pieces apart, mitcad#5988): `inner` wholly on the face's
// material side, `outer` wholly past the face's surface, each within
// `tolerance`. A box holds its shape, so where the boxes are parted the
// shapes are too. False for a face of another surface, or none.
bool plane_parts(const Shape& body, int f, const Box& inner, const Box& outer, double tolerance) {
  if (f < 0 || f >= body.face_count()) {
    return false;
  }
  try {
    OCC_CATCH_SIGNALS
    const TopoDS_Face& face = body.face(f);
    if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Plane) {
      return false;
    }
    const std::pair<gp_Pnt, gp_Dir> at = point_and_normal(face);
    const gp_Vec n(at.second);
    for (unsigned i = 0; i < 8U; ++i) {
      const std::size_t x = (i & 1U) != 0U ? 3U : 0U;
      const std::size_t y = (i & 2U) != 0U ? 4U : 1U;
      const std::size_t z = (i & 4U) != 0U ? 5U : 2U;
      if (gp_Vec(at.first, gp_Pnt(inner[x], inner[y], inner[z])).Dot(n) > tolerance ||
          gp_Vec(at.first, gp_Pnt(outer[x], outer[y], outer[z])).Dot(n) < -tolerance) {
        return false;
      }
    }
    return true;
  } catch (const Standard_Failure&) {
    return false;
  }
}

// The region within `box` on one side of the face's surface: out of the
// face's material (`outer`) or into it. None for surfaces other than
// planes, cylinders, cones, spheres and tori.
std::optional<TopoDS_Shape> side_of(const TopoDS_Face& face, bool outer, const Box& box) {
  const BRepAdaptor_Surface surface(face, false);
  const std::pair<gp_Pnt, gp_Dir> at = point_and_normal(face);
  const gp_Pnt p = at.first;
  const gp_Dir n = at.second;
  const double d = diagonal(box);
  const TopoDS_Shape region = solid_of(box);
  const gp_Pnt centre(0.5 * (box[0] + box[3]), 0.5 * (box[1] + box[4]), 0.5 * (box[2] + box[5]));
  const auto side_point = [&](double step) { return p.Translated(gp_Vec(n) * (outer ? step : -step)); };
  TopoDS_Shape primitive;
  double step = 1.0e-4 * std::max(1.0, d);
  switch (surface.GetType()) {
  case GeomAbs_Plane: {
    const TopoDS_Face plane = BRepBuilderAPI_MakeFace(surface.Plane()).Face();
    const TopoDS_Shape half = BRepPrimAPI_MakeHalfSpace(plane, side_point(1.0)).Solid();
    return boolean<BRepAlgoAPI_Common>(region, half);
  }
  case GeomAbs_Cylinder: {
    const gp_Cylinder c = surface.Cylinder();
    const gp_Ax1 axis = c.Axis();
    const double t = gp_Vec(axis.Location(), centre).Dot(gp_Vec(axis.Direction()));
    const gp_Pnt start = axis.Location().Translated(gp_Vec(axis.Direction()) * (t - d));
    // (Its seam where the face's surface has its own: a face of the body
    // grown along the region's wall then merges with the pieces of the
    // face, mitcad#1783; with the seams apart the merged face was left
    // invalid where a chamfer reached exactly to the face.)
    primitive =
        BRepPrimAPI_MakeCylinder(gp_Ax2(start, axis.Direction(), c.Position().XDirection()), c.Radius(), 2.0 * d)
            .Shape();
    step = std::min(step, 1.0e-3 * c.Radius());
    break;
  }
  case GeomAbs_Cone: {
    const gp_Cone c = surface.Cone();
    const gp_Pnt apex = c.Apex();
    gp_Dir dir = c.Axis().Direction();
    // The nappe of the face's point.
    if (gp_Vec(apex, p).Dot(gp_Vec(dir)) < 0.0) {
      dir.Reverse();
    }
    const double height = std::abs(gp_Vec(apex, centre).Dot(gp_Vec(dir))) + d;
    const double angle = std::abs(c.SemiAngle());
    if (!(angle > 1.0e-6 && angle < kHalfPi - 1.0e-6)) {
      return std::nullopt;
    }
    // On the face's own surface where it can be: its origin, reference
    // radius, axis, seam and angle, the parameter along the cone (v) running
    // over the box's reach on the face's nappe. A face of the body grown
    // along the region's wall then merges with the pieces of the face
    // without its curves moved along the cone: the faces' merge
    // (ShapeUpgrade_UnifySameDomain) moves them by the distance between the
    // surfaces' origins along the axis, which on a cone is not the distance
    // along it (mitcad#3959: a rib's side, tapered by 1 degree, grown up to a
    // rounding on a cone made from its apex 870 away had its curves left
    // 0.13 off the merged faces, each merged face invalid).
    const gp_Ax3& frame = c.Position();
    const double radius0 = c.RefRadius();
    const double sine = std::sin(c.SemiAngle());
    const double cosine = std::cos(c.SemiAngle());
    double low = Precision::Infinite();
    double high = -Precision::Infinite();
    for (int k = 0; k < 8; ++k) {
      const gp_Pnt corner(box[(k & 1) != 0 ? 3 : 0], box[(k & 2) != 0 ? 4 : 1], box[(k & 4) != 0 ? 5 : 2]);
      const double v = gp_Vec(frame.Location(), corner).Dot(gp_Vec(frame.Direction())) / cosine;
      low = std::min(low, v - d);
      high = std::max(high, v + d);
    }
    // (Up to the apex, where the radius on the face's nappe runs out.)
    const double at_apex = -radius0 / sine;
    if (sine > 0.0) {
      low = std::max(low, at_apex);
    } else {
      high = std::min(high, at_apex);
    }
    if (radius0 > Precision::Confusion() && high - low > Precision::Confusion()) {
      const double span = 0.5 * radius0 / std::abs(std::tan(c.SemiAngle()));
      BRepPrimAPI_MakeCone own(gp_Ax2(frame.Location(), frame.Direction(), frame.XDirection()), radius0,
                               radius0 + span * std::tan(c.SemiAngle()), span);
      own.Cone().VMin(low);
      own.Cone().VMax(high);
      primitive = own.Shape();
    } else {
      primitive = BRepPrimAPI_MakeCone(gp_Ax2(apex, dir), 0.0, height * std::tan(angle), height).Shape();
    }
    step = std::min(step, 1.0e-3 * std::max(Precision::Confusion(), apex.Distance(p) * std::sin(angle)));
    break;
  }
  case GeomAbs_Sphere: {
    const gp_Sphere s = surface.Sphere();
    primitive = BRepPrimAPI_MakeSphere(s.Location(), s.Radius()).Shape();
    step = std::min(step, 1.0e-3 * s.Radius());
    break;
  }
  case GeomAbs_Torus: {
    const gp_Torus t = surface.Torus();
    if (!(t.MajorRadius() > t.MinorRadius())) {
      return std::nullopt;
    }
    primitive = BRepPrimAPI_MakeTorus(gp_Ax2(t.Location(), t.Axis().Direction()), t.MajorRadius(),
                                      t.MinorRadius())
                    .Shape();
    step = std::min(step, 1.0e-3 * t.MinorRadius());
    break;
  }
  default:
    return std::nullopt;
  }
  BRepClass3d_SolidClassifier classifier(primitive, side_point(step), Precision::Confusion());
  if (classifier.State() == TopAbs_IN) {
    return boolean<BRepAlgoAPI_Common>(region, primitive);
  }
  if (classifier.State() == TopAbs_OUT) {
    return boolean<BRepAlgoAPI_Cut>(region, primitive);
  }
  return std::nullopt;
}

// Points of a face to test where it lies: its vertices, its edges'
// middles and the middle of its parameters where that is inside it.
std::vector<gp_Pnt> samples(const TopoDS_Face& face) {
  std::vector<gp_Pnt> points;
  for (TopExp_Explorer ex(face, TopAbs_VERTEX); ex.More(); ex.Next()) {
    points.push_back(BRep_Tool::Pnt(TopoDS::Vertex(ex.Current())));
  }
  for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(ex.Current());
    double f = 0.0, l = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, f, l);
    if (!curve.IsNull()) {
      points.push_back(curve->Value(0.5 * (f + l)));
    }
  }
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const gp_Pnt2d middle(0.5 * (u0 + u1), 0.5 * (v0 + v1));
  if (BRepTopAdaptor_FClass2d(face, Precision::PConfusion()).Perform(middle) == TopAbs_IN) {
    points.push_back(BRepAdaptor_Surface(face).Value(middle.X(), middle.Y()));
  }
  return points;
}

// Whether every point lies on the surface, within `tolerance`.
bool on_surface(const std::vector<gp_Pnt>& points, const occ::handle<Geom_Surface>& surface, double tolerance) {
  if (points.empty() || surface.IsNull()) {
    return false;
  }
  for (const gp_Pnt& p : points) {
    GeomAPI_ProjectPointOnSurf projection(p, surface);
    if (projection.NbPoints() == 0 || projection.LowerDistance() > tolerance) {
      return false;
    }
  }
  return true;
}

// The distance between two shapes.
double distance(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepExtrema_DistShapeShape d(a, b);
  return d.IsDone() && d.NbSolution() > 0 ? d.Value() : Precision::Infinite();
}

// Whether a vertex of one lies exactly at a vertex of the other: `distance`
// is 0 then. It would still measure every pair of edges and faces whose
// boxes touch, seconds between two faces with many spline edges
// (mitcad#6804).
bool share_a_corner(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  for (TopExp_Explorer ax(a, TopAbs_VERTEX); ax.More(); ax.Next()) {
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(ax.Current()));
    for (TopExp_Explorer bx(b, TopAbs_VERTEX); bx.More(); bx.Next()) {
      if (p.Distance(BRep_Tool::Pnt(TopoDS::Vertex(bx.Current()))) == 0.0) {
        return true;
      }
    }
  }
  return false;
}

// How many rims nearest_places has measured (rim_measures).
std::atomic<long> measured_rims{0};

// Where a rim lies nearest to a dressup's edges, as
// BRepExtrema_DistShapeShape(rim, edges) finds it.
struct NearestPlaces {
  struct Place {
    gp_Pnt at; // (on the rim)
    bool on_edge = false; // (not at one of its vertices: at `parameter`)
    double parameter = 0.0;
  };
  bool done = false;
  double distance = Precision::Infinite();
  std::vector<Place> places;
};

// What the distance to an edge depends on: its curve in space between its
// ends, its vertices and its tolerance, forward. Not its curves on faces: a
// boolean may give it one more, and the edge would not be known again by its
// bytes. (The edge itself where it has no curve in space, or a vertex inside
// it, whose place the vertex keeps by the curve.)
TopoDS_Shape bare_edge(const TopoDS_Edge& edge) {
  const TopoDS_Shape forward = edge.Oriented(TopAbs_FORWARD);
  TopLoc_Location location;
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, location, first, last);
  if (curve.IsNull()) {
    return forward;
  }
  BRep_Builder builder;
  TopoDS_Edge bare;
  builder.MakeEdge(bare, curve, location, BRep_Tool::Tolerance(edge));
  builder.Range(bare, first, last);
  for (TopoDS_Iterator it(forward); it.More(); it.Next()) {
    const TopAbs_Orientation way = it.Value().Orientation();
    if (way != TopAbs_FORWARD && way != TopAbs_REVERSED) {
      return forward;
    }
    builder.Add(bare, it.Value());
  }
  return bare;
}

// The nearest places of `rim` to `own` (an edge or a compound of edges),
// kept by the bytes of both (mitcad#6377): each try past the narrow faces
// works on a copy of its body, and every one of them, the words of the
// refusal and the same dressup at another size ask it of the same rims and
// edges. Between two spline edges the geometry kernel searches every pair of
// their spans for the least distance, up to a hundred searches a pair of
// edges. (Which way round an edge runs does not matter to the measure.)
NearestPlaces nearest_places(const TopoDS_Edge& rim, const TopoDS_Shape& own) {
  static ContentCache<NearestPlaces> kept(8192, std::size_t(64) << 20);
  BRep_Builder builder;
  const TopoDS_Shape from = bare_edge(rim);
  // (A compound of one edge as the edge itself, to be found by both.)
  TopoDS_Compound to_all;
  builder.MakeCompound(to_all);
  TopoDS_Shape to_one;
  int count = 0;
  for (TopExp_Explorer ex(own, TopAbs_EDGE); ex.More(); ex.Next()) {
    to_one = bare_edge(TopoDS::Edge(ex.Current()));
    builder.Add(to_all, to_one);
    ++count;
  }
  const TopoDS_Shape to = count == 1 ? to_one : TopoDS_Shape(to_all);
  TopoDS_Compound both;
  builder.MakeCompound(both);
  builder.Add(both, from);
  builder.Add(both, to);
  std::string key = shape_bytes(both);
  NearestPlaces found;
  if (!key.empty() && kept.find(key, found)) {
    return found;
  }
  ++measured_rims;
  BRepExtrema_DistShapeShape nearest(from, to);
  if (nearest.IsDone() && nearest.NbSolution() > 0) {
    found.done = true;
    found.distance = nearest.Value();
    for (int i = 1; i <= nearest.NbSolution(); ++i) {
      NearestPlaces::Place place;
      place.at = nearest.PointOnShape1(i);
      place.on_edge = nearest.SupportTypeShape1(i) == BRepExtrema_IsOnEdge;
      if (place.on_edge) {
        nearest.ParOnEdgeS1(i, place.parameter);
      }
      found.places.push_back(place);
    }
  }
  kept.keep(std::move(key), found);
  return found;
}

// Whether a dressup of the selected edges `own` of `face`, reaching `reach`
// from them along the face, reaches the face's far edges `rims` across the
// face (mitcad#1926): a point of a rim within `reach` of the edges whose way
// to the nearest of them runs over the face, the middle of the segment
// between them inside the face (its foot on the face's surface; not on the
// face's boundary, which a segment along an edge of the face follows), not
// through the body or across a hole of the face; where a rim meets the
// edges (the face ending in a point there), its points beside them. A
// plate's top beside a wall 2 thick is no narrow face for a rounding of 3
// at the wall's foot, where its edge with the wall's other side lies 2 from
// that foot, across the wall.
//
// With `reach_at` (`own` one edge; mitcad#5447) the dressup reaches
// reach_at(t) at the place of the edge at relative parameter t, `reach`
// its largest anywhere: a rim point counts only where it lies within the
// reach at its nearest place of the edge (a rounding whose faces meet at a
// sharp angle at one spot of its edge reaches far along them only there).
// `hit`, where given, becomes that nearest place of the edge for the rim
// point found.
//
// Only what can count is measured (mitcad#6377): a rim, and a point of one,
// whose boxes lie farther from the edges than the reach has no point within
// it.
bool reached_across(const TopoDS_Face& face, const TopoDS_Shape& rims, const TopoDS_Shape& own, double reach,
                    double tolerance, const std::function<double(double)>& reach_at = {}, gp_Pnt* hit = nullptr) {
  const bool by_place = reach_at && !own.IsNull() && own.ShapeType() == TopAbs_EDGE;
  // (The relative parameter on `own` of the nearest place `i` of a
  // distance to it.)
  const auto place_on_own = [&](BRepExtrema_DistShapeShape& d, int i) {
    const TopoDS_Edge& edge = TopoDS::Edge(own);
    double first = 0.0;
    double last = 0.0;
    BRep_Tool::Range(edge, first, last);
    if (!(last > first)) {
      return 0.5;
    }
    double u = first;
    if (d.SupportTypeShape2(i) == BRepExtrema_IsOnEdge) {
      d.ParOnEdgeS2(i, u);
    } else {
      const BRepAdaptor_Curve curve(edge);
      if (d.PointOnShape2(i).Distance(curve.Value(last)) < d.PointOnShape2(i).Distance(curve.Value(first))) {
        u = last;
      }
    }
    return std::clamp((u - first) / (last - first), 0.0, 1.0);
  };
  const double limit = reach + tolerance;
  const Proximity own_near(own);
  // (The rims that may come within the reach, and whether one does.)
  std::vector<std::pair<TopoDS_Edge, NearestPlaces>> near_rims;
  bool within = false;
  for (TopExp_Explorer ex(rims, TopAbs_EDGE); ex.More(); ex.Next()) {
    const TopoDS_Edge& rim = TopoDS::Edge(ex.Current());
    if (BRep_Tool::Degenerated(rim) || !may_come_within(Proximity(rim), own_near, limit)) {
      continue;
    }
    near_rims.emplace_back(rim, nearest_places(rim, own));
    within = within || (near_rims.back().second.done && near_rims.back().second.distance <= limit);
  }
  if (!within) {
    return false;
  }
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (surface.IsNull()) {
    return true;
  }
  // (Points all along the rims, and beside each rim's nearest point to the
  // edges, within a tenth to a half of the reach along it.)
  std::vector<gp_Pnt> points;
  for (const auto& [rim, nearest] : near_rims) {
    const BRepAdaptor_Curve curve(rim);
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    for (int k = 0; k <= 32; ++k) {
      points.push_back(curve.Value(first + (last - first) * k / 32.0));
    }
    for (const NearestPlaces::Place& place : nearest.places) {
      points.push_back(place.at);
      double t = first;
      if (place.on_edge) {
        t = place.parameter;
      } else if (place.at.Distance(curve.Value(last)) < place.at.Distance(curve.Value(first))) {
        t = last;
      }
      for (const double part : {-0.5, -0.25, -0.1, 0.1, 0.25, 0.5}) {
        const GCPnts_AbscissaPoint along(curve, part * reach, t);
        if (along.IsDone() && along.Parameter() >= first && along.Parameter() <= last) {
          points.push_back(curve.Value(along.Parameter()));
        }
      }
    }
  }
  const BRepTopAdaptor_FClass2d inside(face, Precision::PConfusion());
  // (The edges' side of the measure and the surface's projection set up once
  // for all the points.)
  BRepExtrema_DistShapeShape to_own;
  to_own.LoadS2(own);
  SurfaceProbe on_face(surface);
  for (const gp_Pnt& q : points) {
    const TopoDS_Vertex at = BRepBuilderAPI_MakeVertex(q).Vertex();
    if (!may_come_within(Proximity(at), own_near, limit)) {
      continue;
    }
    to_own.LoadS1(at);
    to_own.Perform();
    if (!to_own.IsDone() || to_own.NbSolution() == 0 || to_own.Value() > limit) {
      continue;
    }
    // (Where the rim meets the edges, the points beside them tell.)
    if (to_own.Value() <= tolerance) {
      continue;
    }
    for (int i = 1; i <= to_own.NbSolution(); ++i) {
      // (Beyond the reach at its nearest place of the edge, mitcad#5447.)
      if (by_place && to_own.Value() > reach_at(place_on_own(to_own, i)) + tolerance) {
        continue;
      }
      const gp_Pnt middle(0.5 * (q.XYZ() + to_own.PointOnShape2(i).XYZ()));
      const std::optional<gp_Pnt2d> foot = on_face.foot(middle);
      if (foot && inside.Perform(*foot) == TopAbs_IN) {
        if (hit != nullptr) {
          *hit = to_own.PointOnShape2(i);
        }
        return true;
      }
    }
  }
  return false;
}

// reached_across with one reach for the whole face, its answer kept by the
// bytes of the face, its rims and the edges (mitcad#6377): the try with
// walls asks what the try without them asked, on another copy of the body.
bool face_reached_across(const TopoDS_Face& face, const TopoDS_Shape& rims, const TopoDS_Shape& own, double reach,
                         double tolerance) {
  static ContentCache<bool> kept(4096, std::size_t(64) << 20);
  BRep_Builder builder;
  TopoDS_Compound all;
  builder.MakeCompound(all);
  builder.Add(all, face);
  builder.Add(all, rims);
  builder.Add(all, own);
  std::string key = shape_bytes(all);
  if (!key.empty()) {
    char sizes[80];
    std::snprintf(sizes, sizeof sizes, "|%.17g|%.17g", reach, tolerance);
    key += sizes;
  }
  bool reached = false;
  if (!key.empty() && kept.find(key, reached)) {
    return reached;
  }
  reached = reached_across(face, rims, own, reach, tolerance);
  kept.keep(std::move(key), reached);
  return reached;
}

// The shape with the faces merged that lie on one of `surfaces` on both
// sides of an edge between them, and the edges merged only at vertices
// that are no vertices of `input` but those at `loose` (none of the
// shape's other faces or the input's own edges are touched). Its history is
// added to `history`.
TopoDS_Shape merged_on(const TopoDS_Shape& made, const std::vector<occ::handle<Geom_Surface>>& surfaces,
                       const TopoDS_Shape& input, double tolerance, BRepTools_History& history,
                       const std::vector<gp_Pnt>& loose = {}) {
  // (On a copy: the face merge writes p-curves into the edges it keeps,
  // which the shape shares with the operation's inputs.)
  BRepBuilderAPI_Copy copier(made);
  ShapeList made_list;
  made_list.Append(made);
  history.Merge(made_list, copier);
  const TopoDS_Shape shape = copier.Shape();
  NCollection_IndexedDataMap<TopoDS_Shape, ShapeList, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces_of);
  // The surfaces each face lies on.
  std::vector<SurfaceProbe> probes;
  for (const occ::handle<Geom_Surface>& surface : surfaces) {
    probes.emplace_back(surface);
  }
  NCollection_DataMap<TopoDS_Shape, std::vector<int>, TopTools_ShapeMapHasher> lies_on;
  for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
    if (lies_on.IsBound(ex.Current())) {
      continue;
    }
    const std::vector<gp_Pnt> points = samples(TopoDS::Face(ex.Current()));
    std::vector<int> on;
    for (std::size_t s = 0; s < surfaces.size(); ++s) {
      if (probes[s].holds(points, tolerance)) {
        on.push_back(static_cast<int>(s));
      }
    }
    lies_on.Bind(ex.Current(), on);
  }
  ShapeSet keep;
  bool any = false;
  for (int i = 1; i <= faces_of.Extent(); ++i) {
    const ShapeList& faces = faces_of(i);
    bool merge = false;
    bool seam = false;
    if (faces.Extent() == 2 && !faces.First().IsSame(faces.Last())) {
      const std::vector<int>& a = lies_on.Find(faces.First());
      const std::vector<int>& b = lies_on.Find(faces.Last());
      for (const int s : a) {
        merge = merge || std::find(b.begin(), b.end(), s) != b.end();
      }
    } else if (faces.Extent() == 1) {
      // (A seam of a face that may be merged: the merged face makes its
      // own.)
      seam = !lies_on.Find(faces.First()).empty();
    }
    if (merge) {
      any = true;
    } else if (!seam) {
      keep.Add(faces_of.FindKey(i));
    }
  }
  if (!any) {
    return shape;
  }
  std::vector<gp_Pnt> corners;
  for (TopExp_Explorer ex(input, TopAbs_VERTEX); ex.More(); ex.Next()) {
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(ex.Current()));
    if (std::none_of(loose.begin(), loose.end(), [&](const gp_Pnt& q) { return q.Distance(p) <= tolerance; })) {
      corners.push_back(p);
    }
  }
  for (TopExp_Explorer ex(shape, TopAbs_VERTEX); ex.More(); ex.Next()) {
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(ex.Current()));
    const double near = BRep_Tool::Tolerance(TopoDS::Vertex(ex.Current())) + tolerance;
    for (const gp_Pnt& c : corners) {
      if (c.Distance(p) <= near) {
        keep.Add(ex.Current());
        break;
      }
    }
  }
  ShapeUpgrade_UnifySameDomain unify(shape, true, true, false);
  unify.KeepShapes(keep);
  unify.Build();
  history.Merge(unify.History());
  return unify.Shape();
}

// A region next to a face of the selected edges, on one side of the
// face's surface, that a rounding runs over.
struct Region {
  // The cut-out (outside the body, on the face's material side) or the
  // protrusion (of the body, on the face's outer side).
  TopoDS_Shape solid;
  bool protrusion = false;
  // The region on the side of every wall the region is on: cut out again,
  // or (of the body) joined again.
  TopoDS_Shape tool;
  std::vector<int> walls;
};

std::optional<double> lean_of(const TopoDS_Face& wall, const gp_Dir& n);

// The material to join again for a protrusion (`region`, bounded by `walls`)
// that stands on the flat `face`, within `around`, where a dressup of `edges`
// reaches `reach` along the face: the protrusion's feet within that reach swept
// along the face's normal, both ways, as far as the walls within it stand
// upright on the face. There it is the region between the walls, as the region
// on the side of every wall is where a foot lies on one side of each; a rib
// with rounded ends lies on no one side of its ends' cylinders, which its sides
// run on past (mitcad#8056: a rib whose end stood 0.46 inside a plate's rim
// rounded with 1). Farther in the dressup takes nothing away under the
// protrusion: feet and leaning walls there are the protrusion's own, whole.
// None on another surface than a plane, where no foot is within the reach, or
// where a wall there is neither along the normal nor (a low protrusion's top)
// square to it.
std::optional<TopoDS_Shape> between_upright_walls(const Shape& body, const TopoDS_Face& face,
                                                  const TopoDS_Shape& region, const std::vector<int>& walls,
                                                  const TopoDS_Shape& edges, double reach, const Box& around,
                                                  double tolerance) {
  if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Plane) {
    return std::nullopt;
  }
  constexpr double kSquare = 1.0e-7;
  const gp_Dir n = point_and_normal(face).second;
  // (Whether the feet swept hold all of the region.)
  bool whole = true;
  for (const int w : walls) {
    const BRepAdaptor_Surface wall(body.face(w), false);
    if (wall.GetType() == GeomAbs_Plane && wall.Plane().Axis().Direction().IsParallel(n, kSquare)) {
      continue;
    }
    const std::optional<double> lean = lean_of(body.face(w), n);
    if (lean && !(*lean > 0.0)) {
      continue;
    }
    if (within_distance(body.face(w), edges, reach)) {
      return std::nullopt;
    }
    whole = false;
  }
  const occ::handle<Geom_Surface> base = BRep_Tool::Surface(face);
  const double length = diagonal(around);
  gp_Trsf down;
  down.SetTranslation(gp_Vec(n) * -length);
  std::optional<TopoDS_Shape> between;
  for (TopExp_Explorer fx(region, TopAbs_FACE); fx.More(); fx.Next()) {
    const TopoDS_Face& foot = TopoDS::Face(fx.Current());
    if (!on_surface(samples(foot), base, tolerance)) {
      continue;
    }
    if (!within_distance(foot, edges, reach)) {
      whole = false;
      continue;
    }
    BRepPrimAPI_MakePrism sweep(BRepBuilderAPI_Transform(foot, down, true).Shape(), gp_Vec(n) * (2.0 * length));
    if (!sweep.IsDone() || sweep.Shape().ShapeType() != TopAbs_SOLID) {
      return std::nullopt;
    }
    TopoDS_Solid column = TopoDS::Solid(sweep.Shape());
    if (!BRepLib::OrientClosedSolid(column)) {
      return std::nullopt;
    }
    between = between ? boolean<BRepAlgoAPI_Fuse>(*between, column) : TopoDS_Shape(column);
  }
  if (!between) {
    return std::nullopt;
  }
  const TopoDS_Shape near_foot = boolean<BRepAlgoAPI_Common>(solid_of(around), *between);
  return whole ? near_foot : boolean<BRepAlgoAPI_Fuse>(near_foot, region);
}

// The regions next to face `n` of the body within `within` that a rounding
// along the `selected` edges, touching its faces within `contact` of them,
// runs over (`body_volume` and `face_boxes`: the body's volume and its
// faces' boxes).
std::vector<Region> regions_at(const Shape& body, int n, const ShapeSet& selected,
                               const std::vector<int>& spine, const Box& within, double contact,
                               double tolerance, double body_volume, const std::vector<Box>& face_boxes) {
  std::vector<Region> found;
  const TopoDS_Shape& solid = body.occt();
  const TopoDS_Face& face = body.face(n);
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  // The selected edges of the face: the rounding along them touches it
  // (one along the other edges does not).
  BRep_Builder builder;
  TopoDS_Compound edges;
  builder.MakeCompound(edges);
  for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
    if (selected.Contains(ex.Current())) {
      builder.Add(edges, ex.Current());
    }
  }
  // The face's own edges but the selected ones and those that meet them:
  // a region next to the face meets one of them, within the rounding's
  // contact distance of the selected edges (the region's edges along the
  // face). Where no such edge comes that near, no region is looked for (a
  // test of edges, without the booleans below on the whole body).
  ShapeSet corners;
  for (ShapeSet::Iterator it(selected); it.More(); it.Next()) {
    for (TopExp_Explorer vx(it.Value(), TopAbs_VERTEX); vx.More(); vx.Next()) {
      corners.Add(vx.Current());
    }
  }
  TopoDS_Compound rims;
  builder.MakeCompound(rims);
  bool any_rim = false;
  std::vector<Box> rim_boxes;
  for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
    if (selected.Contains(ex.Current())) {
      continue;
    }
    bool meets = false;
    for (TopExp_Explorer vx(ex.Current(), TopAbs_VERTEX); vx.More() && !meets; vx.Next()) {
      meets = corners.Contains(vx.Current());
    }
    if (!meets) {
      builder.Add(rims, ex.Current());
      any_rim = true;
      rim_boxes.push_back(grown(bounds_of(ex.Current()), tolerance));
    }
  }
  if (!any_rim || !within_distance(rims, edges, contact + tolerance)) {
    return found;
  }
  // The regions are taken as far from the edges as the rounding touches
  // the faces (with a margin); their tools as far as it changes the body.
  const Box near = grown(bounds_of(edges), 1.25 * contact + tolerance);
  const Box reached = grown(bounds_of(edges), contact + tolerance);
  // A region's faces: on the face's surface (where it meets it: `meets`),
  // on the box's sides, on the surface of one of the walls `beyond` (a part
  // of a region past them, mitcad#3959), or on a face of the body (its
  // walls, into `walls`). False where a face is none of these.
  const auto faces_of_region = [&](const TopoDS_Shape& region, const std::vector<int>& beyond, bool& meets,
                                   std::vector<int>& walls) {
    meets = false;
    for (TopExp_Explorer fx(region, TopAbs_FACE); fx.More(); fx.Next()) {
      const std::vector<gp_Pnt> points = samples(TopoDS::Face(fx.Current()));
      if (on_surface(points, surface, tolerance)) {
        meets = true;
        continue;
      }
      bool on_side = false;
      for (std::size_t k = 0; k < 6 && !on_side; ++k) {
        on_side = std::all_of(points.begin(), points.end(), [&](const gp_Pnt& p) {
          return std::abs(p.Coord(static_cast<int>(k % 3) + 1) - near[k]) <= tolerance;
        });
      }
      if (on_side || std::any_of(beyond.begin(), beyond.end(), [&](int w) {
            return on_surface(points, BRep_Tool::Surface(body.face(w)), tolerance);
          })) {
        continue;
      }
      int wall = -1;
      const TopoDS_Shape at = BRepBuilderAPI_MakeVertex(points.front()).Vertex();
      const gp_Pnt& q = points.front();
      for (int f = 0; f < body.face_count() && wall < 0; ++f) {
        const Box& b = face_boxes[static_cast<std::size_t>(f)];
        if (q.X() < b[0] || q.Y() < b[1] || q.Z() < b[2] || q.X() > b[3] || q.Y() > b[4] || q.Z() > b[5]) {
          continue;
        }
        if (f != n && on_surface(points, BRep_Tool::Surface(body.face(f)), tolerance) &&
            within_distance(at, body.face(f), tolerance)) {
          wall = f;
        }
      }
      if (wall < 0) {
        return false;
      }
      if (std::find(walls.begin(), walls.end(), wall) == walls.end()) {
        walls.push_back(wall);
      }
    }
    return true;
  };
  for (const bool protrusion : {false, true}) {
    const std::optional<TopoDS_Shape> side = side_of(face, protrusion, near);
    if (!side) {
      continue;
    }
    const TopoDS_Shape candidates =
        protrusion ? boolean<BRepAlgoAPI_Common>(*side, solid) : boolean<BRepAlgoAPI_Cut>(*side, solid);
    // The region held by `tool`, the region between its walls `all` near it: a
    // cut-out's holds none of the body, a protrusion's no other part of the body
    // past the face's surface, and is joined again with the body's material
    // there. None where it is not so.
    const auto held = [&](const TopoDS_Shape& region, double volume, TopoDS_Shape tool,
                          const std::vector<int>& all) -> std::optional<Region> {
      const double eps = 1.0e-6 * volume + 1.0e-12;
      if (absolute_volume_of(boolean<BRepAlgoAPI_Cut>(region, tool)) > eps) {
        return std::nullopt;
      }
      if (!protrusion && absolute_volume_of(boolean<BRepAlgoAPI_Common>(tool, solid)) > eps) {
        return std::nullopt;
      }
      if (protrusion) {
        const TopoDS_Shape kept = boolean<BRepAlgoAPI_Common>(tool, solid);
        if (std::abs(closed_volume_of(boolean<BRepAlgoAPI_Common>(kept, *side))) > volume + eps) {
          return std::nullopt;
        }
        tool = kept;
      }
      return Region{region, protrusion, tool, all};
    };
    // The region (of `volume`) taken, within `around`, with its walls
    // `sides` and, for a protrusion's part past walls (mitcad#3959), the
    // walls `beyond` it lies past on their outer sides: its tool, the region
    // on the side of every wall it is on, holds all of it; a cut-out's none
    // of the body, a protrusion's no other part of the body past the face's
    // surface. None where it is not so.
    const auto taken = [&](const TopoDS_Shape& region, double volume, const std::vector<int>& sides,
                           const std::vector<int>& beyond, const Box& around) -> std::optional<Region> {
      // The region's corners, which lie on the side of every wall the
      // region is on (a test of points before the booleans below).
      std::vector<gp_Pnt> corners_of_region;
      for (TopExp_Explorer vx(region, TopAbs_VERTEX); vx.More(); vx.Next()) {
        corners_of_region.push_back(BRep_Tool::Pnt(TopoDS::Vertex(vx.Current())));
      }
      // (First the plane walls, by the corners' sides of their planes.)
      const bool past_a_plane = std::any_of(sides.begin(), sides.end(), [&](int w) {
        const BRepAdaptor_Surface wall(body.face(w), false);
        if (wall.GetType() != GeomAbs_Plane) {
          return false;
        }
        const std::pair<gp_Pnt, gp_Dir> at = point_and_normal(body.face(w));
        return std::any_of(corners_of_region.begin(), corners_of_region.end(), [&](const gp_Pnt& q) {
          const double on = gp_Vec(at.first, q).Dot(gp_Vec(at.second));
          return protrusion ? on > tolerance : on < -tolerance;
        });
      });
      if (past_a_plane) {
        return std::nullopt;
      }
      std::optional<TopoDS_Shape> tool = solid_of(around);
      for (const int w : sides) {
        // Out of a cut-out's walls' material, into a protrusion's.
        const std::optional<TopoDS_Shape> beyond_wall = side_of(body.face(w), !protrusion, around);
        // (A corner on the wall's own surface is on the wall, whatever the
        // classifier tells of the solid side_of made of it: the corners of
        // the parts of a patterned rib lie 2e-8 from its wall's cone, and
        // the classifier put them outside that cone's solid, mitcad#3959.)
        const occ::handle<Geom_Surface> wall_surface = BRep_Tool::Surface(body.face(w));
        if (!beyond_wall) {
          return std::nullopt;
        }
        BRepClass3d_SolidClassifier classifier(*beyond_wall);
        const bool outside =
            std::any_of(corners_of_region.begin(), corners_of_region.end(), [&](const gp_Pnt& p) {
              classifier.Perform(p, tolerance);
              return classifier.State() == TopAbs_OUT && !on_surface({p}, wall_surface, tolerance);
            });
        if (outside) {
          return std::nullopt;
        }
        tool = boolean<BRepAlgoAPI_Common>(*tool, *beyond_wall);
      }
      // (A part past walls: on their outer sides, out of the material
      // behind them.)
      for (const int w : beyond) {
        const std::optional<TopoDS_Shape> past = side_of(body.face(w), true, around);
        if (!past) {
          return std::nullopt;
        }
        tool = boolean<BRepAlgoAPI_Common>(*tool, *past);
      }
      std::vector<int> all = sides;
      all.insert(all.end(), beyond.begin(), beyond.end());
      return held(region, volume, *tool, all);
    };
    for (TopExp_Explorer cx(candidates, TopAbs_SOLID); cx.More(); cx.Next()) {
      try {
        OCC_CATCH_SIGNALS
        // (Tests of boxes and distances first, which reject most candidates
        // cheaply: one farther from the edges than the rounding touches, or
        // not meeting the face along a rim.)
        const Box bounds = bounds_of(cx.Current());
        if (empty(meet(bounds, reached)) ||
            std::none_of(rim_boxes.begin(), rim_boxes.end(), [&](const Box& b) { return !empty(meet(bounds, b)); }) ||
            !within_distance(cx.Current(), rims, tolerance) || !within_distance(cx.Current(), edges, contact + tolerance)) {
          continue;
        }
        // (A copy: the region's faces are the body's, which the booleans
        // below would write into.)
        const TopoDS_Shape region = BRepBuilderAPI_Copy(cx.Current()).Shape();
        const double region_volume = std::abs(closed_volume_of(region));
        if (region_volume <= 1.0e-9 * std::max(1.0, body_volume)) {
          continue;
        }
        bool meets = false;
        std::vector<int> walls;
        const bool known = faces_of_region(region, {}, meets, walls);
        // (A region bounded by the other face of an edge lies past the edge.)
        const auto past = [&](const std::vector<int>& sides) {
          return std::any_of(sides.begin(), sides.end(), [&](int w) {
            return std::find(spine.begin(), spine.end(), w) != spine.end();
          });
        };
        if (!meets || !known || walls.empty() || past(walls)) {
          continue;
        }
        // Near the region, as far as the rounding there can change the
        // body past the walls (twice its contact distance).
        const Box around = meet(grown(bounds_of(region), 2.0 * contact + tolerance), within);
        if (empty(around)) {
          continue;
        }
        if (const std::optional<Region> whole = taken(region, region_volume, walls, {}, around)) {
          found.push_back(*whole);
          continue;
        }
        // Material on the face's outer side that runs on, past walls the
        // rounding does not come near, into more of the body there
        // (mitcad#3959: ribs on a post's side standing in the band of a
        // rounding of the rim of a cap on the post, the post's side farther
        // from the rim than the rounding touches): the post and the ribs
        // are one region, on the side of no set of its walls. Its parts past
        // those far walls (the ribs, standing out of the post's surface) are
        // each a protrusion of their own, bounded there by the far walls'
        // surfaces; the material behind those, which the rounding does not
        // reach, stays as it is.
        if (!protrusion) {
          continue;
        }
        const auto past_far_walls = [&]() {
          std::vector<int> far;
          for (const int w : walls) {
            if (!within_distance(body.face(w), edges, contact + tolerance)) {
              far.push_back(w);
            }
          }
          if (far.empty() || far.size() == walls.size()) {
            return;
          }
          std::optional<TopoDS_Shape> behind = solid_of(around);
          for (const int w : far) {
            const std::optional<TopoDS_Shape> past_wall = side_of(body.face(w), true, around);
            if (!past_wall) {
              behind.reset();
              break;
            }
            behind = boolean<BRepAlgoAPI_Common>(*behind, *past_wall);
          }
          if (!behind) {
            return;
          }
          const TopoDS_Shape parts = boolean<BRepAlgoAPI_Common>(region, *behind);
          for (TopExp_Explorer px(parts, TopAbs_SOLID); px.More(); px.Next()) {
            const TopoDS_Shape part = BRepBuilderAPI_Copy(px.Current()).Shape();
            const double part_volume = std::abs(closed_volume_of(part));
            if (part_volume <= 1.0e-9 * std::max(1.0, body_volume) ||
                !within_distance(part, edges, contact + tolerance)) {
              continue;
            }
            bool part_meets = false;
            std::vector<int> part_walls;
            if (!faces_of_region(part, far, part_meets, part_walls) || !part_meets || part_walls.empty() ||
                past(part_walls)) {
              continue;
            }
            const Box part_around = meet(grown(bounds_of(part), 2.0 * contact + tolerance), within);
            if (empty(part_around)) {
              continue;
            }
            if (const std::optional<Region> one = taken(part, part_volume, part_walls, far, part_around)) {
              found.push_back(*one);
            }
          }
        };
        const std::size_t before = found.size();
        try {
          OCC_CATCH_SIGNALS
          past_far_walls();
        } catch (const Standard_Failure&) {
          // (No parts there.)
        }
        if (found.size() > before) {
          continue;
        }
        // A protrusion that lies on no one side of a wall near the edges, a
        // rib's rounded end (mitcad#8056): the region over its foot, where
        // its walls there stand upright on the face.
        if (const std::optional<TopoDS_Shape> between =
                between_upright_walls(body, face, region, walls, edges, contact + tolerance, around, tolerance)) {
          if (const std::optional<Region> upright = held(region, region_volume, *between, walls)) {
            found.push_back(*upright);
          }
        }
      } catch (const Standard_Failure&) {
        // (A candidate the geometry kernel fails on is not taken.)
      }
    }
  }
  return found;
}

} // namespace

std::optional<Cutouts> fill_cutouts(const Shape& body, const std::vector<int>& owner, double contact,
                                    double reach) {
  if (!(contact > 0.0) || !(reach > 0.0)) {
    return std::nullopt;
  }
  throw_if_cancelled();
  return occt_guarded([&]() -> std::optional<Cutouts> {
    const TopoDS_Shape& solid = body.occt();
    // The selected edges and their faces.
    BRep_Builder builder;
    TopoDS_Compound edges;
    builder.MakeCompound(edges);
    ShapeSet selected;
    std::vector<int> faces;
    const EdgeFaces edge_faces(body);
    for (int e = 0; e < body.edge_count(); ++e) {
      if (owner[static_cast<std::size_t>(e)] < 0) {
        continue;
      }
      builder.Add(edges, body.edge(e));
      selected.Add(body.edge(e));
      for (const int f : edge_faces.at(e)) {
        if (std::find(faces.begin(), faces.end(), f) == faces.end()) {
          faces.push_back(f);
        }
      }
    }
    if (faces.empty()) {
      return std::nullopt;
    }
    // (Past the regions, twice the contact distance further, and as far as
    // the rounding changes the body.)
    const double farthest = std::max(reach, 3.25 * contact);
    const double tolerance = std::max(1.0e-6, 2.0 * widest_vertex_near(solid, edges, farthest));
    const Box within = grown(bounds_of(edges), farthest + tolerance);
    ShapeList fills, removes;
    TopoDS_Compound recut, rejoin;
    builder.MakeCompound(recut);
    builder.MakeCompound(rejoin);
    std::vector<int> walls;
    const std::vector<int> spine = faces;
    const double body_volume = absolute_volume_of(solid);
    // The body's faces' boxes, to look for a region's walls among the faces
    // near it only.
    std::vector<Box> face_boxes;
    for (int f = 0; f < body.face_count(); ++f) {
      face_boxes.push_back(grown(bounds_of(body.face(f)), tolerance));
    }
    for (const int n : spine) {
      for (const Region& r : regions_at(body, n, selected, spine, within, contact, tolerance, body_volume, face_boxes)) {
        (r.protrusion ? removes : fills).Append(r.solid);
        builder.Add(r.protrusion ? rejoin : recut, r.tool);
        for (const int w : r.walls) {
          if (std::find(walls.begin(), walls.end(), w) == walls.end()) {
            walls.push_back(w);
          }
        }
      }
    }
    if (fills.IsEmpty() && removes.IsEmpty()) {
      return std::nullopt;
    }
    for (const int w : walls) {
      if (std::find(faces.begin(), faces.end(), w) == faces.end()) {
        faces.push_back(w);
      }
    }
    std::vector<occ::handle<Geom_Surface>> surfaces;
    for (const int f : faces) {
      surfaces.push_back(BRep_Tool::Surface(body.face(f)));
    }
    // The body with the cut-outs filled and the protrusions taken away, the
    // pieces of the faces on one surface merged.
    occ::handle<BRepTools_History> history;
    TopoDS_Shape cleared = solid;
    if (!fills.IsEmpty()) {
      BRepAlgoAPI_Fuse fuse;
      cleared = boolean(cleared, fills, fuse);
      history = fuse.History();
    }
    if (!removes.IsEmpty()) {
      BRepAlgoAPI_Cut cut;
      cleared = boolean(cleared, removes, cut);
      if (history.IsNull()) {
        history = cut.History();
      } else {
        history->Merge(cut.History());
      }
    }
    const TopoDS_Shape filled = merged_on(cleared, surfaces, solid, tolerance, *history);
    if (!BRepCheck_Analyzer(filled).IsValid()) {
      return std::nullopt;
    }
    FaceNamer namer(filled);
    namer.carry(*history, body);
    namer.finish();
    Cutouts out;
    out.body = namer.shape();
    out.faces = faces;
    out.tolerance = tolerance;
    out.recut = recut;
    out.rejoin = rejoin;
    const Shape& m = *out.body;
    out.owner.assign(static_cast<std::size_t>(m.edge_count()), -1);
    for (int e = 0; e < body.edge_count(); ++e) {
      const int s = owner[static_cast<std::size_t>(e)];
      if (s < 0) {
        continue;
      }
      const TopoDS_Shape& edge = body.edge(e);
      const NCollection_List<TopoDS_Shape>& modified = history->Modified(edge);
      const int i = history->IsRemoved(edge) || modified.Extent() > 1
                        ? -1
                        : m.edge_index(modified.IsEmpty() ? edge : modified.First());
      if (i < 0) {
        return std::nullopt; // a selected edge split or gone
      }
      out.owner[static_cast<std::size_t>(i)] = s;
    }
    return out;
  });
}

namespace {

// A hole's opening on a planar face beside the selected edges
// (reaches_openings): the face's inner boundary and the faces across it.
struct Opening {
  int face = -1;
  TopoDS_Wire rim;
  std::vector<int> walls;
};

std::vector<Opening> openings_reached(const Shape& body, const std::vector<int>& owner, double contact) {
  std::vector<Opening> found;
  const EdgeFaces edge_faces(body);
  const auto selected = [&](int e) {
    return e >= 0 && e < static_cast<int>(owner.size()) && owner[static_cast<std::size_t>(e)] >= 0;
  };
  const auto type_of = [&](int e) {
    const std::vector<int> pair = edge_faces.at(e);
    return pair.size() != 2 || pair[0] == pair[1]
               ? ChFiDS_Other
               : ChFi3d::DefineConnectType(TopoDS::Edge(body.edge(e)), body.face(pair[0]), body.face(pair[1]),
                                           1.0e-4, false);
  };
  std::vector<int> faces;
  for (int e = 0; e < body.edge_count(); ++e) {
    if (!selected(e)) {
      continue;
    }
    for (const int f : edge_faces.at(e)) {
      if (std::find(faces.begin(), faces.end(), f) == faces.end()) {
        faces.push_back(f);
      }
    }
  }
  BRep_Builder builder;
  for (const int n : faces) {
    const TopoDS_Face& face = body.face(n);
    if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Plane) {
      continue;
    }
    TopoDS_Compound own;
    builder.MakeCompound(own);
    bool concave = true;
    for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More() && concave; ex.Next()) {
      const int e = body.edge_index(ex.Current());
      if (selected(e)) {
        builder.Add(own, ex.Current());
        concave = type_of(e) == ChFiDS_Concave;
      }
    }
    if (!concave) {
      continue;
    }
    const TopoDS_Wire outer = BRepTools::OuterWire(face);
    for (TopExp_Explorer wx(face, TopAbs_WIRE); wx.More(); wx.Next()) {
      if (wx.Current().IsSame(outer) || !within_distance(wx.Current(), own, contact)) {
        continue;
      }
      Opening opening;
      opening.face = n;
      opening.rim = TopoDS::Wire(wx.Current());
      bool hole = true;
      for (TopExp_Explorer ex(wx.Current(), TopAbs_EDGE); ex.More() && hole; ex.Next()) {
        // (A boss's foot is concave: material standing on the face.)
        const int e = body.edge_index(ex.Current());
        hole = e >= 0 && !selected(e) && type_of(e) == ChFiDS_Convex;
        if (!hole) {
          break;
        }
        for (const int f : edge_faces.at(e)) {
          if (f != n && std::find(opening.walls.begin(), opening.walls.end(), f) == opening.walls.end()) {
            opening.walls.push_back(f);
          }
        }
      }
      if (hole && !opening.walls.empty()) {
        found.push_back(opening);
      }
    }
  }
  return found;
}

// How far a wall leans out of the direction `n`: the tangent of the angle
// between them (0 for a wall along it); none for other surfaces than
// planes, cylinders along `n` and cones about it.
std::optional<double> lean_of(const TopoDS_Face& wall, const gp_Dir& n) {
  const BRepAdaptor_Surface surface(wall, false);
  constexpr double kAlong = 1.0e-7;
  switch (surface.GetType()) {
  case GeomAbs_Plane: {
    const double sine = std::abs(surface.Plane().Axis().Direction().Dot(n));
    return sine <= kAlong ? 0.0 : sine / std::sqrt(std::max(1.0e-12, 1.0 - sine * sine));
  }
  case GeomAbs_Cylinder:
    return surface.Cylinder().Axis().Direction().IsParallel(n, kAlong) ? std::optional<double>(0.0) : std::nullopt;
  case GeomAbs_Cone:
    return surface.Cone().Axis().Direction().IsParallel(n, kAlong)
               ? std::optional<double>(std::tan(std::abs(surface.Cone().SemiAngle())))
               : std::nullopt;
  default:
    return std::nullopt;
  }
}

} // namespace

bool reaches_openings(const Shape& body, const std::vector<int>& owner, double contact) {
  return contact > 0.0 && occt_guarded([&]() -> bool { return !openings_reached(body, owner, contact).empty(); });
}

std::optional<Cutouts> fill_openings(const Shape& body, const std::vector<int>& owner, double contact) {
  if (!(contact > 0.0)) {
    return std::nullopt;
  }
  throw_if_cancelled();
  return occt_guarded([&]() -> std::optional<Cutouts> {
    const TopoDS_Shape& solid = body.occt();
    const double tolerance = std::max(1.0e-6, 2.0 * BRep_Tool::MaxTolerance(solid, TopAbs_VERTEX));
    const std::vector<Opening> openings = openings_reached(body, owner, contact);
    std::vector<Box> face_boxes;
    for (int f = 0; f < body.face_count(); ++f) {
      face_boxes.push_back(grown(bounds_of(body.face(f)), tolerance));
    }
    // The selected edges' faces, then the faces the tools meet: those the
    // result's faces are merged on and named after.
    std::vector<int> faces;
    const auto add_face = [&](int f) {
      if (std::find(faces.begin(), faces.end(), f) == faces.end()) {
        faces.push_back(f);
      }
    };
    const EdgeFaces edge_faces(body);
    for (int e = 0; e < body.edge_count(); ++e) {
      if (owner[static_cast<std::size_t>(e)] >= 0) {
        for (const int f : edge_faces.at(e)) {
          add_face(f);
        }
      }
    }
    BRep_Builder builder;
    TopoDS_Compound recut;
    builder.MakeCompound(recut);
    ShapeList plugs;
    std::vector<occ::handle<Geom_Surface>> closed;
    std::vector<gp_Pnt> loose;
    for (const Opening& opening : openings) {
      throw_if_cancelled();
      try {
        OCC_CATCH_SIGNALS
        const TopoDS_Face& face = body.face(opening.face);
        const std::pair<gp_Pnt, gp_Dir> at = point_and_normal(face);
        const gp_Vec out(at.second);
        // The plug's depth: within the hole's first step under the face.
        double depth = 0.25 * contact;
        double lean = 0.0;
        bool known = true;
        for (const int w : opening.walls) {
          const std::optional<double> leaning = lean_of(body.face(w), at.second);
          known = known && leaning.has_value();
          lean = std::max(lean, leaning.value_or(0.0));
          for (TopExp_Explorer vx(body.face(w), TopAbs_VERTEX); vx.More(); vx.Next()) {
            const double under = -gp_Vec(at.first, BRep_Tool::Pnt(TopoDS::Vertex(vx.Current()))).Dot(out);
            if (under > 10.0 * tolerance) {
              depth = std::min(depth, 0.5 * under);
            }
          }
        }
        if (!known) {
          continue;
        }
        const TopoDS_Shape rim = BRepBuilderAPI_Copy(opening.rim).Shape();
        BRepBuilderAPI_MakeFace opened(BRepAdaptor_Surface(face, false).Plane(), TopoDS::Wire(rim), true);
        if (!opened.IsDone()) {
          continue;
        }
        const auto moved_prism = [&](double from, double to) {
          gp_Trsf shift;
          shift.SetTranslation(out * from);
          return BRepPrimAPI_MakePrism(opened.Face().Moved(TopLoc_Location(shift)), out * (to - from)).Shape();
        };
        const TopoDS_Shape plug = moved_prism(-depth, 0.0);
        const TopoDS_Shape space = boolean<BRepAlgoAPI_Cut>(plug, solid);
        const double space_volume = absolute_volume_of(space);
        const double least = 1.0e-6 * space_volume + 1.0e-12;
        if (!(space_volume > tolerance * tolerance * tolerance)) {
          continue;
        }
        // The walls continued from under the plug to twice as high as the
        // dressup reaches.
        TopoDS_Shape walls;
        if (lean == 0.0) {
          walls = moved_prism(-1.5 * depth, 2.0 * contact);
        } else {
          // (As wide as leaning walls get there.)
          const Box around = grown(bounds_of(opening.rim), std::clamp(1.5 * lean, 2.0, 20.0) * contact + tolerance);
          const gp_Pnt floor = at.first.Translated(out * (-1.5 * depth));
          const TopoDS_Face under = BRepBuilderAPI_MakeFace(gp_Pln(floor, at.second)).Face();
          walls = boolean<BRepAlgoAPI_Common>(solid_of(around),
                                              BRepPrimAPI_MakeHalfSpace(under, floor.Translated(out)).Solid());
          bool sided = true;
          for (const int w : opening.walls) {
            const std::optional<TopoDS_Shape> open_side = side_of(body.face(w), true, around);
            sided = sided && open_side.has_value();
            if (sided) {
              walls = boolean<BRepAlgoAPI_Common>(walls, *open_side);
            }
          }
          if (!sided) {
            continue;
          }
        }
        if (absolute_volume_of(boolean<BRepAlgoAPI_Cut>(space, walls)) > least) {
          continue;
        }
        // Less the body, the part the hole opens into.
        std::vector<TopoDS_Shape> tools;
        const TopoDS_Shape open = boolean<BRepAlgoAPI_Cut>(walls, solid);
        for (TopExp_Explorer px(open, TopAbs_SOLID); px.More(); px.Next()) {
          if (absolute_volume_of(boolean<BRepAlgoAPI_Common>(px.Current(), space)) > least) {
            tools.push_back(BRepBuilderAPI_Copy(px.Current()).Shape());
          }
        }
        if (tools.empty()) {
          continue;
        }
        for (const int w : opening.walls) {
          add_face(w);
        }
        for (const TopoDS_Shape& tool : tools) {
          builder.Add(recut, tool);
          const Box bounds = grown(bounds_of(tool), tolerance);
          const Proximity near_tool(tool);
          for (int f = 0; f < body.face_count(); ++f) {
            if (!empty(meet(bounds, face_boxes[static_cast<std::size_t>(f)])) &&
                std::find(faces.begin(), faces.end(), f) == faces.end() &&
                within_distance(near_tool, Proximity(body.face(f)), tolerance)) {
              faces.push_back(f);
            }
          }
        }
        plugs.Append(plug);
        closed.push_back(BRep_Tool::Surface(face));
        for (TopExp_Explorer vx(opening.rim, TopAbs_VERTEX); vx.More(); vx.Next()) {
          loose.push_back(BRep_Tool::Pnt(TopoDS::Vertex(vx.Current())));
        }
      } catch (const Standard_Failure&) {
        // (A hole the geometry kernel fails on is left open.)
      }
    }
    if (plugs.IsEmpty()) {
      return std::nullopt;
    }
    BRepAlgoAPI_Fuse fuse;
    const TopoDS_Shape fused = boolean(solid, plugs, fuse);
    occ::handle<BRepTools_History> history = fuse.History();
    const TopoDS_Shape filled = merged_on(fused, closed, solid, tolerance, *history, loose);
    int solids = 0;
    for (TopExp_Explorer ex(filled, TopAbs_SOLID); ex.More(); ex.Next()) {
      ++solids;
    }
    if (solids != 1 || !BRepCheck_Analyzer(filled).IsValid()) {
      return std::nullopt;
    }
    FaceNamer namer(filled);
    namer.carry(*history, body);
    namer.finish();
    Cutouts result;
    result.body = namer.shape();
    result.faces = faces;
    result.recut = recut;
    TopoDS_Compound none;
    builder.MakeCompound(none);
    result.rejoin = none;
    result.one_by_one = true;
    const Shape& m = *result.body;
    result.owner.assign(static_cast<std::size_t>(m.edge_count()), -1);
    for (int e = 0; e < body.edge_count(); ++e) {
      const int s = owner[static_cast<std::size_t>(e)];
      if (s < 0) {
        continue;
      }
      const TopoDS_Shape& edge = body.edge(e);
      const ShapeList& modified = history->Modified(edge);
      const int i = history->IsRemoved(edge) || modified.Extent() > 1
                        ? -1
                        : m.edge_index(modified.IsEmpty() ? edge : modified.First());
      if (i < 0) {
        return std::nullopt; // a selected edge split or gone
      }
      result.owner[static_cast<std::size_t>(i)] = s;
    }
    return result;
  });
}

ShapePtr joined_at_points_left(const Shape& made, const Shape& input) {
  return occt_guarded([&]() -> ShapePtr {
    using Around = NCollection_IndexedDataMap<TopoDS_Shape, ShapeList, TopTools_ShapeMapHasher>;
    // The vertices where two edges alone meet, both between the same two
    // faces (not on a seam, whose edge has one face).
    const auto points_on_edges = [](const TopoDS_Shape& shape) {
      Around edges_at;
      Around faces_of;
      TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_VERTEX, TopAbs_EDGE, edges_at);
      TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces_of);
      std::vector<TopoDS_Vertex> found;
      for (int v = 1; v <= edges_at.Extent(); ++v) {
        const ShapeList& edges = edges_at(v);
        if (edges.Extent() != 2) {
          continue;
        }
        const TopoDS_Edge& a = TopoDS::Edge(edges.First());
        const TopoDS_Edge& b = TopoDS::Edge(edges.Last());
        const ShapeList* one = faces_of.Seek(a);
        const ShapeList* two = faces_of.Seek(b);
        if (one == nullptr || two == nullptr || one->Extent() != 2 || two->Extent() != 2 ||
            BRep_Tool::Degenerated(a) || BRep_Tool::Degenerated(b)) {
          continue;
        }
        const bool same_faces = (one->First().IsSame(two->First()) && one->Last().IsSame(two->Last())) ||
                                (one->First().IsSame(two->Last()) && one->Last().IsSame(two->First()));
        // (Two edges that close on each other keep both their vertices.)
        TopoDS_Vertex a_first, a_last, b_first, b_last;
        TopExp::Vertices(a, a_first, a_last);
        TopExp::Vertices(b, b_first, b_last);
        const bool closed = (a_first.IsSame(b_first) && a_last.IsSame(b_last)) ||
                            (a_first.IsSame(b_last) && a_last.IsSame(b_first));
        if (same_faces && !closed) {
          found.push_back(TopoDS::Vertex(edges_at.FindKey(v)));
        }
      }
      return found;
    };
    const std::vector<TopoDS_Vertex> own = points_on_edges(input.occt());
    const auto count = [](const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
      NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> shapes;
      TopExp::MapShapes(shape, kind, shapes);
      return shapes.Extent();
    };
    // The pieces are one curve cut at the vertex, whose place on each was
    // found within the vertex's tolerance: they go on in each other within
    // an angle of 1e-4, as smooth edges are told elsewhere. Splines (where
    // two round faces meet) are concatenated; where that gives no valid
    // body, the lines and circles alone are joined.
    for (const bool splines : {true, false}) {
      // (On a copy: the merge writes into the edges it keeps.)
      const ShapePtr copy = working_copy(made);
      const TopoDS_Shape& shape = copy->occt();
      ShapeSet left;
      for (const TopoDS_Vertex& vertex : points_on_edges(shape)) {
        const gp_Pnt at = BRep_Tool::Pnt(vertex);
        const double reach = BRep_Tool::Tolerance(vertex) + 1.0e-6;
        if (std::none_of(own.begin(), own.end(),
                         [&](const TopoDS_Vertex& v) { return BRep_Tool::Pnt(v).Distance(at) <= reach; })) {
          left.Add(vertex);
        }
      }
      if (left.IsEmpty()) {
        return nullptr;
      }
      ShapeSet keep;
      for (TopExp_Explorer ex(shape, TopAbs_VERTEX); ex.More(); ex.Next()) {
        if (!left.Contains(ex.Current())) {
          keep.Add(ex.Current());
        }
      }
      try {
        OCC_CATCH_SIGNALS
        ShapeUpgrade_UnifySameDomain unify(shape, true, false, splines);
        unify.SetAngularTolerance(1.0e-4);
        unify.KeepShapes(keep);
        unify.Build();
        const TopoDS_Shape& result = unify.Shape();
        if (result.IsNull() || count(result, TopAbs_EDGE) >= count(shape, TopAbs_EDGE) ||
            count(result, TopAbs_FACE) != count(shape, TopAbs_FACE) || !BRepCheck_Analyzer(result).IsValid()) {
          continue;
        }
        FaceNamer namer(result);
        namer.carry(*unify.History(), *copy);
        namer.finish();
        ShapePtr joined = namer.shape();
        joined->copy_notes(made);
        return joined;
      } catch (const Standard_Failure&) {
        // (A merge the geometry kernel fails on: the body stays as it was.)
      }
    }
    return nullptr;
  });
}

namespace {

// The region within `box` on the side of the face's surface that holds
// `p`; none where `p` lies on the surface or the surface is not one
// side_of takes.
std::optional<TopoDS_Shape> side_holding(const TopoDS_Face& face, const gp_Pnt& p, const Box& box,
                                         double tolerance) {
  GeomAPI_ProjectPointOnSurf on(p, BRep_Tool::Surface(face));
  if (on.NbPoints() > 0 && on.LowerDistance() <= 10.0 * tolerance) {
    return std::nullopt;
  }
  for (const bool outer : {false, true}) {
    const std::optional<TopoDS_Shape> side = side_of(face, outer, box);
    if (!side) {
      return std::nullopt;
    }
    if (BRepClass3d_SolidClassifier(*side, p, tolerance).State() == TopAbs_IN) {
      return side;
    }
  }
  return std::nullopt;
}

// The direction in which an edge leaves its vertex `v` (its tangent there,
// turned away from the edge's other end); none where it has no tangent.
std::optional<gp_Dir> leaving(const TopoDS_Edge& edge, const TopoDS_Vertex& v) {
  const BRepAdaptor_Curve curve(edge);
  const bool at_first = TopExp::FirstVertex(edge).IsSame(v);
  if (!at_first && !TopExp::LastVertex(edge).IsSame(v)) {
    return std::nullopt;
  }
  gp_Pnt p;
  gp_Vec d;
  curve.D1(at_first ? curve.FirstParameter() : curve.LastParameter(), p, d);
  if (d.Magnitude() <= Precision::Confusion()) {
    return std::nullopt;
  }
  return gp_Dir(at_first ? d : d.Reversed());
}

// Whether `face` ends in a point at `v` between a selected edge and another
// of its edges, `rim` (mitcad#1783): of its edges at `v` only one is
// selected, and the two leave `v` at an acute angle, so that a chamfer of
// the selected edge, of any size, runs past the rim near `v` (the circular
// segment between a chord and its arc, at the chord's ends).
bool ends_in_point(const TopoDS_Face& face, const TopoDS_Edge& rim, const TopoDS_Vertex& v,
                   const ShapeSet& selected) {
  TopoDS_Edge own;
  for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
    if (!selected.Contains(ex.Current())) {
      continue;
    }
    bool at = false;
    for (TopExp_Explorer vx(ex.Current(), TopAbs_VERTEX); vx.More() && !at; vx.Next()) {
      at = vx.Current().IsSame(v);
    }
    if (!at) {
      continue;
    }
    if (!own.IsNull() && !own.IsSame(ex.Current())) {
      return false;
    }
    own = TopoDS::Edge(ex.Current());
  }
  if (own.IsNull()) {
    return false;
  }
  const std::optional<gp_Dir> a = leaving(own, v);
  const std::optional<gp_Dir> b = leaving(rim, v);
  // (Acute by a degree at least: at a right angle the chamfer's contact
  // runs along the rim, not past it.)
  return a && b && a->Angle(*b) < kHalfPi - kHalfPi / 90.0;
}

// Whether `region` touches `edges` (within `tolerance`) only at the points
// `tips` (where faces beside the edges end in a point, ends_in_point):
// everywhere else it keeps off them.
//
// The whole distance, with every place it is found at, is measured last
// (mitcad#6377): a region that lies along an edge has edges of its own on
// that edge, and between two spline curves that run into one another the
// geometry kernel's search for the least distance takes longest. Such a
// region is told by the edges' middles, and where there are no tips by its
// touching the edges at all. (`region_near`: the region taken apart for its
// distances, which its caller has measured with before, mitcad#7571.)
bool touches_only_at(const TopoDS_Shape& region, const Proximity& region_near, const TopoDS_Shape& edges,
                     const std::vector<gp_Pnt>& tips, double tolerance) {
  // (As distance() takes it: no solution, no touch, mitcad#1785.)
  if (!within_distance(region_near, Proximity(edges), tolerance)) {
    return true;
  }
  if (tips.empty()) {
    return false;
  }
  const auto at_tip = [&](const gp_Pnt& p) {
    return std::any_of(tips.begin(), tips.end(), [&](const gp_Pnt& t) { return t.Distance(p) <= 10.0 * tolerance; });
  };
  // (The edges' middles: a region along an edge may give only some of its
  // points in the distance.)
  for (TopExp_Explorer ex(edges, TopAbs_EDGE); ex.More(); ex.Next()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(ex.Current()));
    for (const double t : {0.25, 0.5, 0.75}) {
      const gp_Pnt p = curve.Value(curve.FirstParameter() + t * (curve.LastParameter() - curve.FirstParameter()));
      if (!at_tip(p) &&
          within_distance(region_near, Proximity(BRepBuilderAPI_MakeVertex(p).Vertex()), tolerance)) {
        return false;
      }
    }
  }
  BRepExtrema_DistShapeShape d(region, edges);
  if (!d.IsDone() || d.NbSolution() == 0 || d.Value() > tolerance) {
    return true;
  }
  for (int i = 1; i <= d.NbSolution(); ++i) {
    if (!at_tip(d.PointOnShape2(i))) {
      return false;
    }
  }
  return true;
}

// Whether `region` shares more than `tolerance` of volume (its cube) with
// any of `regions`.
bool overlaps_any(const TopoDS_Shape& region, const ShapeList& regions, double tolerance) {
  const double least = tolerance * tolerance * tolerance;
  for (const TopoDS_Shape& other : regions) {
    if (absolute_volume_of(boolean<BRepAlgoAPI_Common>(region, other)) > least) {
      return true;
    }
  }
  return false;
}

// The face's surface continued past the face along itself (mitcad#1238):
// a plane over the box, a cylinder or cone along its axis `reach` past
// the face (a cone up to its apex), a sphere or torus whole, a surface of
// extrusion or revolution `reach` past the face where it is unbounded,
// another bounded surface (a B-spline) to its own bounds and extended
// `reach` further with matching tangents (GeomLib::ExtendSurfByLength).
// Directions in which the surface closes, by its own word or measured
// (ends_meet), stay as they are. None where it cannot be made.
std::optional<TopoDS_Face> continued_face(const TopoDS_Face& face, const Box& box, double reach) {
  const occ::handle<Geom_Surface> located = BRep_Tool::Surface(face);
  if (located.IsNull()) {
    return std::nullopt;
  }
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const BRepAdaptor_Surface adaptor(face, false);
  const auto made = [](const BRepBuilderAPI_MakeFace& maker) -> std::optional<TopoDS_Face> {
    return maker.IsDone() ? std::optional<TopoDS_Face>(maker.Face()) : std::nullopt;
  };
  switch (adaptor.GetType()) {
  case GeomAbs_Plane: {
    const gp_Pln plane = adaptor.Plane();
    double a0 = Precision::Infinite(), a1 = -Precision::Infinite();
    double b0 = Precision::Infinite(), b1 = -Precision::Infinite();
    for (int i = 0; i < 8; ++i) {
      const gp_Pnt corner(box[(i & 1) ? 3 : 0], box[(i & 2) ? 4 : 1], box[(i & 4) ? 5 : 2]);
      double u = 0.0, v = 0.0;
      ElSLib::Parameters(plane, corner, u, v);
      a0 = std::min(a0, u);
      a1 = std::max(a1, u);
      b0 = std::min(b0, v);
      b1 = std::max(b1, v);
    }
    const double margin = 0.1 * diagonal(box) + reach;
    return made(BRepBuilderAPI_MakeFace(plane, a0 - margin, a1 + margin, b0 - margin, b1 + margin));
  }
  case GeomAbs_Cylinder:
    return made(BRepBuilderAPI_MakeFace(adaptor.Cylinder(), 0.0, 4.0 * kHalfPi, v0 - reach, v1 + reach));
  case GeomAbs_Cone: {
    const gp_Cone cone = adaptor.Cone();
    const double apex = -cone.RefRadius() / std::sin(cone.SemiAngle());
    const double gap = 1.0e-6 * std::max(1.0, reach);
    const bool after = 0.5 * (v0 + v1) > apex;
    const double low = after ? std::max(apex + gap, v0 - reach) : v0 - reach;
    const double high = after ? v1 + reach : std::min(apex - gap, v1 + reach);
    return made(BRepBuilderAPI_MakeFace(cone, 0.0, 4.0 * kHalfPi, low, high));
  }
  case GeomAbs_Sphere:
    return made(BRepBuilderAPI_MakeFace(adaptor.Sphere()));
  case GeomAbs_Torus:
    return made(BRepBuilderAPI_MakeFace(adaptor.Torus()));
  default:
    break;
  }
  occ::handle<Geom_Surface> geometry = located;
  // A trimmed surface continues as its basis.
  while (const auto trimmed = occ::down_cast<Geom_RectangularTrimmedSurface>(geometry)) {
    geometry = trimmed->BasisSurface();
  }
  double a0 = 0.0, a1 = 0.0, b0 = 0.0, b1 = 0.0;
  geometry->Bounds(a0, a1, b0, b1);
  if (geometry->IsKind(STANDARD_TYPE(Geom_BoundedSurface))) {
    // Extended on a copy: the body's surface stays as it is.
    occ::handle<Geom_BoundedSurface> bounded = occ::down_cast<Geom_BoundedSurface>(geometry->Copy());
    const bool u_closed = ends_meet(geometry, true);
    const bool v_closed = ends_meet(geometry, false);
    for (int s = 0; s < 4; ++s) {
      if (!(s < 2 ? u_closed : v_closed)) {
        GeomLib::ExtendSurfByLength(bounded, reach, 1, s < 2, s == 1 || s == 3);
      }
    }
    // (After the other direction is extended, which computes the rows anew.)
    if (u_closed) {
      say_closed(bounded, true);
    }
    if (v_closed) {
      say_closed(bounded, false);
    }
    geometry = bounded;
    geometry->Bounds(a0, a1, b0, b1);
  } else {
    // Surfaces of extrusion and revolution, offsets: infinite bounds
    // become the face's ones and `reach` more.
    a0 = Precision::IsInfinite(a0) ? u0 - reach : a0;
    a1 = Precision::IsInfinite(a1) ? u1 + reach : a1;
    b0 = Precision::IsInfinite(b0) ? v0 - reach : b0;
    b1 = Precision::IsInfinite(b1) ? v1 + reach : b1;
  }
  return made(BRepBuilderAPI_MakeFace(geometry, a0, a1, b0, b1, Precision::Confusion()));
}

// A point inside the face (on its surface, off its boundary), or none.
std::optional<gp_Pnt> inner_point(const TopoDS_Face& face) {
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  BRepTopAdaptor_FClass2d classifier(face, Precision::PConfusion());
  const BRepAdaptor_Surface surface(face);
  for (const int n : {2, 4, 8}) {
    for (int i = 1; i < n; ++i) {
      for (int j = 1; j < n; ++j) {
        const gp_Pnt2d uv(u0 + (u1 - u0) * i / n, v0 + (v1 - v0) * j / n);
        if (classifier.Perform(uv) == TopAbs_IN) {
          return surface.Value(uv.X(), uv.Y());
        }
      }
    }
  }
  return std::nullopt;
}

// `objects` split by `tools`, all at once; none where the geometry kernel
// fails, `why` then being its errors on one line.
std::optional<TopoDS_Shape> split_by(const ShapeList& objects, const ShapeList& tools, std::string& why) {
  try {
    OCC_CATCH_SIGNALS
    BRepAlgoAPI_Splitter splitter;
    splitter.SetArguments(objects);
    splitter.SetTools(tools);
    splitter.SetNonDestructive(true);
    splitter.SetRunParallel(true);
    splitter.Build();
    if (splitter.IsDone() && !splitter.HasErrors()) {
      return splitter.Shape();
    }
    std::ostringstream said;
    splitter.DumpErrors(said);
    why = said.str();
    std::replace(why.begin(), why.end(), '\n', ' ');
  } catch (const Standard_Failure& failure) {
    why = failure.what();
  }
  if (why.empty()) {
    why = "no error named";
  }
  return std::nullopt;
}

// Whether the surface of `tool` lies on or past the plane through `p` square
// to `out` all round `p`, touching it there: tangent to the plane, and
// curving away to the side `out` points to. Told for cylinders, cones,
// spheres and tori, whose curvatures along their parameters are their
// principal ones; false for others, and where the surface curves within a
// few `reach` of `p` (another part of it may come near then).
bool only_touches_plane(const TopoDS_Face& tool, const gp_Pnt& p, const gp_Dir& out, double reach, double tolerance) {
  const BRepAdaptor_Surface surface(tool, false);
  switch (surface.GetType()) {
  case GeomAbs_Cylinder:
  case GeomAbs_Cone:
  case GeomAbs_Sphere:
  case GeomAbs_Torus:
    break;
  default:
    return false;
  }
  const GeomAPI_ProjectPointOnSurf projection(p, BRep_Tool::Surface(tool));
  if (projection.NbPoints() == 0 || projection.LowerDistance() > tolerance) {
    return false;
  }
  double u = 0.0, v = 0.0;
  projection.LowerDistanceParameters(u, v);
  gp_Pnt at;
  gp_Vec du, dv, duu, dvv, duv;
  surface.D2(u, v, at, du, dv, duu, dvv, duv);
  const gp_Vec n = du.Crossed(dv);
  if (n.Magnitude() < 1.0e-9) {
    return false;
  }
  const double along_u = gp_Vec(out).Dot(duu) / du.SquareMagnitude();
  const double along_v = gp_Vec(out).Dot(dvv) / dv.SquareMagnitude();
  const double most = std::max(along_u, along_v);
  // (A surface a little out of parallel, the edge a little off its place,
  // dips under the plane by tilt^2 / (2 curvature): less than the geometry
  // kernel's own tolerance by a hundred times. So does one that curves the
  // other way along the edge by as little as the least here.)
  const double angle = gp_Dir(n).Angle(out);
  const double tilt = std::min(angle, 2.0 * kHalfPi - angle);
  return std::min(along_u, along_v) > -1.0e-2 && most > 1.0e-3 && most < 0.1 / reach &&
         tilt * tilt < 2.0e-9 * most;
}

// Whether the material under a wall's foot surely stays one piece with the
// material beside it when split by `tools` (continued_into), told at a point
// of the foot's boundary (mitcad#7909, GitHub #2099): a rounded side of the
// wall runs out tangent to the plane of `face` there, as a floor's rounded
// rim does, so that side continued only touches the plane and turns back out
// of the material, and no other continued face comes near. The material a
// little under the plane is then joined across that point, its piece has a
// face on the plane beside the wall, and the pieces under the foot cannot
// cover it: continued_into refuses after a split that takes about a second,
// for each of the tries. False where that is not told: the split decides.
bool joined_beside_foot(const std::vector<TopoDS_Face>& sides, const TopoDS_Shape& foot, const ShapeList& tools,
                        const TopoDS_Face& face, const TopoDS_Shape& solid, double depth, double tolerance) {
  // (How far beside and under the point: well past what continued_into takes
  // as on the wall, 10 tolerances, and within what it splits.)
  const double step = 100.0 * tolerance;
  if (depth < 2.0 * step || BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Plane) {
    return false;
  }
  try {
    OCC_CATCH_SIGNALS
    const gp_Dir out = point_and_normal(face).second;
    ShapeSet foot_edges;
    for (TopExp_Explorer ex(foot, TopAbs_EDGE); ex.More(); ex.Next()) {
      foot_edges.Add(ex.Current());
    }
    const auto vertex = [](const gp_Pnt& p) { return BRepBuilderAPI_MakeVertex(p).Vertex(); };
    const auto in_material = [&](const gp_Pnt& p) {
      return BRepClass3d_SolidClassifier(solid, p.Translated(gp_Vec(out) * -step), tolerance).State() == TopAbs_IN;
    };
    for (const TopoDS_Face& side : sides) {
      for (TopExp_Explorer ex(side, TopAbs_EDGE); ex.More(); ex.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(ex.Current());
        if (!foot_edges.Contains(edge) || BRep_Tool::Degenerated(edge)) {
          continue;
        }
        const BRepAdaptor_Curve curve(edge);
        for (const double t : {0.5, 0.25, 0.75}) {
          gp_Pnt p;
          gp_Vec tangent;
          curve.D1(curve.FirstParameter() + t * (curve.LastParameter() - curve.FirstParameter()), p, tangent);
          const gp_Vec across = gp_Vec(out).Crossed(tangent);
          if (across.Magnitude() < 1.0e-9 || !only_touches_plane(side, p, out, step, tolerance)) {
            continue;
          }
          const gp_Vec beside = gp_Vec(gp_Dir(across)) * step;
          const gp_Pnt a = p.Translated(beside);
          const gp_Pnt b = p.Translated(-beside);
          // (The foot on one side of its boundary only.)
          if (within_distance(vertex(a), foot, 10.0 * tolerance) == within_distance(vertex(b), foot, 10.0 * tolerance)) {
            continue;
          }
          const TopoDS_Vertex at = vertex(p);
          bool parted = false;
          for (const TopoDS_Shape& tool : tools) {
            parted = parted || (within_distance(at, tool, 3.0 * step) &&
                                !only_touches_plane(TopoDS::Face(tool), p, out, step, tolerance));
          }
          if (!parted && in_material(a) && in_material(p) && in_material(b)) {
            return true;
          }
        }
      }
    }
  } catch (const Standard_Failure&) {
    // (Not told.)
  }
  return false;
}

// A wall rising from face `face` (a region of the body on the face's
// outer side) continued into the material along its own faces
// (mitcad#1238): the body's material within `depth` under the wall's
// foot (its faces on the face's surface) on the material side of the
// face's surface, split by the wall's faces meeting the foot continued
// along their surfaces (continued_face), the pieces whose faces on the
// surface lie on the foot joined to the wall. The wall alone where it has
// no foot; throws where the pieces do not cover the foot (the continued
// faces not parting the material under it from that under the face), before
// anything is split where that is told beforehand (joined_beside_foot).
// `operands`: what was split, the material first and then the continued faces
// (OverflowFound::WallDropped, mitcad#6423); as it was where nothing is split.
// `in_turn`: the kernel's error where it did not split by all the faces at
// once and they split one after the other; as it was where it did.
TopoDS_Shape continued_into(const TopoDS_Shape& wall, const TopoDS_Face& face, const TopoDS_Shape& solid,
                            double depth, double tolerance, TopoDS_Shape& operands, std::string& in_turn) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  BRep_Builder builder;
  TopoDS_Compound foot;
  builder.MakeCompound(foot);
  bool any_foot = false;
  std::vector<TopoDS_Face> sides;
  for (TopExp_Explorer fx(wall, TopAbs_FACE); fx.More(); fx.Next()) {
    const TopoDS_Face& f = TopoDS::Face(fx.Current());
    if (on_surface(samples(f), surface, tolerance)) {
      builder.Add(foot, f);
      any_foot = true;
    } else {
      sides.push_back(f);
    }
  }
  if (!any_foot) {
    return wall;
  }
  const Box box = grown(bounds_of(foot), depth + tolerance);
  const std::optional<TopoDS_Shape> under = side_of(face, false, box);
  if (!under) {
    throw Standard_Failure("no side of a narrow face to continue a wall into");
  }
  // (A surface extrapolated past its own bounds, a B-spline's, goes on
  // farther than the depth: a thread's flank, nearly level along the
  // thread, comes down that depth only far along it.)
  const double reach = std::max(depth, 0.1 * diagonal(box)) + tolerance;
  ShapeList tools;
  for (const TopoDS_Face& f : sides) {
    if (!within_distance(f, foot, tolerance)) {
      continue;
    }
    if (const std::optional<TopoDS_Face> continued = continued_face(f, box, reach)) {
      tools.Append(*continued);
    }
  }
  if (joined_beside_foot(sides, foot, tools, face, solid, depth, tolerance)) {
    throw Standard_Failure(kWallOnlyTouches);
  }
  const TopoDS_Shape slab = boolean<BRepAlgoAPI_Common>(*under, solid);
  TopoDS_Shape pieces = slab;
  if (!tools.IsEmpty()) {
    TopoDS_Compound split;
    builder.MakeCompound(split);
    builder.Add(split, slab);
    for (const TopoDS_Shape& tool : tools) {
      builder.Add(split, tool);
    }
    operands = split;
    ShapeList objects;
    objects.Append(slab);
    std::optional<TopoDS_Shape> parted = split_by(objects, tools, in_turn);
    if (!parted) {
      // One face after the other (mitcad#6423): the same pieces, without the
      // continued faces' sections with each other outside the material, where
      // a rounding's face and its neighbours touch all along. What comes of
      // it is checked below as before.
      int number = 0;
      for (const TopoDS_Shape& tool : tools) {
        ++number;
        ShapeList one;
        one.Append(tool);
        std::string error;
        parted = split_by(objects, one, error);
        if (!parted) {
          throw Standard_Failure(("splitting a wall's continuation failed, all at once: " + in_turn +
                                  "; in turn, at step " + std::to_string(number) + " of " +
                                  std::to_string(tools.Extent()) + ": " + error)
                                     .c_str());
        }
        objects.Clear();
        for (TopExp_Explorer px(*parted, TopAbs_SOLID); px.More(); px.Next()) {
          objects.Append(px.Current());
        }
      }
    }
    pieces = *parted;
  }
  // The pieces under the foot: each of their faces on the surface lies on
  // the wall, inside and on its boundary.
  // (The wall taken apart once for all the points, mitcad#7571: it, and the
  // classifier of its inside, were set up again for each.)
  const Proximity wall_near(wall);
  const auto on_wall = [&](const gp_Pnt& p) {
    return within_distance(Proximity(BRepBuilderAPI_MakeVertex(p).Vertex()), wall_near, 10.0 * tolerance);
  };
  const auto area_of = [](const TopoDS_Shape& shape) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(shape, props, 1.0e-9);
    return props.Mass();
  };
  ShapeList under_foot;
  double covered = 0.0;
  for (TopExp_Explorer px(pieces, TopAbs_SOLID); px.More(); px.Next()) {
    bool any = false;
    bool all = true;
    double top = 0.0;
    for (TopExp_Explorer fx(px.Current(), TopAbs_FACE); fx.More() && all; fx.Next()) {
      const TopoDS_Face& f = TopoDS::Face(fx.Current());
      std::vector<gp_Pnt> points = samples(f);
      if (!on_surface(points, surface, tolerance)) {
        continue;
      }
      if (const std::optional<gp_Pnt> inside = inner_point(f)) {
        points.push_back(*inside);
      }
      any = true;
      all = std::all_of(points.begin(), points.end(), on_wall);
      top += area_of(f);
    }
    if (any && all) {
      under_foot.Append(px.Current());
      covered += top;
    }
  }
  // The whole foot, or the continued faces did not part the material under
  // it from that under the face (a continuation not long enough).
  const double whole = area_of(foot);
  if (under_foot.IsEmpty() || std::abs(covered - whole) > 1.0e-6 * std::max(1.0, whole)) {
    // (With what was found, for the trace: OverflowFound::walls_dropped.)
    char text[224];
    std::snprintf(text, sizeof text,
                  "a wall past a narrow face's far edge cannot be continued along its faces (%d faces continued, "
                  "%d pieces under its foot cover %.9g of %.9g mm2)",
                  tools.Extent(), under_foot.Extent(), covered, whole);
    throw Standard_Failure(text);
  }
  BRepAlgoAPI_Fuse fuse;
  return boolean(wall, under_foot, fuse);
}

// A convex rim can be only part of a pocket floor's boundary. At an end
// where the floor meets an upright cylindrical wall concavely, continue
// that wall across the narrow face to keep the overhang within the pocket.
std::optional<TopoDS_Shape> clip_to_pocket_walls(const Shape& body, int narrow, int floor, const TopoDS_Edge& rim,
                                                const TopoDS_Shape& filled, const Box& box, double tolerance,
                                                const TopoDS_Shape& overhang) {
  const BRepAdaptor_Surface base(body.face(floor), false);
  if (base.GetType() != GeomAbs_Plane || BRepAdaptor_Surface(body.face(narrow), false).GetType() != GeomAbs_Plane) {
    return std::nullopt;
  }
  const gp_Dir up = base.Plane().Axis().Direction();
  const BRepAdaptor_Curve along(rim);
  const gp_Pnt middle = along.Value(0.5 * (along.FirstParameter() + along.LastParameter()));
  const EdgeFaces edge_faces(body);
  std::optional<TopoDS_Shape> clipped;
  for (TopExp_Explorer ex(body.face(floor), TopAbs_EDGE); ex.More(); ex.Next()) {
    const TopoDS_Edge& border = TopoDS::Edge(ex.Current());
    TopoDS_Vertex corner;
    const int e = body.edge_index(border);
    if (e < 0 || border.IsSame(rim) || !TopExp::CommonVertex(rim, border, corner)) {
      continue;
    }
    for (const int f : edge_faces.at(e)) {
      if (f == floor || f == narrow) {
        continue;
      }
      const TopoDS_Face& wall = body.face(f);
      const BRepAdaptor_Surface surface(wall, false);
      if (surface.GetType() != GeomAbs_Cylinder || !surface.Cylinder().Axis().Direction().IsParallel(up, 1.0e-7) ||
          ChFi3d::DefineConnectType(border, body.face(floor), wall, 1.0e-4, false) != ChFiDS_Concave ||
          !within_distance(filled, border, tolerance)) {
        continue;
      }
      if (const std::optional<TopoDS_Shape> inside = side_holding(wall, middle, box, tolerance)) {
        clipped = boolean<BRepAlgoAPI_Common>(clipped ? *clipped : overhang, *inside);
      }
    }
  }
  return clipped;
}

// (Below: a side of a face, made once for a box.)
std::optional<TopoDS_Shape> kept_side(OverflowParts& kept, const Shape& body, int f, bool outer, const Box& box);

// The part of `space` that is an overhang past face `n`'s far edge `rim`
// (add_overhang: the space outside the body within its box on the outer
// side, `outer`, of the surface of the face beyond, `b`), where `n` itself
// rises past that surface elsewhere within `box` (GitHub mitcad/Mitcad#799,
// mitcad#2697: a slot's wall as high as a pocket's floor across the slot
// over a short stretch only, and higher all along the rest of the slot).
// There that space runs on from the stretch into the space in front of
// `n` where it stands higher, along which the rounding of `n`'s foot is
// tangent to `n`; cut out with the overhang, the rounding came out cut off
// flat at the level of the face beyond along the whole wall, a step out of
// the wall. The space is parted by the faces at the rim's ends but `n` and
// `b` (the pocket's walls, the slot's end), continued along their surfaces
// (continued_face), and the pieces in front of `n` where it stands higher
// (touching a point inside `n`'s part on the outer side of the surface)
// are left out. `space` as it is where `n` does not rise past the surface
// (the cases of mitcad#1260: the narrow face ends at its far edge all
// along) or where it is not parted so.
TopoDS_Shape overhang_beside_rim(const Shape& body, int n, int b, const TopoDS_Edge& rim, const TopoDS_Shape& space,
                                 const TopoDS_Shape& outer, const Box& box, double tolerance) {
  try {
    OCC_CATCH_SIGNALS
    // Points inside `n`'s part past the surface (faces of it of some area,
    // not slivers along the surface).
    std::vector<gp_Pnt> rising;
    const TopoDS_Shape past = boolean<BRepAlgoAPI_Common>(body.face(n), outer);
    for (TopExp_Explorer fx(past, TopAbs_FACE); fx.More(); fx.Next()) {
      const TopoDS_Face& part = TopoDS::Face(fx.Current());
      GProp_GProps props;
      BRepGProp::SurfaceProperties(part, props, 1.0e-9);
      if (!(std::abs(props.Mass()) > tolerance * diagonal(box))) {
        continue;
      }
      if (const std::optional<gp_Pnt> inside = inner_point(part)) {
        rising.push_back(*inside);
      }
    }
    if (rising.empty()) {
      return space;
    }
    // The faces at the rim's ends but `n` and `b`, continued across the box.
    NCollection_IndexedDataMap<TopoDS_Shape, ShapeList, TopTools_ShapeMapHasher> faces_at;
    TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_FACE, faces_at);
    const double reach = diagonal(box) + tolerance;
    ShapeSet taken;
    ShapeList tools;
    for (TopExp_Explorer vx(rim, TopAbs_VERTEX); vx.More(); vx.Next()) {
      if (!faces_at.Contains(vx.Current())) {
        continue;
      }
      for (const TopoDS_Shape& at : faces_at.FindFromKey(vx.Current())) {
        const int f = body.face_index(at);
        if (f < 0 || f == n || f == b || taken.Contains(at)) {
          continue;
        }
        taken.Add(at);
        if (const std::optional<TopoDS_Face> continued = continued_face(TopoDS::Face(at), box, reach)) {
          tools.Append(*continued);
        }
      }
    }
    if (tools.IsEmpty()) {
      return space;
    }
    BRepAlgoAPI_Splitter splitter;
    ShapeList arguments;
    arguments.Append(space);
    splitter.SetArguments(arguments);
    splitter.SetTools(tools);
    splitter.SetNonDestructive(true);
    splitter.SetRunParallel(true);
    splitter.Build();
    if (!splitter.IsDone() || splitter.HasErrors()) {
      return space;
    }
    BRep_Builder builder;
    TopoDS_Compound kept;
    builder.MakeCompound(kept);
    bool any_kept = false;
    bool any_left_out = false;
    for (TopExp_Explorer px(splitter.Shape(), TopAbs_SOLID); px.More(); px.Next()) {
      bool in_front = false;
      for (std::size_t i = 0; i < rising.size() && !in_front; ++i) {
        in_front = within_distance(px.Current(), BRepBuilderAPI_MakeVertex(rising[i]).Vertex(), tolerance);
      }
      if (in_front) {
        any_left_out = true;
        continue;
      }
      builder.Add(kept, px.Current());
      any_kept = true;
    }
    return any_kept && any_left_out ? TopoDS_Shape(kept) : space;
  } catch (const Standard_Failure&) {
    return space;
  }
}

// The space an overflowing chamfer or fillet of concave edges would hang out into
// past face `n`'s far edges (mitcad#1260), added to `recut`: next to the
// space filled past them (`filled`), for each far edge among `rims` that
// it meets, where the narrow face and the face beyond meet convexly, the
// region outside the body within `box` on the outer side of the face
// beyond (its surface continued) that meets that edge and not the selected
// edges (`spine`; but at `tips`, where the narrow face ends in a point,
// mitcad#1783), within `slab` where one is given (the filled space's depth
// under the narrow face and all above it). The chamfer of the filled body
// is cut by it as by the face beyond, which grows out to meet the chamfer.
// Where the narrow face rises past the face beyond's surface elsewhere,
// only the part of that region beside the far edge, not the space in
// front of the face where it stands higher (overhang_beside_rim,
// mitcad#2697). `done` holds the faces beyond taken for `n` already, `kept`
// the sides of the body's faces made before (kept_side, below).
void add_overhang(OverflowParts& kept, const Shape& body, int n, const TopoDS_Shape& filled, const TopoDS_Shape& rims,
                  const TopoDS_Shape& spine, const std::vector<gp_Pnt>& tips,
                  const std::optional<TopoDS_Shape>& slab, const Box& box, double tolerance, double body_volume,
                  std::vector<int>& done, TopoDS_Compound& recut) {
  const EdgeFaces edge_faces(body);
  const double min_volume = 1.0e-9 * std::max(1.0, body_volume);
  const Proximity filled_near(filled);
  BRep_Builder builder;
  for (TopExp_Explorer rx(rims, TopAbs_EDGE); rx.More(); rx.Next()) {
    const TopoDS_Edge& rim = TopoDS::Edge(rx.Current());
    const int r = body.edge_index(rim);
    if (r < 0) {
      continue;
    }
    const Proximity rim_near(rim);
    if (!within_distance(filled_near, rim_near, tolerance)) {
      continue;
    }
    for (const int b : edge_faces.at(r)) {
      if (b == n || std::find(done.begin(), done.end(), b) != done.end() ||
          ChFi3d::DefineConnectType(rim, body.face(n), body.face(b), 1.0e-4, false) != ChFiDS_Convex) {
        continue;
      }
      const std::optional<TopoDS_Shape> side = kept_side(kept, body, b, true, box);
      if (!side) {
        continue;
      }
      done.push_back(b);
      const TopoDS_Shape beyond = overhang_beside_rim(
          body, n, b, rim,
          boolean<BRepAlgoAPI_Cut>(slab ? boolean<BRepAlgoAPI_Common>(*side, *slab) : *side, body.occt()), *side, box,
          tolerance);
      for (TopExp_Explorer px(beyond, TopAbs_SOLID); px.More(); px.Next()) {
        const Proximity piece_near(px.Current());
        if (!within_distance(piece_near, rim_near, tolerance) ||
            !touches_only_at(px.Current(), piece_near, spine, tips, tolerance) ||
            absolute_volume_of(px.Current()) <= min_volume) {
          continue;
        }
        // Continue a terminating wall only through the accepted cutout.
        // Clipping the full half-space first makes the subsequent cut
        // intersect unrelated faces of the whole input body.
        const auto clipped = clip_to_pocket_walls(body, n, b, rim, filled, box, tolerance, px.Current());
        if (!clipped) {
          builder.Add(recut, BRepBuilderAPI_Copy(px.Current()).Shape());
          continue;
        }
        for (TopExp_Explorer piece(*clipped, TopAbs_SOLID); piece.More(); piece.Next()) {
          if (within_distance(piece.Current(), rim, tolerance) && absolute_volume_of(piece.Current()) > min_volume) {
            builder.Add(recut, BRepBuilderAPI_Copy(piece.Current()).Shape());
          }
        }
      }
    }
  }
}

// The outward normal of a face's surface at the surface's point nearest `p`;
// none where the surface has none there.
std::optional<gp_Dir> outward_at(const TopoDS_Face& face, const gp_Pnt& p) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  GeomAPI_ProjectPointOnSurf projection(p, surface);
  if (projection.NbPoints() == 0) {
    return std::nullopt;
  }
  double u = 0.0, v = 0.0;
  projection.LowerDistanceParameters(u, v);
  gp_Pnt at;
  gp_Vec du, dv;
  surface->D1(u, v, at, du, dv);
  gp_Vec normal = du.Crossed(dv);
  if (normal.Magnitude() < gp::Resolution()) {
    return std::nullopt;
  }
  if (face.Orientation() == TopAbs_REVERSED) {
    normal.Reverse();
  }
  return gp_Dir(normal);
}

// Whether the face stands square to a plane of the normal `normal` all
// along: its surface is the sweep of a curve along it.
bool stands_square(const TopoDS_Face& face, const gp_Dir& normal) {
  constexpr double kSquare = 1.0e-6;
  const BRepAdaptor_Surface surface(face, false);
  switch (surface.GetType()) {
  case GeomAbs_Plane:
    return surface.Plane().Axis().Direction().IsNormal(normal, kSquare);
  case GeomAbs_Cylinder:
    return surface.Cylinder().Axis().Direction().IsParallel(normal, kSquare);
  case GeomAbs_SurfaceOfExtrusion:
    return surface.Direction().IsParallel(normal, kSquare);
  default:
    return false;
  }
}

// The space a dressup of concave edges would hang out into past the ends of
// face `n`'s far edges (mitcad#7517), which add_overhang leaves out: it takes
// the outer side of the face beyond a far edge, and past the far edge's end
// the space filled (`filled`) may lie on the inner side of that face's
// surface. An arm's side walls end tangentially at a boss: past the arm's end
// their planes lie outside the boss again, the ceiling continued fills the
// sliver between the two, and the rounding of the boss's foot ran on under it
// to the end of the box it was looked for in, 2.5 mm past the arm.
//
// The part of `filled` on the inner side of every face beyond the far edges
// among `rims` it meets, where they all meet `n` convexly (else none: past a
// wall or a smooth edge another way holds). Its faces on `n`'s surface swept
// out of `n`'s material as far as the dressup reaches, less the body, go to
// `recut`, where `n` is a plane and the faces beside that space (those beyond
// and the other faces of the selected edges `own`) stand square to it, so
// that the sweep is that space; not where it meets the selected edges
// (`spine`) but at `tips`. `open_space`: points of it close to the selected
// edges' other faces, for cut_out_again's check, whatever the faces. Both stay
// empty where `filled` lies on the outer side only (the space past pointed
// ends, `past_rims`): nothing runs on there. `kept` as add_overhang's.
void add_past_rim_ends(OverflowParts& kept, const Shape& body, int n, const TopoDS_Shape& filled,
                       const TopoDS_Shape& rims, const TopoDS_Shape& own, const TopoDS_Shape& spine,
                       const std::vector<gp_Pnt>& tips, double contact, const Box& box, double tolerance,
                       double body_volume, TopoDS_Compound& recut, std::vector<gp_Pnt>& open_space) {
  try {
    OCC_CATCH_SIGNALS
    const EdgeFaces edge_faces(body);
    const TopoDS_Face& face = body.face(n);
    std::vector<int> beyond;
    const Proximity filled_near(filled);
    for (TopExp_Explorer rx(rims, TopAbs_EDGE); rx.More(); rx.Next()) {
      const TopoDS_Edge& rim = TopoDS::Edge(rx.Current());
      const int r = body.edge_index(rim);
      if (r < 0 || !within_distance(filled_near, Proximity(rim), tolerance)) {
        continue;
      }
      for (const int b : edge_faces.at(r)) {
        if (b == n) {
          continue;
        }
        if (ChFi3d::DefineConnectType(rim, face, body.face(b), 1.0e-4, false) != ChFiDS_Convex) {
          return;
        }
        if (std::find(beyond.begin(), beyond.end(), b) == beyond.end()) {
          beyond.push_back(b);
        }
      }
    }
    if (beyond.empty()) {
      return;
    }
    TopoDS_Shape within = filled;
    for (const int b : beyond) {
      const std::optional<TopoDS_Shape> side = kept_side(kept, body, b, false, box);
      if (!side) {
        return;
      }
      within = boolean<BRepAlgoAPI_Common>(within, *side);
    }
    // The selected edges' other faces.
    std::vector<int> others;
    for (TopExp_Explorer ex(own, TopAbs_EDGE); ex.More(); ex.Next()) {
      const int e = body.edge_index(ex.Current());
      if (e < 0) {
        continue;
      }
      for (const int f : edge_faces.at(e)) {
        if (f != n && std::find(others.begin(), others.end(), f) == others.end()) {
          others.push_back(f);
        }
      }
    }
    const double min_volume = 1.0e-9 * std::max(1.0, body_volume);
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
    std::vector<TopoDS_Face> bases;
    for (TopExp_Explorer sx(within, TopAbs_SOLID); sx.More(); sx.Next()) {
      if (absolute_volume_of(sx.Current()) <= min_volume) {
        continue;
      }
      for (TopExp_Explorer fx(sx.Current(), TopAbs_FACE); fx.More(); fx.Next()) {
        if (on_surface(samples(TopoDS::Face(fx.Current())), surface, tolerance)) {
          bases.push_back(TopoDS::Face(fx.Current()));
        }
      }
    }
    // The points: a little beside the edges the space has on the selected
    // edges' other faces, and as little over the face, where any dressup that
    // runs on there has its material.
    const double step = std::max(0.01 * contact, 3.0 * tolerance);
    for (const TopoDS_Face& base : bases) {
      for (TopExp_Explorer ex(base, TopAbs_EDGE); ex.More(); ex.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(ex.Current());
        if (BRep_Tool::Degenerated(edge)) {
          continue;
        }
        const BRepAdaptor_Curve curve(edge);
        for (const double share : {0.25, 0.5, 0.75}) {
          gp_Pnt p;
          gp_Vec along;
          curve.D1(curve.FirstParameter() + share * (curve.LastParameter() - curve.FirstParameter()), p, along);
          const std::optional<gp_Dir> normal = outward_at(face, p);
          if (!normal || along.Magnitude() < gp::Resolution() ||
              std::none_of(others.begin(), others.end(), [&](int f) {
                return on_surface({p}, BRep_Tool::Surface(body.face(f)), tolerance);
              })) {
            continue;
          }
          const gp_Vec across = gp_Vec(*normal).Crossed(along.Normalized());
          for (const double way : {step, -step}) {
            const gp_Pnt beside = p.Translated(across * way);
            if (BRepClass_FaceClassifier(base, beside, tolerance).State() != TopAbs_IN) {
              continue;
            }
            const gp_Pnt over = beside.Translated(gp_Vec(*normal) * step);
            if (BRepClass3d_SolidClassifier(body.occt(), over, tolerance).State() == TopAbs_OUT) {
              open_space.push_back(over);
            }
          }
        }
      }
    }
    if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Plane) {
      return;
    }
    const gp_Dir out = point_and_normal(face).second;
    for (const std::vector<int>* beside : {&beyond, &others}) {
      if (!std::all_of(beside->begin(), beside->end(),
                       [&](int f) { return stands_square(body.face(f), out); })) {
        return;
      }
    }
    BRep_Builder builder;
    for (const TopoDS_Face& base : bases) {
      TopoDS_Shape swept =
          BRepPrimAPI_MakePrism(BRepBuilderAPI_Copy(base).Shape(), gp_Vec(out) * (1.25 * contact + tolerance)).Shape();
      if (volume_of(swept) < 0.0) {
        swept.Reverse();
      }
      const TopoDS_Shape space = boolean<BRepAlgoAPI_Cut>(swept, body.occt());
      for (TopExp_Explorer px(space, TopAbs_SOLID); px.More(); px.Next()) {
        if (absolute_volume_of(px.Current()) <= min_volume) {
          continue;
        }
        const Proximity piece_near(px.Current());
        if (within_distance(piece_near, Proximity(base), tolerance) &&
            touches_only_at(px.Current(), piece_near, spine, tips, tolerance)) {
          builder.Add(recut, BRepBuilderAPI_Copy(px.Current()).Shape());
        }
      }
    }
  } catch (const Standard_Failure&) {
    // (What the geometry kernel fails at is not cut out: where the dressup
    // reaches there, `open_space` refuses it.)
  }
}

using EdgesAt = NCollection_IndexedDataMap<TopoDS_Shape, ShapeList, TopTools_ShapeMapHasher>;

// The face's own part of the chain within `box` (fill_overflow's `sectors`,
// mitcad#1849): on the face's side of a plane through each of its edges
// that runs from a corner of the chain, a vertex where one of the face's
// selected edges meets one other selected edge (`edges_at`: the edges at
// each vertex). The plane holds that edge and parts the two selected edges'
// directions there (t1 - t2, the edges leaving the vertex): across the
// chain at a tangent corner, the mitre at a sharp one, so that the faces on
// either side of the corner part the space between them. None where the
// face has no such edge (a chain's end, a face of one edge).
std::optional<TopoDS_Shape> sector_of(const TopoDS_Face& face, const ShapeSet& selected, const EdgesAt& edges_at,
                                      const Box& box) {
  ShapeSet own;
  for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
    own.Add(ex.Current());
  }
  std::optional<TopoDS_Shape> sector;
  ShapeSet done;
  for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
    const TopoDS_Edge& side = TopoDS::Edge(ex.Current());
    if (selected.Contains(side) || BRep_Tool::Degenerated(side) || done.Contains(side)) {
      continue;
    }
    done.Add(side);
    for (TopExp_Explorer vx(side, TopAbs_VERTEX); vx.More(); vx.Next()) {
      const TopoDS_Vertex& v = TopoDS::Vertex(vx.Current());
      if (!edges_at.Contains(v)) {
        continue;
      }
      TopoDS_Edge mine;
      TopoDS_Edge next;
      int count = 0;
      for (const TopoDS_Shape& edge : edges_at.FindFromKey(v)) {
        if (!selected.Contains(edge)) {
          continue;
        }
        ++count;
        if (own.Contains(edge)) {
          mine = TopoDS::Edge(edge);
        } else {
          next = TopoDS::Edge(edge);
        }
      }
      if (count != 2 || mine.IsNull() || next.IsNull()) {
        continue;
      }
      const std::optional<gp_Dir> t1 = leaving(mine, v);
      const std::optional<gp_Dir> t2 = leaving(next, v);
      const std::optional<gp_Dir> along = leaving(side, v);
      if (!t1 || !t2 || !along) {
        continue;
      }
      // (On the face's side: its selected edge leaves the corner along t1.)
      gp_Vec normal = gp_Vec(*t1) - gp_Vec(*t2);
      normal -= gp_Vec(*along) * normal.Dot(gp_Vec(*along));
      if (normal.Magnitude() < 1.0e-6) {
        continue;
      }
      const gp_Dir n(normal);
      const gp_Pnt at = BRep_Tool::Pnt(v);
      const TopoDS_Face plane = BRepBuilderAPI_MakeFace(gp_Pln(at, n)).Face();
      const TopoDS_Shape half = BRepPrimAPI_MakeHalfSpace(plane, at.Translated(gp_Vec(n))).Solid();
      sector = boolean<BRepAlgoAPI_Common>(sector ? *sector : solid_of(box), half);
    }
  }
  return sector;
}

// The planes of the faces at the chains' ends carried over the narrow
// faces' continuations under the walls taken away past their far edges
// (mitcad#4033). `ends` are the faces at the chains' ends, each with a
// point of its edge; `spine` the selected edges' faces of `body`; `rising`
// the walls found. A ridge on a bar whose sides slant, its slopes going on
// concavely into earlier roundings of the bar's ends: the slopes continued
// past their far edges run on between the bar's slanted sides, not between
// the ridge's end planes, so that the rounding's contacts past the far
// edges end on the slanted sides while its section ends on the end planes,
// and the geometry kernel ended the whole rounding on the slanted sides
// (the ridge's ends sheared by up to 2.3 mm, the material taken away the
// same). In the box round the walls and their narrow faces, under the
// surfaces of the selected edges' faces: the space on the edges' side of
// every end plane that the body leaves empty is filled (and cut out again
// after the dressup: `fills`, `recut`), and the body's material past an
// end plane is taken off (and put back whole: `removes`, `rising`), so that
// the end planes bound the continuations as they bound the narrow faces.
// Only pieces touching a wall; nothing where a face at an end is no plane
// or passes through its edge's point, or a face of the edges is none
// side_of takes. Throws the kernel's failures before it changes anything.
void carry_end_planes(const Shape& body, const std::vector<int>& spine,
                      const std::vector<std::pair<int, gp_Pnt>>& ends, double tolerance, double body_volume,
                      ShapeList& fills, TopoDS_Compound& recut, ShapeList& removes,
                      std::vector<Cutouts::Wall>& rising) {
  if (ends.empty() || rising.empty()) {
    return;
  }
  const TopoDS_Shape& solid = body.occt();
  // The walls and the narrow faces they rise beyond, and the box round them.
  BRep_Builder builder;
  TopoDS_Compound walls;
  builder.MakeCompound(walls);
  Box at_walls = bounds_of(rising.front().solid);
  for (const Cutouts::Wall& wall : rising) {
    builder.Add(walls, wall.solid);
    for (const TopoDS_Shape& part : {wall.solid, static_cast<const TopoDS_Shape&>(body.face(wall.face))}) {
      const Box b = bounds_of(part);
      for (std::size_t i = 0; i < 3; ++i) {
        at_walls[i] = std::min(at_walls[i], b[i]);
        at_walls[i + 3] = std::max(at_walls[i + 3], b[i + 3]);
      }
    }
  }
  at_walls = grown(at_walls, 10.0 * tolerance);
  // (Under the surfaces of the selected edges' faces.)
  std::optional<TopoDS_Shape> under;
  for (const int s : spine) {
    const std::optional<TopoDS_Shape> side = side_of(body.face(s), false, at_walls);
    if (!side) {
      return;
    }
    under = under ? boolean<BRepAlgoAPI_Common>(*under, *side) : *side;
  }
  if (!under) {
    return;
  }
  std::optional<TopoDS_Shape> within = under;
  bool any = false;
  for (const auto& [f, p] : ends) {
    if (std::find(spine.begin(), spine.end(), f) != spine.end()) {
      continue;
    }
    if (BRepAdaptor_Surface(body.face(f), false).GetType() != GeomAbs_Plane) {
      return;
    }
    // (The plane's side holding the edge's point, which lies outside the
    // wall's box: by the plane's normal out of the face's material.)
    const std::pair<gp_Pnt, gp_Dir> on_plane = point_and_normal(body.face(f));
    const double ahead = gp_Vec(on_plane.first, p).Dot(gp_Vec(on_plane.second));
    if (std::abs(ahead) <= 10.0 * tolerance) {
      return;
    }
    const std::optional<TopoDS_Shape> inner = side_of(body.face(f), ahead > 0.0, at_walls);
    if (!inner) {
      return;
    }
    within = boolean<BRepAlgoAPI_Common>(*within, *inner);
    any = true;
  }
  if (!any) {
    return;
  }
  const double least = 1.0e-9 * std::max(1.0, body_volume);
  const Proximity at(walls);
  const Cutouts::Wall first = rising.front();
  // The pieces touching the walls, larger than `least`, of `found`.
  const auto touching = [&](const TopoDS_Shape& found) {
    std::vector<TopoDS_Shape> pieces;
    for (TopExp_Explorer px(found, TopAbs_SOLID); px.More(); px.Next()) {
      if (absolute_volume_of(px.Current()) > least && within_distance(Proximity(px.Current()), at, tolerance)) {
        pieces.push_back(BRepBuilderAPI_Copy(px.Current()).Shape());
      }
    }
    return pieces;
  };
  // (The space the body leaves empty within the end planes, and the
  // material past them; all found before any is taken.)
  const std::vector<TopoDS_Shape> gaps = touching(boolean<BRepAlgoAPI_Cut>(*within, solid));
  const std::vector<TopoDS_Shape> pasts =
      touching(boolean<BRepAlgoAPI_Cut>(boolean<BRepAlgoAPI_Common>(*under, solid), *within));
  for (const TopoDS_Shape& gap : gaps) {
    fills.Append(gap);
    builder.Add(recut, gap);
  }
  for (const TopoDS_Shape& piece : pasts) {
    Cutouts::Wall past;
    past.solid = piece;
    past.continued = piece;
    past.face = first.face;
    past.within = first.within;
    past.whole = true;
    removes.Append(piece);
    rising.push_back(past);
  }
}

// How many pieces of the body with the walls taken away (`cleared`, before
// its faces are joined; `history` from `body` to it) lie apart from the one
// that holds the selected edges (`owner`), where one of them can never go
// back with the walls: no wall's face is a plane that parts the two
// (plane_parts, mitcad#5988), which each needs. 0 where every piece may go
// back, the body is one piece, or a selected edge is not one edge of one
// piece: the whole check on the body with its faces joined decides then.
// Joining the faces of one surface changes no piece, so the answer is the one
// that check gives (mitcad#4855).
int pieces_not_parted(const Shape& body, const std::vector<int>& owner, const TopoDS_Shape& cleared,
                      BRepTools_History& history, const std::vector<Cutouts::Wall>& rising, double tolerance) {
  std::vector<TopoDS_Shape> solids;
  for (TopExp_Explorer ex(cleared, TopAbs_SOLID); ex.More(); ex.Next()) {
    solids.push_back(ex.Current());
  }
  if (solids.size() < 2) {
    return 0;
  }
  std::vector<TopoDS_Shape> images;
  for (int e = 0; e < body.edge_count(); ++e) {
    if (owner[static_cast<std::size_t>(e)] < 0) {
      continue;
    }
    const TopoDS_Shape& edge = body.edge(e);
    const ShapeList& modified = history.Modified(edge);
    if (history.IsRemoved(edge) || modified.Extent() > 1) {
      return 0;
    }
    images.push_back(modified.IsEmpty() ? edge : modified.First());
  }
  TopoDS_Shape holding;
  std::vector<TopoDS_Shape> apart;
  for (const TopoDS_Shape& piece : solids) {
    ShapeSet edges_of;
    for (TopExp_Explorer ex(piece, TopAbs_EDGE); ex.More(); ex.Next()) {
      edges_of.Add(ex.Current());
    }
    const auto held =
        std::count_if(images.begin(), images.end(), [&](const TopoDS_Shape& e) { return edges_of.Contains(e); });
    if (held == 0) {
      apart.push_back(piece);
    } else if (holding.IsNull() && static_cast<std::size_t>(held) == images.size()) {
      holding = piece;
    } else {
      return 0;
    }
  }
  if (holding.IsNull()) {
    return 0;
  }
  const Box holding_box = bounds_of(holding);
  for (const TopoDS_Shape& piece : apart) {
    const Box piece_box = bounds_of(piece);
    if (std::none_of(rising.begin(), rising.end(), [&](const Cutouts::Wall& wall) {
          return plane_parts(body, wall.face, holding_box, piece_box, tolerance);
        })) {
      return static_cast<int>(apart.size());
    }
  }
  return 0;
}

// side_of a face of `body`, taken from `kept` where the same was made before
// (OverflowParts::Side, mitcad#6557). (A kept one as a copy: a boolean's
// arguments never share a solid, as when each was made anew.)
std::optional<TopoDS_Shape> kept_side(OverflowParts& kept, const Shape& body, int f, bool outer, const Box& box) {
  ++kept.sides_asked;
  for (const OverflowParts::Side& side : kept.sides) {
    if (side.face == f && side.outer == outer && side.within == box) {
      ++kept.sides_kept;
      return side.shape ? std::optional<TopoDS_Shape>(BRepBuilderAPI_Copy(*side.shape).Shape()) : std::nullopt;
    }
  }
  const std::optional<TopoDS_Shape> made = side_of(body.face(f), outer, box);
  kept.sides.push_back({f, outer, box, made});
  return made;
}

// Which side of the face's surface `p`, a point off that surface, lies on
// (true: the outer one), told by the surface alone (mitcad#7571): the side
// whose part of `box` side_of makes would hold it. None where it is not told
// so: `p` not well inside the box, or a surface other than a plane, a
// cylinder, a sphere or a torus that does not cross itself.
std::optional<bool> side_told(const TopoDS_Face& face, const gp_Pnt& p, const Box& box, double tolerance) {
  const std::array<double, 3> at{p.X(), p.Y(), p.Z()};
  for (std::size_t i = 0; i < 3; ++i) {
    if (!(at[i] > box[i] + 10.0 * tolerance && at[i] < box[i + 3] - 10.0 * tolerance)) {
      return std::nullopt;
    }
  }
  const BRepAdaptor_Surface surface(face, false);
  // Whether a point lies inside the closed surface, and its (least) radius.
  std::function<bool(const gp_Pnt&)> inside;
  double radius = 0.0;
  switch (surface.GetType()) {
  case GeomAbs_Plane: {
    const std::pair<gp_Pnt, gp_Dir> on_face = point_and_normal(face);
    return gp_Vec(on_face.first, p).Dot(gp_Vec(on_face.second)) > 0.0;
  }
  case GeomAbs_Cylinder: {
    const gp_Cylinder c = surface.Cylinder();
    radius = c.Radius();
    inside = [c](const gp_Pnt& q) { return gp_Lin(c.Axis()).Distance(q) < c.Radius(); };
    break;
  }
  case GeomAbs_Sphere: {
    const gp_Sphere s = surface.Sphere();
    radius = s.Radius();
    inside = [s](const gp_Pnt& q) { return s.Location().Distance(q) < s.Radius(); };
    break;
  }
  case GeomAbs_Torus: {
    const gp_Torus t = surface.Torus();
    if (!(t.MajorRadius() > t.MinorRadius())) {
      return std::nullopt;
    }
    radius = t.MinorRadius();
    inside = [t](const gp_Pnt& q) {
      const double along = gp_Vec(t.Location(), q).Dot(gp_Vec(t.Axis().Direction()));
      return std::hypot(gp_Lin(t.Axis()).Distance(q) - t.MajorRadius(), along) < t.MinorRadius();
    };
    break;
  }
  default:
    return std::nullopt;
  }
  // (The outer side is the one a point of the face moves to along its normal.)
  const std::pair<gp_Pnt, gp_Dir> on_face = point_and_normal(face);
  return inside(p) == inside(on_face.first.Translated(gp_Vec(on_face.second) * (1.0e-3 * radius)));
}

// Which side of a face of `body` holds `p` within `box` (true: the outer
// one), as side_holding tells it; none where it gives none. Where the
// surface tells it (side_told), no side is made for it: the inner one was
// made, a boolean of the box, also where the outer one held the point. Of a
// plane only the side `p` lies on is made: the other cannot hold it.
std::optional<bool> kept_holding(OverflowParts& kept, const Shape& body, int f, const gp_Pnt& p, const Box& box,
                                 double tolerance) {
  const std::array<double, 3> point{p.X(), p.Y(), p.Z()};
  for (const OverflowParts::Holding& holding : kept.holdings) {
    if (holding.face == f && holding.point == point && holding.within == box) {
      return holding.outer;
    }
  }
  std::optional<bool> held;
  const TopoDS_Face& face = body.face(f);
  GeomAPI_ProjectPointOnSurf on(p, BRep_Tool::Surface(face));
  if (on.NbPoints() == 0 || on.LowerDistance() > 10.0 * tolerance) {
    held = side_told(face, p, box, tolerance);
    if (held) {
      kept.holdings.push_back({f, point, box, held});
      return held;
    }
    std::optional<bool> only;
    if (BRepAdaptor_Surface(face, false).GetType() == GeomAbs_Plane) {
      const std::pair<gp_Pnt, gp_Dir> at = point_and_normal(face);
      only = gp_Vec(at.first, p).Dot(gp_Vec(at.second)) > 0.0;
    }
    for (const bool outer : {false, true}) {
      if (only && *only != outer) {
        continue;
      }
      const std::optional<TopoDS_Shape> side = kept_side(kept, body, f, outer, box);
      if (!side) {
        break;
      }
      if (BRepClass3d_SolidClassifier(*side, p, tolerance).State() == TopAbs_IN) {
        held = outer;
        break;
      }
    }
  }
  kept.holdings.push_back({f, point, box, held});
  return held;
}

// side_holding a point, of a face of `body`, with what `kept` has.
std::optional<TopoDS_Shape> kept_side_holding(OverflowParts& kept, const Shape& body, int f, const gp_Pnt& p,
                                              const Box& box, double tolerance) {
  const std::optional<bool> outer = kept_holding(kept, body, f, p, box, tolerance);
  return outer ? kept_side(kept, body, f, *outer, box) : std::nullopt;
}

// The sides of the faces `at` that hold their points within `box`, without
// the face `but`, in order (2 * face, one more for the outer side); empty
// where no face gives one.
std::vector<int> clip_sides(OverflowParts& kept, const Shape& body, const std::vector<std::pair<int, gp_Pnt>>& at,
                            int but, const Box& box, double tolerance) {
  std::vector<int> sides;
  for (const std::pair<int, gp_Pnt>& end : at) {
    if (end.first == but) {
      continue;
    }
    if (const std::optional<bool> outer = kept_holding(kept, body, end.first, end.second, box, tolerance)) {
      sides.push_back(2 * end.first + (*outer ? 1 : 0));
    }
  }
  return sides;
}

// What those sides have in common within `box`; none where there is none.
std::optional<TopoDS_Shape> kept_clip(OverflowParts& kept, const Shape& body, const std::vector<int>& sides,
                                      const Box& box) {
  if (sides.empty()) {
    return std::nullopt;
  }
  ++kept.clips_asked;
  for (const OverflowParts::Clip& clip : kept.clips) {
    if (clip.sides == sides && clip.within == box) {
      ++kept.clips_kept;
      return BRepBuilderAPI_Copy(clip.shape).Shape();
    }
  }
  std::optional<TopoDS_Shape> common;
  for (const int s : sides) {
    const std::optional<TopoDS_Shape> side = kept_side(kept, body, s / 2, s % 2 != 0, box);
    if (side) {
      common = common ? boolean<BRepAlgoAPI_Common>(*common, *side) : *side;
    }
  }
  if (common) {
    kept.clips.push_back({sides, box, *common});
  }
  return common;
}

// Whether the whole of `part` lies under the plane of the planar face
// `face`, on its material's side or on the plane itself: then the part has
// nothing past that plane. Told by its edges and vertices alone (mitcad#6557):
// a solid of flat, cylindrical and conical faces lies within the hull of its
// edges (through each point of such a face runs a straight line in it, on to
// its edges), and how far a line, circle or ellipse reaches is known (of an
// arc, the whole circle's reach). False where it is not told so: another
// surface or curve, or a face that is no plane.
bool wholly_under(const TopoDS_Shape& part, const TopoDS_Face& face) {
  try {
    OCC_CATCH_SIGNALS
    if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Plane) {
      return false;
    }
    const std::pair<gp_Pnt, gp_Dir> at = point_and_normal(face);
    const gp_Vec n(at.second);
    const auto past = [&](const gp_Pnt& p) { return gp_Vec(at.first, p).Dot(n); };
    constexpr double kOnPlane = 1.0e-7;
    for (TopExp_Explorer ex(part, TopAbs_FACE); ex.More(); ex.Next()) {
      const GeomAbs_SurfaceType type = BRepAdaptor_Surface(TopoDS::Face(ex.Current()), false).GetType();
      if (type != GeomAbs_Plane && type != GeomAbs_Cylinder && type != GeomAbs_Cone) {
        return false;
      }
    }
    for (TopExp_Explorer ex(part, TopAbs_VERTEX); ex.More(); ex.Next()) {
      if (past(BRep_Tool::Pnt(TopoDS::Vertex(ex.Current()))) > kOnPlane) {
        return false;
      }
    }
    for (TopExp_Explorer ex(part, TopAbs_EDGE); ex.More(); ex.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(ex.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue; // (A cone's apex: a vertex.)
      }
      const BRepAdaptor_Curve curve(edge);
      gp_Pnt centre;
      gp_Vec major;
      gp_Vec minor;
      switch (curve.GetType()) {
      case GeomAbs_Line:
        continue; // (Between its vertices.)
      case GeomAbs_Circle: {
        const gp_Circ circle = curve.Circle();
        centre = circle.Location();
        major = gp_Vec(circle.XAxis().Direction()) * circle.Radius();
        minor = gp_Vec(circle.YAxis().Direction()) * circle.Radius();
        break;
      }
      case GeomAbs_Ellipse: {
        const gp_Elips ellipse = curve.Ellipse();
        centre = ellipse.Location();
        major = gp_Vec(ellipse.XAxis().Direction()) * ellipse.MajorRadius();
        minor = gp_Vec(ellipse.YAxis().Direction()) * ellipse.MinorRadius();
        break;
      }
      default:
        return false;
      }
      if (past(centre) + std::hypot(major.Dot(n), minor.Dot(n)) > kOnPlane) {
        return false;
      }
    }
    return true;
  } catch (const Standard_Failure&) {
    return false;
  }
}

} // namespace

bool same_in_order(const Shape& a, const Shape& b) {
  if (a.vertex_count() != b.vertex_count() || a.edge_count() != b.edge_count() || a.face_count() != b.face_count()) {
    return false;
  }
  // (Far under the kernel's own 1e-7: the same steps on the same parts give
  // the same numbers but for the last digits.)
  constexpr double kSame = 1.0e-9;
  const auto close = [](double x, double y) { return std::abs(x - y) <= kSame; };
  return occt_guarded([&]() -> bool {
    for (int v = 0; v < a.vertex_count(); ++v) {
      if (BRep_Tool::Pnt(a.vertex(v)).Distance(BRep_Tool::Pnt(b.vertex(v))) > kSame ||
          !close(BRep_Tool::Tolerance(a.vertex(v)), BRep_Tool::Tolerance(b.vertex(v)))) {
        return false;
      }
    }
    for (int e = 0; e < a.edge_count(); ++e) {
      const TopoDS_Edge& one = a.edge(e);
      const TopoDS_Edge& other = b.edge(e);
      if (a.edge_faces(e) != b.edge_faces(e) || a.edge_name(e) != b.edge_name(e) ||
          one.Orientation() != other.Orientation() ||
          a.vertex_index(TopExp::FirstVertex(one)) != b.vertex_index(TopExp::FirstVertex(other)) ||
          a.vertex_index(TopExp::LastVertex(one)) != b.vertex_index(TopExp::LastVertex(other)) ||
          !close(BRep_Tool::Tolerance(one), BRep_Tool::Tolerance(other)) ||
          BRep_Tool::Degenerated(one) != BRep_Tool::Degenerated(other)) {
        return false;
      }
      if (BRep_Tool::Degenerated(one)) {
        continue;
      }
      const BRepAdaptor_Curve on_one(one);
      const BRepAdaptor_Curve on_other(other);
      if (on_one.GetType() != on_other.GetType() || !close(on_one.FirstParameter(), on_other.FirstParameter()) ||
          !close(on_one.LastParameter(), on_other.LastParameter())) {
        return false;
      }
      for (const double share : {0.0, 0.25, 0.5, 0.75, 1.0}) {
        const double t = on_one.FirstParameter() + share * (on_one.LastParameter() - on_one.FirstParameter());
        if (on_one.Value(t).Distance(on_other.Value(t)) > kSame) {
          return false;
        }
      }
    }
    for (int f = 0; f < a.face_count(); ++f) {
      const TopoDS_Face& one = a.face(f);
      const TopoDS_Face& other = b.face(f);
      if (a.face_names(f) != b.face_names(f) || one.Orientation() != other.Orientation() ||
          !close(BRep_Tool::Tolerance(one), BRep_Tool::Tolerance(other))) {
        return false;
      }
      // (Its edges, in its wires' order.)
      TopExp_Explorer x(one, TopAbs_EDGE);
      TopExp_Explorer y(other, TopAbs_EDGE);
      for (; x.More() && y.More(); x.Next(), y.Next()) {
        if (a.edge_index(x.Current()) != b.edge_index(y.Current()) ||
            x.Current().Orientation() != y.Current().Orientation()) {
          return false;
        }
      }
      if (x.More() || y.More()) {
        return false;
      }
      const BRepAdaptor_Surface on_one(one, false);
      const BRepAdaptor_Surface on_other(other, false);
      if (on_one.GetType() != on_other.GetType()) {
        return false;
      }
      Box bounds{};
      Box others{};
      BRepTools::UVBounds(one, bounds[0], bounds[1], bounds[2], bounds[3]);
      BRepTools::UVBounds(other, others[0], others[1], others[2], others[3]);
      for (std::size_t i = 0; i < 4; ++i) {
        if (!close(bounds[i], others[i])) {
          return false;
        }
      }
      for (const double su : {0.0, 0.5, 1.0}) {
        for (const double sv : {0.0, 0.5, 1.0}) {
          const double u = bounds[0] + su * (bounds[1] - bounds[0]);
          const double v = bounds[2] + sv * (bounds[3] - bounds[2]);
          if (on_one.Value(u, v).Distance(on_other.Value(u, v)) > kSame) {
            return false;
          }
        }
      }
    }
    return true;
  });
}

std::optional<Cutouts> fill_overflow(const Shape& body, const std::vector<int>& owner, double contact,
                                     double steepness, bool walls_too, bool at_corners, const OverflowReach* reach,
                                     bool sectors, bool short_ends, bool past_known_empty, OverflowFound* report,
                                     OverflowParts* parts) {
  // (The cautious answer until the search has run to its end.)
  if (report != nullptr) {
    *report = OverflowFound();
  }
  // (The parts of the body cut out here, where the caller keeps none.)
  OverflowParts own_parts;
  OverflowParts& body_parts = parts != nullptr ? *parts : own_parts;
  // (Each step's seconds into `report`, also where the step ends the search:
  // the time since the last step's end goes to the step entered.)
  struct StepSeconds {
    double* into = nullptr;
    std::chrono::steady_clock::time_point from = std::chrono::steady_clock::now();
    void next(double* step) {
      const auto now = std::chrono::steady_clock::now();
      if (into != nullptr) {
        *into += std::chrono::duration<double>(now - from).count();
      }
      into = step;
      from = now;
    }
    ~StepSeconds() { next(nullptr); }
  } step_seconds;
  step_seconds.next(report != nullptr ? &report->seconds_regions : nullptr);
  // (The time since `from` into `step`, a part of the regions' time.)
  const auto spent = [](double* step, std::chrono::steady_clock::time_point from) {
    if (step != nullptr) {
      *step += std::chrono::duration<double>(std::chrono::steady_clock::now() - from).count();
    }
  };
  if (!(contact > 0.0) || !(steepness > 0.0)) {
    return std::nullopt;
  }
  throw_if_cancelled();
  return occt_guarded([&]() -> std::optional<Cutouts> {
    const TopoDS_Shape& solid = body.occt();
    const double tolerance = std::max(1.0e-6, 2.0 * BRep_Tool::MaxTolerance(solid, TopAbs_VERTEX));
    // The selected edges, their vertices and their faces.
    BRep_Builder builder;
    TopoDS_Compound edges;
    builder.MakeCompound(edges);
    ShapeSet selected;
    ShapeSet corners;
    std::vector<int> spine;
    const EdgeFaces edge_faces(body);
    for (int e = 0; e < body.edge_count(); ++e) {
      if (owner[static_cast<std::size_t>(e)] < 0) {
        continue;
      }
      builder.Add(edges, body.edge(e));
      selected.Add(body.edge(e));
      for (TopExp_Explorer vx(body.edge(e), TopAbs_VERTEX); vx.More(); vx.Next()) {
        corners.Add(vx.Current());
      }
      for (const int f : edge_faces.at(e)) {
        if (std::find(spine.begin(), spine.end(), f) == spine.end()) {
          spine.push_back(f);
        }
      }
    }
    if (spine.empty()) {
      return std::nullopt;
    }
    // The faces at the ends of the chains (at a vertex of one selected edge,
    // beside that edge's own faces), each with a point of that edge: the
    // regions are looked for on that point's side of them.
    NCollection_IndexedDataMap<TopoDS_Shape, ShapeList, TopTools_ShapeMapHasher> edges_at, faces_at;
    TopExp::MapShapesAndUniqueAncestors(solid, TopAbs_VERTEX, TopAbs_EDGE, edges_at);
    TopExp::MapShapesAndUniqueAncestors(solid, TopAbs_VERTEX, TopAbs_FACE, faces_at);
    std::vector<std::pair<int, gp_Pnt>> ends;
    // (The selected edge of each of `ends`, by index in `body`, and the
    // vertex the chain ends at.)
    std::vector<int> end_edges;
    std::vector<TopoDS_Vertex> end_vertices;
    std::vector<int> end_faces;
    for (int e = 0; e < body.edge_count(); ++e) {
      if (owner[static_cast<std::size_t>(e)] < 0) {
        continue;
      }
      const TopoDS_Edge& edge = TopoDS::Edge(body.edge(e));
      const TopoDS_Vertex first = TopExp::FirstVertex(edge);
      const TopoDS_Vertex last = TopExp::LastVertex(edge);
      if (first.IsNull() || last.IsNull() || first.IsSame(last)) {
        continue;
      }
      const BRepAdaptor_Curve curve(edge);
      const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
      const std::vector<int> own = edge_faces.at(e);
      for (const TopoDS_Vertex& vertex : {first, last}) {
        if (!edges_at.Contains(vertex) || !faces_at.Contains(vertex)) {
          continue;
        }
        int chained = 0;
        for (const TopoDS_Shape& other : edges_at.FindFromKey(vertex)) {
          chained += selected.Contains(other) ? 1 : 0;
        }
        if (chained != 1) {
          continue;
        }
        for (const TopoDS_Shape& face : faces_at.FindFromKey(vertex)) {
          const int f = body.face_index(face);
          if (f < 0 || std::find(own.begin(), own.end(), f) != own.end()) {
            continue;
          }
          ends.emplace_back(f, middle);
          end_edges.push_back(e);
          end_vertices.push_back(vertex);
          if (std::find(end_faces.begin(), end_faces.end(), f) == end_faces.end()) {
            end_faces.push_back(f);
          }
        }
      }
    }
    // (Measured once for all the tries of a body, mitcad#6440: a modelled
    // thread's faces take their time.)
    if (!body_parts.body_volume) {
      body_parts.body_volume = absolute_volume_of(solid);
    }
    const double body_volume = *body_parts.body_volume;
    if (body_parts.face_boxes.empty()) {
      for (int f = 0; f < body.face_count(); ++f) {
        body_parts.face_boxes.push_back(grown(bounds_of(body.face(f)), tolerance));
      }
    }
    const std::vector<Box>& face_boxes = body_parts.face_boxes;
    ShapeList fills, removes;
    // (Whether a region past a pointed end is among them, mitcad#4124.)
    bool past_pointed_ends = false;
    // (The flats at the ends of the faces' own stretches, mitcad#6450.)
    std::vector<Cutouts::Flat> flats;
    // (Points no result may hold, Cutouts::open_space, mitcad#7517.)
    std::vector<gp_Pnt> open_space;
    TopoDS_Compound recut, rejoin;
    builder.MakeCompound(recut);
    builder.MakeCompound(rejoin);
    std::vector<int> walls;
    // (The regions taken, each with the face it was found past, for the
    // walls above: the faces of the body they meet, looked for only where
    // the body filled is not refused before they are needed, mitcad#6440.)
    std::vector<std::pair<TopoDS_Shape, int>> taken_regions;
    std::vector<Cutouts::Wall> rising;
    // (At corners, each selected edge of a face on its own, with the points
    // where the regions met other selected edges' ends.)
    std::vector<gp_Pnt> loose;
    // (Whether any face has its own part of the chain, `sectors`.)
    bool any_sector = false;
    // (What the search found, for `found`: whether a face counted, narrow
    // or ending on rims; whether one counted as narrow; whether the spaces
    // past the far edges gave a region or a corner point, mitcad#4855.)
    bool any_face = false;
    bool any_narrow = false;
    bool past_touched = false;
    // (Whether the search for the walls took anything: a wall, or a point
    // where a wall's region touched the selected edges' vertices,
    // mitcad#5445.)
    bool wall_taken = false;
    std::vector<std::pair<int, TopoDS_Shape>> groups;
    for (const int n : spine) {
      if (!at_corners) {
        groups.emplace_back(n, TopoDS_Shape());
        continue;
      }
      for (TopExp_Explorer ex(body.face(n), TopAbs_EDGE); ex.More(); ex.Next()) {
        if (selected.Contains(ex.Current())) {
          groups.emplace_back(n, ex.Current());
        }
      }
    }
    for (const std::pair<int, TopoDS_Shape>& group : groups) {
      const int n = group.first;
      const TopoDS_Shape& single = group.second;
      const TopoDS_Face& face = body.face(n);
      // The face's selected edges, and its rims: its other edges but those
      // that meet them (at corners: the edge, and the face's other edges but
      // the selected ones and those meeting the edge).
      // (In the edge's own order too: the set's is by address, another in each
      // copy of the body, mitcad#6440.)
      ShapeSet ends_of_single;
      std::vector<TopoDS_Shape> ends_in_order;
      if (!single.IsNull()) {
        for (TopExp_Explorer vx(single, TopAbs_VERTEX); vx.More(); vx.Next()) {
          if (!ends_of_single.Contains(vx.Current())) {
            ends_of_single.Add(vx.Current());
            ends_in_order.push_back(vx.Current());
          }
        }
      }
      // A rim may meet them where the face ends in a point between a
      // selected edge and the rim (ends_in_point, mitcad#1783: a circular
      // segment beside a chord whose ends lie on the arc), the regions past
      // it then touching the selected edges at those points (`tips`) only.
      TopoDS_Compound own, rims;
      builder.MakeCompound(own);
      builder.MakeCompound(rims);
      bool any_rim = false;
      std::vector<gp_Pnt> tips;
      // (The rims the face ends in a point with at the selected edges' ends.)
      ShapeSet pointed_rims;
      // (The face's edges that meet none of them: its far edges.)
      std::vector<TopoDS_Shape> apart;
      for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
        if (selected.Contains(ex.Current())) {
          if (single.IsNull() || single.IsSame(ex.Current())) {
            builder.Add(own, ex.Current());
          }
          continue;
        }
        if (BRep_Tool::Degenerated(TopoDS::Edge(ex.Current()))) {
          continue;
        }
        bool meets = false;
        bool pointed = true;
        std::vector<gp_Pnt> at;
        for (TopExp_Explorer vx(ex.Current(), TopAbs_VERTEX); vx.More(); vx.Next()) {
          const bool corner =
              single.IsNull() ? corners.Contains(vx.Current()) : ends_of_single.Contains(vx.Current());
          if (!corner) {
            continue;
          }
          meets = true;
          const TopoDS_Vertex& v = TopoDS::Vertex(vx.Current());
          if (ends_in_point(face, TopoDS::Edge(ex.Current()), v, selected)) {
            at.push_back(BRep_Tool::Pnt(v));
          } else {
            pointed = false;
          }
        }
        if (!meets || pointed) {
          builder.Add(rims, ex.Current());
          any_rim = true;
          tips.insert(tips.end(), at.begin(), at.end());
        }
        if (meets && pointed) {
          pointed_rims.Add(ex.Current());
        }
        if (!meets) {
          apart.push_back(ex.Current());
        }
      }
      // (Only where the dressup reaches no far edge of the face, one that
      // does not meet the chain: the face narrow only because it ends in
      // points at the chain's ends, a tooth's tip. A dressup that runs past
      // a far edge onto the face beyond, an edge ending on an oblique face
      // (geometry.dressup_consumes_face's third chain past the next face),
      // is the other tries' case, mitcad#4124.)
      if (!pointed_rims.IsEmpty() && !apart.empty()) {
        // (Told without the whole distance to each far edge, mitcad#6377.)
        const Proximity own_near(own);
        if (std::any_of(apart.begin(), apart.end(), [&](const TopoDS_Shape& rim) {
              return within_distance(Proximity(rim), own_near, contact + tolerance);
            })) {
          pointed_rims.Clear();
        }
      }
      // The rims a chain of the face's selected edges ends on (GitHub #353:
      // a rounding of the edges round a side face, as large as the face is
      // high and deep, its chains ending on the face's bottom and back
      // edges): a far edge of the face that meets a chain's end, the face
      // at that end being the face beyond the rim. The space past them is
      // looked for last (`past_ends`), on the far side of those faces and on
      // the face's side of the ending edges' other faces, the chains' other
      // ends held as before; the regions touch the chains there only.
      TopoDS_Compound end_rims;
      builder.MakeCompound(end_rims);
      bool any_end_rim = false;
      bool pointed_end_rims = false;
      std::vector<std::size_t> on_rim;
      std::vector<gp_Pnt> end_tips;
      if (single.IsNull()) {
        for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
          const int rim = body.edge_index(ex.Current());
          if (rim < 0 || selected.Contains(ex.Current()) || BRep_Tool::Degenerated(TopoDS::Edge(ex.Current()))) {
            continue;
          }
          const std::vector<int> beyond = edge_faces.at(rim);
          bool taken = false;
          std::vector<std::size_t> ending;
          for (std::size_t k = 0; k < ends.size(); ++k) {
            const std::vector<int> along = edge_faces.at(end_edges[k]);
            if (ends[k].first == n || std::find(beyond.begin(), beyond.end(), ends[k].first) == beyond.end() ||
                std::find(along.begin(), along.end(), n) == along.end()) {
              continue;
            }
            bool at_rim = false;
            for (TopExp_Explorer vx(ex.Current(), TopAbs_VERTEX); vx.More() && !at_rim; vx.Next()) {
              at_rim = vx.Current().IsSame(end_vertices[k]);
            }
            if (!at_rim) {
              continue;
            }
            taken = true;
            ending.push_back(k);
          }
          if (!taken) {
            continue;
          }
          // (A far edge of the face for another of its selected edges, one
          // that does not meet it, within the dressup's reach: not only an
          // edge across the face at the chain's end.)
          bool far_for_another = false;
          for (TopExp_Explorer other(own, TopAbs_EDGE); other.More() && !far_for_another; other.Next()) {
            bool meets = false;
            for (TopExp_Explorer vx(other.Current(), TopAbs_VERTEX); vx.More() && !meets; vx.Next()) {
              for (TopExp_Explorer wx(ex.Current(), TopAbs_VERTEX); wx.More() && !meets; wx.Next()) {
                meets = vx.Current().IsSame(wx.Current());
              }
            }
            far_for_another = !meets && within_distance(ex.Current(), other.Current(), contact + tolerance);
          }
          // (Or a rim the face ends in a point with at the chain's end,
          // ends_in_point, on the face at that end (mitcad#4124: a tooth's
          // tip cut by a slanted facet, the facet and the tooth's top
          // narrowing to the edge between them, each ending on a side of the
          // tooth; the space past those sides is where the rounding runs on
          // before the sides cut it). Such a rounding runs on along the
          // edge past its end, as far as the oblique side lets it: the space
          // past the rim is looked for as far out as a wall's.)
          const bool pointed_end = !far_for_another && pointed_rims.Contains(ex.Current());
          if (taken && (far_for_another || pointed_end)) {
            pointed_end_rims = pointed_end_rims || pointed_end;
            builder.Add(end_rims, ex.Current());
            any_end_rim = true;
            for (const std::size_t k : ending) {
              if (std::find(on_rim.begin(), on_rim.end(), k) == on_rim.end()) {
                on_rim.push_back(k);
                end_tips.push_back(BRep_Tool::Pnt(end_vertices[k]));
              }
            }
          }
        }
      }
      // How far the dressup reaches along this face (`reach`: by edge, a
      // two-distance or distance-and-angle chamfer's leg on it, mitcad#1819;
      // else `contact` on every face): a face narrower than the dressup's
      // longer leg but not than its leg on that face is no narrow face.
      // (Only which faces are narrow: the regions are looked for within the
      // dressup's whole reach, `contact`, as its longer leg runs on along
      // the other face and its bevel past the narrow face's far edge there.)
      double reach_n = contact;
      if (reach != nullptr && *reach) {
        reach_n = 0.0;
        for (TopExp_Explorer ex(own, TopAbs_EDGE); ex.More(); ex.Next()) {
          const int e = body.edge_index(ex.Current());
          if (e >= 0 && owner[static_cast<std::size_t>(e)] >= 0) {
            reach_n = std::max(reach_n, (*reach)(body, owner[static_cast<std::size_t>(e)], e, n));
          }
        }
      }
      // (Across the face: not a far edge on the other side of a wall or a
      // hole of the face, mitcad#1926.)
      const bool narrow = any_rim && reach_n > 0.0 && face_reached_across(face, rims, own, reach_n, tolerance);
      const bool ends_on_rims =
          any_end_rim && reach_n > 0.0 && within_distance(end_rims, own, reach_n + tolerance);
      if (!narrow && !ends_on_rims) {
        continue;
      }
      any_face = true;
      any_narrow = any_narrow || narrow;
      // (The rims and their ends' points as the space past the ends' rims
      // takes them.)
      TopoDS_Compound all_rims;
      builder.MakeCompound(all_rims);
      for (const TopoDS_Compound* some : {&rims, &end_rims}) {
        for (TopoDS_Iterator it(*some); it.More(); it.Next()) {
          builder.Add(all_rims, it.Value());
        }
      }
      std::vector<gp_Pnt> all_tips = tips;
      all_tips.insert(all_tips.end(), end_tips.begin(), end_tips.end());
      // With `sectors`, the regions within the face's own part of the chain
      // (mitcad#1849), in a box as large as the largest looked in; a face
      // with no corner of the chain is left to the other tries.
      std::optional<TopoDS_Shape> sector;
      if (sectors && single.IsNull()) {
        sector = sector_of(face, selected, edges_at, grown(bounds_of(own), 3.0 * contact + 2.0 * tolerance));
        any_sector = any_sector || sector.has_value();
        if (!sector) {
          continue;
        }
      }
      // The face's own stretch of a chain that goes straight on past it
      // (mitcad#5873): where the face ends in a point at a vertex of one of
      // its selected edges (ends_in_point, a far edge running into the
      // edge there) and the chain goes on from that vertex along one other
      // selected edge, not the face's, that continues the edge's direction,
      // the regions keep to the face's side of the plane square to its
      // edge there. The face's surface holds the next edge too (a pocket's
      // wall narrowing to nothing where a slanted floor crosses the top,
      // the boss's wall going on below the same edge line past the
      // crossing), so that the space past the far edge, bounded by that
      // surface, ran on along the next edge and touched it all along, and
      // no region was taken. The faces at such a vertex do not clip the
      // regions at corners (the top beyond the far edge, holding the edge's
      // middle on its other side, took the whole space away).
      std::optional<TopoDS_Shape> own_stretch;
      ShapeSet stretch_ends;
      {
        ShapeSet edges_of_face;
        for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
          edges_of_face.Add(ex.Current());
        }
        // (As large as every box the regions are looked for in.)
        const Box stretch_box = grown(bounds_of(edges), 3.0 * contact + 2.0 * tolerance);
        for (TopExp_Explorer ex(own, TopAbs_EDGE); ex.More(); ex.Next()) {
          const TopoDS_Edge& mine = TopoDS::Edge(ex.Current());
          for (TopExp_Explorer vx(mine, TopAbs_VERTEX); vx.More(); vx.Next()) {
            const TopoDS_Vertex& v = TopoDS::Vertex(vx.Current());
            if (stretch_ends.Contains(v) || !edges_at.Contains(v)) {
              continue;
            }
            TopoDS_Edge next;
            int others = 0;
            for (const TopoDS_Shape& other : edges_at.FindFromKey(v)) {
              if (selected.Contains(other) && !other.IsSame(mine)) {
                ++others;
                if (!edges_of_face.Contains(other)) {
                  next = TopoDS::Edge(other);
                }
              }
            }
            if (others != 1 || next.IsNull()) {
              continue;
            }
            const std::optional<gp_Dir> t1 = leaving(mine, v);
            const std::optional<gp_Dir> t2 = leaving(next, v);
            if (!t1 || !t2 || t1->Angle(t2->Reversed()) > kTangentChainAngle) {
              continue;
            }
            // (Only where the face's surface holds the next edge: only then
            // the space past the far edge runs on along it. A rounding's face
            // beside its edge whose side edge leaves the chain a little under
            // a right angle, the chain going on along the plane the rounding
            // is tangent to, is no such face: the space past its far edge is
            // looked for as before, mitcad#6205.)
            const BRepAdaptor_Curve on_next(next);
            std::vector<gp_Pnt> along_next;
            for (const double share : {0.25, 0.5, 0.75, 1.0}) {
              const bool from_first = TopExp::FirstVertex(next).IsSame(v);
              const double at_share = from_first ? share : 1.0 - share;
              along_next.push_back(on_next.Value(on_next.FirstParameter() +
                                                 at_share * (on_next.LastParameter() - on_next.FirstParameter())));
            }
            if (!on_surface(along_next, BRep_Tool::Surface(face), tolerance)) {
              continue;
            }
            bool pointed = false;
            for (TopExp_Explorer rx(face, TopAbs_EDGE); rx.More() && !pointed; rx.Next()) {
              const TopoDS_Edge& rim = TopoDS::Edge(rx.Current());
              if (selected.Contains(rim) || BRep_Tool::Degenerated(rim)) {
                continue;
              }
              bool at_v = false;
              for (TopExp_Explorer wx(rim, TopAbs_VERTEX); wx.More() && !at_v; wx.Next()) {
                at_v = wx.Current().IsSame(v);
              }
              pointed = at_v && ends_in_point(face, rim, v, selected);
            }
            if (!pointed) {
              continue;
            }
            const gp_Pnt at = BRep_Tool::Pnt(v);
            const TopoDS_Face plane = BRepBuilderAPI_MakeFace(gp_Pln(at, *t1)).Face();
            const TopoDS_Shape half = BRepPrimAPI_MakeHalfSpace(plane, at.Translated(gp_Vec(*t1))).Solid();
            own_stretch = boolean<BRepAlgoAPI_Common>(own_stretch ? *own_stretch : solid_of(stretch_box), half);
            stretch_ends.Add(v);
            if (const std::optional<std::string> vertex = body.name_of_vertex(v)) {
              flats.push_back({gp_Pln(at, *t1), *vertex});
            }
          }
        }
      }
      // A chamfer of concave edges adds material (mitcad#1260): past a
      // convex far edge of the narrow face it would hang out over the face
      // beyond, which cuts it instead.
      bool concave = true;
      for (TopExp_Explorer ex(own, TopAbs_EDGE); ex.More() && concave; ex.Next()) {
        const int e = body.edge_index(ex.Current());
        const std::vector<int> pair = e < 0 ? std::vector<int>() : edge_faces.at(e);
        concave = pair.size() == 2 && ChFi3d::DefineConnectType(TopoDS::Edge(ex.Current()), body.face(pair[0]),
                                                                 body.face(pair[1]), 1.0e-4, false) == ChFiDS_Concave;
      }
      std::vector<int> trimmed_by;
      for (const bool protrusion : {false, true}) {
        if (protrusion && !walls_too) {
          continue;
        }
        // (The spaces past the far edges a try without walls found empty:
        // not looked for again, mitcad#4855.)
        if (!protrusion && past_known_empty) {
          continue;
        }
        // (A wall is looked for farther out: whether the chamfer comes out
        // of it again is told within that box.)
        // (At corners about all the selected edges, so that the regions of
        // the edges meeting there line up.)
        const Box near = grown(bounds_of(single.IsNull() ? TopoDS_Shape(own) : TopoDS_Shape(edges)),
                               (protrusion ? 3.0 : 1.25) * contact + tolerance);
        // A chamfer of concave edges stays on the narrow face's side of its
        // surface: under a plane only a slab a quarter of the chamfer deep
        // is filled (and cut out again with the overhang), so that the
        // regions do not reach down to faces of the body farther under it
        // (mitcad#1783: a thread under a disc, its faces split by them).
        std::optional<TopoDS_Shape> slab;
        if (concave && !protrusion && BRepAdaptor_Surface(face, false).GetType() == GeomAbs_Plane) {
          const std::pair<gp_Pnt, gp_Dir> on_face = point_and_normal(face);
          const gp_Pnt floor = on_face.first.Translated(gp_Vec(on_face.second) * (-0.25 * contact));
          const TopoDS_Face under = BRepBuilderAPI_MakeFace(gp_Pln(floor, on_face.second)).Face();
          slab = BRepPrimAPI_MakeHalfSpace(under, on_face.first.Translated(gp_Vec(on_face.second))).Solid();
        }
        // The space on the face's side looked in, made where a way below
        // first asks for it (mitcad#6557: not where the spaces are kept from
        // the try before); none where the surface has no sides.
        bool side_made = false;
        std::optional<TopoDS_Shape> side;
        const auto region_side = [&]() -> const std::optional<TopoDS_Shape>& {
          if (!side_made) {
            std::optional<TopoDS_Shape> made = kept_side(body_parts, body, n, protrusion, near);
            for (const std::optional<TopoDS_Shape>* bound : {&sector, &own_stretch, &slab}) {
              if (made && *bound) {
                made = boolean<BRepAlgoAPI_Common>(*made, **bound);
              }
            }
            side = made;
            side_made = true;
          }
          return side;
        };
        const auto clipped = [&](const std::optional<TopoDS_Shape>& clip) -> std::optional<TopoDS_Shape> {
          if (!clip || !region_side()) {
            return std::nullopt;
          }
          return boolean<BRepAlgoAPI_Common>(*region_side(), *clip);
        };
        // On the edges' side of the faces at the chains' ends too, where
        // nothing is found without that (the space past the far edge
        // running round an end to the edges).
        std::vector<std::pair<int, gp_Pnt>> clips = ends;
        if (!single.IsNull()) {
          // At corners: on the edge's side of every face at its ends but its
          // own two.
          clips.clear();
          const BRepAdaptor_Curve curve(TopoDS::Edge(single));
          const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
          const int e = body.edge_index(single);
          const std::vector<int> own_faces = e < 0 ? std::vector<int>() : edge_faces.at(e);
          for (const TopoDS_Shape& end : ends_in_order) {
            // (Not at an end the face's own stretch ends at, mitcad#5873.)
            if (!faces_at.Contains(end) || stretch_ends.Contains(end)) {
              continue;
            }
            for (const TopoDS_Shape& at : faces_at.FindFromKey(end)) {
              const int f = body.face_index(at);
              if (f >= 0 && std::find(own_faces.begin(), own_faces.end(), f) == own_faces.end()) {
                clips.emplace_back(f, middle);
              }
            }
          }
        }
        const auto sides_at = [&](const std::vector<std::pair<int, gp_Pnt>>& at) {
          return clip_sides(body_parts, body, at, n, near, tolerance);
        };
        // The tries: the regions unclipped, then clipped by the faces at
        // every chain's ends; where neither finds one, clipped by the faces
        // at each of the face's own selected edges' ends alone, near that
        // edge (GitHub #353: two chains along one narrow face, the faces at
        // their ends one plane held on opposite sides, so that the regions
        // past the face's far edge, clipped by them all, are empty).
        // (Each region is made when its try comes, mitcad#6557: a try that is
        // left out, one before it having found something, made its clips for
        // nothing. A region that gives none is no try.)
        // (`clip`: the sides that clip the face's side to the region, which
        // with the face and the box tell the region, so that one looked in
        // before is not cut out of the body again, mitcad#6440; none where
        // the region is told otherwise or there is none.)
        struct Try {
          std::function<std::optional<std::vector<int>>()> clip;
          std::function<std::optional<TopoDS_Shape>()> region;
          TopoDS_Shape near_to;
          bool by_edge;
          bool past_ends;
          // (The clip is the whole region, within a box of its own.)
          bool whole;
          // (The face's whole region: every way after it but those past the
          // chains' ends' rims looks in a part of it.)
          bool open;
        };
        std::vector<Try> tries;
        if (narrow && !single.IsNull()) {
          tries.push_back({[&]() -> std::optional<std::vector<int>> { return sides_at(clips); },
                           [&]() -> std::optional<TopoDS_Shape> {
                             const std::optional<TopoDS_Shape> by = kept_clip(body_parts, body, sides_at(clips), near);
                             return by ? clipped(by) : region_side();
                           },
                           own, false, false, false, false});
        }
        if (narrow && single.IsNull()) {
          // (The sides that clip a region, none where there are none: such a
          // try has no region.)
          const auto some_sides =
              [&](const std::vector<std::pair<int, gp_Pnt>>& at) -> std::optional<std::vector<int>> {
            std::vector<int> sides = sides_at(at);
            if (sides.empty()) {
              return std::nullopt;
            }
            return sides;
          };
          tries.push_back({[]() -> std::optional<std::vector<int>> { return std::vector<int>(); },
                           [&]() -> std::optional<TopoDS_Shape> { return region_side(); }, own, false, false, false,
                           true});
          tries.push_back({[&, some_sides] { return some_sides(clips); },
                           [&] { return clipped(kept_clip(body_parts, body, sides_at(clips), near)); }, own, false,
                           false, false, false});
          for (TopExp_Explorer ex(own, TopAbs_EDGE); ex.More(); ex.Next()) {
            const int e = body.edge_index(ex.Current());
            std::vector<std::pair<int, gp_Pnt>> at_its_ends;
            for (std::size_t k = 0; k < ends.size(); ++k) {
              if (end_edges[k] == e && ends[k].first != n) {
                at_its_ends.push_back(ends[k]);
              }
            }
            if (!at_its_ends.empty()) {
              tries.push_back({[some_sides, at_its_ends] { return some_sides(at_its_ends); },
                               [&, at_its_ends] {
                                 return clipped(kept_clip(body_parts, body, sides_at(at_its_ends), near));
                               },
                               ex.Current(), true, false, false, false});
            }
          }
        }
        // Last, past the rims the chains end on (`end_rims`): the far side
        // of the face at each such end, on the face's side of the ending
        // edge's other faces, together; on the edges' side of the faces at
        // the other ends.
        const auto past_rims = [&]() -> std::optional<TopoDS_Shape> {
          // (Past rims the face ends in a point with: each end's part within
          // the same reach of its own end, under the face's surface, so that
          // the parts keep off the chain's other edges, mitcad#4124.)
          const double out = 1.25 * contact + tolerance;
          const gp_Pnt inside = point_and_normal(face).first;
          std::optional<TopoDS_Shape> past;
          bool sided = true;
          for (const std::size_t k : on_rim) {
            const gp_Pnt at = BRep_Tool::Pnt(end_vertices[k]);
            const gp_Pnt beyond(2.0 * at.X() - ends[k].second.X(), 2.0 * at.Y() - ends[k].second.Y(),
                                2.0 * at.Z() - ends[k].second.Z());
            const Box box = pointed_end_rims ? grown(bounds_of(end_vertices[k]), out) : near;
            std::optional<TopoDS_Shape> part =
                kept_side_holding(body_parts, body, ends[k].first, beyond, box, tolerance);
            for (const int f : edge_faces.at(end_edges[k])) {
              if (!part || f == n) {
                continue;
              }
              if (const std::optional<TopoDS_Shape> within =
                      kept_side_holding(body_parts, body, f, inside, box, tolerance)) {
                part = boolean<BRepAlgoAPI_Common>(*part, *within);
              }
            }
            if (part && pointed_end_rims) {
              std::optional<TopoDS_Shape> under = kept_side(body_parts, body, n, false, box);
              if (under && sector) {
                under = boolean<BRepAlgoAPI_Common>(*under, *sector);
              }
              sided = sided && under.has_value();
              if (under) {
                part = boolean<BRepAlgoAPI_Common>(*part, *under);
              }
              // (Only the wedge between the end edge's two faces near its
              // line, where the dressup runs on: cut square to the wedge's
              // bisector where the faces lie the reach from the edge, not the
              // space far under the faces, which fused apart from the body.)
              const std::vector<int> pair = edge_faces.at(end_edges[k]);
              if (part && !concave && pair.size() == 2 &&
                  BRepAdaptor_Surface(body.face(pair[0]), false).GetType() == GeomAbs_Plane &&
                  BRepAdaptor_Surface(body.face(pair[1]), false).GetType() == GeomAbs_Plane) {
                const gp_Vec sum = gp_Vec(point_and_normal(body.face(pair[0])).second) +
                                   gp_Vec(point_and_normal(body.face(pair[1])).second);
                if (sum.Magnitude() > 1.0e-6) {
                  const gp_Dir into(sum.Reversed());
                  const double half = std::min(1.0, 0.5 * sum.Magnitude());
                  const double depth = out * std::sqrt(std::max(0.0, 1.0 - half * half)) + tolerance;
                  const TopoDS_Face cap =
                      BRepBuilderAPI_MakeFace(gp_Pln(at.Translated(gp_Vec(into) * depth), into)).Face();
                  part = boolean<BRepAlgoAPI_Common>(*part, BRepPrimAPI_MakeHalfSpace(cap, at).Solid());
                }
                // (With `short_ends`: along the edge only as far past its end
                // as the face at the end, a plane, leaves the dressup's
                // contact lines on the two faces, `contact` from the edge (a
                // bound on how far it touches them), where the dressup run on
                // as far as the box would reach over other parts of the body.)
                const TopoDS_Face& wall = body.face(ends[k].first);
                if (part && short_ends && BRepAdaptor_Surface(wall, false).GetType() == GeomAbs_Plane &&
                    at.Distance(ends[k].second) > tolerance) {
                  const gp_Dir away(gp_Vec(ends[k].second, at));
                  const gp_Dir across = point_and_normal(wall).second;
                  double run = 0.0;
                  for (std::size_t i = 0; i < pair.size(); ++i) {
                    // (Into the face, square to the edge: under the other
                    // face's plane, the edge being convex.)
                    const gp_Vec other(point_and_normal(body.face(pair[1 - i])).second);
                    gp_Vec in = gp_Vec(away).Crossed(gp_Vec(point_and_normal(body.face(pair[i])).second));
                    if (in.Magnitude() <= 1.0e-9 || std::abs(gp_Vec(away).Dot(gp_Vec(across))) <= 1.0e-9) {
                      continue;
                    }
                    in.Normalize();
                    if (in.Dot(other) > 0.0) {
                      in.Reverse();
                    }
                    run = std::max(run, -contact * in.Dot(gp_Vec(across)) / gp_Vec(away).Dot(gp_Vec(across)));
                  }
                  const double length = run + 10.0 * tolerance;
                  const TopoDS_Face stop =
                      BRepBuilderAPI_MakeFace(gp_Pln(at.Translated(gp_Vec(away) * length), away)).Face();
                  part = boolean<BRepAlgoAPI_Common>(*part, BRepPrimAPI_MakeHalfSpace(stop, at).Solid());
                }
              }
              // (On the edges' side of the faces at the other chain ends
              // within its box only: not of a chain elsewhere on the face,
              // another tooth's sides.)
              for (std::size_t j = 0; j < ends.size() && part; ++j) {
                if (ends[j].first == n || std::find(on_rim.begin(), on_rim.end(), j) != on_rim.end() ||
                    empty(meet(box, grown(bounds_of(end_vertices[j]), tolerance)))) {
                  continue;
                }
                if (const std::optional<TopoDS_Shape> at_end =
                        kept_side_holding(body_parts, body, ends[j].first, ends[j].second, box, tolerance)) {
                  part = boolean<BRepAlgoAPI_Common>(*part, *at_end);
                }
              }
            }
            if (part) {
              past = past ? boolean<BRepAlgoAPI_Fuse>(*past, *part) : *part;
            }
          }
          for (std::size_t k = 0; k < ends.size() && past && !pointed_end_rims; ++k) {
            if (ends[k].first == n || std::find(on_rim.begin(), on_rim.end(), k) != on_rim.end()) {
              continue;
            }
            if (const std::optional<TopoDS_Shape> at_end =
                    kept_side_holding(body_parts, body, ends[k].first, ends[k].second, near, tolerance)) {
              past = boolean<BRepAlgoAPI_Common>(*past, *at_end);
            }
          }
          if (!past || !sided) {
            return std::nullopt;
          }
          return pointed_end_rims ? past : clipped(past);
        };
        if (ends_on_rims && !protrusion) {
          // (Past rims the face ends in a point with, first: that space is
          // where the dressup runs on past the chain's ends, mitcad#4124.)
          if (pointed_end_rims) {
            tries.insert(tries.begin(), Try{nullptr, past_rims, own, false, true, true, false});
          } else {
            tries.push_back({nullptr, past_rims, own, false, true, false, false});
          }
        }
        // Past the far edges alone, where a chain of convex edges ends at a
        // vertex its own two faces run on past, no other face meeting there
        // (mitcad#8019: a flat face beside a ruled one that falls away, the
        // edge split half a millimetre short of the wall both end at). No
        // face clips the space at such an end, so the space under the face's
        // surface ran on from the far edge's wall round over the edge's other
        // face, which falls away from that surface, touched the selected edge
        // all along and was left out in every try above. Here it is bounded by
        // the walls themselves: the outer sides of the faces beyond the
        // convex far edges within the dressup's reach, together.
        const auto past_walls = [&]() -> std::optional<TopoDS_Shape> {
          std::optional<TopoDS_Shape> past;
          std::vector<int> beyond;
          for (TopExp_Explorer rx(rims, TopAbs_EDGE); rx.More(); rx.Next()) {
            const TopoDS_Edge& rim = TopoDS::Edge(rx.Current());
            const int r = body.edge_index(rim);
            if (r < 0 || !within_distance(rim, own, contact + tolerance)) {
              continue;
            }
            for (const int b : edge_faces.at(r)) {
              if (b == n || std::find(beyond.begin(), beyond.end(), b) != beyond.end() ||
                  ChFi3d::DefineConnectType(rim, face, body.face(b), 1.0e-4, false) != ChFiDS_Convex) {
                continue;
              }
              beyond.push_back(b);
              if (const std::optional<TopoDS_Shape> outer = kept_side(body_parts, body, b, true, near)) {
                past = past ? boolean<BRepAlgoAPI_Fuse>(*past, *outer) : *outer;
              }
            }
          }
          return clipped(past);
        };
        if (narrow && !protrusion && !concave && single.IsNull()) {
          // (Whether one of the face's selected edges ends so.)
          bool runs_on = false;
          for (TopExp_Explorer ex(own, TopAbs_EDGE); ex.More() && !runs_on; ex.Next()) {
            const int e = body.edge_index(ex.Current());
            const TopoDS_Vertex first = TopExp::FirstVertex(TopoDS::Edge(ex.Current()));
            const TopoDS_Vertex last = TopExp::LastVertex(TopoDS::Edge(ex.Current()));
            if (e < 0 || first.IsNull() || last.IsNull() || first.IsSame(last)) {
              continue;
            }
            const std::vector<int> pair = edge_faces.at(e);
            for (const TopoDS_Vertex& v : {first, last}) {
              if (!edges_at.Contains(v) || !faces_at.Contains(v)) {
                continue;
              }
              int chained = 0;
              for (const TopoDS_Shape& other : edges_at.FindFromKey(v)) {
                chained += selected.Contains(other) ? 1 : 0;
              }
              bool own_faces_only = chained == 1;
              for (const TopoDS_Shape& at : faces_at.FindFromKey(v)) {
                own_faces_only =
                    own_faces_only && std::find(pair.begin(), pair.end(), body.face_index(at)) != pair.end();
              }
              runs_on = runs_on || own_faces_only;
            }
          }
          if (runs_on) {
            tries.push_back({nullptr, past_walls, own, false, false, false, false});
          }
        }
        // The body within a box round `near` (mitcad#4396): every region
        // tried below lies within `near` (side_of and side_holding keep to
        // their box; the boxes past the rims hold ends of the face's own
        // edges, `out` from them, as `near` does), so the space it leaves of
        // a region, or its common with one, is that of this part of the
        // body. The geometry kernel sets the part up once for all the tries;
        // the whole body it set up again for each (a box's floor, its 900
        // faces 400 of them a dozen modelled threads', for each region past
        // each of twelve ribs' tops rounded against the walls: a third of
        // a rounding's 55 s). Where the part cannot be cut out, the whole body.
        // The part is kept for the other faces and edges looked for in the
        // same box and for the next tries (OverflowParts, mitcad#4855), and
        // for a wall it reaches as far as the wall can be continued under the
        // face (its `depth` below), so that this takes the part too. (Cut out
        // on a copy: the part outlives this try's body.)
        const double deepest = protrusion ? 1.5 * steepness * contact : 0.0;
        const Box part_box = grown(near, std::max(1.0, 0.01 * diagonal(near)) + deepest + 30.0 * tolerance);
        std::optional<std::size_t> near_part;
        const auto body_near = [&]() -> const TopoDS_Shape& {
          if (!near_part) {
            ++body_parts.asked;
            for (std::size_t i = 0; i < body_parts.parts.size() && !near_part; ++i) {
              if (holds_box(body_parts.parts[i].within, part_box)) {
                near_part = i;
                ++body_parts.kept;
              }
            }
          }
          if (!near_part) {
            // (A box that holds the whole body, as a rounding about as large as
            // the body has it, takes nothing off it: no boolean, mitcad#7571.)
            const bool whole = std::all_of(face_boxes.begin(), face_boxes.end(),
                                           [&](const Box& face_box) { return holds_box(part_box, face_box); });
            TopoDS_Shape part;
            try {
              OCC_CATCH_SIGNALS
              const TopoDS_Shape cut = whole ? solid : boolean<BRepAlgoAPI_Common>(solid, solid_of(part_box));
              part = BRepBuilderAPI_Copy(cut).Shape();
            } catch (const Standard_Failure&) {
              part = solid;
            }
            near_part = body_parts.parts.size();
            body_parts.parts.push_back({part_box, part});
          }
          return body_parts.parts[*near_part].part;
        };
        // (No wall rises past a plane the whole body near by lies under: the
        // walls are the body's parts past it within `near`, which that part
        // holds, mitcad#6557.)
        if (protrusion && narrow && wholly_under(body_near(), face)) {
          if (report != nullptr) {
            ++report->walls_left_out;
          }
          continue;
        }
        // (Whether the face's whole region held nothing within reach: none of
        // its spaces or walls, a clipped region's being parts of them, lies at
        // the far edges and near the selected ones, mitcad#6557. Only what
        // touches the edges elsewhere can be mended by a clip.)
        bool open_out_of_reach = false;
        bool any = false;
        bool any_together = false;
        // (The selected edge looked at alone, for the spaces kept.)
        const int single_edge = single.IsNull() ? -1 : body.edge_index(single);
        for (std::size_t way = 0; way < tries.size(); ++way) {
          const Try& attempt = tries[way];
          if (attempt.by_edge ? any_together : any) {
            continue;
          }
          if (open_out_of_reach && !attempt.past_ends) {
            if (report != nullptr) {
              ++report->clips_left_out;
            }
            continue;
          }
          const TopoDS_Compound& rims_here = attempt.past_ends ? all_rims : rims;
          const std::vector<gp_Pnt>& tips_here = attempt.past_ends ? all_tips : tips;
          // (The spaces past the far edges as the try before found them on
          // this body, where it looked the same way: OverflowParts::Spaces,
          // mitcad#6557. They are only measured and copied below.)
          std::optional<TopoDS_Shape> candidates;
          // (The region they come from among those kept, for the walls'
          // continuations.)
          std::optional<std::size_t> region_at;
          const bool keeps = !protrusion && (single.IsNull() || single_edge >= 0);
          bool known = false;
          if (keeps) {
            ++body_parts.spaces_asked;
            for (const OverflowParts::Spaces& before : body_parts.spaces) {
              if (before.face == n && before.edge == single_edge && before.sectors == sectors &&
                  before.short_ends == short_ends && before.contact == contact && before.way == way) {
                ++body_parts.spaces_kept;
                candidates = before.found;
                known = true;
                break;
              }
            }
          }
          if (!known) {
            // (The same region looked in before, for another edge or by the
            // try before: the face's side in the same box clipped by the same
            // sides, in whichever order, OverflowParts::Region, mitcad#6440.
            // A sector or the face's own stretch bounds a region of its own.)
            std::optional<std::vector<int>> clip;
            if (attempt.clip && !sector && !own_stretch) {
              const StepTime sides_time(report != nullptr ? &report->seconds_sides_told : nullptr);
              clip = attempt.clip();
            }
            if (clip) {
              std::sort(clip->begin(), clip->end());
              clip->erase(std::unique(clip->begin(), clip->end()), clip->end());
            }
            if (clip) {
              ++body_parts.regions_asked;
              for (std::size_t i = 0; i < body_parts.regions.size(); ++i) {
                const OverflowParts::Region& region = body_parts.regions[i];
                if (region.face == n && region.wall == protrusion && region.slab == slab.has_value() &&
                    region.contact == contact && region.within == near && region.sides == *clip) {
                  region_at = i;
                  ++body_parts.regions_kept;
                  break;
                }
              }
            }
            const auto cut_from = std::chrono::steady_clock::now();
            if (region_at) {
              candidates = body_parts.regions[*region_at].found;
            } else if (const std::optional<TopoDS_Shape> region = attempt.region()) {
              candidates = protrusion ? boolean<BRepAlgoAPI_Common>(*region, body_near())
                                      : boolean<BRepAlgoAPI_Cut>(*region, body_near());
            }
            spent(report != nullptr ? &report->seconds_regions_cut : nullptr, cut_from);
            if (clip && !region_at) {
              region_at = body_parts.regions.size();
              body_parts.regions.push_back({n, protrusion, slab.has_value(), contact, near, *clip, candidates, {}});
            }
            if (keeps) {
              body_parts.spaces.push_back({n, single_edge, sectors, short_ends, contact, way, candidates});
            }
          }
          if (!candidates) {
            continue;
          }
          int looked_at = 0;
          int out_of_reach = 0;
          int candidate_number = -1;
          // (What each candidate is measured against, taken apart once for
          // them all, mitcad#7571.)
          std::optional<Proximity> rims_near;
          std::optional<Proximity> selected_near;
          const auto wall_dropped = [&](const std::string& why, const TopoDS_Shape& operands) {
            if (protrusion && report != nullptr) {
              report->walls_dropped.push_back({n, way, candidate_number, why, operands});
            }
          };
          for (TopExp_Explorer cx(*candidates, TopAbs_SOLID); cx.More(); cx.Next()) {
            ++looked_at;
            ++candidate_number;
            TopoDS_Shape operands;
            std::string in_turn;
            try {
              OCC_CATCH_SIGNALS
              // Past a far edge of the face, near the edges, not at them.
              // (At corners it may touch the other selected edges' ends.)
              std::optional<StepTime> near_time;
              near_time.emplace(report != nullptr ? &report->seconds_near : nullptr);
              if (!rims_near) {
                rims_near.emplace(rims_here);
              }
              if (!selected_near) {
                selected_near.emplace(attempt.near_to);
              }
              const Proximity candidate(cx.Current());
              if (!within_distance(candidate, *rims_near, tolerance) ||
                  !within_distance(candidate, *selected_near, contact + tolerance)) {
                ++out_of_reach;
                continue;
              }
              if (!touches_only_at(cx.Current(), candidate, single.IsNull() ? TopoDS_Shape(edges) : single, tips_here,
                                   tolerance)) {
                wall_dropped("touches the edges", operands);
                continue;
              }
              // (By edge: a region another edge's try found already.)
              if (attempt.by_edge && overlaps_any(cx.Current(), protrusion ? removes : fills, tolerance)) {
                continue;
              }
              if (!single.IsNull()) {
                for (TopExp_Explorer vx(edges, TopAbs_VERTEX); vx.More(); vx.Next()) {
                  if (within_distance(candidate, Proximity(vx.Current()), tolerance)) {
                    loose.push_back(BRep_Tool::Pnt(TopoDS::Vertex(vx.Current())));
                    past_touched = past_touched || !protrusion;
                    wall_taken = wall_taken || protrusion;
                  }
                }
              }
              near_time.reset();
              const TopoDS_Shape found = BRepBuilderAPI_Copy(cx.Current()).Shape();
              if (absolute_volume_of(found) <= 1.0e-9 * std::max(1.0, body_volume)) {
                continue;
              }
              if (protrusion) {
                // (How deep the chamfer can go under the face's surface past
                // its far edge: its legs' ratio times how far its contact
                // reaches past the wall, and half again.)
                // (Also of a wall that cannot be continued, mitcad#7571.)
                const StepTime continued_time(report != nullptr ? &report->seconds_walls_continued : nullptr);
                const double past = std::max(0.0, contact - distance(found, own));
                const double depth = 1.5 * steepness * past + 10.0 * tolerance;
                Cutouts::Wall wall;
                wall.solid = found;
                wall.face = n;
                wall.within = near;
                wall.whole = sector.has_value();
                // (The same wall continued as deep before, by the try before
                // or another edge: taken as it was, mitcad#6440.)
                if (region_at) {
                  ++body_parts.continued_asked;
                  for (const OverflowParts::Continued& before : body_parts.regions[*region_at].continued) {
                    if (before.solid == candidate_number && before.depth == depth) {
                      wall.continued = BRepBuilderAPI_Copy(before.shape).Shape();
                      ++body_parts.continued_kept;
                      break;
                    }
                  }
                }
                if (wall.continued.IsNull()) {
                  // (Within the body's part near by, which holds all the
                  // continuation can take: the whole body, a thread's turns
                  // among its faces, was set up twice for each wall,
                  // mitcad#4855.)
                  const TopoDS_Shape& part = body_near();
                  const TopoDS_Shape& under =
                      holds_box(body_parts.parts[*near_part].within, grown(bounds_of(found), depth + 20.0 * tolerance))
                          ? part
                          : solid;
                  wall.continued = boolean<BRepAlgoAPI_Common>(
                      continued_into(found, face, under, depth, tolerance, operands, in_turn), under);
                  if (!in_turn.empty() && report != nullptr) {
                    report->walls_split_in_turn.push_back({n, way, candidate_number, in_turn, operands});
                  }
                  if (region_at && !wall.continued.IsNull()) {
                    body_parts.regions[*region_at].continued.push_back(
                        {candidate_number, depth, BRepBuilderAPI_Copy(wall.continued).Shape()});
                  }
                }
                removes.Append(found);
                rising.push_back(wall);
                wall_taken = true;
              } else {
                fills.Append(found);
                past_touched = true;
                past_pointed_ends = past_pointed_ends || attempt.whole;
                builder.Add(recut, found);
                if (concave) {
                  // (Where the face keeps to its own stretch of the chain,
                  // the overhang does too (mitcad#5873): past the vertex it
                  // ends at, the space over the face beyond ran on along the
                  // next selected edge, touched it all along and was left
                  // out, and what the rounding adds over the face beyond
                  // stayed, a flap with a flat end.)
                  std::optional<TopoDS_Shape> within = slab;
                  if (own_stretch) {
                    within = slab ? boolean<BRepAlgoAPI_Common>(*own_stretch, *slab) : *own_stretch;
                  }
                  add_overhang(body_parts, body, n, found, rims_here,
                               single.IsNull() ? TopoDS_Shape(edges) : single, tips_here, within, near, tolerance,
                               body_volume, trimmed_by, recut);
                  // (And past the far edges' ends, mitcad#7517.)
                  add_past_rim_ends(body_parts, body, n, found, rims_here, own,
                                    single.IsNull() ? TopoDS_Shape(edges) : single, tips_here, contact, near,
                                    tolerance, body_volume, recut, open_space);
                }
              }
              any = true;
              any_together = any_together || !attempt.by_edge;
              taken_regions.emplace_back(found, n);
            } catch (const Standard_Failure& failure) {
              // (A candidate the geometry kernel fails on is not taken.)
              std::string text = failure.what();
              if (!in_turn.empty() && text.find(in_turn) == std::string::npos) {
                text += " (after a split by one face after the other: " + in_turn + ")";
              }
              wall_dropped(text, operands);
            }
          }
          open_out_of_reach = open_out_of_reach || (attempt.open && out_of_reach == looked_at);
        }
      }
    }
    // The end planes carried over the narrow faces' continuations under the
    // walls taken away (carry_end_planes, mitcad#4033); not at corners or
    // within sectors.
    if (walls_too && !at_corners && !sectors && !rising.empty()) {
      try {
        OCC_CATCH_SIGNALS
        carry_end_planes(body, spine, ends, tolerance, body_volume, fills, recut, removes, rising);
      } catch (const Standard_Failure&) {
        // (Where a boolean of it fails, the walls as before.)
      }
    }
    // (The search ran to its end: what it found, mitcad#4855.)
    if (report != nullptr) {
      report->faces = any_face;
      report->narrow = any_narrow;
      report->nothing_past = !past_touched;
      report->regions = !fills.IsEmpty() || !removes.IsEmpty();
      report->searched = true;
      report->walls = walls_too && wall_taken;
    }
    if ((sectors && !any_sector) || (fills.IsEmpty() && removes.IsEmpty())) {
      return std::nullopt;
    }
    // The body with the regions past the far edges filled and the walls
    // there taken away, the pieces of the faces on one surface merged.
    step_seconds.next(report != nullptr ? &report->seconds_booleans : nullptr);
    occ::handle<BRepTools_History> history;
    TopoDS_Shape cleared = solid;
    if (!fills.IsEmpty()) {
      BRepAlgoAPI_Fuse fuse;
      cleared = boolean(cleared, fills, fuse);
      history = fuse.History();
    }
    if (!removes.IsEmpty()) {
      BRepAlgoAPI_Cut cut;
      cleared = boolean(cleared, removes, cut);
      if (history.IsNull()) {
        history = cut.History();
      } else {
        history->Merge(cut.History());
      }
    }
    // Fallen apart with a piece that cannot go back with the walls: told
    // before the faces are joined, which goes through every face of the body
    // (mitcad#4855: both tries with walls of a rounding beside a modelled
    // thread ended so). (Not past pointed ends, whose pieces of no volume
    // are dropped below.)
    step_seconds.next(report != nullptr ? &report->seconds_checked : nullptr);
    if (!past_pointed_ends && !rising.empty()) {
      const int apart = pieces_not_parted(body, owner, cleared, *history, rising, tolerance);
      if (apart > 0) {
        if (report != nullptr) {
          report->apart_pieces = apart;
          report->apart_across_face = 1;
          report->filled_solids = apart + 1;
        }
        return std::nullopt;
      }
    }
    step_seconds.next(report != nullptr ? &report->seconds_joined : nullptr);
    // The regions' walls: the body's faces each region taken meets.
    for (const auto& [region, past] : taken_regions) {
      try {
        OCC_CATCH_SIGNALS
        const Box bounds = grown(bounds_of(region), tolerance);
        const Proximity region_near(region);
        for (int f = 0; f < body.face_count(); ++f) {
          if (f == past || empty(meet(bounds, face_boxes[static_cast<std::size_t>(f)])) ||
              std::find(walls.begin(), walls.end(), f) != walls.end()) {
            continue;
          }
          if (within_distance(region_near, Proximity(body.face(f)), tolerance)) {
            walls.push_back(f);
          }
        }
      } catch (const Standard_Failure&) {
        // (The walls found before the geometry kernel failed are kept.)
      }
    }
    std::vector<int> faces = spine;
    for (const std::vector<int>* more : {&end_faces, &walls}) {
      for (const int f : *more) {
        if (std::find(faces.begin(), faces.end(), f) == faces.end()) {
          faces.push_back(f);
        }
      }
    }
    std::vector<occ::handle<Geom_Surface>> surfaces;
    for (const int f : faces) {
      surfaces.push_back(BRep_Tool::Surface(body.face(f)));
    }
    TopoDS_Shape filled = merged_on(cleared, surfaces, solid, tolerance, *history, loose);
    step_seconds.next(report != nullptr ? &report->seconds_checked : nullptr);
    // (Past pointed ends: solids of no volume the fuse leaves where regions
    // touch one another along their faces, the spaces past a tooth's two
    // sides, dropped, the one solid of volume kept, mitcad#4124.)
    if (past_pointed_ends) {
      int all = 0;
      std::vector<TopoDS_Shape> real;
      for (TopExp_Explorer ex(filled, TopAbs_SOLID); ex.More(); ex.Next()) {
        ++all;
        if (absolute_volume_of(ex.Current()) > 1.0e-9 * std::max(1.0, body_volume)) {
          real.push_back(ex.Current());
        }
      }
      if (all > 1 && real.size() == 1) {
        filled = real.front();
      }
    }
    int solids = 0;
    for (TopExp_Explorer ex(filled, TopAbs_SOLID); ex.More(); ex.Next()) {
      ++solids;
    }
    // A selected edge split or gone, told from the booleans' history before
    // the body is checked: either way nothing is returned, and the check of
    // a body with a thread's faces takes seconds (mitcad#4855: the tries
    // with walls past a thread's crest, each 5 to 7 s).
    for (int e = 0; e < body.edge_count(); ++e) {
      if (owner[static_cast<std::size_t>(e)] < 0) {
        continue;
      }
      const TopoDS_Shape& edge = body.edge(e);
      if (history->IsRemoved(edge) || history->Modified(edge).Extent() > 1) {
        if (report != nullptr) {
          report->edges_split = true;
        }
        return std::nullopt;
      }
    }
    // The body's material the walls taken away leave apart from it
    // (mitcad#5284): a wall is cut out of the body within the box it was
    // looked for in, and where the body goes on past the box's floor (a
    // base deeper than the rim under a band whose bottom edges are bevelled
    // across the strip beside the rim), what lies past that floor holds on
    // to the rest of the body only through the wall, and the cleared body
    // fell apart. Each such piece, holding no selected edge and touching a
    // wall, goes with the walls: put back whole, as it stood, with them
    // (put_walls_back), and the dressup is built on the piece holding the
    // selected edges.
    //
    // Only such pieces (mitcad#4855): each reaches past the box of a wall
    // it touches (the body going on past the floor, not a piece the cut
    // left within the space searched), and lies farther from the selected
    // edges than the dressup reaches (`contact`), so that putting it back
    // as it stood takes nothing back that the dressup takes away. A
    // rounding beside a modelled thread's flank, the thread's next turns
    // taken away as walls, left pieces of the body apart near its edges:
    // they went back whole, and the geometry kernel's rounding on the
    // piece left ran to the kernel's time limit (300 s), where the try was
    // refused in 5 s before and the rounding built a later way in 3 s.
    //
    // And only where the face a wall it touches rises from is a plane that
    // parts the two (mitcad#5988): the selected edges' piece wholly on the
    // face's material side, the piece apart wholly past the face's surface,
    // where the wall is (mitcad#5284's base under the rim, below the band's
    // bottom strip). The thread's piece passed both checks above, and the
    // rounding still ran to the time limit in the three tests of the nut
    // (each 300 s of its 400): a piece apart that is not the body going on
    // past the wall's face is not put back.
    if (solids > 1 && !rising.empty()) {
      std::vector<TopoDS_Shape> images;
      for (int e = 0; e < body.edge_count(); ++e) {
        if (owner[static_cast<std::size_t>(e)] < 0) {
          continue;
        }
        const TopoDS_Shape& edge = body.edge(e);
        const NCollection_List<TopoDS_Shape>& modified = history->Modified(edge);
        images.push_back(modified.IsEmpty() ? edge : modified.First());
      }
      TopoDS_Shape holding;
      std::vector<TopoDS_Shape> apart;
      bool split = false;
      for (TopExp_Explorer ex(filled, TopAbs_SOLID); ex.More() && !split; ex.Next()) {
        ShapeSet edges_of;
        for (TopExp_Explorer gx(ex.Current(), TopAbs_EDGE); gx.More(); gx.Next()) {
          edges_of.Add(gx.Current());
        }
        const std::size_t held = static_cast<std::size_t>(
            std::count_if(images.begin(), images.end(), [&](const TopoDS_Shape& e) { return edges_of.Contains(e); }));
        if (held == images.size() && holding.IsNull()) {
          holding = ex.Current();
        } else if (held == 0) {
          apart.push_back(ex.Current());
        } else {
          split = true; // the selected edges in more than one piece
        }
      }
      const double least = 1.0e-9 * std::max(1.0, body_volume);
      bool all_held_by_walls = !split && !holding.IsNull() && !apart.empty();
      if (report != nullptr && !split && !holding.IsNull()) {
        report->apart_pieces = static_cast<int>(apart.size());
      }
      // (The selected edges in the body filled, for the dressup's reach.)
      TopoDS_Compound held_edges;
      builder.MakeCompound(held_edges);
      for (const TopoDS_Shape& image : images) {
        builder.Add(held_edges, image);
      }
      std::optional<Proximity> edges_near;
      const Box holding_box = holding.IsNull() ? Box{} : bounds_of(holding);
      for (std::size_t i = 0; i < apart.size() && all_held_by_walls; ++i) {
        const Box piece_box = bounds_of(apart[i]);
        const Proximity piece(apart[i]);
        bool touches = false;
        bool past_box = false;
        bool past_face = false;
        for (std::size_t w = 0; w < rising.size() && !past_face; ++w) {
          if (!within_distance(piece, Proximity(rising[w].solid), tolerance)) {
            continue;
          }
          touches = true;
          const Box box = grown(rising[w].within, tolerance);
          const bool past_this_box = !(piece_box[0] >= box[0] && piece_box[1] >= box[1] && piece_box[2] >= box[2] &&
                                       piece_box[3] <= box[3] && piece_box[4] <= box[4] && piece_box[5] <= box[5]);
          past_box = past_box || past_this_box;
          // (The plane of the face this wall rises from parts the piece
          // from the selected edges' piece, mitcad#5988.)
          past_face = past_this_box && plane_parts(body, rising[w].face, holding_box, piece_box, tolerance);
        }
        if (touches && !past_box) {
          if (report != nullptr) {
            ++report->apart_within_box;
          }
          all_held_by_walls = false;
          break;
        }
        if (touches && !past_face) {
          if (report != nullptr) {
            ++report->apart_across_face;
          }
          all_held_by_walls = false;
          break;
        }
        if (touches) {
          if (!edges_near) {
            edges_near.emplace(held_edges);
          }
          if (within_distance(piece, *edges_near, contact + tolerance)) {
            if (report != nullptr) {
              ++report->apart_reached;
            }
            all_held_by_walls = false;
            break;
          }
        }
        all_held_by_walls = touches && absolute_volume_of(apart[i]) > least;
      }
      if (all_held_by_walls) {
        if (report != nullptr) {
          report->apart_taken = static_cast<int>(apart.size());
        }
        const Cutouts::Wall first = rising.front();
        for (const TopoDS_Shape& piece : apart) {
          Cutouts::Wall below;
          below.solid = BRepBuilderAPI_Copy(piece).Shape();
          below.continued = below.solid;
          below.face = first.face;
          below.within = first.within;
          below.whole = true;
          rising.push_back(below);
        }
        filled = holding;
        solids = 1;
      }
    }
    if (solids != 1 || !BRepCheck_Analyzer(filled).IsValid()) {
      // (How many solids, for the try's line in the trace, mitcad#5284.)
      if (report != nullptr) {
        report->filled_solids = solids;
      }
      return std::nullopt;
    }
    FaceNamer namer(filled);
    namer.carry(*history, body);
    namer.finish();
    Cutouts out;
    out.body = namer.shape();
    out.faces = faces;
    out.recut = recut;
    out.rejoin = rejoin;
    out.rising = rising;
    out.nearest_names = true;
    out.spine = spine;
    out.past_pointed_ends = past_pointed_ends;
    out.flats = flats;
    out.open_space = open_space;
    const Shape& m = *out.body;
    out.owner.assign(static_cast<std::size_t>(m.edge_count()), -1);
    for (int e = 0; e < body.edge_count(); ++e) {
      const int s = owner[static_cast<std::size_t>(e)];
      if (s < 0) {
        continue;
      }
      const TopoDS_Shape& edge = body.edge(e);
      const NCollection_List<TopoDS_Shape>& modified = history->Modified(edge);
      const int i = history->IsRemoved(edge) || modified.Extent() > 1
                        ? -1
                        : m.edge_index(modified.IsEmpty() ? edge : modified.First());
      if (i < 0) {
        return std::nullopt; // a selected edge split or gone
      }
      out.owner[static_cast<std::size_t>(i)] = s;
    }
    return out;
  });
}

long rim_measures() { return measured_rims.load(); }

std::string overflow_failure(const Shape& body, const std::vector<int>& owner, double contact, const char* role,
                             const OverflowReach* reach, const char* cause, const OverflowReachAt* reach_at,
                             std::string* freeform_words) {
  if (freeform_words != nullptr) {
    freeform_words->clear();
  }
  if (!(contact > 0.0)) {
    return {};
  }
  try {
    OCC_CATCH_SIGNALS
    const double tolerance = std::max(1.0e-6, 2.0 * BRep_Tool::MaxTolerance(body.occt(), TopAbs_VERTEX));
    ShapeSet selected;
    for (int e = 0; e < body.edge_count() && e < static_cast<int>(owner.size()); ++e) {
      if (owner[static_cast<std::size_t>(e)] >= 0) {
        selected.Add(body.edge(e));
      }
    }
    NCollection_IndexedDataMap<TopoDS_Shape, ShapeList, TopTools_ShapeMapHasher> edges_at;
    TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges_at);
    const EdgeFaces edge_faces(body);
    // (The faces beside the edges: a rim with one of them, at a vertex of
    // the edge, is a corner of a wall leaning along the chain, no far edge.)
    std::vector<int> spine;
    for (int e = 0; e < body.edge_count() && e < static_cast<int>(owner.size()); ++e) {
      if (owner[static_cast<std::size_t>(e)] < 0) {
        continue;
      }
      for (const int f : edge_faces.at(e)) {
        if (std::find(spine.begin(), spine.end(), f) == spine.end()) {
          spine.push_back(f);
        }
      }
    }
    std::string first;
    std::string message;
    std::vector<ErrorPlace> places;
    int more = 0;
    // (The face the words name first, and whether it narrows to nothing at
    // a vertex of its edge where the chain goes on, mitcad#5873.)
    int named_face = -1;
    bool named_narrows = false;
    for (int e = 0; e < body.edge_count() && e < static_cast<int>(owner.size()); ++e) {
      if (owner[static_cast<std::size_t>(e)] < 0) {
        continue;
      }
      ShapeSet ends;
      for (TopExp_Explorer vx(body.edge(e), TopAbs_VERTEX); vx.More(); vx.Next()) {
        ends.Add(vx.Current());
      }
      // (The edge's ends where another selected edge goes on.)
      ShapeSet chain_goes_on;
      for (ShapeSet::Iterator it(ends); it.More(); it.Next()) {
        if (!edges_at.Contains(it.Value())) {
          continue;
        }
        for (const TopoDS_Shape& other : edges_at.FindFromKey(it.Value())) {
          if (selected.Contains(other) && !other.IsSame(body.edge(e))) {
            chain_goes_on.Add(it.Value());
            break;
          }
        }
      }
      for (const int n : edge_faces.at(e)) {
        // (Whether a far edge counted below runs into the edge at an end
        // where the chain goes on, the face ending in a point there.)
        bool narrows = false;
        const double along =
            reach != nullptr && *reach ? (*reach)(body, owner[static_cast<std::size_t>(e)], e, n) : contact;
        // With `reach_at`, the reach at each place of the edge, within
        // `along` (mitcad#5447); whether it changes along the edge (the
        // place the rounding reaches past the far edge is then painted too).
        std::function<double(double)> here;
        bool varies = false;
        if (reach_at != nullptr && *reach_at) {
          const int s = owner[static_cast<std::size_t>(e)];
          here = [&body, reach_at, along, tolerance, s, e, n](double t) {
            return std::min(along, (*reach_at)(body, s, e, n, t)) - 2.0 * tolerance;
          };
          double low = along;
          double high = 0.0;
          for (int k = 0; k <= 8; ++k) {
            const double at = here(k / 8.0);
            low = std::min(low, at);
            high = std::max(high, at);
          }
          varies = high > 1.01 * low + tolerance;
        }
        std::optional<gp_Pnt> spot;
        // The face's far edges nearer the edge than the chamfer reaches
        // (not those at the edge's own ends), and the faces beyond them.
        std::vector<std::string> beyond;
        for (TopExp_Explorer ex(body.face(n), TopAbs_EDGE); ex.More(); ex.Next()) {
          const int rim = body.edge_index(ex.Current());
          if (rim < 0 || selected.Contains(ex.Current()) || BRep_Tool::Degenerated(TopoDS::Edge(ex.Current()))) {
            continue;
          }
          // (Not at the edge's own ends, but where the face ends in a point
          // there, between the edge and the rim, as fill_overflow takes it:
          // a wall whose top runs down to its foot at the chain's end,
          // mitcad#1926.)
          bool meets = false;
          for (TopExp_Explorer vx(ex.Current(), TopAbs_VERTEX); vx.More() && !meets; vx.Next()) {
            meets = ends.Contains(vx.Current()) &&
                    !ends_in_point(body.face(n), TopoDS::Edge(ex.Current()), TopoDS::Vertex(vx.Current()), selected);
          }
          for (TopExp_Explorer vx(ex.Current(), TopAbs_VERTEX); vx.More() && !meets; vx.Next()) {
            if (ends.Contains(vx.Current())) {
              for (const int f : edge_faces.at(rim)) {
                meets = meets || (f != n && std::find(spine.begin(), spine.end(), f) != spine.end());
              }
            }
          }
          // (Across the face, mitcad#1926; within the reach at its place of
          // the edge, mitcad#5447. A rim farther than `along` is told there,
          // mitcad#6377.)
          gp_Pnt at;
          if (meets ||
              !reached_across(body.face(n), ex.Current(), body.edge(e), along - 2.0 * tolerance, tolerance, here,
                              &at)) {
            continue;
          }
          for (TopExp_Explorer vx(ex.Current(), TopAbs_VERTEX); vx.More() && !narrows; vx.Next()) {
            narrows = chain_goes_on.Contains(vx.Current()) &&
                      ends_in_point(body.face(n), TopoDS::Edge(ex.Current()), TopoDS::Vertex(vx.Current()), selected);
          }
          if (!spot) {
            spot = at;
          }
          for (const int f : edge_faces.at(rim)) {
            if (f != n && !body.face_names(f).empty() &&
                std::find(beyond.begin(), beyond.end(), body.face_names(f).front()) == beyond.end()) {
              beyond.push_back(body.face_names(f).front());
            }
          }
        }
        if (beyond.empty() || body.face_names(n).empty()) {
          continue;
        }
        if (!first.empty()) {
          ++more;
          continue;
        }
        named_face = n;
        named_narrows = narrows;
        // In plain words for the person, the names for agents and their
        // places painted (mitcad#1612).
        const std::string& edge = body.edge_name(e);
        places.push_back(edge_place(edge));
        places.push_back(face_place(body.face_names(n).front()));
        // (Which face it would take away, painted, and why it cannot: the
        // faces beyond do not meet it, mitcad#1819.)
        message = std::string("the ") + role +
                  " is wider than the face beside its edge and would take that face away, but cannot meet the " +
                  (beyond.size() == 1 ? "face" : "faces") + " beyond it";
        first = std::string("the ") + role + " of " + (edge.empty() ? std::string("an unnamed edge") : "edge " + edge) +
                " is wider than face " + body.face_names(n).front() + ", which it would take away, and cannot meet " +
                (beyond.size() == 1 ? "face " : "faces ") + beyond.front();
        places.push_back(face_place(beyond.front()));
        for (std::size_t k = 1; k < beyond.size() && k < 3; ++k) {
          first += (k + 1 == beyond.size() || k == 2 ? " and " : ", ") + beyond[k];
          places.push_back(face_place(beyond[k]));
        }
        first += " beyond it";
        // (Where the reach changes along the edge, the place of the edge
        // where it reaches past the far edge, painted, mitcad#5447.)
        if (varies && spot) {
          char point[128];
          std::snprintf(point, sizeof point, " (near point (%.4g, %.4g, %.4g) of its edge)", spot->X(), spot->Y(),
                        spot->Z());
          first += point;
          places.push_back(point_place(*spot));
        }
        // The corner where it meets other bevels (a fillet's: roundings,
        // mitcad#3776), if any.
        const bool rounding = std::strcmp(role, "fillet") == 0;
        for (ShapeSet::Iterator it(ends); it.More(); it.Next()) {
          if (!edges_at.Contains(it.Value())) {
            continue;
          }
          // (A selected edge that continues this one smoothly there, end
          // to end in the same direction, is the same bevel's, no corner:
          // mitcad#4087, a line running tangentially into an arc.)
          const TopoDS_Vertex vertex_here = TopoDS::Vertex(it.Value());
          const auto past = [&](const TopoDS_Edge& edge) -> std::optional<gp_Vec> {
            TopoDS_Vertex first;
            TopoDS_Vertex last;
            TopExp::Vertices(edge, first, last);
            if (first.IsSame(last) || (!first.IsSame(vertex_here) && !last.IsSame(vertex_here))) {
              return std::nullopt;
            }
            const BRepAdaptor_Curve curve(edge);
            gp_Pnt p;
            gp_Vec d;
            curve.D1(first.IsSame(vertex_here) ? curve.FirstParameter() : curve.LastParameter(), p, d);
            if (d.Magnitude() < 1.0e-12) {
              return std::nullopt;
            }
            d.Normalize();
            return first.IsSame(vertex_here) ? -d : d;
          };
          const std::optional<gp_Vec> own_past = past(body.edge(e));
          int others = 0;
          for (const TopoDS_Shape& other : edges_at.FindFromKey(it.Value())) {
            if (!selected.Contains(other) || other.IsSame(body.edge(e))) {
              continue;
            }
            const std::optional<gp_Vec> other_past = past(TopoDS::Edge(other));
            if (own_past && other_past && own_past->Angle(-*other_past) <= kTangentChainAngle) {
              continue;
            }
            ++others;
          }
          const std::optional<std::string> vertex = body.name_of_vertex(it.Value());
          if (others >= 1 && vertex) {
            const std::string bevels =
                others == 1 ? std::string(rounding ? "rounding" : "bevel") + " of 1 more edge"
                            : std::string(rounding ? "roundings" : "bevels") + " of " + std::to_string(others) +
                                  " more edges";
            first += ", at its corner with the " + bevels + " at vertex " + *vertex;
            message += ", at its corner with the " + bevels;
            places.push_back(vertex_place(*vertex));
            break;
          }
        }
      }
    }
    if (first.empty()) {
      return first;
    }
    if (more > 0) {
      const std::string such = " (and " + std::to_string(more) + " more such " + (more == 1 ? "face" : "faces") + ")";
      first += such;
      message += such;
    }
    // (Why it cannot, mitcad#1849.) That the face is free-form only where
    // the face named is one: the cause comes where any face beside the
    // edges is free-form, and a plane beside them, named here, is no such
    // face (mitcad#5873: a drafted wall that is a plane, beside a chain
    // whose other faces are free-form roundings). Such a face that
    // narrows to nothing where the chain goes on past it is said to,
    // with the selection that takes it away whole.
    const auto with_cause = [&](const char* given) {
      std::string why = given != nullptr ? given : "";
      if (given != nullptr && named_face >= 0 && std::strcmp(given, kFreeformCause) == 0) {
        const GeomAbs_SurfaceType type = BRepAdaptor_Surface(body.face(named_face), false).GetType();
        if (type != GeomAbs_BSplineSurface && type != GeomAbs_BezierSurface) {
          const bool rounding = std::strcmp(role, "fillet") == 0;
          why = named_narrows ? std::string(": the face beside its edge narrows to nothing where the chain goes on "
                                            "past it; ") +
                                    (rounding ? "rounding" : "beveling") + " that face's far edges in the same " +
                                    role + " too can build it"
                              : std::string();
        }
      }
      return placed_error(message + why, first + why, places);
    };
    if (freeform_words != nullptr) {
      *freeform_words = with_cause(kFreeformCause);
    }
    return with_cause(cause);
  } catch (const Standard_Failure&) {
    return {};
  }
}

std::string overflow_tangent(const Shape& body, const std::vector<int>& owner,
                             const std::function<double(int, int)>& reach) {
  try {
    OCC_CATCH_SIGNALS
    const double tolerance = std::max(1.0e-6, 2.0 * BRep_Tool::MaxTolerance(body.occt(), TopAbs_VERTEX));
    // How near the contact may come to the far edge's extreme and count as
    // touching it: a tenth of a micrometre at least (a narrower strip of the
    // face would be left, mitcad#1106).
    const double touching = std::max(1.0e-4, 10.0 * tolerance);
    ShapeSet selected;
    for (int e = 0; e < body.edge_count() && e < static_cast<int>(owner.size()); ++e) {
      if (owner[static_cast<std::size_t>(e)] >= 0) {
        selected.Add(body.edge(e));
      }
    }
    const EdgeFaces edge_faces(body);
    std::vector<int> spine;
    for (int e = 0; e < body.edge_count() && e < static_cast<int>(owner.size()); ++e) {
      if (owner[static_cast<std::size_t>(e)] < 0) {
        continue;
      }
      for (const int f : edge_faces.at(e)) {
        if (std::find(spine.begin(), spine.end(), f) == spine.end()) {
          spine.push_back(f);
        }
      }
    }
    for (const int n : spine) {
      // The face's selected edges with their reach along it, their
      // vertices, and its far edges: its other edges but those meeting them.
      std::vector<std::pair<int, double>> own;
      ShapeSet ends;
      double farthest = 0.0;
      for (TopExp_Explorer ex(body.face(n), TopAbs_EDGE); ex.More(); ex.Next()) {
        const int e = body.edge_index(ex.Current());
        if (e < 0 || !selected.Contains(ex.Current()) ||
            std::any_of(own.begin(), own.end(), [&](const std::pair<int, double>& o) { return o.first == e; })) {
          continue;
        }
        const double along = reach(e, n);
        if (!(along > 0.0)) {
          continue;
        }
        own.emplace_back(e, along);
        farthest = std::max(farthest, along);
        for (TopExp_Explorer vx(ex.Current(), TopAbs_VERTEX); vx.More(); vx.Next()) {
          ends.Add(vx.Current());
        }
      }
      if (own.empty()) {
        continue;
      }
      // How far past the contact a point lies (negative: short of it): the
      // least of its distances from the edges less their reach, and the
      // edge that gives it.
      const auto past = [&](const gp_Pnt& p, int* edge) {
        const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(p).Vertex();
        double least = Precision::Infinite();
        for (const auto& [e, along] : own) {
          const double gap = distance(vertex, body.edge(e)) - along;
          if (gap < least) {
            least = gap;
            if (edge != nullptr) {
              *edge = e;
            }
          }
        }
        return least;
      };
      for (TopExp_Explorer ex(body.face(n), TopAbs_EDGE); ex.More(); ex.Next()) {
        const TopoDS_Edge& rim = TopoDS::Edge(ex.Current());
        const int r = body.edge_index(rim);
        if (r < 0 || selected.Contains(rim) || BRep_Tool::Degenerated(rim)) {
          continue;
        }
        bool meets = false;
        for (TopExp_Explorer vx(rim, TopAbs_VERTEX); vx.More() && !meets; vx.Next()) {
          meets = ends.Contains(vx.Current());
        }
        if (meets || !within_distance(rim, body.face(n), tolerance)) {
          continue;
        }
        double nearest = Precision::Infinite();
        for (const auto& [e, along] : own) {
          nearest = std::min(nearest, distance(rim, body.edge(e)) - along);
        }
        // (Wholly past the contact: no tangent.)
        if (nearest > touching) {
          continue;
        }
        // The gap along the far edge, sampled; at each of its extremes (a
        // closed edge's ends joined), the extreme found by golden sections
        // and compared with nothing.
        const BRepAdaptor_Curve curve(rim);
        const double t0 = curve.FirstParameter();
        const double t1 = curve.LastParameter();
        const bool closed = TopExp::FirstVertex(rim).IsSame(TopExp::LastVertex(rim));
        constexpr int kSamples = 64;
        std::vector<double> gaps(kSamples + 1);
        for (int k = 0; k <= kSamples; ++k) {
          gaps[static_cast<std::size_t>(k)] = past(curve.Value(t0 + (t1 - t0) * k / kSamples), nullptr);
        }
        const double step = (t1 - t0) / kSamples;
        for (int k = closed ? 0 : 1; k < kSamples; ++k) {
          const double before = gaps[static_cast<std::size_t>(k == 0 ? kSamples - 1 : k - 1)];
          const double here = gaps[static_cast<std::size_t>(k)];
          const double after = gaps[static_cast<std::size_t>(k + 1)];
          const bool highest = here >= before && here >= after;
          const bool lowest = here <= before && here <= after;
          // (Neither, or level along the edge: an edge parallel to the
          // contact, which a contact meets along its length or not at all.)
          if ((!highest && !lowest) || (here == before && here == after) || std::abs(here) > 0.25 * farthest) {
            continue;
          }
          // (A parameter of a closed edge's span before its start taken
          // round.)
          const auto at = [&](double t) {
            if (closed && t < t0) {
              t += t1 - t0;
            }
            return curve.Value(t);
          };
          const double sign = highest ? 1.0 : -1.0;
          double a = t0 + (k - 1) * step;
          double b = t0 + (k + 1) * step;
          constexpr double kGolden = 0.6180339887498949;
          double c = b - kGolden * (b - a);
          double d = a + kGolden * (b - a);
          double fc = sign * past(at(c), nullptr);
          double fd = sign * past(at(d), nullptr);
          for (int i = 0; i < 60 && b - a > 1.0e-12 * std::max(1.0, std::abs(t1 - t0)); ++i) {
            if (fc > fd) {
              b = d;
              d = c;
              fd = fc;
              c = b - kGolden * (b - a);
              fc = sign * past(at(c), nullptr);
            } else {
              a = c;
              c = d;
              fc = fd;
              d = a + kGolden * (b - a);
              fd = sign * past(at(d), nullptr);
            }
          }
          const gp_Pnt p = at(0.5 * (a + b));
          int edge = -1;
          const double extreme = past(p, &edge);
          if (std::abs(extreme) > touching || edge < 0) {
            continue;
          }
          // In plain words for the person (mitcad#1327, mitcad#1613); the
          // chamfered edge, the far edge and the point where the contact
          // touches it painted, and their names, the faces and the point
          // for agents (mitcad#1612, mitcad#1617).
          std::vector<std::string> beyond;
          for (const int f : edge_faces.at(r)) {
            if (f != n && !body.face_names(f).empty()) {
              beyond.push_back(body.face_names(f).front());
            }
          }
          const std::string& chamfered = body.edge_name(edge);
          const std::string& far_edge = body.edge_name(r);
          const std::vector<ErrorPlace> places{edge_place(chamfered), edge_place(far_edge), point_place(p)};
          char touch[96];
          std::snprintf(touch, sizeof touch, "(%.4g, %.4g, %.4g)", std::abs(p.X()) < 5.0e-5 ? 0.0 : p.X(),
                        std::abs(p.Y()) < 5.0e-5 ? 0.0 : p.Y(), std::abs(p.Z()) < 5.0e-5 ? 0.0 : p.Z());
          return placed_error(
              "the chamfer reaches exactly to the far edge of the narrow face beside its edge: its contact "
              "touches that edge in a point, and the chamfer cannot be built there as a sound solid at this "
              "size",
              "the chamfer of " + (chamfered.empty() ? std::string("an unnamed edge") : "edge " + chamfered) +
                  " reaches exactly to the far edge " + (far_edge.empty() ? std::string("(unnamed)") : far_edge) +
                  " of face " + (body.face_names(n).empty() ? std::string("?") : body.face_names(n).front()) +
                  (beyond.empty() ? std::string() : " where face " + beyond.front() + " lies beyond it") +
                  ", at " + touch +
                  ": its contact touches that edge there, so that the face would end in a point; it cannot be "
                  "built there as a sound solid at this size",
              places);
        }
      }
    }
    return {};
  } catch (const Standard_Failure&) {
    return {};
  }
}

namespace {

// How far past a narrow face's far edge a dressup may reach into a wall's
// foot and still count as meeting the wall at that edge (put_walls_back,
// mitcad#4440; the slack of a strip exactly as wide as a bevel, as
// mitcad#4420's), in millimetres.
constexpr double kMetAtFarEdge = 1.0e-3;

// How wide a part of a wall is on the narrow face's surface `surface`: the
// widest of its faces on that surface (twice its area over its boundary's
// length), the stretch of the wall's foot a dressup's surface runs over
// past the far edge; 0 where the part meets the surface only along an edge
// (mitcad#4440).
double foot_width(const TopoDS_Shape& part, const occ::handle<Geom_Surface>& surface, double tolerance) {
  double widest = 0.0;
  for (TopExp_Explorer fx(part, TopAbs_FACE); fx.More(); fx.Next()) {
    const TopoDS_Face& face = TopoDS::Face(fx.Current());
    if (!on_surface(samples(face), surface, tolerance)) {
      continue;
    }
    GProp_GProps area;
    BRepGProp::SurfaceProperties(face, area, 1.0e-9);
    double boundary = 0.0;
    for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
      if (!BRep_Tool::Degenerated(TopoDS::Edge(ex.Current()))) {
        GProp_GProps length;
        BRepGProp::LinearProperties(ex.Current(), length);
        boundary += length.Mass();
      }
    }
    if (boundary > 0.0) {
      widest = std::max(widest, 2.0 * std::abs(area.Mass()) / boundary);
    }
  }
  return widest;
}

// How much of the trimmed bevel's boundary runs against the wall. A corner
// face can be just as close as a side face at a single point, but its
// continued cone has no bearing on the wall under the rest of that side.
double wall_contact_length(const TopoDS_Face& face, const TopoDS_Shape& wall, double tolerance) {
  double total = 0.0;
  for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(ex.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (within_distance(BRepBuilderAPI_MakeVertex(middle).Vertex(), wall, tolerance)) {
      GProp_GProps length;
      BRepGProp::LinearProperties(edge, length);
      total += length.Mass();
    }
  }
  return total;
}

} // namespace

bool put_walls_back(Cutouts& cutouts, const Shape& chamfered, const std::string& generated, const Shape& input) {
  if (cutouts.rising.empty()) {
    return true;
  }
  throw_if_cancelled();
  return occt_guarded([&]() -> bool {
    const double tolerance = std::max(1.0e-6, 2.0 * BRep_Tool::MaxTolerance(input.occt(), TopAbs_VERTEX));
    std::vector<TopoDS_Face> made;
    for (int f = 0; f < chamfered.face_count(); ++f) {
      const NameList& names = chamfered.face_names(f);
      if (std::any_of(names.begin(), names.end(),
                      [&](const std::string& name) { return name.compare(0, generated.size(), generated) == 0; })) {
        made.push_back(chamfered.face(f));
      }
    }
    BRep_Builder builder;
    TopoDS_Compound rejoin;
    builder.MakeCompound(rejoin);
    for (const Cutouts::Wall& wall : cutouts.rising) {
      TopoDS_Shape back = wall.continued;
      // The chamfer's face nearest the wall, and the wall's parts on its
      // open side at the narrow face's far edge.
      const TopoDS_Face* best = nullptr;
      if (!wall.whole && !made.empty()) {
        std::vector<double> distances;
        distances.reserve(made.size());
        for (const TopoDS_Face& face : made) {
          distances.push_back(distance(face, wall.solid));
        }
        const double nearest = *std::min_element(distances.begin(), distances.end());
        double longest = -1.0;
        double best_distance = Precision::Infinite();
        for (std::size_t k = 0; k < made.size(); ++k) {
          const double d = distances[k];
          if (d >= Precision::Infinite() || d > nearest + tolerance) {
            continue;
          }
          const double contact = wall_contact_length(made[k], wall.solid, tolerance);
          if (contact > longest || (contact == longest && d < best_distance)) {
            longest = contact;
            best_distance = d;
            best = &made[k];
          }
        }
      }
      // (A wall found within its face's sector is put back whole, the face
      // beyond grown out to meet the dressup, mitcad#1849.)
      const std::optional<TopoDS_Shape> open = best != nullptr ? side_of(*best, true, wall.within) : std::nullopt;
      if (open) {
        ShapeList cut;
        bool closed = true;
        // (Whether a part on the open side touches the narrow face, cut or
        // met at its far edge only.)
        bool any_part = false;
        const occ::handle<Geom_Surface> foot = BRep_Tool::Surface(input.face(wall.face));
        const TopoDS_Shape parts = boolean<BRepAlgoAPI_Common>(wall.solid, *open);
        // (How much of the wall lies on the open side.)
        double open_volume = 0.0;
        for (TopExp_Explorer px(parts, TopAbs_SOLID); px.More(); px.Next()) {
          open_volume += std::abs(closed_volume_of(px.Current()));
        }
        for (TopExp_Explorer px(parts, TopAbs_SOLID); px.More(); px.Next()) {
          if (!within_distance(px.Current(), input.face(wall.face), tolerance)) {
            continue;
          }
          // (The chamfer comes out of the wall again only where the part
          // stays inside the box the wall was looked for in.)
          const Box b = bounds_of(px.Current());
          for (std::size_t i = 0; i < 3; ++i) {
            closed = closed && b[i] > wall.within[i] + 10.0 * tolerance &&
                     b[i + 3] < wall.within[i + 3] - 10.0 * tolerance;
          }
          any_part = true;
          // A part the dressup's surface meets only along the narrow face's
          // far edge (no wider on the face's surface than
          // kMetAtFarEdge): the dressup reaches exactly to the far edge
          // and does not run on into the wall there, so it is not cut
          // away (mitcad#4440: a band's bottom edges bevelled 0.5 across a
          // strip 0.5 wide above a rim; the bevel's plane, continued past
          // its contact, ran through the rim and out of its bottom, and
          // the rim lost a prism along the one side the nearest of the
          // bevel's faces lies on).
          if (foot_width(px.Current(), foot, tolerance) <= kMetAtFarEdge) {
            continue;
          }
          cut.Append(px.Current());
        }
        // The dressup comes out of the wall again only where its surface
        // passes through the wall: a part of the wall lies on the surface's
        // material side. A wall wholly on its open side (but for slivers
        // within a millionth of its volume) lies past the dressup, which
        // does not reach it: put back whole, continued down to the dressup,
        // which it cuts at the far edge (mitcad#4033: a ridge rounded with a
        // ball wider than both of its slopes, the rounding's contacts on the
        // slopes continued a little past their far edges, where earlier
        // roundings of the block's top edges rise above the slopes' planes;
        // the rounding's surface curves away under them past its contacts,
        // and the earlier roundings, cut away whole, were lost).
        const bool passes_through = open_volume < (1.0 - 1.0e-6) * std::abs(closed_volume_of(wall.solid));
        // (Where every such part is met at the far edge only, the wall is
        // put back as it stood, as where parts are cut: the dressup ends on
        // its foot, mitcad#4440.)
        if (any_part && closed && passes_through) {
          if (cut.IsEmpty()) {
            back = wall.solid;
          } else {
            BRepAlgoAPI_Cut operation;
            back = boolean(wall.solid, cut, operation);
          }
        }
      }
      builder.Add(rejoin, back);
    }
    cutouts.rejoin = rejoin;
    return true;
  });
}

namespace {

// The gap (mm) between a dressup and a wall beside it from which on the two
// stay apart (vertices_reaching_across): the narrowest strip an importer's
// chamfer keeps (chamfer_keeping_strips), and the distance within which its
// joins take two planar faces for one. Nearer edges meet, as before.
constexpr double kOwnGap = 1.0e-5;

// cut_out_again's booleans, on the dressup of the cleared body as given.
ShapePtr regions_put_back(const ShapePtr& rounded, const Cutouts& cutouts, const Shape& input, ShapePtr* unmerged,
                          CutAgainTimes* times) {
  throw_if_cancelled();
  // (Each step's seconds added to `times`, where given, from the last call.)
  auto step_from = std::chrono::steady_clock::now();
  const auto step_ended = [&](double CutAgainTimes::*step) {
    const auto now = std::chrono::steady_clock::now();
    if (times != nullptr) {
      times->*step += std::chrono::duration<double>(now - step_from).count();
    }
    step_from = now;
  };
  return occt_guarded([&]() -> ShapePtr {
    const double tolerance = cutouts.tolerance > 0.0
                                 ? cutouts.tolerance
                                 : std::max(1.0e-6, 2.0 * BRep_Tool::MaxTolerance(input.occt(), TopAbs_VERTEX));
    const auto solids_of = [](const TopoDS_Shape& compound) {
      ShapeList list;
      for (TopExp_Explorer ex(compound, TopAbs_SOLID); ex.More(); ex.Next()) {
        list.Append(ex.Current());
      }
      return list;
    };
    occ::handle<BRepTools_History> history;
    TopoDS_Shape shape = rounded->occt();
    const ShapeList recut = solids_of(cutouts.recut);
    if (!recut.IsEmpty() && cutouts.one_by_one) {
      for (const TopoDS_Shape& tool : recut) {
        throw_if_cancelled();
        BRepAlgoAPI_Cut cut;
        ShapeList one;
        one.Append(tool);
        shape = boolean(shape, one, cut);
        if (history.IsNull()) {
          history = cut.History();
        } else {
          history->Merge(cut.History());
        }
      }
    } else if (!recut.IsEmpty()) {
      BRepAlgoAPI_Cut cut;
      shape = boolean(shape, recut, cut);
      history = cut.History();
    }
    const ShapeList rejoin = solids_of(cutouts.rejoin);
    if (!rejoin.IsEmpty()) {
      BRepAlgoAPI_Fuse fuse;
      shape = boolean(shape, rejoin, fuse);
      if (history.IsNull()) {
        history = fuse.History();
      } else {
        history->Merge(fuse.History());
      }
    }
    step_ended(&CutAgainTimes::booleans);
    if (history.IsNull()) {
      return nullptr;
    }
    // (Past pointed ends: the solids of no volume the cut leaves beside the
    // body dropped, as fill_overflow drops them, mitcad#4124.)
    if (cutouts.past_pointed_ends) {
      const double least = 1.0e-9 * std::max(1.0, absolute_volume_of(input.occt()));
      int all = 0;
      std::vector<TopoDS_Shape> real;
      for (TopExp_Explorer ex(shape, TopAbs_SOLID); ex.More(); ex.Next()) {
        ++all;
        if (absolute_volume_of(ex.Current()) > least) {
          real.push_back(ex.Current());
        }
      }
      if (all > 1 && real.size() == 1) {
        shape = real.front();
      }
    }
    std::vector<occ::handle<Geom_Surface>> surfaces;
    for (const int f : cutouts.faces) {
      surfaces.push_back(BRep_Tool::Surface(input.face(f)));
    }
    const auto one_valid_solid = [](const TopoDS_Shape& candidate) {
      int solids = 0;
      for (TopExp_Explorer ex(candidate, TopAbs_SOLID); ex.More(); ex.Next()) {
        ++solids;
      }
      return solids == 1 && BRepCheck_Analyzer(candidate).IsValid();
    };
    // Whether the dressup still runs on past the end of a narrow face's far
    // edge (Cutouts::open_space, mitcad#7517): a spur, no result.
    const auto runs_on = [&](const TopoDS_Shape& candidate) {
      return std::any_of(cutouts.open_space.begin(), cutouts.open_space.end(), [&](const gp_Pnt& p) {
        return BRepClass3d_SolidClassifier(candidate, p, tolerance).State() == TopAbs_IN;
      });
    };
    // (The faces' surfaces, each set up once for the points of all.)
    std::map<int, SurfaceProbe> probes;
    const auto on_face_surface = [&](const std::vector<gp_Pnt>& points, int f) {
      auto probe = probes.find(f);
      if (probe == probes.end()) {
        probe = probes.emplace(f, SurfaceProbe(BRep_Tool::Surface(input.face(f)))).first;
      }
      return probe->second.holds(points, tolerance);
    };
    // (The faces themselves, each taken apart once for the measures of all.)
    std::map<int, std::unique_ptr<Proximity>> faces_near;
    const auto face_near = [&](int f) -> const Proximity& {
      std::unique_ptr<Proximity>& kept = faces_near[f];
      if (!kept) {
        kept = std::make_unique<Proximity>(input.face(f));
      }
      return *kept;
    };
    // (The seconds since `from` added to a part of the naming's.)
    const auto part_ended = [&](double CutAgainTimes::*part, std::chrono::steady_clock::time_point from) {
      if (times != nullptr) {
        times->*part += std::chrono::duration<double>(std::chrono::steady_clock::now() - from).count();
      }
    };
    // The result named by its history.
    const auto name = [&](const TopoDS_Shape& result, const BRepTools_History& made) {
      FaceNamer namer(result);
      // A face of the rounding merged from several of the input's faces on
      // one surface (the narrow faces and the space filled past them, all
      // on one plane, mitcad#1783) is cut back into pieces in those faces:
      // each piece named by the input's face it lies in, not after all of
      // them.
      std::vector<int> merged_faces;
      for (int f = 0; f < rounded->face_count(); ++f) {
        // (Only faces with the input's names alone: a face the rounding
        // made keeps its own name and those of the faces it took away.)
        std::vector<int> from;
        bool of_input = true;
        for (const std::string& n : rounded->face_names(f)) {
          const std::vector<int> found = input.find_faces(n);
          of_input = of_input && !found.empty();
          for (const int g : found) {
            if (std::find(from.begin(), from.end(), g) == from.end()) {
              from.push_back(g);
            }
          }
        }
        if (of_input && from.size() > 1) {
          merged_faces.push_back(f);
        }
      }
      namer.carry(made, *rounded, merged_faces);
      if (!merged_faces.empty()) {
        const auto from = std::chrono::steady_clock::now();
        namer.carry_by_containment(input, tolerance);
        part_ended(&CutAgainTimes::named_within, from);
      }
      // A face the cut or the join made lies on a wall of a region: it is
      // that face of the input (grown out or back to the rounding), named
      // after it.
      for (TopExp_Explorer ex(result, TopAbs_FACE); ex.More(); ex.Next()) {
        if (namer.named(ex.Current())) {
          continue;
        }
        throw_if_cancelled();
        const auto by_surface = std::chrono::steady_clock::now();
        const std::vector<gp_Pnt> points = samples(TopoDS::Face(ex.Current()));
        const Proximity piece(ex.Current());
        int best = -1;
        double nearest = Precision::Infinite();
        std::vector<int> on_surfaces;
        for (const int f : cutouts.faces) {
          if (on_face_surface(points, f)) {
            on_surfaces.push_back(f);
          }
        }
        // (What is left of a flat a region ended on: the dressup's corner at
        // that vertex, mitcad#6450; a face on an input face's surface is that face's.)
        if (on_surfaces.empty() && !cutouts.corner_prefix.empty()) {
          const auto flat = std::find_if(cutouts.flats.begin(), cutouts.flats.end(), [&](const Cutouts::Flat& at) {
            return std::all_of(points.begin(), points.end(),
                               [&](const gp_Pnt& p) { return at.plane.Distance(p) <= tolerance; });
          });
          if (flat != cutouts.flats.end()) {
            namer.add(ex.Current(), cutouts.corner_prefix + flat->vertex + ")");
            continue;
          }
        }
        // (The one face on its surface is the nearest wherever it is: not
        // measured how far.)
        if (on_surfaces.size() == 1) {
          if (within_distance(piece, face_near(on_surfaces.front()), Precision::Infinite())) {
            best = on_surfaces.front();
          }
          on_surfaces.clear();
        }
        for (const int f : on_surfaces) {
          // (Only a nearer face is taken: none after one it touches, and one
          // not within the nearest so far is not measured.)
          if (nearest <= 0.0) {
            break;
          }
          if (best >= 0 && !within_distance(piece, face_near(f), nearest)) {
            continue;
          }
          const double d =
              share_a_corner(ex.Current(), input.face(f)) ? 0.0 : distance(ex.Current(), input.face(f));
          if (d < nearest) {
            nearest = d;
            best = f;
          }
        }
        part_ended(&CutAgainTimes::named_by_surface, by_surface);
        // (A wall continued straight down: the nearest of the faces.)
        // (Of those it meets, the one holding most of its points: the
        // wall's foot is its top edge.)
        // (How far a face is from the piece is measured only where two of them
        // hold as many of its points: a wall beside a rounding that many
        // holes cut into took seconds for each face, mitcad#6804.)
        if (best < 0 && cutouts.nearest_names) {
          const auto by_distance = std::chrono::steady_clock::now();
          std::vector<std::unique_ptr<Proximity>> points_near;
          for (const gp_Pnt& p : points) {
            points_near.push_back(std::make_unique<Proximity>(BRepBuilderAPI_MakeVertex(p).Vertex()));
          }
          const auto how_far = [&](int f) {
            return share_a_corner(ex.Current(), input.face(f)) ? 0.0 : distance(ex.Current(), input.face(f));
          };
          std::optional<double> best_distance; // (once it is asked for)
          int most = -1;
          for (const int f : cutouts.faces) {
            if (std::find(cutouts.spine.begin(), cutouts.spine.end(), f) != cutouts.spine.end()) {
              continue;
            }
            if (best >= 0 && !within_distance(piece, face_near(f), tolerance)) {
              continue;
            }
            int held = 0;
            for (const std::unique_ptr<Proximity>& p : points_near) {
              held += within_distance(*p, face_near(f), 10.0 * tolerance) ? 1 : 0;
            }
            std::optional<double> d;
            bool taken = held > most;
            if (held == most) {
              if (!best_distance) {
                best_distance = how_far(best);
              }
              // (Nothing is nearer than a face it touches.)
              if (*best_distance > 0.0) {
                d = how_far(f);
                taken = *d < *best_distance;
              }
            }
            if (taken) {
              most = held;
              best_distance = d;
              best = f;
            }
          }
          part_ended(&CutAgainTimes::named_by_distance, by_distance);
        }
        if (best >= 0) {
          namer.add(ex.Current(), input.face_names(best), -1);
        }
      }
      namer.finish();
      ShapePtr named = namer.shape();
      named->copy_notes(*rounded);
      return named;
    };
    // The pieces on the input's faces' surfaces merged (on a copy of the
    // history, which the merge adds to).
    const occ::handle<BRepTools_History> merging = new BRepTools_History(*history);
    const TopoDS_Shape merged = merged_on(shape, surfaces, input.occt(), tolerance, *merging);
    const bool valid = one_valid_solid(merged);
    step_ended(&CutAgainTimes::merged);
    if (valid) {
      if (runs_on(merged)) {
        return nullptr;
      }
      ShapePtr named = name(merged, *merging);
      step_ended(&CutAgainTimes::named);
      return named;
    }
    // Where the merge leaves an invalid face, the pieces as they are, for
    // the caller to take when nothing else builds (mitcad#1613: the rim of
    // a disc whose cylinder is in a left-handed frame, as an extrusion
    // makes it, grown up to a chamfer that reaches exactly to it).
    if (unmerged != nullptr && unmerged->get() == nullptr && one_valid_solid(shape) && !runs_on(shape)) {
      *unmerged = name(shape, *history);
    }
    return nullptr;
  });
}

} // namespace

ShapePtr cut_out_again(const ShapePtr& rounded, const Cutouts& cutouts, const Shape& input, ShapePtr* unmerged,
                       CutAgainTimes* times) {
  if (!rounded) {
    return nullptr;
  }
  // (mitcad#6087) The geometry kernel gives a bevel's end vertices a
  // tolerance of 1e-4 mm where their edges need 1e-7. A chamfer of 3 mm on
  // a face 2.99991 mm wide ends 0.00009 mm past the wall there: with that
  // tolerance the boolean that puts the wall back took the wall's corner
  // and the bevel's end for one vertex, and the wall ended on the bevel's
  // contact line, 0.00009 mm too high at one end, where it is to end on the
  // bevel. On the bevel's other side, 0.00009 mm short of its wall, the
  // strip between them came to a point. The dressup's vertices that reach
  // across such a gap are cut down to what their edges need first; where
  // that builds no valid solid, the vertices as the kernel made them.
  const std::optional<ShapePtr> own = occt_guarded([&]() -> std::optional<ShapePtr> {
    BRep_Builder builder;
    TopoDS_Compound regions;
    builder.MakeCompound(regions);
    for (const TopoDS_Shape& region : {cutouts.recut, cutouts.rejoin}) {
      if (!region.IsNull()) {
        builder.Add(regions, region);
      }
    }
    if (vertices_reaching_across(rounded->occt(), regions, kOwnGap, false) == 0) {
      return std::nullopt;
    }
    const ShapePtr copy = working_copy(*rounded);
    vertices_reaching_across(copy->occt(), regions, kOwnGap, true);
    return copy;
  });
  if (own) {
    try {
      if (ShapePtr result = regions_put_back(*own, cutouts, input, nullptr, times)) {
        return result;
      }
    } catch (const Cancelled&) {
      throw;
    } catch (const std::bad_alloc&) {
      throw;
    } catch (const std::exception&) {
      // (A boolean the kernel fails: the vertices as it made them.)
    }
  }
  return regions_put_back(rounded, cutouts, input, unmerged, times);
}

namespace {

// Whether the face's surface is one side_of takes: a plane, cylinder, cone,
// sphere or torus.
bool side_surface(const TopoDS_Face& face) {
  switch (BRepAdaptor_Surface(face, false).GetType()) {
  case GeomAbs_Plane:
  case GeomAbs_Cylinder:
  case GeomAbs_Cone:
  case GeomAbs_Sphere:
  case GeomAbs_Torus:
    return true;
  default:
    return false;
  }
}

} // namespace

bool partly_tangent_far_edges(const Shape& body, const std::vector<int>& owner, double contact) {
  if (!(contact > 0.0)) {
    return false;
  }
  return occt_guarded([&]() -> bool {
    const EdgeFaces edge_faces(body);
    for (int e = 0; e < body.edge_count() && e < static_cast<int>(owner.size()); ++e) {
      const std::vector<int> pair = owner[static_cast<std::size_t>(e)] < 0 ? std::vector<int>() : edge_faces.at(e);
      const TopoDS_Edge& edge = TopoDS::Edge(body.edge(e));
      if (pair.size() != 2 || pair[0] == pair[1] || BRep_Tool::Degenerated(edge) ||
          ChFi3d::DefineConnectType(edge, body.face(pair[0]), body.face(pair[1]), 1.0e-4, false) !=
              ChFiDS_Concave) {
        continue;
      }
      TopoDS_Vertex first;
      TopoDS_Vertex last;
      TopExp::Vertices(edge, first, last);
      for (const int n : pair) {
        const TopoDS_Face& face = body.face(n);
        bool tangent = false;
        bool sharp = false;
        for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
          const TopoDS_Edge& side = TopoDS::Edge(ex.Current());
          const int r = body.edge_index(side);
          if (r < 0 || side.IsSame(edge) || BRep_Tool::Degenerated(side)) {
            continue;
          }
          bool meets = false;
          for (TopExp_Explorer vx(side, TopAbs_VERTEX); vx.More() && !meets; vx.Next()) {
            meets = vx.Current().IsSame(first) || vx.Current().IsSame(last);
          }
          const std::vector<int> faces = edge_faces.at(r);
          const auto across = std::find_if(faces.begin(), faces.end(), [&](int f) { return f != n; });
          if (meets || across == faces.end() || !within_distance(side, edge, contact)) {
            continue;
          }
          const TopoDS_Face& beyond = body.face(*across);
          if (is_smooth(side, face, beyond)) {
            tangent = tangent || (side_surface(beyond) &&
                                  BRepAdaptor_Surface(beyond, false).GetType() != GeomAbs_Plane);
          } else {
            sharp = sharp ||
                    ChFi3d::DefineConnectType(side, face, beyond, 1.0e-4, false) == ChFiDS_Convex;
          }
        }
        if (tangent && sharp) {
          return true;
        }
      }
    }
    return false;
  });
}

std::optional<FacesBeyondGrown> faces_beyond_grown(const Shape& body, const std::vector<int>& owner,
                                                   double contact, bool rising, bool partly) {
  if (!(contact > 0.0)) {
    return std::nullopt;
  }
  throw_if_cancelled();
  return occt_guarded([&]() -> std::optional<FacesBeyondGrown> {
    const TopoDS_Shape& solid = body.occt();
    const double tolerance = std::max(1.0e-6, 2.0 * BRep_Tool::MaxTolerance(solid, TopAbs_VERTEX));
    // Whether an edge lies wholly nearer the picked edge than `reach`: at
    // its ends, its middle and its quarters (`rising`: a far edge across
    // the narrow face from the picked edge, not one running away from it).
    const auto wholly_within = [](const TopoDS_Edge& side, const TopoDS_Edge& from, double reach) {
      const BRepAdaptor_Curve curve(side);
      for (int i = 0; i <= 4; ++i) {
        const double t = curve.FirstParameter() + 0.25 * i * (curve.LastParameter() - curve.FirstParameter());
        if (!(distance(BRepBuilderAPI_MakeVertex(curve.Value(t)).Vertex(), from) < reach)) {
          return false;
        }
      }
      return true;
    };
    const double body_volume = absolute_volume_of(solid);
    const EdgeFaces edge_faces(body);
    ShapeSet selected;
    for (int e = 0; e < body.edge_count() && e < static_cast<int>(owner.size()); ++e) {
      if (owner[static_cast<std::size_t>(e)] >= 0) {
        selected.Add(body.edge(e));
      }
    }
    // The picked edges beside a narrow face replaced: each with its other
    // face and the faces beyond the narrow face's far edges (and, where the
    // space past the faces beyond is filled, the walls at the strip's ends,
    // which the filled space's ends lie on).
    struct Replaced {
      int edge = -1;
      int other = -1;
      std::vector<int> beyond;
      std::vector<int> ends;
    };
    std::vector<Replaced> replaced;
    std::vector<int> narrow;
    bool any_sharp = false;
    ShapeList taken;
    ShapeList added;
    // (The vertices of the picked edges and of the far edges: the edges
    // through them on the merged faces' boundaries are joined again.)
    std::vector<gp_Pnt> loose;
    for (int e = 0; e < body.edge_count() && e < static_cast<int>(owner.size()); ++e) {
      if (owner[static_cast<std::size_t>(e)] < 0) {
        continue;
      }
      throw_if_cancelled();
      const std::vector<int> pair = edge_faces.at(e);
      if (pair.size() != 2 || pair[0] == pair[1]) {
        continue;
      }
      const TopoDS_Edge& edge = TopoDS::Edge(body.edge(e));
      if (BRep_Tool::Degenerated(edge) ||
          ChFi3d::DefineConnectType(edge, body.face(pair[0]), body.face(pair[1]), 1.0e-4, false) !=
              (rising ? ChFiDS_Convex : ChFiDS_Concave)) {
        continue;
      }
      TopoDS_Vertex first;
      TopoDS_Vertex last;
      TopExp::Vertices(edge, first, last);
      if (first.IsNull() || last.IsNull()) {
        continue;
      }
      for (std::size_t k = 0; k < 2; ++k) {
        const int n = pair[k];
        const int other = pair[1 - k];
        if (std::find(narrow.begin(), narrow.end(), n) != narrow.end()) {
          continue;
        }
        const TopoDS_Face& face = body.face(n);
        if (!side_surface(face) || !side_surface(body.face(other))) {
          continue;
        }
        // Its far edges (those that do not meet the picked edge), each with
        // the face beyond it: all nearer the edge than the rounding reaches,
        // all going on tangentially into a face of side_of's surfaces. The
        // face holds no other selected edge. (`rising`: only the far edges
        // wholly within the reach, each going on concavely into one and the
        // same face beyond of side_of's surfaces; the face's other far edges
        // lie past the rounding.)
        bool fits = true;
        bool sharp = false;
        std::vector<int> rims;
        std::vector<int> beyond;
        // (The faces across the narrow face's edges that meet the picked
        // edge: the walls at the ends of the strip, mitcad#2419.)
        std::vector<int> ends;
        for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More() && fits; ex.Next()) {
          const TopoDS_Edge& side = TopoDS::Edge(ex.Current());
          if (side.IsSame(edge) || BRep_Tool::Degenerated(side)) {
            continue;
          }
          if (selected.Contains(side)) {
            fits = false;
            continue;
          }
          bool meets = false;
          for (TopExp_Explorer vx(side, TopAbs_VERTEX); vx.More() && !meets; vx.Next()) {
            meets = vx.Current().IsSame(first) || vx.Current().IsSame(last);
          }
          const int r = body.edge_index(side);
          int b = -1;
          if (r >= 0) {
            for (const int f : edge_faces.at(r)) {
              b = f != n ? f : b;
            }
          }
          if (meets) {
            if (b >= 0 && b != other && std::find(ends.begin(), ends.end(), b) == ends.end()) {
              ends.push_back(b);
            }
            continue;
          }
          if (rising) {
            if (!wholly_within(side, edge, contact - tolerance)) {
              continue;
            }
            fits = b >= 0 && b != other && side_surface(body.face(b)) &&
                   ChFi3d::DefineConnectType(side, face, body.face(b), 1.0e-4, false) == ChFiDS_Concave &&
                   (beyond.empty() || beyond.front() == b);
          } else if (partly && b >= 0 && b != other && side_surface(body.face(b)) &&
                     ChFi3d::DefineConnectType(side, face, body.face(b), 1.0e-4, false) == ChFiDS_Convex) {
            // (A corner where the face beyond has ended: no face beyond.)
            sharp = true;
            continue;
          } else {
            fits = b >= 0 && b != other && side_surface(body.face(b)) && is_smooth(side, face, body.face(b)) &&
                   distance(side, edge) < contact - tolerance;
          }
          if (fits && std::find(rims.begin(), rims.end(), r) == rims.end()) {
            rims.push_back(r);
            beyond.push_back(b);
          }
        }
        if (!fits || rims.empty()) {
          continue;
        }
        // The material between the narrow face, the faces beyond continued
        // and the other face's surface: on the narrow face's side of the
        // other face's surface, into the narrow face's material, out of the
        // faces' beyond, near the face.
        const Box box = grown(bounds_of(face), contact + tolerance);
        const std::optional<TopoDS_Shape> beside =
            side_holding(body.face(other), point_and_normal(face).first, box, tolerance);
        if (!beside) {
          continue;
        }
        // The region on the narrow face's side of the other face's surface,
        // on one side of the narrow face's surface (`into` its material or
        // out of it) and on the other side of the faces' beyond (out of
        // their material or into it); none where a surface is not one
        // side_of takes.
        const auto between = [&](bool into) -> std::optional<TopoDS_Shape> {
          const std::optional<TopoDS_Shape> across = side_of(face, !into, box);
          if (!across) {
            return std::nullopt;
          }
          TopoDS_Shape region = boolean<BRepAlgoAPI_Common>(*beside, *across);
          for (const int b : beyond) {
            const std::optional<TopoDS_Shape> side = side_of(body.face(b), into, box);
            if (!side) {
              return std::nullopt;
            }
            region = boolean<BRepAlgoAPI_Common>(region, *side);
          }
          return region;
        };
        ShapeList pieces;
        bool bounded = true;
        // The solids of `found` beside the narrow face and the edge, larger
        // than `least`, each bounded by the faces' surfaces and the body,
        // never by the box (else it is no narrow strip beside the edge).
        const auto collect = [&](const TopoDS_Shape& found, double least) {
          for (TopExp_Explorer px(found, TopAbs_SOLID); px.More(); px.Next()) {
            const TopoDS_Shape& piece = px.Current();
            if (absolute_volume_of(piece) <= least || !within_distance(piece, face, tolerance) ||
                !within_distance(piece, edge, tolerance)) {
              continue;
            }
            const Box b = bounds_of(piece);
            for (std::size_t i = 0; i < 3; ++i) {
              bounded = bounded && b[i] > box[i] + 10.0 * tolerance && b[i + 3] < box[i + 3] - 10.0 * tolerance;
            }
            pieces.Append(BRepBuilderAPI_Copy(piece).Shape());
          }
        };
        if (const std::optional<TopoDS_Shape> region = between(true)) {
          collect(boolean<BRepAlgoAPI_Common>(*region, solid), 1.0e-9 * std::max(1.0, body_volume));
        } else {
          continue;
        }
        // Faces beyond that bend away from the material instead (a hole's
        // round wall, the narrow face a short straight stretch tangent to
        // it before a corner, mitcad#2419, GitHub #667): continued past the
        // far edges they run out of the material, under the narrow face, to
        // the other face's surface. The space between the narrow face, the
        // faces beyond continued and the other face's surface is filled
        // (between the walls at the strip's ends, on their material's side),
        // so that the faces beyond run on to the other face; the ball, which
        // touches the faces beyond past the far edges, rolls over all of it,
        // and what is filled lies inside what the rounding adds (the caller
        // checks that its result holds the whole input). (Slivers: with a
        // strip 0.1 wide before a wall of radius 9, the space filled is 0.6
        // micrometres deep at most, so its size is measured against the
        // strip's, not the body's.)
        bool fill = false;
        if (pieces.IsEmpty() && bounded && !rising) {
          std::optional<TopoDS_Shape> region = between(false);
          for (const int w : ends) {
            if (!region) {
              break;
            }
            const std::optional<TopoDS_Shape> wall =
                side_surface(body.face(w)) ? side_of(body.face(w), false, box) : std::nullopt;
            region = wall ? std::optional<TopoDS_Shape>(boolean<BRepAlgoAPI_Common>(*region, *wall)) : std::nullopt;
          }
          if (!region) {
            continue;
          }
          GProp_GProps strip;
          BRepGProp::SurfaceProperties(face, strip, 1.0e-9);
          collect(boolean<BRepAlgoAPI_Cut>(*region, solid), 1.0e-6 * std::abs(strip.Mass()) * contact);
          fill = true;
        }
        if (pieces.IsEmpty() || !bounded) {
          continue;
        }
        any_sharp = any_sharp || sharp;
        for (const TopoDS_Shape& piece : pieces) {
          (fill ? added : taken).Append(piece);
        }
        for (const TopoDS_Vertex& v : {first, last}) {
          loose.push_back(BRep_Tool::Pnt(v));
        }
        for (const int r : rims) {
          for (TopExp_Explorer vx(body.edge(r), TopAbs_VERTEX); vx.More(); vx.Next()) {
            loose.push_back(BRep_Tool::Pnt(TopoDS::Vertex(vx.Current())));
          }
        }
        narrow.push_back(n);
        replaced.push_back({e, other, beyond, fill ? ends : std::vector<int>{}});
        break;
      }
    }
    if (replaced.empty()) {
      return std::nullopt;
    }
    // The body with that material taken away and that space filled, the
    // pieces of the other faces, of the faces beyond and of the walls at the
    // filled strips' ends on their surfaces merged.
    occ::handle<BRepTools_History> history;
    TopoDS_Shape cleared = solid;
    if (!taken.IsEmpty()) {
      BRepAlgoAPI_Cut cut;
      cleared = boolean(cleared, taken, cut);
      history = cut.History();
    }
    if (!added.IsEmpty()) {
      BRepAlgoAPI_Fuse fuse;
      cleared = boolean(cleared, added, fuse);
      if (history.IsNull()) {
        history = fuse.History();
      } else {
        history->Merge(fuse.History());
      }
    }
    std::vector<occ::handle<Geom_Surface>> surfaces;
    for (const Replaced& r : replaced) {
      surfaces.push_back(BRep_Tool::Surface(body.face(r.other)));
      for (const int b : r.beyond) {
        surfaces.push_back(BRep_Tool::Surface(body.face(b)));
      }
      for (const int w : r.ends) {
        surfaces.push_back(BRep_Tool::Surface(body.face(w)));
      }
    }
    const TopoDS_Shape grown_body = merged_on(cleared, surfaces, solid, tolerance, *history, loose);
    int solids = 0;
    for (TopExp_Explorer ex(grown_body, TopAbs_SOLID); ex.More(); ex.Next()) {
      ++solids;
    }
    if (solids != 1 || !BRepCheck_Analyzer(grown_body).IsValid()) {
      return std::nullopt;
    }
    FaceNamer namer(grown_body);
    namer.carry(*history, body);
    namer.finish();
    FacesBeyondGrown out;
    out.body = namer.shape();
    for (const Replaced& r : replaced) {
      out.replaced.emplace_back(r.edge, r.other);
    }
    out.filled = taken.IsEmpty();
    out.partly = any_sharp;
    const Shape& m = *out.body;
    // The faces of `m` an input face became.
    const auto images = [&](const TopoDS_Shape& face) {
      std::vector<int> found;
      if (history->IsRemoved(face)) {
        return found;
      }
      const ShapeList& modified = history->Modified(face);
      if (modified.IsEmpty()) {
        const int i = m.face_index(face);
        if (i >= 0) {
          found.push_back(i);
        }
      }
      for (const TopoDS_Shape& image : modified) {
        const int i = m.face_index(image);
        if (i >= 0 && std::find(found.begin(), found.end(), i) == found.end()) {
          found.push_back(i);
        }
      }
      return found;
    };
    const auto holds = [](const std::vector<int>& faces, int f) {
      return f >= 0 && std::find(faces.begin(), faces.end(), f) != faces.end();
    };
    out.owner.assign(static_cast<std::size_t>(m.edge_count()), -1);
    for (int e = 0; e < body.edge_count() && e < static_cast<int>(owner.size()); ++e) {
      const int s = owner[static_cast<std::size_t>(e)];
      if (s < 0) {
        continue;
      }
      const TopoDS_Shape& edge = body.edge(e);
      const auto r = std::find_if(replaced.begin(), replaced.end(), [&](const Replaced& x) { return x.edge == e; });
      if (r == replaced.end()) {
        const NCollection_List<TopoDS_Shape>& modified = history->Modified(edge);
        const int i = history->IsRemoved(edge) || modified.Extent() > 1
                          ? -1
                          : m.edge_index(modified.IsEmpty() ? edge : modified.First());
        if (i < 0) {
          return std::nullopt; // a selected edge split or gone
        }
        out.owner[static_cast<std::size_t>(i)] = s;
        continue;
      }
      // The new edge between the other face and a face beyond, nearest the
      // picked edge.
      const std::vector<int> others = images(body.face(r->other));
      std::vector<int> beyonds;
      for (const int b : r->beyond) {
        for (const int i : images(body.face(b))) {
          beyonds.push_back(i);
        }
      }
      int best = -1;
      double nearest = Precision::Infinite();
      for (int i = 0; i < m.edge_count(); ++i) {
        const std::array<int, 2> faces = m.edge_faces(i);
        if (!(holds(others, faces[0]) && holds(beyonds, faces[1])) &&
            !(holds(others, faces[1]) && holds(beyonds, faces[0]))) {
          continue;
        }
        const double d = distance(m.edge(i), edge);
        if (d < nearest) {
          nearest = d;
          best = i;
        }
      }
      if (best < 0 || !(nearest < contact) || out.owner[static_cast<std::size_t>(best)] >= 0) {
        return std::nullopt;
      }
      out.owner[static_cast<std::size_t>(best)] = s;
      // (The new edge and its vertices stand for the picked edge and its
      // vertices, the nearer of them each, in the names of the rounding's
      // faces.)
      if (!m.edge_name(best).empty() && !body.edge_name(e).empty() && m.edge_name(best) != body.edge_name(e)) {
        out.renames.emplace_back(m.edge_name(best), body.edge_name(e));
      }
      TopoDS_Vertex own_first;
      TopoDS_Vertex own_last;
      TopExp::Vertices(m.edge(best), own_first, own_last);
      TopoDS_Vertex first;
      TopoDS_Vertex last;
      TopExp::Vertices(TopoDS::Edge(edge), first, last);
      for (const TopoDS_Vertex& v : {own_first, own_last}) {
        if (v.IsNull() || first.IsNull() || last.IsNull()) {
          continue;
        }
        const gp_Pnt p = BRep_Tool::Pnt(v);
        const TopoDS_Vertex& stands_for =
            p.Distance(BRep_Tool::Pnt(first)) <= p.Distance(BRep_Tool::Pnt(last)) ? first : last;
        const std::optional<std::string> own = m.name_of_vertex(v);
        const std::optional<std::string> theirs = body.name_of_vertex(stands_for);
        if (own && theirs && *own != *theirs) {
          out.renames.emplace_back(*own, *theirs);
        }
      }
    }
    return out;
  });
}

std::optional<ShapePtr> added_past_walls(const Shape& body, int edge, int face, const Shape& made) {
  if (edge < 0 || edge >= body.edge_count() || face < 0 || face >= body.face_count()) {
    return std::nullopt;
  }
  throw_if_cancelled();
  return occt_guarded([&]() -> std::optional<ShapePtr> {
    const TopoDS_Shape& solid = body.occt();
    const double tolerance = std::max(1.0e-6, 2.0 * BRep_Tool::MaxTolerance(solid, TopAbs_VERTEX));
    const double body_volume = absolute_volume_of(solid);
    const TopoDS_Face& top = body.face(face);
    const BRepAdaptor_Surface surface(top, false);
    if (surface.GetType() != GeomAbs_Plane) {
      return std::nullopt;
    }
    const TopoDS_Edge& picked = TopoDS::Edge(body.edge(edge));
    const BRepAdaptor_Curve curve(picked);
    if (BRep_Tool::Degenerated(picked) || curve.GetType() != GeomAbs_Line) {
      return std::nullopt;
    }
    const gp_Dir normal = point_and_normal(top).second;
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    // Across the edge in the face's plane, towards the face.
    gp_Vec across = gp_Vec(normal).Crossed(gp_Vec(curve.Line().Direction()));
    if (across.Magnitude() < gp::Resolution()) {
      return std::nullopt;
    }
    across.Normalize();
    const gp_Pln plane = surface.Plane();
    BRepTopAdaptor_FClass2d classifier(top, Precision::PConfusion());
    const auto inside = [&](const gp_Pnt& p) {
      double u = 0.0;
      double v = 0.0;
      ElSLib::Parameters(plane, p, u, v);
      return classifier.Perform(gp_Pnt2d(u, v)) == TopAbs_IN;
    };
    const double step = std::max(100.0 * tolerance, 1.0e-4);
    gp_Vec towards;
    if (inside(middle.Translated(across * step))) {
      towards = across;
    } else if (inside(middle.Translated(across * -step))) {
      towards = across.Reversed();
    } else {
      return std::nullopt;
    }
    const Box box = grown(bounds_of(made.occt()), 1.0 + 10.0 * tolerance);
    const double depth = diagonal(box);
    // The face's prism out of the body: the material under the face within
    // its walls continued at right angles to it.
    BRepPrimAPI_MakePrism prism(top, gp_Vec(normal) * depth, true);
    if (!prism.IsDone()) {
      return std::nullopt;
    }
    // Past the edge, on the side away from the face.
    const TopoDS_Face parting = BRepBuilderAPI_MakeFace(gp_Pln(middle, gp_Dir(towards))).Face();
    const TopoDS_Shape half = BRepPrimAPI_MakeHalfSpace(parting, middle.Translated(towards * -1.0)).Solid();
    const TopoDS_Shape beyond = boolean<BRepAlgoAPI_Common>(solid_of(box), half);
    BRepAlgoAPI_Cut cut;
    ShapeList tools;
    tools.Append(solid);
    tools.Append(prism.Shape());
    tools.Append(beyond);
    const TopoDS_Shape left = boolean(made.occt(), tools, cut);
    BRep_Builder builder;
    TopoDS_Compound lip;
    builder.MakeCompound(lip);
    int pieces = 0;
    // (A piece thicker on average than ten times the tolerance, not a
    // sliver between the walls and faces of `made` on their surfaces a few
    // 1e-7 apart: a lip may be micrometres thin where the earlier rounding
    // reaches only just past the contact, GitHub #560's design.)
    for (TopExp_Explorer ex(left, TopAbs_SOLID); ex.More(); ex.Next()) {
      GProp_GProps area;
      BRepGProp::SurfaceProperties(ex.Current(), area);
      const double volume = absolute_volume_of(ex.Current());
      if (volume > 1.0e-15 * std::max(1.0, body_volume) && volume > 10.0 * tolerance * std::abs(area.Mass())) {
        builder.Add(lip, BRepBuilderAPI_Copy(ex.Current()).Shape());
        ++pieces;
      }
    }
    if (pieces == 0) {
      return ShapePtr{};
    }
    // The walls: the faces on the face's other edges. Where the lip touches
    // one, it stands at right angles to the face along that edge (its normal
    // across the face's), so that the prism's side there is the wall
    // continued past the face.
    const EdgeFaces edge_faces(body);
    std::vector<int> walls;
    for (TopExp_Explorer ex(top, TopAbs_EDGE); ex.More(); ex.Next()) {
      const TopoDS_Edge& side = TopoDS::Edge(ex.Current());
      if (side.IsSame(picked) || BRep_Tool::Degenerated(side)) {
        continue;
      }
      const int s = body.edge_index(side);
      int wall = -1;
      if (s >= 0) {
        for (const int f : edge_faces.at(s)) {
          wall = f != face ? f : wall;
        }
      }
      if (wall >= 0 && std::find(walls.begin(), walls.end(), wall) == walls.end()) {
        walls.push_back(wall);
      }
      if (!within_distance(lip, side, 10.0 * tolerance)) {
        continue;
      }
      if (wall < 0) {
        throw std::runtime_error("the rounding runs past the face's edge onto no face");
      }
      const occ::handle<Geom_Surface> wall_surface = BRep_Tool::Surface(body.face(wall));
      const BRepAdaptor_Curve along(side);
      for (int i = 0; i <= 4; ++i) {
        const gp_Pnt p =
            along.Value(along.FirstParameter() + 0.25 * i * (along.LastParameter() - along.FirstParameter()));
        GeomAPI_ProjectPointOnSurf projection(p, wall_surface);
        if (projection.NbPoints() == 0) {
          throw std::runtime_error("the rounding runs past a wall it cannot follow");
        }
        double u = 0.0;
        double v = 0.0;
        projection.LowerDistanceParameters(u, v);
        gp_Pnt q;
        gp_Vec du;
        gp_Vec dv;
        wall_surface->D1(u, v, q, du, dv);
        const gp_Vec n = du.Crossed(dv);
        if (n.Magnitude() < gp::Resolution() || std::abs(gp_Vec(normal).Dot(n.Normalized())) > 1.0e-6) {
          throw std::runtime_error("the rounding runs past a wall that does not stand at right angles to its face");
        }
      }
    }
    // (Its faces on a wall's surface named after the wall: the faces they
    // leave in the result are that wall continued.)
    std::vector<Shape::NamedFace> named;
    for (TopExp_Explorer ex(lip, TopAbs_FACE); ex.More(); ex.Next()) {
      const std::vector<gp_Pnt> points = samples(TopoDS::Face(ex.Current()));
      for (const int w : walls) {
        if (on_surface(points, BRep_Tool::Surface(body.face(w)), 10.0 * tolerance)) {
          named.push_back({ex.Current(), body.face_names(w)});
          break;
        }
      }
    }
    return std::make_shared<Shape>(lip, named);
  });
}

std::optional<ShapePtr> removal_continued(const Shape& body, const Shape& dressed, const gp_Pln& plane,
                                          const gp_Dir& out, double length) {
  if (!(length > 0.0)) {
    return std::nullopt;
  }
  throw_if_cancelled();
  return occt_guarded([&]() -> std::optional<ShapePtr> {
    const double tolerance = std::max(1.0e-6, 2.0 * BRep_Tool::MaxTolerance(body.occt(), TopAbs_VERTEX));
    const TopoDS_Shape removed = boolean<BRepAlgoAPI_Cut>(body.occt(), dressed.occt());
    const double body_volume = absolute_volume_of(body.occt());
    if (absolute_volume_of(removed) <= 1.0e-12 * std::max(1.0, body_volume)) {
      return ShapePtr{};
    }
    BRep_Builder builder;
    TopoDS_Compound prisms;
    builder.MakeCompound(prisms);
    int count = 0;
    for (TopExp_Explorer ex(removed, TopAbs_FACE); ex.More(); ex.Next()) {
      const TopoDS_Face& face = TopoDS::Face(ex.Current());
      const BRepAdaptor_Surface surface(face, false);
      if (surface.GetType() != GeomAbs_Plane) {
        continue;
      }
      const gp_Pln on = surface.Plane();
      if (!on.Axis().Direction().IsParallel(plane.Axis().Direction(), 1.0e-9) ||
          plane.Distance(on.Location()) > 10.0 * tolerance) {
        continue;
      }
      BRepPrimAPI_MakePrism prism(face, gp_Vec(out) * length, true);
      if (!prism.IsDone()) {
        return std::nullopt;
      }
      builder.Add(prisms, prism.Shape());
      ++count;
    }
    if (count == 0) {
      return ShapePtr{};
    }
    // (Named after the dressed body's faces they run on from: the faces
    // they leave in the material put back are those faces continued.)
    std::vector<Shape::NamedFace> named;
    for (TopExp_Explorer ex(prisms, TopAbs_FACE); ex.More(); ex.Next()) {
      const std::vector<gp_Pnt> points = samples(TopoDS::Face(ex.Current()));
      for (int f = 0; f < dressed.face_count(); ++f) {
        if (on_surface(points, BRep_Tool::Surface(dressed.face(f)), 10.0 * tolerance)) {
          named.push_back({ex.Current(), dressed.face_names(f)});
          break;
        }
      }
    }
    return std::make_shared<Shape>(prisms, named);
  });
}

std::optional<TopoDS_Face> continued_wall_face(const TopoDS_Face& face, const std::array<double, 6>& box,
                                               double reach) {
  return continued_face(face, box, reach);
}

} // namespace mitcad::geometry::detail
