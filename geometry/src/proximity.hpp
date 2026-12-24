// SPDX-License-Identifier: MIT
#pragma once

// Whether shapes come within a distance of each other, and whether points
// lie on a surface, asked again and again by the dressups' checks and
// fallbacks (mitcad#1785): the same answers as BRepExtrema's distance and a
// projection on the surface give, without measuring more than the answer
// needs.

#include <array>
#include <cstddef>
#include <memory>
#include <optional>
#include <vector>

#include <BRepClass3d_SolidClassifier.hxx>
#include <Bnd_Box.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <TopoDS_Face.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Standard_Handle.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopAbs_State.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

namespace mitcad::geometry::detail {

// A shape taken apart as BRepExtrema_DistShapeShape takes it: its
// vertices, edges and faces, each with its bounding box. Made once for a
// shape that is measured against many others; a solid also keeps its
// classifier and the vertices it has classified.
class Proximity {
public:
  explicit Proximity(const TopoDS_Shape& of);
  Proximity(const Proximity&) = delete;
  Proximity& operator=(const Proximity&) = delete;
  ~Proximity();

  using Map = NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>;

private:
  friend bool within_distance(const Proximity& a, const Proximity& b, double limit);
  friend bool may_come_within(const Proximity& a, const Proximity& b, double limit);
  // The pairs of vertices, edges and faces whose boxes (or their pieces')
  // come within `limit`, in BRepExtrema_DistShapeShape's order, until
  // `take` (the two parts with their boxes) says true: whether one did.
  template <class Take>
  static bool any_near_pair(const Proximity& a, const Proximity& b, double limit, Take&& take);
  // Whether a vertex of `points` lies inside this solid, as
  // BRepExtrema_DistShapeShape classifies it.
  bool holds_vertex_of(const Proximity& points) const;

  TopoDS_Shape shape_;
  bool solid_;
  Map vertices_, edges_, faces_;
  std::vector<Bnd_Box> vertex_boxes_, edge_boxes_, face_boxes_;
  // The boxes of the Bezier pieces of a B-spline or Bezier edge's curve
  // and face's surface, each holding its piece (none for other curves and
  // surfaces): a helix's box holds the whole thread, its pieces' a turn's
  // part each.
  std::vector<std::vector<Bnd_Box>> edge_pieces_, face_pieces_;
  // The poles of those pieces of an edge's curve (homogeneous: x w, y w,
  // z w, w), so that pairs of edges whose pieces' boxes come near are told
  // apart by the boxes of the pieces' halves (mitcad#1796), and the edge's
  // tolerance.
  using Hull = std::vector<std::array<double, 4>>;
  std::vector<std::vector<Hull>> edge_hulls_;
  std::vector<double> edge_tolerances_;
  Bnd_Box bounds_; // a solid's, grown by its classifier's tolerance
  mutable std::unique_ptr<BRepClass3d_SolidClassifier> classifier_;
  mutable NCollection_DataMap<TopoDS_Shape, bool, TopTools_ShapeMapHasher> inside_;
};

// Whether BRepExtrema_DistShapeShape's distance between the shapes is at
// most `limit` (a vertex of one inside the other solid counting as no
// distance, as there): the same measures of the same pairs of vertices,
// edges and faces, with the same boxes, but stopping at the first pair
// within the limit and never measuring pairs whose boxes are farther apart
// than it. The full distance measures every pair whose boxes come nearer
// than the nearest pair found so far, also when the shapes touch: between
// the helical edges of a modelled thread a few such measures take seconds.
// False where the distance finds nothing.
bool within_distance(const Proximity& a, const Proximity& b, double limit);
bool within_distance(const TopoDS_Shape& a, const TopoDS_Shape& b, double limit);

// Whether within_distance could be true, told by the boxes alone, nothing
// measured (mitcad#6377): false only where the shapes are surely farther
// apart than `limit`, true where they may or do come within it. The measure
// of two spline edges is a search over every pair of their spans, whatever
// their distance.
bool may_come_within(const Proximity& a, const Proximity& b, double limit);

// A surface points are projected on again and again: whether points lie
// on it as a projection of each (GeomAPI_ProjectPointOnSurf on the whole
// surface) tells, the projection set up once for all of them, and a point
// outside the box of a bounded surface's poles (which holds the surface)
// not projected at all.
class SurfaceProbe {
public:
  explicit SurfaceProbe(const occ::handle<Geom_Surface>& surface);
  SurfaceProbe(SurfaceProbe&&) noexcept;
  SurfaceProbe& operator=(SurfaceProbe&&) noexcept;
  ~SurfaceProbe();

  // Whether every point lies on the surface within `tolerance` (false for
  // no points or no surface).
  bool holds(const std::vector<gp_Pnt>& points, double tolerance);

  // The parameters of the point's nearest foot on the surface, as
  // GeomAPI_ProjectPointOnSurf(point, surface) gives them (mitcad#6377);
  // none where it finds none.
  std::optional<gp_Pnt2d> foot(const gp_Pnt& point);

private:
  // The projection performed for `point`, set up the first time.
  GeomAPI_ProjectPointOnSurf& projected(const gp_Pnt& point);

  occ::handle<Geom_Surface> surface_;
  Bnd_Box poles_; // void where the surface is not bounded
  std::unique_ptr<GeomAPI_ProjectPointOnSurf> projection_;
};

// The crossings of lines with a body's faces, as
// IntCurvesFace_ShapeIntersector finds them (the same points of the same
// faces, in the same order), but asking only the faces the line's segment
// can cross (mitcad#1801). The shape intersector asks every face for every
// line, and a face whose surface is not a plane or quadric searches a
// polyhedron of its whole surface and classifies what it finds in the
// face: on a body with a modelled thread, every ray of the dressups'
// checks searched every turn of the thread's faces. Here a face is asked
// only where the segment passes through its surface's box, a B-spline's
// only where it passes through the boxes of its Bezier patches' poles,
// halved again and again (which hold the surface), and each face's
// searcher is made when first asked and kept with the face for the
// thread's next bodies that share it.
class BoundaryRays {
public:
  BoundaryRays(const TopoDS_Shape& body, double tolerance);
  BoundaryRays(const BoundaryRays&) = delete;
  BoundaryRays& operator=(const BoundaryRays&) = delete;
  ~BoundaryRays();

  // As IntCurvesFace_ShapeIntersector::Perform: the crossings with W in
  // [from, to] along the line.
  void Perform(const gp_Lin& line, double from, double to);
  // The nearest crossing (the least W in [from, to]) and every crossing
  // within the confusion tolerance of it, as Perform finds them, without
  // asking the faces the segment can cross only farther on; none only where
  // Perform finds none.
  void PerformNearest(const gp_Lin& line, double from, double to);
  // False, as the shape intersector's, when a face cannot be intersected
  // at all (a surface without extent in a direction).
  bool IsDone() const { return done_; }
  int NbPnt() const { return static_cast<int>(hits_.size()); }
  // The i-th crossing (1-based) by W.
  double WParameter(int i) const;
  double UParameter(int i) const;
  double VParameter(int i) const;
  TopAbs_State State(int i) const;
  const TopoDS_Face& Face(int i) const;
  const gp_Pnt& Pnt(int i) const;

  // How many faces the last Perform asked (for the tests).
  int asked() const { return asked_; }

private:
  struct Part;
  struct Hit {
    std::size_t part;
    int point; // (its number on its face)
    double w, u, v;
    TopAbs_State state;
    gp_Pnt pnt;
  };
  const Hit& hit(int i) const { return hits_[static_cast<std::size_t>(i - 1)]; }
  // Where the segment from `start` to `end` enters face i's boxes (the
  // fraction of the segment), none where it misses them.
  std::optional<double> enters(std::size_t i, const gp_Pnt& start, const gp_Pnt& end) const;
  // Face i's crossings added; false where it is not done.
  bool ask(std::size_t i, const gp_Lin& line, double from, double to);
  void sort_hits();

  std::vector<Part> parts_;
  double tolerance_;
  bool ready_ = true;
  bool done_ = false;
  int asked_ = 0;
  std::vector<Hit> hits_;
};

// Which side of a closed body's boundary a point lies on, as a ray from it
// first crosses the boundary (mitcad#1257).
enum class RaySide { Inside, Outside, Near };

// The least cosine of a ray's angle with the boundary's normal where it
// crosses it first that tells the side.
constexpr double kRayTransverse = 0.05;

// The side of `point` by the first crossing of the boundary (loaded into
// `boundary`) along a ray in `direction`: leaving the body there (along the
// face's outward normal), the point lies inside it; entering it, outside.
// Near where the boundary lies within `close` of the point along the ray:
// the point is then no farther than that from it on either side. None where
// the ray meets nothing up to `reach`, or meets the boundary at a tangent
// or on a face's edge: a solid classifier tells then. (A classifier's rays
// run through the whole body: on a body of long spline faces, a thread's,
// it took 60 ms a point in a debug build, 40 times as long as the rounding
// it checked; a short ray meets only the faces near the point.)
std::optional<RaySide> ray_side(BoundaryRays& boundary, const gp_Pnt& point, const gp_Dir& direction, double close,
                                double reach);

// The side of `point` by rays the whole way through the body (`through`
// longer than its box's diagonal) in a few fixed directions skew to the
// axes (a body's faces and edges mostly run along them), the first that
// tells (ray_side): Inside or Outside; Near where one finds the boundary
// within `tolerance` / kRayTransverse of the point (it may lie within
// `tolerance` of it, on it for a classifier); none where none tells
// (mitcad#1796).
std::optional<RaySide> skew_ray_side(BoundaryRays& boundary, const gp_Pnt& point, double tolerance,
                                     double through);

// A ray length that runs through the whole of a shape from any point in its
// box (twice its box's diagonal); 0 for an empty shape.
double length_through(const TopoDS_Shape& shape);

// Which side of a closed body's boundary points lie on, as
// BRepClass3d_SolidClassifier tells, rays through the body asked first
// (skew_ray_side), the classifier only where they cannot tell
// (mitcad#1796): a classifier measures its ray against every edge whose box
// it crosses, and a modelled thread's or a loft's spline edges span the
// body, tens of milliseconds a point. Both are made once, when first
// needed.
class PointSide {
public:
  explicit PointSide(const TopoDS_Shape& body);
  PointSide(const PointSide&) = delete;
  PointSide& operator=(const PointSide&) = delete;
  ~PointSide();

  // IN, OUT, or ON within `tolerance` of the boundary, as
  // BRepClass3d_SolidClassifier(body).Perform(point, tolerance) gives it
  // (rays tell IN or OUT only for a point farther than `tolerance` from
  // the faces they cross, which all but a point that near an edge is).
  TopAbs_State state(const gp_Pnt& point, double tolerance);

  // Where a ray from `point` along `direction` first enters the body within
  // `reach` (mitcad#4528): the distance along it to its first crossing of
  // the boundary, where `point` lies outside the body (the crossing's face
  // turned against the ray, or a point halfway there outside where the ray
  // meets the boundary on an edge or at a tangent); none where it crosses
  // nothing that near, and none where `point` lies inside the body or on
  // its boundary (the ray leaves the body first). Exact along the ray: a
  // wall however thin is met. Where the faces cannot be asked along rays
  // (BoundaryRays not done), points a fortieth of `reach` apart tell, and
  // between the last outside and the first not, halving down to a
  // millionth of it (the last outside is the answer).
  std::optional<double> entry(const gp_Pnt& point, const gp_Dir& direction, double reach);

private:
  TopoDS_Shape body_;
  std::unique_ptr<BoundaryRays> rays_;
  double through_ = 0.0;
  std::unique_ptr<BRepClass3d_SolidClassifier> classifier_;
};

} // namespace mitcad::geometry::detail
