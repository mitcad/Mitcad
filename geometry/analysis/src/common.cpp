// SPDX-License-Identifier: MIT
#include "mitcad/analysis/common.hpp"

#include <algorithm>
#include <array>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <map>
#include <memory>
#include <numeric>
#include <optional>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBndLib.hxx>
#include <BRepGProp_Domain.hxx>
#include <BRepGProp_Face.hxx>
#include <BRepGProp_MeshProps.hxx>
#include <BRepGProp_Sinert.hxx>
#include <BRepGProp_Vinert.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_Shape.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Message_ProgressScope.hxx>
#include <Message_ThreadUserBreak.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_Map.hxx>
#include <OSD_Parallel.hxx>
#include <Poly_Triangulation.hxx>
#include <Precision.hxx>
#include <Standard_DomainError.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Mat.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <math.hxx>
#include <math_Vector.hxx>

#include "body_faces.hpp"
#include "convert.hpp"
#include "face_integral.hpp"
#include "mitcad/analysis/trimmed_box.hpp"

namespace mitcad::analysis {

namespace detail {

bool has_mesh_faces(const TopoDS_Shape& shape) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    if (BRep_Tool::Surface(TopoDS::Face(it.Current()), location).IsNull()) {
      return true;
    }
  }
  return false;
}

bool closed_mesh(const TopoDS_Shape& shape, const StopAsked& stop) {
  constexpr int kAskEvery = 4096;
  // Each triangle edge, keyed by its end points, must be used exactly twice.
  using Point = std::array<double, 3>;
  std::map<std::pair<Point, Point>, int> edges;
  bool any = false;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> mesh =
        BRep_Tool::Triangulation(TopoDS::Face(it.Current()), location);
    if (mesh.IsNull()) {
      return false;
    }
    const gp_Trsf transform = location.Transformation();
    for (int i = 1; i <= mesh->NbTriangles(); ++i) {
      if (stop && i % kAskEvery == 0 && stop()) {
        throw Stopped();
      }
      int n[3] = {0, 0, 0};
      mesh->Triangle(i).Get(n[0], n[1], n[2]);
      Point p[3];
      for (int k = 0; k < 3; ++k) {
        const gp_Pnt q = mesh->Node(n[k]).Transformed(transform);
        p[k] = {q.X(), q.Y(), q.Z()};
      }
      // Degenerate triangles (at poles of the surface) enclose nothing.
      if (p[0] == p[1] || p[1] == p[2] || p[0] == p[2]) {
        continue;
      }
      for (int k = 0; k < 3; ++k) {
        const Point& a = p[k];
        const Point& b = p[(k + 1) % 3];
        ++edges[a < b ? std::make_pair(a, b) : std::make_pair(b, a)];
      }
      any = true;
    }
  }
  if (!any) {
    return false;
  }
  for (const auto& [edge, count] : edges) {
    if (count != 2) {
      return false;
    }
  }
  return true;
}

} // namespace detail

Bounds bounds(const TopoDS_Shape& shape) {
  Bounds result;
  if (shape.IsNull()) {
    return result;
  }
  Bnd_Box box;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    TopLoc_Location location;
    if (!BRep_Tool::Surface(face, location).IsNull()) {
      // OCCT's optimal box samples the surface over the whole parameter
      // rectangle the boundary spans and fails where it has no value beyond
      // the face (a shelled body's inner offset faces): the face's own box
      // then (trimmed_face_box, mitcad#2633, mitcad#2668), which throws
      // only when the face cannot be boxed at all.
      Bnd_Box face_box;
      try {
        BRepBndLib::AddOptimal(face, face_box, false, false);
      } catch (const Standard_DomainError&) {
        face_box = trimmed_face_box(face);
      }
      if (!face_box.IsVoid()) {
        box.Add(face_box);
      }
      continue;
    }
    // A mesh face: its nodes, without the face tolerance.
    const occ::handle<Poly_Triangulation> mesh = BRep_Tool::Triangulation(face, location);
    if (!mesh.IsNull()) {
      const gp_Trsf transform = location.Transformation();
      for (int i = 1; i <= mesh->NbNodes(); ++i) {
        box.Add(mesh->Node(i).Transformed(transform));
      }
    }
  }
  // Edges and vertices outside faces (wires, points).
  for (TopExp_Explorer it(shape, TopAbs_EDGE, TopAbs_FACE); it.More(); it.Next()) {
    BRepBndLib::AddOptimal(it.Current(), box, false, false);
  }
  for (TopExp_Explorer it(shape, TopAbs_VERTEX, TopAbs_EDGE); it.More(); it.Next()) {
    BRepBndLib::AddOptimal(it.Current(), box, false, false);
  }
  if (box.IsVoid()) {
    return result;
  }
  box.Get(result.min.x, result.min.y, result.min.z, result.max.x, result.max.y, result.max.z);
  result.empty = false;
  return result;
}

namespace {

// The point the integrals of a shape are taken about: the mean of its
// vertices, as OCCT takes it (any point gives the same totals; a near one
// keeps them accurate).
gp_Pnt reference_point(const TopoDS_Shape& shape) {
  gp_XYZ sum(0.0, 0.0, 0.0);
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_VERTEX); it.More(); it.Next()) {
    sum += BRep_Tool::Pnt(TopoDS::Vertex(it.Current())).XYZ();
    ++count;
  }
  return gp_Pnt(count > 0 ? sum / count : sum);
}

using detail::Integral;

std::atomic<std::size_t> integrated_faces{0}; // faces_integrated()

// OCCT's fixed rule, for a face reaching to infinity.
template <class Inert>
GProp_GProps unbounded_face(const TopoDS_Face& face, const gp_Pnt& at) {
  BRepGProp_Face surface(face);
  Inert props;
  props.SetLocation(at);
  if (face.NbChildren() == 0) {
    props.Perform(surface);
  } else {
    BRepGProp_Domain domain(face);
    props.Perform(surface, domain);
  }
  return props;
}

// Whether the import's trace is on (MITCAD_IMPORT_TRACE set): slow sums
// name their slowest faces (trace_slow).
bool trace_on() {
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

const char* surface_kind(int type) {
  switch (static_cast<GeomAbs_SurfaceType>(type)) {
  case GeomAbs_Plane:
    return "plane";
  case GeomAbs_Cylinder:
    return "cylinder";
  case GeomAbs_Cone:
    return "cone";
  case GeomAbs_Sphere:
    return "sphere";
  case GeomAbs_Torus:
    return "torus";
  case GeomAbs_BezierSurface:
    return "Bezier";
  case GeomAbs_BSplineSurface:
    return "B-spline";
  case GeomAbs_SurfaceOfRevolution:
    return "revolution";
  case GeomAbs_SurfaceOfExtrusion:
    return "extrusion";
  case GeomAbs_OffsetSurface:
    return "offset";
  default:
    return "other";
  }
}

// What each face's integral took, kept when the trace is on.
struct Timing {
  bool on = trace_on();
  std::chrono::steady_clock::time_point started = std::chrono::steady_clock::now();
  std::vector<double> seconds;
  std::vector<detail::IntegralCost> costs;

  explicit Timing(std::size_t faces) {
    if (on) {
      seconds.assign(faces, 0.0);
      costs.assign(faces, detail::IntegralCost());
    }
  }

  detail::IntegralCost* cost(std::size_t k) { return on ? &costs[k] : nullptr; }

  // Runs one face's integration, timed when the trace is on.
  template <class F>
  void time(std::size_t k, F&& f) {
    if (!on) {
      f();
      return;
    }
    const auto t0 = std::chrono::steady_clock::now();
    f();
    seconds[k] = std::chrono::duration<double>(std::chrono::steady_clock::now() - t0).count();
  }

  // The slowest faces of a sum that took over a second, on stderr.
  void report(const char* what) const {
    if (!on) {
      return;
    }
    const double all = std::chrono::duration<double>(std::chrono::steady_clock::now() - started).count();
    if (all < 1.0) {
      return;
    }
    std::vector<std::size_t> order(seconds.size());
    std::iota(order.begin(), order.end(), std::size_t{0});
    std::sort(order.begin(), order.end(), [&](std::size_t a, std::size_t b) { return seconds[a] > seconds[b]; });
    const double cpu = std::accumulate(seconds.begin(), seconds.end(), 0.0);
    std::fprintf(stderr, "analysis trace: %s of %zu faces: %.2f s (%.2f s on all threads); the slowest:\n", what,
                 seconds.size(), all, cpu);
    for (std::size_t i = 0; i < order.size() && i < 5; ++i) {
      const std::size_t k = order[i];
      const detail::IntegralCost& c = costs[k];
      std::fprintf(stderr,
                   "analysis trace:   number %zu in the body, %s surface: %.2f s, %zu pieces across x %zu along, "
                   "%zu boundary curves, %zu boundary points, %zu surface points evaluated\n",
                   k + 1, surface_kind(c.surface), seconds[k], c.across_pieces, c.along_pieces, c.curves,
                   c.boundary_points, c.evaluations);
    }
  }
};

// A face's integral about `at`: over its triangles for a mesh face, span by
// span over its surface otherwise (detail::integrate_face).
std::optional<GProp_GProps> face_integral(const TopoDS_Face& face, const gp_Pnt& at, Integral integral,
                                          detail::IntegralCost* cost = nullptr, const StopAsked& stop = {}) {
  TopLoc_Location location;
  if (BRep_Tool::Surface(face, location).IsNull()) {
    const occ::handle<Poly_Triangulation>& mesh = BRep_Tool::Triangulation(face, location);
    if (mesh.IsNull() || mesh->NbNodes() == 0 || mesh->NbTriangles() == 0) {
      return std::nullopt;
    }
    BRepGProp_MeshProps props(integral == Integral::Volume ? BRepGProp_MeshProps::Vinert
                                                           : BRepGProp_MeshProps::Sinert);
    props.SetLocation(at);
    props.Perform(mesh, location, face.Orientation());
    return props;
  }
  if (std::optional<GProp_GProps> props =
          detail::integrate_face(face, at, integral, cost, detail::Across::Auto, &stop)) {
    return props;
  }
  if (integral == Integral::Volume) {
    return unbounded_face<BRepGProp_Vinert>(face, at);
  }
  return unbounded_face<BRepGProp_Sinert>(face, at);
}

// What stops the work of the calling thread's faces: `stop`, or without one
// the break its kernel work is asked for (the scope OCCT's algorithms ask,
// Message_ThreadUserBreak: Check Geometry's cancel, mitcad#7907). Asked from
// the faces' threads, so the scope must outlive the work.
StopAsked asked_here(const StopAsked& stop) {
  const Message_ProgressScope* const scope = Message_ThreadUserBreak::Scope();
  if (stop || scope == nullptr) {
    return stop;
  }
  return [scope] { return scope->UserBreak(); };
}

// Runs `each(k)` for every face index on all cores (on one below 8 faces),
// then throws the first face's error, if any. Once `stop` asks, no other
// face starts, and it throws Stopped.
template <class F>
void for_each_face(std::size_t count, F&& each, const StopAsked& stop = {}) {
  std::vector<std::exception_ptr> errors(count);
  OSD_Parallel::For(
      0, static_cast<int>(count),
      [&](int i) {
        const auto k = static_cast<std::size_t>(i);
        try {
          if (stop && stop()) {
            throw Stopped();
          }
          each(k);
        } catch (...) {
          errors[k] = std::current_exception();
        }
      },
      count < 8);
  for (std::size_t k = 0; k < count; ++k) {
    if (errors[k]) {
      std::rethrow_exception(errors[k]);
    }
  }
}

// The faces' integrals, each face on its own.
std::vector<std::optional<GProp_GProps>> each_face(const std::vector<TopoDS_Face>& faces, const gp_Pnt& at,
                                                   Integral integral, const StopAsked& stop = {}) {
  std::vector<std::optional<GProp_GProps>> parts(faces.size());
  Timing timing(faces.size());
  const StopAsked asked = asked_here(stop);
  for_each_face(
      faces.size(),
      [&](std::size_t k) {
        timing.time(k, [&] { parts[k] = face_integral(faces[k], at, integral, timing.cost(k), asked); });
      },
      asked);
  timing.report(integral == Integral::Volume ? "volume integral" : "surface integral");
  return parts;
}

// The integrals added in the faces' order.
GProp_GProps sum_in_order(const std::vector<std::optional<GProp_GProps>>& parts) {
  GProp_GProps total(gp::Origin());
  for (const std::optional<GProp_GProps>& part : parts) {
    if (part) {
      total.Add(*part);
    }
  }
  return total;
}

// The sum of the faces' integrals. The faces are integrated on all cores
// and added in their order, so the sum is the same as one face after
// another: the import measures every body of hundreds of stored states,
// which took half of a large design's time on one core.
GProp_GProps sum_of_faces(const std::vector<TopoDS_Face>& faces, const gp_Pnt& at, Integral integral,
                          const StopAsked& stop = {}) {
  return sum_in_order(each_face(faces, at, integral, stop));
}

// A face's volume and surface integrals from one pass where its surface
// allows (detail::integrate_face_both), each as face_integral gives it, and
// its volume integral reversed when that pass gave it.
struct BothIntegrals {
  std::optional<GProp_GProps> volume;
  std::optional<GProp_GProps> surface;
  std::optional<GProp_GProps> reversed_volume;
  // Whether they were taken of the face reversed (its orientation).
  bool reversed = false;
};

BothIntegrals both_integrals(const TopoDS_Face& face, const gp_Pnt& at, detail::IntegralCost* cost,
                             const StopAsked& stop) {
  BothIntegrals out;
  out.reversed = face.Orientation() == TopAbs_REVERSED;
  TopLoc_Location location;
  if (!BRep_Tool::Surface(face, location).IsNull()) {
    if (std::optional<detail::FaceIntegrals> both = detail::integrate_face_both(face, at, cost, &stop)) {
      out.volume = both->volume;
      out.surface = both->surface;
      out.reversed_volume = both->reversed_volume;
      return out;
    }
  }
  // A mesh face or one reaching to infinity: each integral on its own.
  out.volume = face_integral(face, at, Integral::Volume);
  out.surface = face_integral(face, at, Integral::Surface);
  return out;
}

// The distinct faces (by IsSame) of a shape's face lists, each integrated
// once both ways on all cores.
class FaceTable {
public:
  void add(const std::vector<TopoDS_Face>& faces) {
    for (const TopoDS_Face& face : faces) {
      if (m_index.Add(face) > static_cast<int>(m_faces.size())) {
        m_faces.push_back(face);
      }
    }
  }

  // Integrates the faces not integrated yet, always about the same point.
  // Stopped part way (Stopped), it keeps those done, and the next call goes
  // on with the others.
  void integrate(const gp_Pnt& at, const char* what, const StopAsked& stop = {}) {
    m_results.resize(m_faces.size());
    m_done.resize(m_faces.size(), 0);
    std::vector<std::size_t> left;
    for (std::size_t k = 0; k < m_faces.size(); ++k) {
      if (m_done[k] == 0) {
        left.push_back(k);
      }
    }
    Timing timing(m_faces.size());
    const StopAsked asked = asked_here(stop);
    for_each_face(
        left.size(),
        [&](std::size_t j) {
          const std::size_t k = left[j];
          timing.time(k, [&] { m_results[k] = both_integrals(m_faces[k], at, timing.cost(k), asked); });
          m_done[k] = 1;
          integrated_faces.fetch_add(1, std::memory_order_relaxed);
        },
        asked);
    timing.report(what);
  }

  // The face's volume integral as integrating it in its own orientation
  // gives it; empty when it was not integrated so (the caller integrates
  // it on its own).
  std::optional<std::optional<GProp_GProps>> volume(const TopoDS_Face& face) const {
    const int index = m_index.FindIndex(face);
    if (index <= 0) {
      return std::nullopt;
    }
    const BothIntegrals& r = m_results[static_cast<std::size_t>(index - 1)];
    if ((face.Orientation() == TopAbs_REVERSED) == r.reversed) {
      return std::optional<std::optional<GProp_GProps>>(std::in_place, r.volume);
    }
    if (r.reversed_volume) {
      return std::optional<std::optional<GProp_GProps>>(std::in_place, r.reversed_volume);
    }
    return std::nullopt;
  }

  // The face's surface integral (the same either way round).
  std::optional<GProp_GProps> surface(const TopoDS_Face& face) const {
    const int index = m_index.FindIndex(face);
    return index > 0 ? m_results[static_cast<std::size_t>(index - 1)].surface : std::nullopt;
  }

private:
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> m_index;
  std::vector<TopoDS_Face> m_faces;
  std::vector<BothIntegrals> m_results;
  std::vector<char> m_done; // (not of bool: the faces' threads write theirs at once)
};

// The volume integrals of `faces` from the table, those it has not
// integrated so on their own: as each_face(faces, at, Volume) gives them.
std::vector<std::optional<GProp_GProps>> volumes_from(const FaceTable& table, const std::vector<TopoDS_Face>& faces,
                                                     const gp_Pnt& at, bool table_at) {
  std::vector<std::optional<GProp_GProps>> parts(faces.size());
  std::vector<TopoDS_Face> apart;
  std::vector<std::size_t> apart_index;
  for (std::size_t k = 0; k < faces.size(); ++k) {
    std::optional<std::optional<GProp_GProps>> found;
    if (table_at) {
      found = table.volume(faces[k]);
    }
    if (found) {
      parts[k] = *found;
    } else {
      apart.push_back(faces[k]);
      apart_index.push_back(k);
    }
  }
  if (!apart.empty()) {
    std::vector<std::optional<GProp_GProps>> own = each_face(apart, at, Integral::Volume);
    for (std::size_t j = 0; j < apart.size(); ++j) {
      parts[apart_index[j]] = own[j];
    }
  }
  return parts;
}

using ShapeSet = NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>;

// The faces a volume integral counts, in their order: those that bound
// material (forward or reversed), of closed shells only with
// `only_closed`, a face shared by two shells once with `skip_shared`.
std::vector<TopoDS_Face> bounding_faces(const TopoDS_Shape& shape, bool only_closed, bool skip_shared) {
  ShapeSet forward;
  ShapeSet reversed;
  std::vector<TopoDS_Face> faces;
  const auto add_faces = [&](const TopoDS_Shape& part) {
    for (TopExp_Explorer it(part, TopAbs_FACE); it.More(); it.Next()) {
      const TopoDS_Face& face = TopoDS::Face(it.Current());
      const TopAbs_Orientation orientation = face.Orientation();
      if (orientation != TopAbs_FORWARD && orientation != TopAbs_REVERSED) {
        continue;
      }
      if (skip_shared && !(orientation == TopAbs_FORWARD ? forward : reversed).Add(face)) {
        continue;
      }
      faces.push_back(face);
    }
  };
  if (!only_closed) {
    add_faces(shape);
  } else {
    ShapeSet shells;
    for (TopExp_Explorer it(shape, TopAbs_SHELL); it.More(); it.Next()) {
      if ((!skip_shared || shells.Add(it.Current())) && BRep_Tool::IsClosed(it.Current())) {
        add_faces(it.Current());
      }
    }
  }
  return faces;
}

std::vector<TopoDS_Face> all_faces(const TopoDS_Shape& shape) {
  std::vector<TopoDS_Face> faces;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    faces.push_back(TopoDS::Face(it.Current()));
  }
  return faces;
}

// The surface integral of `faces` from the table (which holds them all).
GProp_GProps surface_from(const FaceTable& table, const std::vector<TopoDS_Face>& faces) {
  GProp_GProps total(gp::Origin());
  for (const TopoDS_Face& face : faces) {
    if (const std::optional<GProp_GProps> part = table.surface(face)) {
      total.Add(*part);
    }
  }
  return total;
}

// The volume integral about `at` of the strips between the face's curves of
// its edges and the edges' own curves (closed_volume), oriented with the
// face: R(t, s) = A(t) + s (C(t) - A(t)), A the curve on the face and C the
// edge's, s from 0 to 1. Its normal, the one across it times the one along
// it, points the way the face's does where the strip carries the face on
// past its boundary. Taken between the ends of the edge's C2 pieces, each in
// parts so that an edge has at least four, with eight points along a part
// and two across (exact there: of degree 2 in s).
double strips_volume(const TopoDS_Face& face, const gp_Pnt& at) {
  TopLoc_Location location;
  if (BRep_Tool::Surface(face, location).IsNull()) {
    return 0.0;
  }
  constexpr int kPoints = 8;
  constexpr int kLeastParts = 4;
  math_Vector points(1, kPoints);
  math_Vector weights(1, kPoints);
  math::GaussPoints(kPoints, points);
  math::GaussWeights(kPoints, weights);
  const double across[2] = {0.5 - 0.5 / std::sqrt(3.0), 0.5 + 0.5 / std::sqrt(3.0)};
  const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
  double total = 0.0;
  for (TopExp_Explorer it(forward, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    const TopAbs_Orientation orientation = edge.Orientation();
    if ((orientation != TopAbs_FORWARD && orientation != TopAbs_REVERSED) ||
        BRep_Tool::Tolerance(edge) <= Precision::Confusion() || BRep_Tool::Degenerated(edge) ||
        !BRep_Tool::SameParameter(edge)) {
      continue;
    }
    TopLoc_Location placed;
    double first = 0.0;
    double last = 0.0;
    double on_first = 0.0;
    double on_last = 0.0;
    if (BRep_Tool::Curve(edge, placed, first, last).IsNull() || !(first < last) ||
        Precision::IsInfinite(first) || Precision::IsInfinite(last) ||
        BRep_Tool::CurveOnSurface(edge, forward, on_first, on_last).IsNull()) {
      continue;
    }
    const BRepAdaptor_Curve own(edge);
    const BRepAdaptor_Curve on_face(edge, forward);
    const int pieces = std::max(1, own.NbIntervals(GeomAbs_C2));
    NCollection_Array1<double> ends(1, pieces + 1);
    ends.SetValue(1, first);
    ends.SetValue(pieces + 1, last);
    if (pieces > 1) {
      own.Intervals(ends, GeomAbs_C2);
    }
    const int parts = (kLeastParts + pieces - 1) / pieces;
    double strip = 0.0;
    for (int piece = 1; piece <= pieces; ++piece) {
      const double half = 0.5 * (ends.Value(piece + 1) - ends.Value(piece)) / parts;
      for (int part = 0; part < parts; ++part) {
        const double middle = ends.Value(piece) + (2 * part + 1) * half;
        for (int i = 1; i <= kPoints; ++i) {
          const double t = middle + half * points(i);
          gp_Pnt own_point;
          gp_Pnt face_point;
          gp_Vec own_tangent;
          gp_Vec face_tangent;
          own.D1(t, own_point, own_tangent);
          on_face.D1(t, face_point, face_tangent);
          const gp_Vec width(face_point, own_point);
          const gp_Vec turn = own_tangent - face_tangent;
          for (const double s : across) {
            const gp_Vec from_at(at, face_point.Translated(width * s));
            const gp_Vec normal = width.Crossed(face_tangent + turn * s);
            strip += 0.5 * half * weights(i) * from_at.Dot(normal);
          }
        }
      }
    }
    total += orientation == TopAbs_REVERSED ? -strip : strip;
  }
  // (The divergence theorem's third.)
  return (face.Orientation() == TopAbs_REVERSED ? -total : total) / 3.0;
}

} // namespace

std::size_t faces_integrated() { return integrated_faces.load(std::memory_order_relaxed); }

Measures volume_and_surface_properties(const TopoDS_Shape& shape, bool only_closed) {
  const gp_Pnt at = reference_point(shape);
  const std::vector<TopoDS_Face> faces = all_faces(shape);
  const std::vector<TopoDS_Face> bounding = bounding_faces(shape, only_closed, false);
  FaceTable table;
  table.add(faces);
  table.add(bounding);
  table.integrate(at, "volume and surface integrals");
  return {sum_in_order(volumes_from(table, bounding, at, true)), surface_from(table, faces)};
}

BodyMeasures body_measures(const TopoDS_Shape& raw, const TopoDS_Shape& oriented) {
  const gp_Pnt at = reference_point(oriented);
  const gp_Pnt raw_at = reference_point(raw);
  const std::vector<TopoDS_Face> faces = all_faces(oriented);
  const std::vector<TopoDS_Face> bounding = bounding_faces(oriented, false, false);
  FaceTable table;
  table.add(faces);
  table.add(bounding);
  table.integrate(at, "a body's volume and surface integrals");
  // (The same vertices give the same point; any other point integrates
  // the raw faces on their own.)
  const bool same_at = raw_at.X() == at.X() && raw_at.Y() == at.Y() && raw_at.Z() == at.Z();
  return {sum_in_order(volumes_from(table, bounding_faces(raw, false, false), raw_at, same_at)),
          sum_in_order(volumes_from(table, bounding, at, true)), surface_from(table, faces)};
}

namespace detail {

struct BodyFaces::State {
  // What encloses a volume: a solid, or a closed mesh body as a whole.
  struct Enclosing {
    TopoDS_Shape shape;
    bool closed_only = true;
    gp_Pnt at;
    // Its faces about its own point, where that is not the body's.
    std::unique_ptr<FaceTable> own;
  };

  TopoDS_Shape shape;
  bool laid_out = false;
  bool made = false;
  gp_Pnt at;
  std::vector<TopoDS_Face> faces;
  FaceTable table; // of all faces, about the body's point
  std::vector<Enclosing> enclosing;
  std::shared_ptr<const BodySums> sums; // once made

  static bool same_point(const gp_Pnt& a, const gp_Pnt& b) {
    return a.X() == b.X() && a.Y() == b.Y() && a.Z() == b.Z();
  }

  void lay_out(const StopAsked& stop) {
    std::vector<TopoDS_Shape> found;
    for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
      found.push_back(it.Current());
    }
    // A closed mesh body (STL, OBJ) encloses a volume without being a solid.
    if (found.empty() && has_mesh_faces(shape) && closed_mesh(shape, stop)) {
      found.push_back(shape);
    }
    at = reference_point(shape);
    faces = all_faces(shape);
    table.add(faces);
    for (const TopoDS_Shape& part : found) {
      Enclosing one;
      one.shape = part;
      one.closed_only = part.ShapeType() == TopAbs_SOLID;
      one.at = reference_point(part);
      if (!same_point(one.at, at)) {
        one.own = std::make_unique<FaceTable>();
        one.own->add(bounding_faces(part, one.closed_only, false));
      }
      enclosing.push_back(std::move(one));
    }
    laid_out = true;
  }

  // The volume integral of `one`, turned as `turned` is: as
  // volume_properties(turned, one.closed_only) gives it.
  GProp_GProps volume(const Enclosing& one, const TopoDS_Shape& turned) const {
    const gp_Pnt about = reference_point(turned);
    return sum_in_order(volumes_from(one.own ? *one.own : table, bounding_faces(turned, one.closed_only, false), about,
                                     same_point(about, one.at)));
  }
};

BodyFaces::BodyFaces(const TopoDS_Shape& shape) : m_state(std::make_unique<State>()) { m_state->shape = shape; }

BodyFaces::~BodyFaces() = default;

const TopoDS_Shape& BodyFaces::shape() const { return m_state->shape; }

void BodyFaces::make(const StopAsked& stop) {
  State& state = *m_state;
  if (state.made) {
    return;
  }
  if (!state.laid_out) {
    state.lay_out(stop);
  }
  state.table.integrate(state.at, "a body's volume and surface integrals", stop);
  for (State::Enclosing& one : state.enclosing) {
    if (one.own) {
      one.own->integrate(one.at, "a solid's volume and surface integrals", stop);
    }
  }
  std::vector<GProp_GProps> volumes;
  for (const State::Enclosing& one : state.enclosing) {
    GProp_GProps volume = state.volume(one, one.shape);
    if (volume.Mass() < 0.0) {
      // An inside-out solid: measure it the right way round.
      volume = state.volume(one, one.shape.Reversed());
    }
    if (volume.Mass() > 0.0) {
      volumes.push_back(volume);
    }
  }
  state.sums = std::make_shared<const BodySums>(BodySums{std::move(volumes), surface_from(state.table, state.faces)});
  state.made = true;
  // The sums are all that is asked for from now on.
  state.table = FaceTable();
  state.enclosing.clear();
  state.faces.clear();
}

const std::vector<GProp_GProps>& BodyFaces::volumes() const { return m_state->sums->volumes; }

const GProp_GProps& BodyFaces::surface() const { return m_state->sums->surface; }

std::shared_ptr<const BodySums> BodyFaces::sums() const { return m_state->sums; }

namespace {

// The integrals of what `props` measures, moved by a rigid motion: the point
// they are taken about and the centre go along, the matrix of inertia about
// that point turns.
class MovedProps : public GProp_GProps {
public:
  MovedProps(const GProp_GProps& props, const gp_Trsf& motion) : GProp_GProps(props) {
    const gp_Mat turn = motion.HVectorialPart();
    loc.Transform(motion);
    g.SetXYZ(g.XYZ().Multiplied(turn));
    inertia = turn.Multiplied(inertia).Multiplied(turn.Transposed());
  }
};

} // namespace

void BodyFaces::take_moved(const BodySums& source, const gp_Trsf& motion) {
  auto moved = std::make_shared<BodySums>();
  moved->volumes.reserve(source.volumes.size());
  for (const GProp_GProps& volume : source.volumes) {
    moved->volumes.push_back(MovedProps(volume, motion));
  }
  moved->surface = MovedProps(source.surface, motion);
  m_state->sums = std::move(moved);
  m_state->made = true;
}

} // namespace detail

GProp_GProps volume_properties(const TopoDS_Shape& shape, bool only_closed, bool skip_shared) {
  const gp_Pnt at = reference_point(shape);
  // A volume integral counts the faces that bound material.
  return sum_of_faces(bounding_faces(shape, only_closed, skip_shared), at, Integral::Volume);
}

GProp_GProps surface_properties(const TopoDS_Shape& shape, bool skip_shared, const StopAsked& stop) {
  const gp_Pnt at = reference_point(shape);
  ShapeSet seen;
  std::vector<TopoDS_Face> faces;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    if (!skip_shared || seen.Add(it.Current())) {
      faces.push_back(TopoDS::Face(it.Current()));
    }
  }
  return sum_of_faces(faces, at, Integral::Surface, stop);
}

std::vector<double> sampling_areas(const std::vector<TopoDS_Face>& faces) {
  std::vector<double> areas(faces.size(), 0.0);
  for_each_face(faces.size(), [&](std::size_t k) {
    TopLoc_Location location;
    if (!BRep_Tool::Surface(faces[k], location).IsNull()) {
      if (const std::optional<double> quick = detail::quick_area(faces[k])) {
        areas[k] = *quick;
        return;
      }
    }
    areas[k] = surface_properties(faces[k]).Mass();
  });
  return areas;
}

GProp_GProps faces_volume(const std::vector<TopoDS_Face>& faces, const gp_Pnt& at) {
  std::vector<TopoDS_Face> bounding;
  for (const TopoDS_Face& face : faces) {
    if (face.Orientation() == TopAbs_FORWARD || face.Orientation() == TopAbs_REVERSED) {
      bounding.push_back(face);
    }
  }
  return sum_of_faces(bounding, at, Integral::Volume);
}

double closed_volume(const TopoDS_Shape& shape) {
  const gp_Pnt at = reference_point(shape);
  const std::vector<TopoDS_Face> faces = bounding_faces(shape, false, false);
  std::vector<double> strips(faces.size(), 0.0);
  for_each_face(faces.size(), [&](std::size_t k) { strips[k] = strips_volume(faces[k], at); });
  double volume = sum_of_faces(faces, at, Integral::Volume).Mass();
  for (const double strip : strips) {
    volume += strip;
  }
  return volume;
}

TopoDS_Shape oriented_solids(const TopoDS_Shape& shape) {
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    // The sign of the volume integrated span by span, not of OCCT's fixed
    // rule (mitcad#7449): of a thin solid between long curves the faces'
    // parts cancel but for the thickness, and that rule's error is larger. A
    // fillet weld's bead round a branch at 30 degrees, 1697.6 mm3, came out
    // as -10232.6, was turned inside out, and had the whole of each pipe it
    // only touches in common with it.
    const bool inside_out = volume_properties(it.Current()).Mass() < 0.0;
    builder.Add(compound, inside_out ? it.Current().Reversed() : it.Current());
  }
  return compound;
}

} // namespace mitcad::analysis
