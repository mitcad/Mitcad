// SPDX-License-Identifier: MIT
#include "wall_crossing.hpp"

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <limits>
#include <map>
#include <optional>
#include <set>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepExtrema_SelfIntersection.hxx>
#include <BRepGProp.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <GeomLProp_SLProps.hxx>
#include <Geom_Surface.hxx>
#include <IMeshTools_Parameters.hxx>
#include <Message_ProgressRange.hxx>
#include <NCollection_DataMap.hxx>
#include <Poly_Triangle.hxx>
#include <Poly_Triangulation.hxx>
#include <Precision.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <Standard_Failure.hxx>
#include <Standard_OutOfMemory.hxx>
#include <TColStd_PackedMapOfInteger.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopAbs_State.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "face_select.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "shell_cavity.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

// The deviation of the triangles from the faces: a twentieth of the wall, no
// finer than a five-thousandth of the wall's size.
constexpr double kDeviation = 0.05;
constexpr double kFinest = 2.0e-4;
constexpr double kAngle = 0.35; // radians
// How often a face is tried, each time at a quarter of the deviation and
// half the angle, before it cannot be drawn. (The mesher itself divides a
// face's edges finer several times before it gives up, and a face it gives
// up on is its slowest: 6 s of a shell of 7 s with a third try.)
constexpr int kTries = 2;
// Of the places where the triangles of two faces meet, how many are weighed
// (by how far they lie inside both faces) and how many of those are looked at
// on the faces themselves (mitcad#7401).
constexpr std::size_t kWeighed = 4000;
constexpr std::size_t kLookedAt = 32;
// A strip narrower than this part of the wall is not judged so.
constexpr double kStrip = 0.1;
// How far one face passes through the other where they cross, at least, as a
// part of the wall.
constexpr double kInside = 0.01;
// The least sine of the angle between their normals there.
constexpr double kLeastSine = 1.0e-3;

// The check's steps timed for the shell's trace.
class Laps {
public:
  void mark(const char* what) {
    if (!step_timing()) {
      return;
    }
    const auto now = std::chrono::steady_clock::now();
    step_trace(std::string("the wall's faces: step ") + what + ": " +
                std::to_string(std::chrono::duration<double>(now - m_since).count()) + " s");
    m_since = now;
  }

private:
  std::chrono::steady_clock::time_point m_since = std::chrono::steady_clock::now();
};

struct Crossing {
  int a = -1;
  int b = -1;
  gp_Pnt at;
  double depth = 0.0;
};

// What the check found, kept where its time runs out.
struct Found {
  std::vector<Crossing> crossings;
  std::vector<int> undrawn;
  // Every face was looked at; what an undrawn face meets need not have been.
  bool finished = false;
};

TopoDS_Compound compound_of(const Shape& wall, const std::vector<int>& faces) {
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  for (const int f : faces) {
    builder.Add(compound, wall.face(f));
  }
  return compound;
}

// A copy of `shape`, sharing its geometry, with triangles of its own: the
// mesher writes them into the faces it is given.
TopoDS_Shape meshed_copy(const TopoDS_Shape& shape, double deviation, double angle) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(shape, false, false).Shape();
  IMeshTools_Parameters parameters;
  parameters.Deflection = deviation;
  parameters.Angle = angle;
  parameters.InParallel = true;
  interruptible([&](const Message_ProgressRange& range) {
    const BRepMesh_IncrementalMesh mesher(copy, parameters, range);
  });
  return copy;
}

bool has_triangles(const TopoDS_Face& face) {
  TopLoc_Location location;
  const auto triangles = BRep_Tool::Triangulation(face, location);
  return !triangles.IsNull() && triangles->NbTriangles() > 0;
}

Bnd_Box box_of(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::Add(shape, box, false);
  return box;
}

// The mean width of a face: a strip's area over half its outline.
double mean_width(const TopoDS_Face& face) {
  GProp_GProps area;
  GProp_GProps outline;
  BRepGProp::SurfaceProperties(face, area);
  BRepGProp::LinearProperties(face, outline);
  return outline.Mass() > 0.0 ? 2.0 * std::abs(area.Mass()) / outline.Mass() : 0.0;
}

// A copy of a face with triangles made at a finer deviation; none where no
// triangles can be made of it there either.
std::optional<TopoDS_Face> with_finer_triangles(const TopoDS_Face& face, double deviation) {
  double finer = deviation;
  double angle = kAngle;
  for (int i = 1; i < kTries; ++i) {
    finer *= 0.25;
    angle *= 0.5;
    const TopoDS_Face copy = TopoDS::Face(meshed_copy(face, finer, angle));
    if (has_triangles(copy)) {
      return copy;
    }
  }
  return std::nullopt;
}

// How far `p` lies from the nearest edge of `face`, past that edge's
// tolerance; 0 where it cannot be measured.
double clear_of_edges(const gp_Pnt& p, const TopoDS_Face& face) {
  const TopoDS_Shape vertex = BRepBuilderAPI_MakeVertex(p).Vertex();
  double clear = std::numeric_limits<double>::max();
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepExtrema_DistShapeShape distance(vertex, edge);
    if (!distance.IsDone() || distance.NbSolution() < 1) {
      return 0.0;
    }
    clear = std::min(clear, distance.Value() - BRep_Tool::Tolerance(edge));
  }
  return std::max(clear, 0.0);
}

// The surface of a face, asked for the point and the normal nearest to a
// given point.
class NearSurface {
public:
  explicit NearSurface(const TopoDS_Face& face)
      : m_surface(BRep_Tool::Surface(face)), m_analysis(m_surface) {}

  gp_Pnt foot(const gp_Pnt& p) { return m_analysis.Value(m_analysis.ValueOfUV(p, Precision::Confusion())); }

  std::optional<gp_Vec> normal(const gp_Pnt& p) {
    const gp_Pnt2d uv = m_analysis.ValueOfUV(p, Precision::Confusion());
    GeomLProp_SLProps props(m_surface, uv.X(), uv.Y(), 1, Precision::Confusion());
    if (!props.IsNormalDefined()) {
      return std::nullopt;
    }
    return gp_Vec(props.Normal());
  }

  // The point nearest to `p` with the normal there, of one search.
  struct Foot {
    gp_Pnt at;
    gp_Vec normal;
  };
  std::optional<Foot> foot_and_normal(const gp_Pnt& p) {
    const gp_Pnt2d uv = m_analysis.ValueOfUV(p, Precision::Confusion());
    GeomLProp_SLProps props(m_surface, uv.X(), uv.Y(), 1, Precision::Confusion());
    if (!props.IsNormalDefined()) {
      return std::nullopt;
    }
    return Foot{m_analysis.Value(uv), gp_Vec(props.Normal())};
  }

  // How far `p` stands off the surface, positive on its normal's side.
  std::optional<double> side(const gp_Pnt& p) {
    const std::optional<gp_Vec> n = normal(p);
    if (!n) {
      return std::nullopt;
    }
    return gp_Vec(foot(p), p).Dot(*n);
  }

private:
  occ::handle<Geom_Surface> m_surface;
  ShapeAnalysis_Surface m_analysis;
};

// How far the face `b` passes through `a` at the point `p` of their section:
// the lesser of its distances from `a` on the two sides of the section, at
// steps up to `reach` across it; 0 where it stays on one side (it touches)
// or this cannot be measured.
double passes_through(NearSurface& a, NearSurface& b, const gp_Pnt& p, double reach) {
  const std::optional<gp_Vec> na = a.normal(p);
  const std::optional<gp_Vec> nb = b.normal(p);
  if (!na || !nb) {
    return 0.0;
  }
  const gp_Vec along = na->Crossed(*nb);
  if (along.Magnitude() <= kLeastSine) {
    return 0.0;
  }
  // (In `b`'s tangent plane, square to the section.)
  const gp_Vec across = nb->Crossed(along).Normalized();
  double through = 0.0;
  for (const double part : {1.0, 0.5, 0.25}) {
    const double step = part * reach;
    const std::optional<double> before = a.side(b.foot(p.Translated(across * -step)));
    const std::optional<double> beyond = a.side(b.foot(p.Translated(across * step)));
    if (before && beyond && *before * *beyond < 0.0) {
      through = std::max(through, std::min(std::abs(*before), std::abs(*beyond)));
    }
  }
  return through;
}

struct Passing {
  gp_Pnt at;
  double depth = 0.0;
};

// The least depth of a crossing.
double least_depth(double thickness) { return std::max(kInside * thickness, 1.0e-4); }

// Whether the two faces pass through each other by more than the least depth
// at `p`, a point of both.
std::optional<Passing> passing_at(const gp_Pnt& p, const TopoDS_Face& a, const TopoDS_Face& b, NearSurface& on_a,
                                  NearSurface& on_b, double thickness) {
  const double least = least_depth(thickness);
  // (Within `reach` of the point both faces go on: no edge of theirs is
  // nearer.)
  const double reach = std::min({clear_of_edges(p, a), clear_of_edges(p, b), thickness});
  if (reach <= least) {
    return std::nullopt;
  }
  const double depth = std::min(passes_through(on_a, on_b, p, reach), passes_through(on_b, on_a, p, reach));
  if (depth <= least) {
    return std::nullopt;
  }
  return Passing{p, depth};
}

// Where the two faces pass through each other, inside both, by the geometry
// kernel's section of the whole faces; none where they do not. For a face
// without triangles only: where two faces lie along each other or touch along
// a curve, that section takes many seconds (mitcad#7401).
std::optional<Passing> crossing_of_section(const TopoDS_Face& a, const TopoDS_Face& b, double thickness) {
  try {
    BRepAlgoAPI_Section section;
    section.Init1(a);
    section.Init2(b);
    section.Approximation(false);
    section.ComputePCurveOn1(false);
    section.ComputePCurveOn2(false);
    section.SetNonDestructive(true);
    build(section);
    if (!section.IsDone() || section.HasErrors()) {
      return std::nullopt;
    }
    NearSurface on_a(a);
    NearSurface on_b(b);
    for (TopExp_Explorer it(section.Shape(), TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const BRepAdaptor_Curve curve(edge);
      const double first = curve.FirstParameter();
      const double last = curve.LastParameter();
      for (const double part : {0.5, 0.25, 0.75, 0.1, 0.9}) {
        throw_if_cancelled();
        const gp_Pnt p = curve.Value(first + part * (last - first));
        if (const std::optional<Passing> met = passing_at(p, a, b, on_a, on_b, thickness)) {
          return met;
        }
      }
    }
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure& failure) {
    shell_trace(std::string("the wall's faces: a section of two of them raised ") + failure.what());
  }
  return std::nullopt;
}

// --- The same question at the places where the faces' triangles meet

struct Triangle {
  std::array<gp_Pnt, 3> corners;
  std::array<double, 3> low;
  std::array<double, 3> high;
};

// A face's triangles, and their edges along the face's outline (those of one
// triangle alone).
struct FaceMesh {
  std::vector<Triangle> triangles;
  std::vector<std::pair<gp_Pnt, gp_Pnt>> outline;
};

FaceMesh mesh_of(const TopoDS_Face& face) {
  FaceMesh mesh;
  TopLoc_Location location;
  const auto triangulation = BRep_Tool::Triangulation(face, location);
  if (triangulation.IsNull()) {
    return mesh;
  }
  const gp_Trsf placed = location.Transformation();
  const auto node = [&](int i) { return triangulation->Node(i).Transformed(placed); };
  std::map<std::pair<int, int>, int> sides;
  for (int t = 1; t <= triangulation->NbTriangles(); ++t) {
    std::array<int, 3> n{};
    triangulation->Triangle(t).Get(n[0], n[1], n[2]);
    Triangle triangle;
    for (std::size_t i = 0; i < 3; ++i) {
      triangle.corners[i] = node(n[i]);
      ++sides[std::minmax({n[i], n[(i + 1) % 3]})];
    }
    for (std::size_t k = 0; k < 3; ++k) {
      const int axis = static_cast<int>(k) + 1;
      const auto [low, high] = std::minmax({triangle.corners[0].Coord(axis), triangle.corners[1].Coord(axis),
                                            triangle.corners[2].Coord(axis)});
      triangle.low[k] = low;
      triangle.high[k] = high;
    }
    mesh.triangles.push_back(triangle);
  }
  for (const auto& [ends, count] : sides) {
    if (count == 1) {
      mesh.outline.emplace_back(node(ends.first), node(ends.second));
    }
  }
  return mesh;
}

bool boxes_meet(const Triangle& a, const Triangle& b) {
  for (std::size_t k = 0; k < 3; ++k) {
    if (a.low[k] > b.high[k] || b.low[k] > a.high[k]) {
      return false;
    }
  }
  return true;
}

// Adds the points where a side of `a` passes through `b`. (A side that only
// ends on `b`, as at a corner both have, does not.)
void add_passages(const Triangle& a, const Triangle& b, std::vector<gp_Pnt>& points) {
  const gp_Vec first(b.corners[0], b.corners[1]);
  const gp_Vec second(b.corners[0], b.corners[2]);
  const gp_Vec normal = first.Crossed(second);
  const double square = normal.SquareMagnitude();
  if (square <= gp::Resolution()) {
    return;
  }
  std::array<double, 3> side{};
  for (std::size_t i = 0; i < 3; ++i) {
    side[i] = gp_Vec(b.corners[0], a.corners[i]).Dot(normal);
  }
  constexpr double kEnd = 1.0e-6;    // of the side, at each end
  constexpr double kBeyond = 1.0e-9; // of the triangle, so that no passage is lost between two
  for (std::size_t i = 0; i < 3; ++i) {
    const std::size_t j = (i + 1) % 3;
    if (side[i] * side[j] >= 0.0) {
      continue;
    }
    const double part = side[i] / (side[i] - side[j]);
    if (part < kEnd || part > 1.0 - kEnd) {
      continue;
    }
    const gp_Pnt p = a.corners[i].Translated(gp_Vec(a.corners[i], a.corners[j]) * part);
    const gp_Vec to(b.corners[0], p);
    const double u = to.Crossed(second).Dot(normal) / square;
    const double v = first.Crossed(to).Dot(normal) / square;
    if (u >= -kBeyond && v >= -kBeyond && u + v <= 1.0 + kBeyond) {
      points.push_back(p);
    }
  }
}

// The points where the triangles of `a` and `b` meet: the middle of each line
// two of them meet in, and four more on one longer than `spacing`.
std::vector<gp_Pnt> meeting_points(const FaceMesh& a, const FaceMesh& b, double spacing) {
  std::vector<gp_Pnt> points;
  std::vector<const Triangle*> others;
  others.reserve(b.triangles.size());
  double longest = 0.0; // along x, in which they are sorted
  for (const Triangle& triangle : b.triangles) {
    others.push_back(&triangle);
    longest = std::max(longest, triangle.high[0] - triangle.low[0]);
  }
  std::sort(others.begin(), others.end(),
            [](const Triangle* x, const Triangle* y) { return x->low[0] < y->low[0]; });
  std::vector<gp_Pnt> passages;
  for (const Triangle& triangle : a.triangles) {
    throw_if_cancelled();
    auto it = std::lower_bound(others.begin(), others.end(), triangle.low[0] - longest,
                               [](const Triangle* x, double low) { return x->low[0] < low; });
    for (; it != others.end() && (*it)->low[0] <= triangle.high[0]; ++it) {
      if (!boxes_meet(triangle, **it)) {
        continue;
      }
      passages.clear();
      add_passages(triangle, **it, passages);
      add_passages(**it, triangle, passages);
      if (passages.empty()) {
        continue;
      }
      // (The line's two ends: the passages farthest apart.)
      gp_Pnt from = passages.front();
      gp_Pnt to = passages.front();
      for (std::size_t i = 0; i < passages.size(); ++i) {
        for (std::size_t j = i + 1; j < passages.size(); ++j) {
          if (passages[i].Distance(passages[j]) > from.Distance(to)) {
            from = passages[i];
            to = passages[j];
          }
        }
      }
      const gp_Vec along(from, to);
      points.push_back(from.Translated(along * 0.5));
      if (along.Magnitude() > spacing) {
        for (const double part : {0.25, 0.75, 0.1, 0.9}) {
          points.push_back(from.Translated(along * part));
        }
      }
    }
  }
  return points;
}

// How far `p` lies from the nearest of the outline's sides.
double off_outline(const gp_Pnt& p, const FaceMesh& mesh) {
  double nearest = std::numeric_limits<double>::max();
  for (const auto& [from, to] : mesh.outline) {
    const gp_Vec along(from, to);
    const double square = along.SquareMagnitude();
    const double part = square > gp::Resolution() ? std::clamp(gp_Vec(from, p).Dot(along) / square, 0.0, 1.0) : 0.0;
    nearest = std::min(nearest, p.Distance(from.Translated(along * part)));
  }
  return nearest;
}

// Of the points where the triangles of the two faces meet, those to look at:
// the farthest inside both faces first, each a little away from the ones
// before it.
std::vector<gp_Pnt> places_to_look(const FaceMesh& a, const FaceMesh& b, double thickness) {
  const std::vector<gp_Pnt> points = meeting_points(a, b, 0.25 * thickness);
  Bnd_Box box;
  std::vector<std::pair<double, gp_Pnt>> weighed; // how far inside, the point
  const std::size_t stride = points.size() / kWeighed + 1;
  for (std::size_t i = 0; i < points.size(); i += stride) {
    throw_if_cancelled();
    box.Add(points[i]);
    weighed.emplace_back(std::min(off_outline(points[i], a), off_outline(points[i], b)), points[i]);
  }
  std::vector<gp_Pnt> places;
  if (weighed.empty()) {
    return places;
  }
  std::stable_sort(weighed.begin(), weighed.end(),
                   [](const auto& x, const auto& y) { return x.first > y.first; });
  const double apart =
      std::max(0.25 * thickness, std::sqrt(box.SquareExtent()) / static_cast<double>(kLookedAt));
  for (const auto& weighed_point : weighed) {
    const gp_Pnt& p = weighed_point.second;
    if (std::none_of(places.begin(), places.end(), [&](const gp_Pnt& q) { return q.Distance(p) < apart; })) {
      places.push_back(p);
      if (places.size() == kLookedAt) {
        break;
      }
    }
  }
  return places;
}

// The point of both surfaces that `p`, a point near both, leads to: again and
// again the nearest point of the line in which their tangent planes meet.
// None where the surfaces do not meet there or only touch, given up once two
// steps in a row have not come twice as near.
std::optional<gp_Pnt> on_both(NearSurface& a, NearSurface& b, gp_Pnt p) {
  constexpr int kSteps = 12;
  constexpr double kNear = 1.0e-6; // well under the least depth
  double before = std::numeric_limits<double>::max();
  int slow = 0;
  for (int i = 0; i < kSteps; ++i) {
    const std::optional<NearSurface::Foot> fa = a.foot_and_normal(p);
    const std::optional<NearSurface::Foot> fb = b.foot_and_normal(p);
    if (!fa || !fb) {
      return std::nullopt;
    }
    const double off = std::max(p.Distance(fa->at), p.Distance(fb->at));
    if (off <= kNear) {
      return p;
    }
    slow = off > 0.5 * before ? slow + 1 : 0;
    if (slow == 2) {
      return std::nullopt;
    }
    before = off;
    const double square = fa->normal.Crossed(fb->normal).SquareMagnitude();
    if (square <= kLeastSine * kLeastSine) {
      return std::nullopt;
    }
    const double cosine = fa->normal.Dot(fb->normal);
    const double to_a = gp_Vec(p, fa->at).Dot(fa->normal);
    const double to_b = gp_Vec(p, fb->at).Dot(fb->normal);
    p.Translate(fa->normal * ((to_a - cosine * to_b) / square) + fb->normal * ((to_b - cosine * to_a) / square));
  }
  return std::nullopt;
}

bool lies_in(const gp_Pnt& p, const TopoDS_Face& face) {
  return BRepClass_FaceClassifier(face, p, Precision::Confusion()).State() == TopAbs_IN;
}

// (mitcad#7401) Where the two faces pass through each other, inside both,
// looked for on the faces themselves at the places where their triangles
// (`mesh_a`, `mesh_b`) meet; none where they do not. The section of the whole
// faces is not needed for it: a wall whose offset faces touch along a curve
// (the two arms of a Y tube along the circle where they leave the trunk) took
// the whole time of the check for the one section, and was not checked.
std::optional<Passing> crossing_of_triangles(const TopoDS_Face& a, const TopoDS_Face& b, const FaceMesh& mesh_a,
                                             const FaceMesh& mesh_b, double thickness) {
  try {
    NearSurface on_a(a);
    NearSurface on_b(b);
    for (const gp_Pnt& place : places_to_look(mesh_a, mesh_b, thickness)) {
      throw_if_cancelled();
      const std::optional<gp_Pnt> p = on_both(on_a, on_b, place);
      if (!p || !lies_in(*p, a) || !lies_in(*p, b)) {
        continue;
      }
      if (const std::optional<Passing> met = passing_at(*p, a, b, on_a, on_b, thickness)) {
        return met;
      }
    }
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure& failure) {
    shell_trace(std::string("the wall's faces: the look at two of them raised ") + failure.what());
  }
  return std::nullopt;
}

void look(const Shape& body, const Shape& wall, double thickness, Found& found) {
  // The faces the shell made: on no surface of the body's (the faces it
  // kept share theirs with the body's own).
  std::set<const Geom_Surface*> kept_surfaces;
  TopLoc_Location location;
  for (int f = 0; f < body.face_count(); ++f) {
    kept_surfaces.insert(BRep_Tool::Surface(body.face(f), location).get());
  }
  std::vector<bool> made(static_cast<std::size_t>(wall.face_count()), false);
  ShapeMap at_made;
  for (int f = 0; f < wall.face_count(); ++f) {
    if (kept_surfaces.count(BRep_Tool::Surface(wall.face(f), location).get()) == 0) {
      made[static_cast<std::size_t>(f)] = true;
      TopExp::MapShapes(wall.face(f), TopAbs_EDGE, at_made);
    }
  }
  // They and the kept faces beside them.
  std::vector<int> faces;
  for (int f = 0; f < wall.face_count(); ++f) {
    bool beside = made[static_cast<std::size_t>(f)];
    for (TopExp_Explorer it(wall.face(f), TopAbs_EDGE); it.More() && !beside; it.Next()) {
      beside = at_made.Contains(it.Current());
    }
    if (beside) {
      faces.push_back(f);
    }
  }
  const auto is_made = [&](std::size_t i) { return static_cast<bool>(made[static_cast<std::size_t>(faces[i])]); };
  if (at_made.IsEmpty()) {
    found.finished = true;
    return;
  }

  throw_if_cancelled();
  Laps laps;
  const TopoDS_Compound looked_at = compound_of(wall, faces);
  const Bnd_Box whole = box_of(looked_at);
  if (whole.IsVoid()) {
    found.finished = true;
    return;
  }
  step_trace("the wall's faces: the check of " + std::to_string(faces.size()) + " faces begins");
  const double deviation = std::max(kDeviation * thickness, kFinest * std::sqrt(whole.SquareExtent()));
  const TopoDS_Shape copy = meshed_copy(looked_at, deviation, kAngle);
  std::vector<TopoDS_Face> copies;
  for (TopExp_Explorer it(copy, TopAbs_FACE); it.More(); it.Next()) {
    copies.push_back(TopoDS::Face(it.Current()));
  }
  if (copies.size() != faces.size()) {
    shell_trace("the wall's faces: their copy has another number of faces; not checked");
    return;
  }
  laps.mark("triangles");

  // The faces with triangles together (`triangled`: their places in `faces`),
  // those without on their own.
  BRep_Builder builder;
  TopoDS_Compound drawn;
  builder.MakeCompound(drawn);
  std::vector<std::size_t> triangled;
  std::vector<std::size_t> bare;
  std::set<std::size_t> undrawn; // those of `bare` found broken
  for (std::size_t i = 0; i < copies.size(); ++i) {
    if (has_triangles(copies[i])) {
      builder.Add(drawn, copies[i]);
      triangled.push_back(i);
    } else {
      bare.push_back(i);
    }
  }
  for (const std::size_t i : bare) {
    const TopoDS_Face& face = wall.face(faces[i]);
    if (!is_made(i)) {
      continue;
    }
    // (With them it is looked at as the others are, a narrow strip too.)
    if (const std::optional<TopoDS_Face> finer = with_finer_triangles(face, deviation)) {
      copies[i] = *finer;
    } else if (mean_width(face) > kStrip * thickness) {
      shell_trace("the wall's faces: no triangles can be made of " + primary_name(wall, faces[i]));
      found.undrawn.push_back(faces[i]);
      undrawn.insert(i);
    }
  }

  if (!bare.empty()) {
    laps.mark("faces without triangles");
  }

  // The pairs to look at.
  std::set<std::pair<std::size_t, std::size_t>> pairs;
  const auto pair_up = [&](std::size_t i, std::size_t j) {
    if (i != j && (is_made(i) || is_made(j))) {
      pairs.insert({std::min(i, j), std::max(i, j)});
    }
  };
  if (triangled.size() > 1) {
    BRepExtrema_SelfIntersection overlaps(drawn);
    overlaps.Perform();
    using Overlapping = NCollection_DataMap<int, TColStd_PackedMapOfInteger>;
    for (Overlapping::Iterator it(overlaps.OverlapElements()); it.More(); it.Next()) {
      for (TColStd_PackedMapOfInteger::Iterator other(it.Value()); other.More(); other.Next()) {
        pair_up(triangled.at(static_cast<std::size_t>(it.Key())),
                triangled.at(static_cast<std::size_t>(other.Key())));
      }
    }
  }
  const std::size_t overlapping = pairs.size();
  for (const std::size_t i : bare) {
    const Bnd_Box box = box_of(wall.face(faces[i]));
    for (std::size_t j = 0; j < faces.size(); ++j) {
      if (!box.IsOut(box_of(wall.face(faces[j])))) {
        pair_up(i, j);
      }
    }
  }
  if (!pairs.empty()) {
    shell_trace("the wall's faces: of " + std::to_string(faces.size()) + " looked at, " +
                std::to_string(overlapping) + " pairs overlap as triangles, " +
                std::to_string(pairs.size() - overlapping) + " more lie at faces without triangles");
  }
  laps.mark("pairs");
  // Those without a common edge first: two faces beside each other mostly
  // overlap as triangles alone.
  std::vector<std::pair<std::size_t, std::size_t>> ordered(pairs.begin(), pairs.end());
  std::stable_partition(ordered.begin(), ordered.end(), [&](const std::pair<std::size_t, std::size_t>& pair) {
    ShapeMap edges;
    TopExp::MapShapes(wall.face(faces[pair.first]), TopAbs_EDGE, edges);
    for (TopExp_Explorer it(wall.face(faces[pair.second]), TopAbs_EDGE); it.More(); it.Next()) {
      if (edges.Contains(it.Current())) {
        return false;
      }
    }
    return true;
  });
  // Those at an undrawn face last (mitcad#7333): each takes a section of the
  // whole faces, seconds of it where the one is broken, and that face has its
  // own note.
  const auto at_undrawn = std::stable_partition(
      ordered.begin(), ordered.end(), [&](const std::pair<std::size_t, std::size_t>& pair) {
        return undrawn.count(pair.first) == 0 && undrawn.count(pair.second) == 0;
      });
  const auto others = static_cast<std::size_t>(at_undrawn - ordered.begin());
  std::map<std::size_t, FaceMesh> meshes; // by the place in `faces`
  const auto mesh_at = [&](std::size_t i) -> const FaceMesh& {
    const auto [it, is_new] = meshes.try_emplace(i);
    if (is_new) {
      it->second = mesh_of(copies[i]);
    }
    return it->second;
  };
  for (std::size_t k = 0; k < ordered.size(); ++k) {
    if (k == others) {
      found.finished = true;
      laps.mark("crossings away from the faces without triangles");
    }
    throw_if_cancelled();
    const auto [i, j] = ordered[k];
    const int a = faces[i];
    const int b = faces[j];
    const bool as_triangles = has_triangles(copies[i]) && has_triangles(copies[j]);
    const std::optional<Passing> met =
        as_triangles ? crossing_of_triangles(wall.face(a), wall.face(b), mesh_at(i), mesh_at(j), thickness)
                     : crossing_of_section(wall.face(a), wall.face(b), thickness);
    if (met) {
      shell_trace("the wall's faces: " + primary_name(wall, a) + " and " + primary_name(wall, b) +
                  " pass through each other by " + std::to_string(met->depth) + " mm at (" +
                  std::to_string(met->at.X()) + ", " + std::to_string(met->at.Y()) + ", " +
                  std::to_string(met->at.Z()) + ")");
      found.crossings.push_back(Crossing{a, b, met->at, met->depth});
    }
  }
  if (!ordered.empty()) {
    laps.mark("crossings");
  }
  found.finished = true;
  step_trace("the wall's faces: the check came to its end");
}

// The place on the body a face of the wall comes from: what stands inside
// <feature>:offset(...) and <feature>:offset_cap(...) (one of several
// pieces "#k" too), else its own name.
ErrorPlace source_of(const std::string& feature, const std::string& name) {
  std::string source = name;
  for (const char* role : {"offset", "offset_cap"}) {
    const std::string prefix = face_name(feature, role) + "(";
    const std::size_t end = name.rfind(')');
    if (name.rfind(prefix, 0) == 0 && end != std::string::npos && end >= prefix.size()) {
      source = name.substr(prefix.size(), end - prefix.size());
      break;
    }
  }
  if (source.rfind("E{", 0) == 0) {
    return edge_place(source);
  }
  return source.rfind("V{", 0) == 0 ? vertex_place(source) : face_place(source);
}

// The places on the body of the wall's faces, each once.
class SourcePlaces {
public:
  SourcePlaces(const std::string& feature, const Shape& wall) : m_feature(feature), m_wall(wall) {}

  void add(int f) {
    const std::string name = primary_name(m_wall, f);
    if (name.empty()) {
      return;
    }
    const ErrorPlace source = source_of(m_feature, name);
    if (m_placed.insert(source.name).second) {
      places.push_back(source);
    }
  }

  std::vector<ErrorPlace> places;

private:
  const std::string& m_feature;
  const Shape& m_wall;
  std::set<std::string> m_placed;
};

std::string crossing_refusal(const std::string& feature, const Shape& wall, const std::vector<Crossing>& crossings) {
  SourcePlaces sources(feature, wall);
  std::string named;
  for (const Crossing& crossing : crossings) {
    sources.add(crossing.a);
    sources.add(crossing.b);
    char depth[32];
    std::snprintf(depth, sizeof depth, " by %.3g mm", crossing.depth);
    named += (named.empty() ? " (" : "; ") + primary_name(wall, crossing.a) + " crosses " +
             primary_name(wall, crossing.b) + depth;
  }
  sources.places.push_back(point_place(crossings.front().at));
  return placed_error(kWallFacesCross, kWallFacesCross + named + ")", sources.places);
}

} // namespace

WallFaults wall_faults(const std::string& feature, const Shape& body, const Shape& wall, double thickness,
                       double seconds) {
  if (!(thickness > 0.0)) {
    return {};
  }
  Found found;
  const TimeLimit limit(seconds);
  try {
    const CancelScope scope(limit);
    look(body, wall, thickness, found);
  } catch (const Cancelled&) {
    if (limit.outer_cancelled()) {
      throw;
    }
    shell_trace("the wall's faces: the check ran out of its time");
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure& failure) {
    shell_trace(std::string("the wall's faces: the check raised ") + failure.what());
  }
  WallFaults faults;
  faults.unfinished = !found.finished;
  if (!found.crossings.empty()) {
    faults.crossing = crossing_refusal(feature, wall, found.crossings);
  }
  if (!found.undrawn.empty()) {
    SourcePlaces sources(feature, wall);
    for (const int f : found.undrawn) {
      sources.add(f);
    }
    faults.undrawn = found.undrawn.size() == 1 ? kWallFaceUndrawn : kWallFacesUndrawn;
    faults.undrawn_places = sources.places;
  }
  return faults;
}

} // namespace mitcad::geometry::detail
