// SPDX-License-Identifier: MIT
#include "mitcad/analysis/compare.hpp"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdlib>
#include <limits>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepClass_FaceClassifier.hxx>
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
#include <Precision.hxx>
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

// Volume of a - b, or nothing when the boolean operation fails or does
// not finish by the deadline.
std::optional<double> difference(const TopoDS_Shape& a, const TopoDS_Shape& b, double fuzzy,
                                 const Deadline& deadline) {
  if (over(deadline)) {
    return std::nullopt;
  }
  if (!has_solid(a)) {
    return 0.0;
  }
  if (!has_solid(b)) {
    return solid_volume(a);
  }
  BRepAlgoAPI_Cut cut;
  NCollection_List<TopoDS_Shape> object;
  NCollection_List<TopoDS_Shape> tool;
  object.Append(a);
  tool.Append(b);
  cut.SetArguments(object);
  cut.SetTools(tool);
  // The shapes are the model's bodies, which other results share: a
  // destructive boolean gives their edges p-curves and tolerances.
  cut.SetNonDestructive(true);
  if (fuzzy > 0.0) {
    cut.SetFuzzyValue(fuzzy);
  }
  if (deadline) {
    const Handle(Message_ProgressIndicator) timer = new Timer(*deadline);
    cut.Build(timer->Start());
  } else {
    cut.Build();
  }
  if (!cut.IsDone() || cut.HasErrors()) {
    return std::nullopt;
  }
  return solid_volume(cut.Shape());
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
    const GProp_GProps props = surface_properties(it.Current());
    faces.emplace_back(TopoDS::Face(it.Current()), props.Mass());
    total += props.Mass();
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
  std::vector<std::vector<gp_Pnt>> on_faces;
  for (const auto& [face, face_area] : faces) {
    TopLoc_Location location;
    if (BRep_Tool::Surface(face, location).IsNull() || slivers.Contains(face)) {
      continue;
    }
    const double share = total > 0.0 ? static_cast<double>(target) * face_area / total : 0.0;
    const auto count = std::max<std::size_t>(4, static_cast<std::size_t>(std::lround(share)));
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
    if (!points.empty()) {
      on_faces.push_back(std::move(points));
    }
  }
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

  // Lowers `best` to the squared distance of `p` from a point inside the
  // face where the distance has a minimum, when one is nearer. A point
  // found within `enough` (a squared distance) needs no search from the
  // face's seeds.
  void nearer(const gp_Pnt& p, double& best, double enough = 0.0) {
    if (!m_ready) {
      return;
    }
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
    // A point found on the face needs nothing more.
    if (m_free_form && best > std::max(Precision::SquareConfusion(), enough)) {
      nearer_from_seeds(p, best);
    }
  }

private:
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
    // scan of them per point is cheaper than one gradient search.
    constexpr int side = 25;
    const BRepTopAdaptor_FClass2d classifier(m_face, Precision::PConfusion());
    m_seeds.reserve(static_cast<std::size_t>(side * side));
    for (int i = 0; i < side; ++i) {
      for (int j = 0; j < side; ++j) {
        const double u = m_u0 + (m_u1 - m_u0) * (i + 0.5) / side;
        const double v = m_v0 + (m_v1 - m_v0) * (j + 0.5) / side;
        const TopAbs_State state = classifier.Perform(gp_Pnt2d(u, v));
        if (state == TopAbs_IN || state == TopAbs_ON) {
          m_seeds.push_back(Seed{u, v, m_surface.Value(u, v)});
        }
      }
    }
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
    const std::vector<double> us = period_shifts(u, m_periodic_u, m_period_u, m_u0, m_u1, m_tolerance_u);
    const std::vector<double> vs = period_shifts(v, m_periodic_v, m_period_v, m_v0, m_v1, m_tolerance_v);
    for (const double at_u : us) {
      for (const double at_v : vs) {
        m_classifier.Perform(m_face, gp_Pnt2d(at_u, at_v), m_tolerance);
        const TopAbs_State state = m_classifier.State();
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
  BRepClass_FaceClassifier m_classifier;
  std::vector<Seed> m_seeds;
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
      m_edges.push_back(std::move(item));
    }
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
    TopExp::MapShapes(shape, TopAbs_FACE, faces);
    for (int i = 1; i <= faces.Extent(); ++i) {
      Face item;
      const TopoDS_Face& face = TopoDS::Face(faces(i));
      BRepBndLib::Add(face, item.box, false);
      item.projection = std::make_unique<FaceProjection>(face);
      m_faces.push_back(std::move(item));
    }
  }

  // The distance of `p` from the shape; nothing when no vertex, edge or
  // face gave one.
  std::optional<double> operator()(const gp_Pnt& p) {
    double best = std::numeric_limits<double>::infinity();
    for (const gp_Pnt& vertex : m_vertices) {
      best = std::min(best, p.SquareDistance(vertex));
    }
    if (best <= m_enough) {
      return std::sqrt(best);
    }
    // The faces first, nearest box first: a point on or near a face finds
    // its distance there, and the boxes of the others leave them out.
    for (const std::size_t k : nearest_first(m_faces, p)) {
      Face& item = m_faces[k];
      if (square_distance(item.box, p) > best) {
        break;
      }
      item.projection->nearer(p, best, m_enough);
      if (best <= m_enough) {
        return std::sqrt(best);
      }
    }
    const TopoDS_Vertex at = BRepBuilderAPI_MakeVertex(p).Vertex();
    for (const std::size_t k : nearest_first(m_edges, p)) {
      Edge& item = m_edges[k];
      if (square_distance(item.box, p) > best) {
        break;
      }
      item.projection->Perform(at);
      if (!item.projection->IsDone()) {
        continue;
      }
      for (int i = 1; i <= item.projection->NbExt(); ++i) {
        best = std::min(best, item.projection->SquareDistance(i));
      }
    }
    if (!std::isfinite(best)) {
      return std::nullopt;
    }
    return std::sqrt(best);
  }

private:
  struct Face {
    Bnd_Box box;
    std::unique_ptr<FaceProjection> projection;
  };
  struct Edge {
    Bnd_Box box;
    std::unique_ptr<BRepExtrema_ExtPC> projection;
  };

  // The items' indices by the distance of their boxes from `p`.
  template <class Item>
  static std::vector<std::size_t> nearest_first(const std::vector<Item>& items, const gp_Pnt& p) {
    std::vector<std::pair<double, std::size_t>> order;
    order.reserve(items.size());
    for (std::size_t k = 0; k < items.size(); ++k) {
      order.emplace_back(square_distance(items[k].box, p), k);
    }
    std::sort(order.begin(), order.end());
    std::vector<std::size_t> indices;
    indices.reserve(order.size());
    for (const auto& entry : order) {
      indices.push_back(entry.second);
    }
    return indices;
  }

  // The squared resolution (0: none).
  double m_enough = 0.0;
  std::vector<gp_Pnt> m_vertices;
  std::vector<Edge> m_edges;
  std::vector<Face> m_faces;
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
    return out;
  }

  // Every point measured.
  bool complete() const { return !m_samples.points.empty() && m_result.samples == m_samples.points.size(); }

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
  Direction a_to_b(a, options.samples, b, options.resolution, &area_a);
  std::optional<Direction> b_to_a;
  std::vector<Direction*> directions{&a_to_b};
  if (options.symmetric) {
    // B's slivers give no points (mitcad#5063).
    b_to_a.emplace(b, options.samples, a, options.resolution, &area_b, options.b_sliver_width);
    directions.push_back(&*b_to_a);
  }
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

  const TopoDS_Shape solids_a = oriented_solids(a);
  const TopoDS_Shape solids_b = oriented_solids(b);
  result.volume_a = solid_volume(solids_a);
  result.volume_b = solid_volume(solids_b);
  // (An infinite limit: never, whatever was sampled; mitcad#4917.)
  const bool never = std::isinf(options.booleans_above) && options.booleans_above > 0.0;
  if (!never &&
      !(sampled && options.booleans_above > 0.0 && result.max_deviation <= options.booleans_above)) {
    result.a_minus_b = difference(solids_a, solids_b, options.fuzzy, deadline);
    result.b_minus_a = difference(solids_b, solids_a, options.fuzzy, deadline);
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
    const double larger = std::max(result.volume_a, result.volume_b);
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
