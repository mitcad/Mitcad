// SPDX-License-Identifier: MIT
#include "mitcad/analysis/compare.hpp"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <limits>
#include <memory>
#include <optional>
#include <string>
#include <tuple>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BOPAlgo_BOP.hxx>
#include <BOPAlgo_Operation.hxx>
#include <BOPAlgo_PaveFiller.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_ExtPC.hxx>
#include <BRepTools.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <Extrema_ExtAlgo.hxx>
#include <Extrema_ExtFlag.hxx>
#include <Extrema_ExtPS.hxx>
#include <Extrema_POnSurf.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressScope.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <OSD_Parallel.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "convert.hpp"

namespace mitcad::analysis {

namespace {

using Clock = std::chrono::steady_clock;

// When the comparison is to stop; none without a limit.
using Deadline = std::optional<Clock::time_point>;

bool over(const Deadline& deadline) { return deadline && Clock::now() >= *deadline; }

// A progress indicator that shows nothing and asks OCCT's algorithms to
// stop at the deadline.
class Timer final : public Message_ProgressIndicator {
public:
  explicit Timer(Clock::time_point deadline) : m_deadline(deadline) {}

protected:
  bool UserBreak() override { return Clock::now() >= m_deadline; }
  void Show(const Message_ProgressScope&, const bool) override {}

private:
  Clock::time_point m_deadline;
};

bool has_solid(const TopoDS_Shape& shape) { return TopExp_Explorer(shape, TopAbs_SOLID).More(); }

double solid_volume(const TopoDS_Shape& shape) {
  return std::abs(volume_properties(shape, true).Mass());
}

// The volumes of a - b and of b - a, each nothing when its boolean
// operation fails or does not finish by the deadline. Both cuts are built
// from one intersection of the two shapes: the intersection is the same
// for both (the two shapes' vertices, edges and faces against each other),
// and on nearly coincident bodies it is nearly all of a cut's time (its
// edge/face stage alone ran over 30 s each way on a 229-face body, while
// building a cut from it took a tenth of a second, mitcad#5280).
std::pair<std::optional<double>, std::optional<double>> differences(const TopoDS_Shape& a, const TopoDS_Shape& b,
                                                                    double fuzzy, const Deadline& deadline) {
  if (over(deadline)) {
    return {std::nullopt, std::nullopt};
  }
  const bool solid_a = has_solid(a);
  const bool solid_b = has_solid(b);
  if (!solid_a || !solid_b) {
    return {solid_a ? solid_volume(a) : 0.0, solid_b ? solid_volume(b) : 0.0};
  }
  BOPAlgo_PaveFiller intersection;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(a);
  arguments.Append(b);
  intersection.SetArguments(arguments);
  // The shapes are the model's bodies, which other results share: a
  // destructive boolean gives their edges p-curves and tolerances.
  intersection.SetNonDestructive(true);
  if (fuzzy > 0.0) {
    intersection.SetFuzzyValue(fuzzy);
  }
  try {
    if (deadline) {
      const Handle(Message_ProgressIndicator) timer = new Timer(*deadline);
      intersection.Perform(timer->Start());
    } else {
      intersection.Perform();
    }
  } catch (const Standard_Failure&) {
    return {std::nullopt, std::nullopt};
  }
  if (intersection.HasErrors()) {
    return {std::nullopt, std::nullopt};
  }
  // CUT: a - b; CUT21: b - a, the tool less the argument.
  const auto cut = [&](BOPAlgo_Operation operation) -> std::optional<double> {
    if (over(deadline)) {
      return std::nullopt;
    }
    BOPAlgo_BOP builder;
    builder.AddArgument(a);
    builder.AddTool(b);
    builder.SetOperation(operation);
    try {
      if (deadline) {
        const Handle(Message_ProgressIndicator) timer = new Timer(*deadline);
        builder.PerformWithFiller(intersection, timer->Start());
      } else {
        builder.PerformWithFiller(intersection);
      }
    } catch (const Standard_Failure&) {
      return std::nullopt;
    }
    if (builder.HasErrors()) {
      return std::nullopt;
    }
    return solid_volume(builder.Shape());
  };
  std::optional<double> a_minus_b = cut(BOPAlgo_CUT);
  std::optional<double> b_minus_a = cut(BOPAlgo_CUT21);
  return {a_minus_b, b_minus_a};
}

// The faces of a shape without its solids, so that distances are measured
// to the surface also from points inside.
TopoDS_Shape surface_of(const TopoDS_Shape& shape) {
  BRep_Builder builder;
  TopoDS_Compound faces;
  builder.MakeCompound(faces);
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    builder.Add(faces, it.Current());
  }
  return faces;
}

// Runs `each(k)` for every index below `count` on all cores (on the calling
// thread below 8), then throws the first index's error, if any; a crash
// inside OCCT on another thread is its index's error too.
template <class F>
void on_all_cores(std::size_t count, F&& each) {
  std::vector<std::exception_ptr> errors(count);
  OSD_Parallel::For(
      0, static_cast<int>(count),
      [&](int i) {
        const auto k = static_cast<std::size_t>(i);
        try {
          OCC_CATCH_SIGNALS
          each(k);
        } catch (...) {
          errors[k] = std::current_exception();
        }
      },
      count < 8);
  for (const std::exception_ptr& error : errors) {
    if (error) {
      std::rethrow_exception(error);
    }
  }
}

// The points sampled on a shape, in the order they are to be measured:
// the first `first_round` of them one on each face that has any.
struct Samples {
  std::vector<gp_Pnt> points;
  std::size_t first_round = 0;
};

// The points inside a face on a `side` x `side` grid of its parameter box
// (`side` odd), the middle first, where a fillet or a bulge deviates
// most, then outwards ring by ring.
std::vector<gp_Pnt> face_grid(const BRepAdaptor_Surface& surface, const BRepTopAdaptor_FClass2d& classifier,
                              double u0, double u1, double v0, double v1, int side) {
  const int middle = side / 2;
  std::vector<std::pair<int, int>> cells;
  cells.reserve(static_cast<std::size_t>(side) * static_cast<std::size_t>(side));
  for (int i = 0; i < side; ++i) {
    for (int j = 0; j < side; ++j) {
      cells.emplace_back(i, j);
    }
  }
  const auto ring = [middle](const std::pair<int, int>& cell) {
    return std::max(std::abs(cell.first - middle), std::abs(cell.second - middle));
  };
  std::stable_sort(cells.begin(), cells.end(),
                   [&ring](const std::pair<int, int>& p, const std::pair<int, int>& q) { return ring(p) < ring(q); });
  std::vector<gp_Pnt> points;
  for (const auto& [i, j] : cells) {
    const double u = u0 + (u1 - u0) * (i + 0.5) / side;
    const double v = v0 + (v1 - v0) * (j + 0.5) / side;
    if (classifier.Perform(gp_Pnt2d(u, v)) == TopAbs_IN) {
      points.push_back(surface.Value(u, v));
    }
  }
  return points;
}

// The points inside a face, about `count` of them, on a grid of its
// parameter box; none where no grid has a point inside.
std::vector<gp_Pnt> points_on(const TopoDS_Face& face, std::size_t count) {
  // An odd grid samples the middle of the parameter range.
  const auto side = static_cast<int>(std::ceil(std::sqrt(static_cast<double>(count)))) | 1;
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const BRepAdaptor_Surface surface(face);
  const BRepTopAdaptor_FClass2d classifier(face, Precision::PConfusion());
  std::vector<gp_Pnt> points = face_grid(surface, classifier, u0, u1, v0, v1, side);
  // A narrow face (a strip, a corner patch, a triangle in a corner of its
  // parameter box) may have no point of the grid inside: finer grids,
  // odd too, until one has, as many points as its share at most.
  for (int finer = 2 * side + 1; points.empty() && finer <= 63; finer = 2 * finer + 1) {
    points = face_grid(surface, classifier, u0, u1, v0, v1, finer);
    if (points.size() > count) {
      points.resize(count);
    }
  }
  return points;
}

using ShapeSet = NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>;
using Ancestors =
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// Whether a face of `area` (mm²) is narrower than `width` (mm): its area at
// most `width` times the diagonal of its box, which is no more than its
// mean width for a strip and about its size for a compact face, as the
// .f3d import counts a stored body's slivers (mitcad#4832). Never when
// `width` is 0.
bool narrower_than(const TopoDS_Face& face, double area, double width) {
  if (!(width > 0.0)) {
    return false;
  }
  Bnd_Box box;
  BRepBndLib::Add(face, box, false);
  if (box.IsVoid() || box.IsOpen()) {
    return false;
  }
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  const double diagonal = std::sqrt((x1 - x0) * (x1 - x0) + (y1 - y0) * (y1 - y0) + (z1 - z0) * (z1 - z0));
  return area <= width * diagonal;
}

// Whether a face `owners` names is one of `slivers` (false for a vertex or
// an edge of no face).
bool touches(const NCollection_List<TopoDS_Shape>& owners, const ShapeSet& slivers) {
  for (const TopoDS_Shape& face : owners) {
    if (slivers.Contains(face)) {
      return true;
    }
  }
  return false;
}

// Points on the faces of a shape: a grid in each face's parameter range
// with about `target` points over the whole area, plus the vertices and the
// midpoints of the edges. They come in the order that reaches every face
// first (mitcad#4992): one point of each face (its middle one), the edges'
// midpoints, the faces' other points a round over the faces at a time,
// then the vertices. (Face by face, a comparison its time cut short had
// measured some faces only: a body with four small corner faces 0.067 mm
// off read as within 0.00001 mm.)
//
// Faces narrower than `sliver_width` (narrower_than; 0: none) give no
// points, nor do the vertices and edges that bound such a face, also
// where they bound another face too: the points of a sliver measure its
// length, not its width. A body stored in an .f3d file kept a needle of
// four planes under a micrometre wide, 2.5 mm long, standing on a rounded
// tooth's tip where the file's rounding ended on the tip's edges, and its
// top vertex measured 2.1 mm from the replay's body, whose volume was the
// file's within 5e-7 (mitcad#5063). Another stored body's rounding stopped
// 0.16 mm short of its edge's end, keeping a piece of the sharp edge and a
// sliver of the face beside it; that edge piece and its inner end bound
// the neighbouring face as well, and measure how far the sliver reaches,
// 0.024 mm from the kernel's rounding on the same body (mitcad#5097). The
// neighbours' interior points are sampled as before.
Samples sample(const TopoDS_Shape& shape, std::size_t target, double* area = nullptr, double sliver_width = 0.0) {
  std::vector<std::pair<TopoDS_Face, double>> faces;
  double total = 0.0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    faces.emplace_back(TopoDS::Face(it.Current()), 0.0);
  }
  // (Only the points' shares of the faces come from the areas, so they are
  // the quick ones, and the faces take them on all cores: exact and one
  // after another they took 5 to 11 s a body of some 250 faces, its whole
  // time, and no point was measured, mitcad#6072.)
  std::vector<TopoDS_Face> each;
  each.reserve(faces.size());
  for (const auto& [face, face_area] : faces) {
    each.push_back(face);
  }
  const std::vector<double> areas = sampling_areas(each);
  for (std::size_t k = 0; k < faces.size(); ++k) {
    faces[k].second = areas[k];
    total += areas[k];
  }
  if (area != nullptr) {
    *area = total;
  }
  ShapeSet slivers;
  for (const auto& [face, face_area] : faces) {
    if (narrower_than(face, face_area, sliver_width)) {
      slivers.Add(face);
    }
  }
  // Each face's points, on all cores (mitcad#7336: one face after another
  // the set-up of a comparison of two bodies of 300 faces took 1.1 s), then
  // in the faces' order.
  std::vector<std::pair<TopoDS_Face, std::size_t>> sampled;
  for (const auto& [face, face_area] : faces) {
    TopLoc_Location location;
    if (BRep_Tool::Surface(face, location).IsNull() || slivers.Contains(face)) {
      continue;
    }
    const double share = total > 0.0 ? static_cast<double>(target) * face_area / total : 0.0;
    sampled.emplace_back(face, std::max<std::size_t>(4, static_cast<std::size_t>(std::lround(share))));
  }
  std::vector<std::vector<gp_Pnt>> on_faces(sampled.size());
  on_all_cores(sampled.size(),
               [&](std::size_t k) { on_faces[k] = points_on(sampled[k].first, sampled[k].second); });
  on_faces.erase(std::remove_if(on_faces.begin(), on_faces.end(),
                                [](const std::vector<gp_Pnt>& points) { return points.empty(); }),
                 on_faces.end());
  Samples out;
  std::size_t rounds = 0;
  for (const std::vector<gp_Pnt>& points : on_faces) {
    out.points.push_back(points.front());
    rounds = std::max(rounds, points.size());
  }
  out.first_round = out.points.size();
  // (The faces of each vertex and edge only where there are slivers.)
  Ancestors vertex_faces;
  Ancestors edge_faces;
  if (!slivers.IsEmpty()) {
    TopExp::MapShapesAndAncestors(shape, TopAbs_VERTEX, TopAbs_FACE, vertex_faces);
    TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, edge_faces);
  }
  const auto on_slivers = [&slivers](const Ancestors& owners, const TopoDS_Shape& item) {
    const NCollection_List<TopoDS_Shape>* found = owners.Seek(item);
    return found != nullptr && touches(*found, slivers);
  };
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
    if (BRep_Tool::Degenerated(edge) || !BRep_Tool::IsGeometric(edge) || on_slivers(edge_faces, edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    out.points.push_back(curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())));
  }
  for (std::size_t k = 1; k < rounds; ++k) {
    for (const std::vector<gp_Pnt>& points : on_faces) {
      if (k < points.size()) {
        out.points.push_back(points[k]);
      }
    }
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
  TopExp::MapShapes(shape, TopAbs_VERTEX, vertices);
  for (int i = 1; i <= vertices.Extent(); ++i) {
    if (on_slivers(vertex_faces, vertices(i))) {
      continue;
    }
    out.points.push_back(BRep_Tool::Pnt(TopoDS::Vertex(vertices(i))));
  }
  return out;
}

// The squared distance of a point from a box (0 inside it, and for a void
// box, which bounds nothing it could leave out).
double square_distance(const Bnd_Box& box, const gp_Pnt& p) {
  if (box.IsVoid()) {
    return 0.0;
  }
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  const double dx = std::max({x0 - p.X(), 0.0, p.X() - x1});
  const double dy = std::max({y0 - p.Y(), 0.0, p.Y() - y1});
  const double dz = std::max({z0 - p.Z(), 0.0, p.Z() - z1});
  return dx * dx + dy * dy + dz * dz;
}

// The values of a parameter that name the same point as `value` on a
// surface periodic in it with `period` (whole periods apart) and lie in
// [low, high] within `tolerance`: `value` itself first. Only `value` when
// the surface is not periodic in it.
std::vector<double> period_shifts(double value, bool periodic, double period, double low, double high,
                                  double tolerance) {
  std::vector<double> values{value};
  if (!periodic || !(period > 0.0) || !(high >= low)) {
    return values;
  }
  // A face's box spans a few turns at most; more than this is no face.
  constexpr double most = 64.0;
  const double below = std::ceil((low - tolerance - value) / period);
  const double above = std::floor((high + tolerance - value) / period);
  if (!(below <= above)) {
    return values;
  }
  const int first = static_cast<int>(std::max(below, -most));
  const int last = static_cast<int>(std::min(above, most));
  for (int k = first; k <= last; ++k) {
    if (k != 0) {
      values.push_back(value + k * period);
    }
  }
  return values;
}

// A point's projection onto a face: the minima of its distance to the
// face's surface whose parameters lie in the face. Set up as
// BRepExtrema_ExtPF does, but that one classifies each minimum in the
// face's parameters only at the one value its surface projection gives,
// moved into the period that starts at the low end of the face's
// parameter box. A face of a periodic surface whose curves run over more
// than one period (a wall winding round a cylinder several times, its
// curves starting whole turns off the surface's range; the hook design of
// mitcad#4542, mitcad#4604) lies at that value in one turn only: on the
// other turns the face was taken as absent and the distance fell to its
// edges. Here each minimum is classified at every value whole periods
// apart that lies in the face's parameter box, and lies in the face when
// any of them does.
//
// On a free-form face (a B-spline, a Bezier, an offset or a swept surface)
// that projection is a gradient search started from the minima of a grid
// of the surface's points, and it keeps only the searches that end within
// the parameter tolerance in OCCT's iteration limit: one that does not
// (a doubly curved spline, its derivatives changing at the knots) gives no
// minimum, and the point's distance fell to the face's edges or another
// face. A torus a rounding made as a spline, of the file's torus's area,
// measured 0.95 mm from a point lying on that torus (mitcad#4866). So a
// free-form face also keeps points inside it on a grid of its parameters:
// the nearest of them bounds the distance (it is a point of the face), and
// a descent on the surface from it to the foot of the point, inside the
// face, gives the distance there. Both are distances to points of the
// face, so the measure never reads less than the face's true distance.
class FaceProjection {
public:
  explicit FaceProjection(const TopoDS_Face& face) : m_face(face) {
    m_surface.Initialize(face, false);
    const GeomAbs_SurfaceType type = m_surface.GetType();
    if (type == GeomAbs_OtherSurface) {
      return;
    }
    m_free_form = type != GeomAbs_Plane && type != GeomAbs_Cylinder && type != GeomAbs_Cone &&
                  type != GeomAbs_Sphere && type != GeomAbs_Torus;
    m_tolerance = BRep_Tool::Tolerance(face);
    const double tolerance = std::min(m_tolerance, Precision::Confusion());
    m_tolerance_u = std::max(m_surface.UResolution(tolerance), Precision::PConfusion());
    m_tolerance_v = std::max(m_surface.VResolution(tolerance), Precision::PConfusion());
    BRepTools::UVBounds(face, m_u0, m_u1, m_v0, m_v1);
    m_periodic_u = m_surface.IsUPeriodic();
    m_periodic_v = m_surface.IsVPeriodic();
    m_period_u = m_periodic_u ? m_surface.UPeriod() : 0.0;
    m_period_v = m_periodic_v ? m_surface.VPeriod() : 0.0;
    // The nearest point inside a face is a minimum of the distance (or on
    // its boundary, which the edges give): the maxima are left out.
    m_extrema.SetFlag(Extrema_ExtFlag_MIN);
    m_extrema.SetAlgo(Extrema_ExtAlgo_Grad);
    m_extrema.Initialize(m_surface, m_u0, m_u1, m_v0, m_v1, m_tolerance_u, m_tolerance_v);
    m_ready = true;
  }

  FaceProjection(const FaceProjection&) = delete;
  FaceProjection& operator=(const FaceProjection&) = delete;

  // Whether its surface is free-form: its projection searches a grid of
  // the surface's points, which `quick` leaves out.
  bool free_form() const { return m_free_form; }

  // The time the questions whether points lie in the face took so far, its
  // classifier's set-up included (mitcad#4992: OCCT's exact classifier,
  // asked before the polygons, took 9.0 s of a body's 325 points).
  Clock::duration classified_spent() const { return m_classified_spent; }

  // Lowers `best` to the squared distance of `p` from a point inside the
  // face where the distance has a minimum, when one is nearer. A point
  // found within `enough` (a squared distance) needs no search from the
  // face's seeds.
  void nearer(const gp_Pnt& p, double& best, double enough = 0.0) {
    if (!m_ready) {
      return;
    }
    project(p, best);
    // A point found on the face needs nothing more.
    if (m_free_form && best > std::max(Precision::SquareConfusion(), enough)) {
      nearer_from_seeds(p, best);
    }
  }

  // The quick search of `p` (mitcad#5494): on an elementary surface the
  // whole projection, which is closed-form; on a free-form one the descent
  // from the nearest of the face's seeds only, without the gradient search
  // over the grid of its surface's points. A modelled thread's flank, one
  // spline face over all its turns, has a grid of 44 x 1001 points, and
  // each point measured near it went over the whole grid: a body of 106
  // faces with such threads measured a quarter of its points in its ten
  // seconds. Lowers `best` to distances of points of the face only, as
  // `nearer` does.
  void quick(const gp_Pnt& p, double& best) {
    if (!m_ready) {
      return;
    }
    if (m_free_form) {
      nearer_from_seeds(p, best);
    } else {
      project(p, best);
    }
  }

  // What `nearer` adds to `quick` for the same point: the gradient search
  // of a free-form face (an elementary one's projection is whole).
  void rest(const gp_Pnt& p, double& best) {
    if (m_ready && m_free_form) {
      project(p, best);
    }
  }

private:
  // Lowers `best` to the squared distance of `p` from the nearest minimum
  // of its distance to the surface that lies inside the face, when that is
  // nearer: the surface's projection (on a free-form surface the gradient
  // search from the minima of a grid of its points).
  void project(const gp_Pnt& p, double& best) {
    m_extrema.Perform(p);
    if (m_extrema.IsDone()) {
      // The nearest minimum first: the first inside the face is the one,
      // and the others need no classification (each one walks the face's
      // edges, mitcad#4992).
      std::vector<std::pair<double, int>> minima;
      for (int i = 1; i <= m_extrema.NbExt(); ++i) {
        const double d = m_extrema.SquareDistance(i);
        if (d < best) {
          minima.emplace_back(d, i);
        }
      }
      std::sort(minima.begin(), minima.end());
      for (const auto& [d, i] : minima) {
        double u = 0.0;
        double v = 0.0;
        m_extrema.Point(i).Parameter(u, v);
        if (inside(u, v)) {
          best = d;
          break;
        }
      }
    }
  }

  // A point inside the face, at parameters (u, v).
  struct Seed {
    double u;
    double v;
    gp_Pnt point;
  };

  // The seeds of a free-form face: the points of a grid in the face's
  // parameter box that lie inside it (as `sample` takes them), set up at
  // the first point measured and kept for the others.
  void seed() {
    m_seeded = true;
    // An odd side samples the middle of the parameter box; 625 points are
    // as many surface evaluations and classifications once per face, and a
    // scan of them per point is cheaper than one gradient search. A spline
    // of many knot spans one way (a thread's flank over all its turns,
    // mitcad#5494) gets two seeds a span that way, so that the nearest
    // seed of a point on the face lies on the point's own turn, where the
    // descent from it ends at the point's foot: 25 seeds over a dozen turns
    // left two a turn, and the nearest one often lay a turn away.
    int side_u = 25;
    int side_v = 25;
    if (m_surface.GetType() == GeomAbs_BSplineSurface) {
      side_u = seeds_along(m_surface.NbUKnots() - 1, m_u1 - m_u0,
                           m_surface.LastUParameter() - m_surface.FirstUParameter());
      side_v = seeds_along(m_surface.NbVKnots() - 1, m_v1 - m_v0,
                           m_surface.LastVParameter() - m_surface.FirstVParameter());
    }
    // (At most as many as 25 by 401: where both ways have many spans, the
    // side with more seeds gives way.)
    constexpr int most_seeds = 25 * 401;
    while (side_u * side_v > most_seeds && std::max(side_u, side_v) > 25) {
      if (side_u > side_v) {
        side_u = std::max(25, side_u * 3 / 4);
      } else {
        side_v = std::max(25, side_v * 3 / 4);
      }
    }
    const Clock::time_point started = Clock::now();
    const BRepTopAdaptor_FClass2d& classifier = boundary();
    m_seeds.reserve(static_cast<std::size_t>(side_u) * static_cast<std::size_t>(side_v));
    for (int i = 0; i < side_u; ++i) {
      for (int j = 0; j < side_v; ++j) {
        const double u = m_u0 + (m_u1 - m_u0) * (i + 0.5) / side_u;
        const double v = m_v0 + (m_v1 - m_v0) * (j + 0.5) / side_v;
        const TopAbs_State state = classifier.Perform(gp_Pnt2d(u, v), false);
        if (state == TopAbs_IN || state == TopAbs_ON) {
          m_seeds.push_back(Seed{u, v, m_surface.Value(u, v)});
        }
      }
    }
    m_classified_spent += Clock::now() - started;
  }

  // Seeds along one parameter of a spline: two a knot span of the part of
  // its `range` the face's box spans (`spans` in all over the range), 25
  // at least and 401 at most.
  static int seeds_along(int spans, double spanned, double range) {
    if (spans <= 0 || !(range > 0.0) || !(spanned > 0.0)) {
      return 25;
    }
    const double within = std::ceil(static_cast<double>(spans) * std::min(1.0, spanned / range));
    return static_cast<int>(std::clamp(2.0 * within + 1.0, 25.0, 401.0));
  }

  // The face's classifier in its parameters, set up at its first use: its
  // outline as polygons, within whose deflection it classifies a point
  // exactly (BRepClass_FaceClassifier), elsewhere by the polygons. The
  // exact classifier for every point walked every edge's curve: the bore
  // of a tapped hole, one cylinder face over all the thread's turns, is
  // bounded by two helices of hundreds of spans (mitcad#5494).
  const BRepTopAdaptor_FClass2d& boundary() {
    if (!m_boundary) {
      m_boundary = std::make_unique<BRepTopAdaptor_FClass2d>(m_face, m_tolerance);
    }
    return *m_boundary;
  }

  // Lowers `best` to the squared distance of `p` from the face's nearest
  // seed, and from the point a descent on the surface from that seed ends
  // at, when it lies inside the face and is nearer.
  void nearer_from_seeds(const gp_Pnt& p, double& best) {
    if (!m_seeded) {
      seed();
    }
    const Seed* nearest = nullptr;
    double from_seed = std::numeric_limits<double>::infinity();
    for (const Seed& item : m_seeds) {
      const double d = p.SquareDistance(item.point);
      if (d < from_seed) {
        from_seed = d;
        nearest = &item;
      }
    }
    if (nearest == nullptr) {
      return;
    }
    best = std::min(best, from_seed);
    double u = nearest->u;
    double v = nearest->v;
    const double d = descend(p, u, v);
    if (d < best && inside(u, v)) {
      best = d;
    }
  }

  // Moves (u, v) on the face's surface, within the face's parameter box, to
  // where the distance of `p` has a minimum: Gauss-Newton steps on the
  // squared distance, each halved until it brings the surface's point
  // nearer, until a step falls within the parameter tolerance or brings it
  // no nearer. Every point it passes is a point of the surface, so the
  // squared distance it returns is one of the surface's at (u, v).
  double descend(const gp_Pnt& p, double& u, double& v) const {
    gp_Pnt s;
    gp_Vec du;
    gp_Vec dv;
    m_surface.D1(u, v, s, du, dv);
    double d = s.SquareDistance(p);
    constexpr int most_steps = 64;
    constexpr int most_halvings = 16;
    for (int step = 0; step < most_steps && d > 0.0; ++step) {
      const gp_Vec r(s, p);
      const double a = du.Dot(du);
      const double b = du.Dot(dv);
      const double c = dv.Dot(dv);
      const double ru = r.Dot(du);
      const double rv = r.Dot(dv);
      const double det = a * c - b * b;
      double su = 0.0;
      double sv = 0.0;
      if (det > 1e-12 * a * c && det > 0.0) {
        su = (c * ru - b * rv) / det;
        sv = (a * rv - b * ru) / det;
      } else {
        // Where the derivatives are parallel or one vanishes (a pole of the
        // surface), each parameter alone.
        su = a > 0.0 ? ru / a : 0.0;
        sv = c > 0.0 ? rv / c : 0.0;
      }
      // At the minimum the step vanishes.
      const bool last = std::abs(su) <= m_tolerance_u && std::abs(sv) <= m_tolerance_v;
      bool nearer = false;
      double t = 1.0;
      for (int halving = 0; halving < most_halvings && !nearer; ++halving) {
        const double nu = std::clamp(u + t * su, m_u0, m_u1);
        const double nv = std::clamp(v + t * sv, m_v0, m_v1);
        gp_Pnt ns;
        gp_Vec ndu;
        gp_Vec ndv;
        m_surface.D1(nu, nv, ns, ndu, ndv);
        const double nd = ns.SquareDistance(p);
        if (nd < d) {
          nearer = true;
          u = nu;
          v = nv;
          s = ns;
          du = ndu;
          dv = ndv;
          d = nd;
        }
        t *= 0.5;
      }
      if (last || !nearer) {
        break;
      }
    }
    return d;
  }

  bool inside(double u, double v) {
    const Clock::time_point started = Clock::now();
    const bool found = inside_at_some_turn(u, v);
    m_classified_spent += Clock::now() - started;
    return found;
  }

  bool inside_at_some_turn(double u, double v) {
    const std::vector<double> us = period_shifts(u, m_periodic_u, m_period_u, m_u0, m_u1, m_tolerance_u);
    const std::vector<double> vs = period_shifts(v, m_periodic_v, m_period_v, m_v0, m_v1, m_tolerance_v);
    const BRepTopAdaptor_FClass2d& classifier = boundary();
    for (const double at_u : us) {
      for (const double at_v : vs) {
        // (Each shift as it is: they are the periods' values already.)
        const TopAbs_State state = classifier.Perform(gp_Pnt2d(at_u, at_v), false);
        if (state == TopAbs_IN || state == TopAbs_ON) {
          return true;
        }
      }
    }
    return false;
  }

  TopoDS_Face m_face;
  // The projection points to this adaptor, so the object stays put.
  BRepAdaptor_Surface m_surface;
  Extrema_ExtPS m_extrema;
  std::unique_ptr<BRepTopAdaptor_FClass2d> m_boundary;
  std::vector<Seed> m_seeds;
  Clock::duration m_classified_spent{};
  bool m_seeded = false;
  bool m_free_form = false;
  bool m_ready = false;
  double m_tolerance = 0.0;
  double m_tolerance_u = 0.0;
  double m_tolerance_v = 0.0;
  double m_u0 = 0.0;
  double m_u1 = 0.0;
  double m_v0 = 0.0;
  double m_v1 = 0.0;
  bool m_periodic_u = false;
  bool m_periodic_v = false;
  double m_period_u = 0.0;
  double m_period_v = 0.0;
};

// What the distances of a shape's points took, for the import's trace
// (mitcad#5494).
struct DistanceCost {
  // The points measured: found at a vertex, by the quick search, and
  // searched in full.
  std::size_t at_vertex = 0;
  std::size_t quick_found = 0;
  std::size_t in_full = 0;
  // The quick searches' time, then the full searches' of the elementary
  // faces, the free-form ones (and how many) and the edges (how many).
  Clock::duration quick{};
  Clock::duration elementary{};
  Clock::duration free_form{};
  std::size_t free_form_searches = 0;
  Clock::duration edges{};
  std::size_t edge_searches = 0;
};

// Distances of points from the faces of a shape, their edges and their
// vertices: the nearest of the points on a face where the distance has a
// minimum inside it, the nearest points on the edges and the vertices, as
// BRepExtrema_DistShapeShape measures them from a vertex. That one sets up
// each face's projection again for every point, and for a B-spline face
// the projection first evaluates a grid of the surface's points over all
// its spans: a side lofted along rails has 320 spans of degree 3 along the
// loft and 12 of degree 9 around it, some 100 000 points, and a comparison
// of such a body with its mirror image took two minutes, all of it in
// these grids (mitcad#2595). Here each face's and edge's projection is
// set up once, its grid built at its first point and kept for the others,
// and as BRepExtrema_DistShapeShape does, a face or edge whose bounding box
// lies farther than the nearest distance found so far is left out. A face
// is measured with FaceProjection, which finds it also on the turns of a
// periodic surface past the first (mitcad#4604). With a resolution, a
// point found that near the shape (on a vertex or a face) is measured:
// the faces and edges left are not tried (mitcad#4992).
//
// With a resolution, the faces and edges whose boxes lie within it are
// first searched quickly (mitcad#5494): an elementary face by its whole
// projection, a free-form face by the descent from its nearest seed, an
// edge by a descent along its curve from the nearest of its points. A
// point that lies on the shape (nearly every point of nearly equal shapes)
// is found so without the free-form faces' grid searches and the edges'
// projections, which on a modelled thread's whole faces and helices took
// milliseconds a point. Only a point not found within the resolution so
// is searched in full, as before.
class SurfaceDistance {
public:
  explicit SurfaceDistance(const TopoDS_Shape& shape, double resolution = 0.0)
      : m_enough(resolution > 0.0 ? resolution * resolution : 0.0) {
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
    TopExp::MapShapes(shape, TopAbs_VERTEX, vertices);
    for (int i = 1; i <= vertices.Extent(); ++i) {
      m_vertices.push_back(BRep_Tool::Pnt(TopoDS::Vertex(vertices(i))));
    }
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
    TopExp::MapShapes(shape, TopAbs_EDGE, edges);
    for (int i = 1; i <= edges.Extent(); ++i) {
      const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
      if (BRep_Tool::Degenerated(edge) || !BRep_Tool::IsGeometric(edge)) {
        continue;
      }
      Edge item;
      BRepBndLib::Add(edge, item.box, false);
      // The projection keeps the edge's curve; it does not move once set up.
      item.projection = std::make_unique<BRepExtrema_ExtPC>();
      item.projection->Initialize(edge);
      item.curve = std::make_unique<BRepAdaptor_Curve>(edge);
      m_edges.push_back(std::move(item));
    }
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
    TopExp::MapShapes(shape, TopAbs_FACE, faces);
    std::vector<TopoDS_Face> each;
    for (int i = 1; i <= faces.Extent(); ++i) {
      each.push_back(TopoDS::Face(faces(i)));
    }
    // (Each face's projection is its own: on all cores, mitcad#7336.)
    m_faces.resize(each.size());
    on_all_cores(each.size(), [&](std::size_t k) {
      BRepBndLib::Add(each[k], m_faces[k].box, false);
      m_faces[k].projection = std::make_unique<FaceProjection>(each[k]);
    });
  }

  // The distance of `p` from the shape; nothing when no vertex, edge or
  // face gave one.
  std::optional<double> operator()(const gp_Pnt& p) {
    double best = std::numeric_limits<double>::infinity();
    for (const gp_Pnt& vertex : m_vertices) {
      best = std::min(best, p.SquareDistance(vertex));
    }
    if (best <= m_enough) {
      ++m_cost.at_vertex;
      return std::sqrt(best);
    }
    const Order faces = nearest_first(m_faces, p);
    Order edges;
    bool edges_ordered = false;
    // The quick search of the faces and edges within the resolution
    // (mitcad#5494): only those can give a distance within it.
    if (m_enough > 0.0) {
      const Clock::time_point started = Clock::now();
      edges = nearest_first(m_edges, p);
      edges_ordered = true;
      const bool found = quick(p, faces, edges, best);
      m_cost.quick += Clock::now() - started;
      if (found) {
        ++m_cost.quick_found;
        return std::sqrt(best);
      }
    }
    ++m_cost.in_full;
    // The faces first, nearest box first: a point on or near a face finds
    // its distance there, and the boxes of the others leave them out.
    for (const auto& [box, k] : faces) {
      if (box > best) {
        break;
      }
      Face& item = m_faces[k];
      const Clock::time_point started = Clock::now();
      if (m_enough > 0.0 && box <= m_enough) {
        // (Searched quickly already.)
        item.projection->rest(p, best);
      } else {
        item.projection->nearer(p, best, m_enough);
      }
      if (item.projection->free_form()) {
        m_cost.free_form += Clock::now() - started;
        ++m_cost.free_form_searches;
      } else {
        m_cost.elementary += Clock::now() - started;
      }
      if (best <= m_enough) {
        return std::sqrt(best);
      }
    }
    if (!edges_ordered) {
      edges = nearest_first(m_edges, p);
    }
    const Clock::time_point edges_started = Clock::now();
    const TopoDS_Vertex at = BRepBuilderAPI_MakeVertex(p).Vertex();
    for (const auto& [box, k] : edges) {
      if (box > best) {
        break;
      }
      Edge& item = m_edges[k];
      ++m_cost.edge_searches;
      item.projection->Perform(at);
      if (!item.projection->IsDone()) {
        continue;
      }
      for (int i = 1; i <= item.projection->NbExt(); ++i) {
        best = std::min(best, item.projection->SquareDistance(i));
      }
    }
    m_cost.edges += Clock::now() - edges_started;
    if (!std::isfinite(best)) {
      return std::nullopt;
    }
    return std::sqrt(best);
  }

  // What its distances took so far.
  const DistanceCost& cost() const { return m_cost; }

  // The time the faces' questions whether points lie in them took so far
  // (mitcad#4992).
  Clock::duration classified_spent() const {
    Clock::duration spent{};
    for (const Face& item : m_faces) {
      spent += item.projection->classified_spent();
    }
    return spent;
  }

private:
  struct Face {
    Bnd_Box box;
    std::unique_ptr<FaceProjection> projection;
  };
  struct Edge {
    Bnd_Box box;
    std::unique_ptr<BRepExtrema_ExtPC> projection;
    // Its curve, and points along it with their parameters for the quick
    // search, set up at its first one.
    std::unique_ptr<BRepAdaptor_Curve> curve;
    std::vector<std::pair<double, gp_Pnt>> seeds;
    bool seeded = false;
  };

  // The items' indices by the squared distance of their boxes from a point,
  // nearest first, each with that distance.
  using Order = std::vector<std::pair<double, std::size_t>>;

  template <class Item>
  static Order nearest_first(const std::vector<Item>& items, const gp_Pnt& p) {
    Order order;
    order.reserve(items.size());
    for (std::size_t k = 0; k < items.size(); ++k) {
      order.emplace_back(square_distance(items[k].box, p), k);
    }
    std::sort(order.begin(), order.end());
    return order;
  }

  // The quick search of `p` (mitcad#5494): the faces, then the edges, whose
  // boxes lie within the resolution, each by its quick search; whether one
  // gave a distance within the resolution. Lowers `best` to distances of
  // points of the shape only.
  bool quick(const gp_Pnt& p, const Order& faces, const Order& edges, double& best) {
    for (const auto& [box, k] : faces) {
      if (box > m_enough) {
        break;
      }
      m_faces[k].projection->quick(p, best);
      if (best <= m_enough) {
        return true;
      }
    }
    for (const auto& [box, k] : edges) {
      if (box > m_enough) {
        break;
      }
      along_edge(m_edges[k], p, best);
      if (best <= m_enough) {
        return true;
      }
    }
    return false;
  }

  // Lowers `best` to the squared distance of `p` from the edge's nearest
  // seed, and from the point a descent along its curve from that seed ends
  // at: points of the edge, so never nearer than the edge is. A helix of a
  // modelled thread, one edge over all its turns, has hundreds of spans,
  // and its projection samples every span for every point; the edge's
  // middle of the other shape lies on it, and so do the vertices the other
  // shape has along it where its faces are split (mitcad#5494).
  static void along_edge(Edge& item, const gp_Pnt& p, double& best) {
    const BRepAdaptor_Curve& curve = *item.curve;
    const double t0 = curve.FirstParameter();
    const double t1 = curve.LastParameter();
    if (!item.seeded) {
      item.seeded = true;
      // Four points a knot span of a spline (17 at least, 2001 at most),
      // 17 along any other curve.
      int count = 17;
      if (curve.GetType() == GeomAbs_BSplineCurve) {
        count = std::clamp(4 * (curve.NbKnots() - 1) + 1, 17, 2001);
      }
      if (t1 > t0) {
        item.seeds.reserve(static_cast<std::size_t>(count));
        for (int k = 0; k < count; ++k) {
          const double t = t0 + (t1 - t0) * k / (count - 1);
          item.seeds.emplace_back(t, curve.Value(t));
        }
      }
    }
    const std::pair<double, gp_Pnt>* nearest = nullptr;
    double from_seed = std::numeric_limits<double>::infinity();
    for (const auto& seed : item.seeds) {
      const double d = p.SquareDistance(seed.second);
      if (d < from_seed) {
        from_seed = d;
        nearest = &seed;
      }
    }
    if (nearest == nullptr) {
      return;
    }
    best = std::min(best, from_seed);
    const double tolerance = std::max(curve.Resolution(Precision::Confusion()), Precision::PConfusion());
    best = std::min(best, descend_along(curve, p, nearest->first, t0, t1, tolerance));
  }

  // The squared distance of `p` from the curve's point at the parameter a
  // descent from `t` ends at, within [t0, t1]: Gauss-Newton steps on the
  // squared distance, each halved until it brings the curve's point
  // nearer, until a step falls within `tolerance` or brings it no nearer.
  // Every point it passes is a point of the curve.
  static double descend_along(const BRepAdaptor_Curve& curve, const gp_Pnt& p, double t, double t0, double t1,
                              double tolerance) {
    gp_Pnt c;
    gp_Vec d1;
    curve.D1(t, c, d1);
    double d = c.SquareDistance(p);
    constexpr int most_steps = 64;
    constexpr int most_halvings = 16;
    for (int step = 0; step < most_steps && d > 0.0; ++step) {
      const double a = d1.Dot(d1);
      if (!(a > 0.0)) {
        break;
      }
      // (The curve's point less `p`, along its tangent.)
      const double s = -gp_Vec(p, c).Dot(d1) / a;
      const bool last = std::abs(s) <= tolerance;
      bool nearer = false;
      double f = 1.0;
      for (int halving = 0; halving < most_halvings && !nearer; ++halving) {
        const double nt = std::clamp(t + f * s, t0, t1);
        gp_Pnt nc;
        gp_Vec nd1;
        curve.D1(nt, nc, nd1);
        const double nd = nc.SquareDistance(p);
        if (nd < d) {
          nearer = true;
          t = nt;
          c = nc;
          d1 = nd1;
          d = nd;
        }
        f *= 0.5;
      }
      if (last || !nearer) {
        break;
      }
    }
    return d;
  }

  // The squared resolution (0: none).
  double m_enough = 0.0;
  std::vector<gp_Pnt> m_vertices;
  std::vector<Edge> m_edges;
  std::vector<Face> m_faces;
  DistanceCost m_cost;
};

// One direction of a comparison: the points sampled on one shape, measured
// from the other's surface one at a time.
class Direction {
public:
  Direction(const TopoDS_Shape& shape, std::size_t target, const TopoDS_Shape& other, double resolution,
            double* area, double sliver_width = 0.0)
      : m_samples(sample(shape, target, area, sliver_width)), m_surface(surface_of(other)),
        m_measurable(TopExp_Explorer(m_surface, TopAbs_FACE).More()), m_distance(m_surface, resolution) {
    m_result.points = m_samples.points.size();
  }

  Direction(const Direction&) = delete;
  Direction& operator=(const Direction&) = delete;

  // Every point tried (none when the other shape has no face).
  bool done() const { return !m_measurable || m_next >= m_samples.points.size(); }

  // The share of its points tried.
  double progress() const {
    return m_samples.points.empty() ? 1.0
                                    : static_cast<double>(m_next) / static_cast<double>(m_samples.points.size());
  }

  // Measures the next point.
  void measure_next() {
    const Clock::time_point started = Clock::now();
    const gp_Pnt& p = m_samples.points[m_next++];
    const std::optional<double> found = m_distance(p);
    m_spent += Clock::now() - started;
    if (!found) {
      return;
    }
    const double d = *found;
    m_sum += d * d;
    ++m_result.samples;
    if (d > m_result.max || m_result.samples == 1) {
      m_result.max = d;
      m_result.at = detail::vec(p);
    }
  }

  Deviation result() const {
    Deviation out = m_result;
    if (out.samples > 0) {
      out.rms = std::sqrt(m_sum / static_cast<double>(out.samples));
    }
    out.every_face = m_measurable && !m_samples.points.empty() && m_next >= m_samples.first_round;
    out.seconds = std::chrono::duration<double>(m_spent).count();
    // Where it went, for the import's report (mitcad#4992).
    const DistanceCost& spent = m_distance.cost();
    out.searched = spent.in_full;
    out.searched_seconds = std::chrono::duration<double>(spent.elementary + spent.free_form + spent.edges).count();
    out.free_form_seconds = std::chrono::duration<double>(spent.free_form).count();
    out.classified_seconds = std::chrono::duration<double>(m_distance.classified_spent()).count();
    return out;
  }

  // Every point measured.
  bool complete() const { return !m_samples.points.empty() && m_result.samples == m_samples.points.size(); }

  // What its points' distances took (mitcad#5494).
  const DistanceCost& cost() const { return m_distance.cost(); }

private:
  Samples m_samples;
  TopoDS_Shape m_surface;
  bool m_measurable = false;
  SurfaceDistance m_distance;
  Deviation m_result;
  double m_sum = 0.0;
  std::size_t m_next = 0;
  Clock::duration m_spent{};
};

// Measures the directions' points in turns, by the deadline and at most
// `most` points in all (0: all): the one with the smaller share of its
// points tried goes next, so that both get their share of the time, and
// each reaches all its faces early (`sample`'s order). One direction
// measured first took the whole time on a body of 31 faces: 561 points one
// way and none the other, its four corner faces off by 0.067 mm unseen
// (mitcad#4992).
void measure(const std::vector<Direction*>& directions, const Deadline& deadline, std::size_t most) {
  std::size_t measured = 0;
  for (;;) {
    Direction* next = nullptr;
    for (Direction* direction : directions) {
      if (!direction->done() && (next == nullptr || direction->progress() < next->progress())) {
        next = direction;
      }
    }
    if (next == nullptr || over(deadline) || (most > 0 && measured >= most)) {
      return;
    }
    next->measure_next();
    ++measured;
  }
}

// Whether MITCAD_IMPORT_TRACE is set (the import's trace).
bool import_trace_on() {
  static const bool on = [] {
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_IMPORT_TRACE") != 0 || value == nullptr) {
      return false;
    }
    std::free(value);
    return true;
#else
    return std::getenv("MITCAD_IMPORT_TRACE") != nullptr;
#endif
  }();
  return on;
}

double seconds_of(Clock::duration duration) { return std::chrono::duration<double>(duration).count(); }

// Where one direction's time went, in words, for the import's trace
// (mitcad#5494).
std::string cost_words(const char* which, double setup, const Deviation& deviation, const DistanceCost& cost) {
  char text[640];
  std::snprintf(text, sizeof text,
                "%s: set up in %.2f s (its points sampled, the other's faces and edges prepared), %zu of %zu "
                "points measured in %.2f s: %zu at a vertex, %zu by the quick search (%.2f s in all), %zu "
                "searched in full (elementary faces %.2f s, free-form faces %.2f s in %zu searches, edges "
                "%.2f s in %zu searches)",
                which, setup, deviation.samples, deviation.points, deviation.seconds, cost.at_vertex,
                cost.quick_found, seconds_of(cost.quick), cost.in_full, seconds_of(cost.elementary),
                seconds_of(cost.free_form), cost.free_form_searches, seconds_of(cost.edges), cost.edge_searches);
  return text;
}

} // namespace

std::vector<std::optional<double>> surface_distances(const std::vector<gp_Pnt>& points,
                                                     const TopoDS_Shape& shape) {
  std::vector<std::optional<double>> result;
  result.reserve(points.size());
  SurfaceDistance distance(surface_of(shape));
  for (const gp_Pnt& p : points) {
    result.push_back(distance(p));
  }
  return result;
}

bool plausible_differences(double differences, double max_deviation, double area, double fuzzy) {
  return differences <= 4.0 * (max_deviation + fuzzy) * area;
}

Comparison compare(const TopoDS_Shape& a, const TopoDS_Shape& b, const CompareOptions& options) {
  if (a.IsNull() || b.IsNull()) {
    throw Error("cannot compare a null shape");
  }
  Comparison result;
  Deadline deadline;
  if (options.seconds > 0.0) {
    deadline = Clock::now() + std::chrono::duration_cast<Clock::duration>(
                                  std::chrono::duration<double>(options.seconds));
  }
  // The deviations first: with a time limit, the booleans (which may not
  // finish) get what is left.
  // Both directions' points first, then measured in turns (mitcad#4992).
  double area_a = 0.0;
  double area_b = 0.0;
  // (Each step's time for the import's trace, mitcad#5494.)
  const Clock::time_point setup_started = Clock::now();
  Direction a_to_b(a, options.samples, b, options.resolution, &area_a);
  const Clock::time_point a_set_up = Clock::now();
  std::optional<Direction> b_to_a;
  std::vector<Direction*> directions{&a_to_b};
  if (options.symmetric) {
    // B's slivers give no points (mitcad#5063).
    b_to_a.emplace(b, options.samples, a, options.resolution, &area_b, options.b_sliver_width);
    directions.push_back(&*b_to_a);
  }
  const Clock::time_point b_set_up = Clock::now();
  measure(directions, deadline, options.most_points);
  result.a_to_b = a_to_b.result();
  result.complete = a_to_b.complete();
  if (b_to_a) {
    result.b_to_a = b_to_a->result();
    result.complete = result.complete && b_to_a->complete();
  }
  // Whether every point was measured both ways.
  const bool sampled = result.complete && options.symmetric;
  result.max_deviation = std::max(result.a_to_b.max, result.b_to_a.max);

  // (An infinite limit: never, whatever was sampled; mitcad#4917.)
  const bool never = std::isinf(options.booleans_above) && options.booleans_above > 0.0;
  const bool booleans = !never && !(sampled && options.booleans_above > 0.0 &&
                                    result.max_deviation <= options.booleans_above);
  const Clock::time_point volumes_started = Clock::now();
  TopoDS_Shape solids_a;
  TopoDS_Shape solids_b;
  if (options.volumes || booleans) {
    solids_a = oriented_solids(a);
    solids_b = oriented_solids(b);
  }
  double volume_a = 0.0;
  double volume_b = 0.0;
  if (options.volumes) {
    volume_a = result.volume_a = solid_volume(solids_a);
    volume_b = result.volume_b = solid_volume(solids_b);
  }
  // Where the comparison's time went: each direction's setup and points,
  // and the volumes (mitcad#5494: a body of 106 faces measured a quarter
  // of its points in its ten seconds).
  if (import_trace_on()) {
    const std::string first = cost_words("the first's points", seconds_of(a_set_up - setup_started),
                                         result.a_to_b, a_to_b.cost());
    const std::string second =
        b_to_a ? cost_words("the second's", seconds_of(b_set_up - a_set_up), result.b_to_a, b_to_a->cost())
               : std::string("the second's not measured");
    std::fprintf(stderr, "geometry: compare: %s; %s; the volumes in %.2f s\n", first.c_str(), second.c_str(),
                 seconds_of(Clock::now() - volumes_started));
  }
  if (booleans) {
    std::tie(result.a_minus_b, result.b_minus_a) = differences(solids_a, solids_b, options.fuzzy, deadline);
  }
  // With every point measured, differences the deviations rule out are a
  // boolean that took the shapes as apart: unknown.
  if (sampled && result.a_minus_b && result.b_minus_a &&
      !plausible_differences(*result.a_minus_b + *result.b_minus_a, result.max_deviation, area_a + area_b,
                             options.fuzzy)) {
    result.a_minus_b.reset();
    result.b_minus_a.reset();
  }
  if (result.a_minus_b && result.b_minus_a) {
    if (!options.volumes) {
      volume_a = solid_volume(solids_a);
      volume_b = solid_volume(solids_b);
    }
    const double larger = std::max(volume_a, volume_b);
    result.relative_difference = larger > 0.0 ? (*result.a_minus_b + *result.b_minus_a) / larger : 0.0;
  }

  result.bounds_a = bounds(a);
  result.bounds_b = bounds(b);
  if (!result.bounds_a.empty && !result.bounds_b.empty) {
    const Bounds& p = result.bounds_a;
    const Bounds& q = result.bounds_b;
    result.bounds_difference =
        std::max({std::abs(p.min.x - q.min.x), std::abs(p.min.y - q.min.y),
                  std::abs(p.min.z - q.min.z), std::abs(p.max.x - q.max.x),
                  std::abs(p.max.y - q.max.y), std::abs(p.max.z - q.max.z)});
  }
  return result;
}

} // namespace mitcad::analysis
