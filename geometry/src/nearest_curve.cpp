// SPDX-License-Identifier: MIT
#include "mitcad/geometry/nearest_curve.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <iterator>
#include <limits>
#include <map>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepExtrema_SupportType.hxx>
#include <BRep_Tool.hxx>
#include <BSplCLib.hxx>
#include <Bnd_Box.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GeomAbs_Shape.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "spine.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

// How near the curve runs to the nearest points between its places (mm).
constexpr double kFit = 1e-6;
// How far past the faces' free edges a point of the source may lie (mm):
// the import's geometric tolerance (mitcad#224), as curve_on_face.cpp's.
constexpr double kPastEdge = 1e-2;
// Distances to two faces that differ by no more than this (mm) are the same.
constexpr double kTie = 1e-7;
// Nearest points no farther apart than this (mm) are one place.
constexpr double kTogether = 1e-6;
// A stretch whose nearest points stay this near one of them (mm) is a point.
constexpr double kStandsStill = 5e-7;
// A stretch of the source shorter than this (mm) that the spline still
// misses holds a corner of the curve or a jump.
constexpr double kCornerStretch = 1e-3;
// The corner is looked for until the stretch is this short (mm), or until
// the nearest points run straight along it within kStraight.
constexpr double kNarrow = 1e-7;
constexpr double kStraight = 2e-9;
// The parts a stretch is looked at in for its corner (even), and the spans
// on both sides of the one the spline misses most that the first stretch
// takes: beside a corner the spline misses in some spans more, each by about
// a quarter of the one before.
constexpr std::size_t kCornerParts = 8;
constexpr double kCornerSpans = 8.0;
// Nearest points farther apart than this (mm) at the ends of so narrow a
// stretch are a jump.
constexpr double kJump = 1e-5;
// Poles nearer than this (mm) to the line between the ends are on it.
constexpr double kOnLine = 1e-7;
// The angle to a full turn back (radians) within which two pieces one
// after the other run over each other.
constexpr double kTurnBack = 1e-3;
// The spans the places start with, and the spacing (mm) and the number of
// the places a finished spline is looked at again.
constexpr int kFirstSpans = 16;
constexpr double kLookSpacing = 0.25;
constexpr int kLeastLooks = 64;
constexpr int kMostLooks = 4000;
// More places in one piece, or more pieces, than this is no curve to make.
constexpr std::size_t kMostPlaces = 6000;
constexpr int kMostCorners = 1000;

std::string point_text(const gp_Pnt& p) {
  char text[96];
  std::snprintf(text, sizeof text, "(%.6g, %.6g, %.6g)", p.X(), p.Y(), p.Z());
  return text;
}

[[noreturn]] void past_the_faces(const gp_Pnt& point) {
  throw std::invalid_argument(
      placed_error("part of the curves has no nearest point along the faces' normals: it lies past the faces' edges, "
                   "or in the middle of a round face; pick more of the faces, or curves that lie over them",
                   "the curves' point " + point_text(point) +
                       " has no nearest point along the faces' normals: it lies past the faces' edges, or in the "
                       "middle of a round face",
                   {point_place(point)}));
}

[[noreturn]] void jumps(const gp_Pnt& before, const gp_Pnt& after) {
  throw std::invalid_argument(
      placed_error("normal to the faces, the curves fall in separate places: their nearest point jumps from one place "
                   "on the faces to another; pick fewer faces, or curves that lie nearer to them",
                   "normal to the faces, the curves fall in separate places: their nearest point jumps from one place "
                   "on the faces to another, from " +
                       point_text(before) + " to " + point_text(after),
                   {point_place(before), point_place(after)}));
}

[[noreturn]] void folds(const gp_Pnt& at) {
  throw std::invalid_argument(
      placed_error("normal to the faces, the curves fold back over themselves: pick curves that run along the faces, "
                   "not up from them and down again",
                   "normal to the faces, the curves fold back over themselves at " + point_text(at),
                   {point_place(at)}));
}

[[noreturn]] void too_many_places() {
  throw std::runtime_error("the curves' nearest points on the faces turn too often to be joined into a curve: pick "
                           "fewer curves or faces");
}

// One face the curve is taken to.
struct Target {
  TopoDS_Face face;
  occ::handle<Geom_Surface> surface;
  Bnd_Box box;
};

// A nearest point of one face.
struct Reached {
  // Where it lies on the face, the better first: a point inside it lies
  // square under the point, one on an edge square to the edge.
  enum class On { Inside, Edge, Vertex };
  std::size_t target = 0;
  On on = On::Inside;
  // On an edge the face meets itself at (a cylinder's seam).
  bool seam = false;
  double distance = 0.0;
  gp_Pnt point;
};

// The surface's point nearest to `p` from its parameters `uv` near it, to
// the last digits (Newton's steps on the distance); `start` where the steps
// do not settle beside it.
gp_Pnt settled(const occ::handle<Geom_Surface>& surface, gp_Pnt2d uv, const gp_Pnt& p, const gp_Pnt& start) {
  gp_Pnt at = start;
  for (int i = 0; i < 12; ++i) {
    gp_Vec su;
    gp_Vec sv;
    gp_Vec suu;
    gp_Vec svv;
    gp_Vec suv;
    surface->D2(uv.X(), uv.Y(), at, su, sv, suu, svv, suv);
    const gp_Vec r(p, at);
    const double fu = r.Dot(su);
    const double fv = r.Dot(sv);
    const double a = su.Dot(su) + r.Dot(suu);
    const double b = su.Dot(sv) + r.Dot(suv);
    const double c = sv.Dot(sv) + r.Dot(svv);
    const double det = a * c - b * b;
    if (!(a > 0.0) || !(c > 0.0) || !(det > 1e-12 * a * c)) {
      return start;
    }
    const double du = (b * fv - c * fu) / det;
    const double dv = (b * fu - a * fv) / det;
    uv.SetCoord(uv.X() + du, uv.Y() + dv);
    if ((su * du + sv * dv).Magnitude() <= 1e-13 * std::max(1.0, r.Magnitude())) {
      break;
    }
  }
  at = surface->Value(uv.X(), uv.Y());
  const bool beside = at.Distance(start) <= 1e-4 && p.Distance(at) <= p.Distance(start) + 1e-9;
  return beside ? at : start;
}

// The faces the curve is taken to.
class Faces {
public:
  explicit Faces(const std::vector<SectionPart>& onto) {
    for (const SectionPart& part : onto) {
      if (!part.shape) {
        throw std::invalid_argument("a body the curves are projected onto has no shape");
      }
      detail::require_surfaces(part.shape->occt(), "projected curve");
      if (part.faces.empty()) {
        for (TopExp_Explorer it(part.shape->occt(), TopAbs_FACE); it.More(); it.Next()) {
          add(TopoDS::Face(it.Current()));
        }
        continue;
      }
      for (const std::string& name : part.faces) {
        const std::vector<int> found = part.shape->find_faces(name);
        if (found.empty()) {
          throw std::invalid_argument(no_face_error(name));
        }
        for (const int f : found) {
          add(part.shape->face(f));
        }
      }
    }
    if (m_targets.empty()) {
      throw std::invalid_argument("there are no faces to project the curves onto");
    }
  }

  // The faces' point nearest to `p`; refused where it is not along their
  // normals.
  gp_Pnt nearest(const gp_Pnt& p) const {
    Bnd_Box here;
    here.Set(p);
    std::vector<std::pair<double, std::size_t>> order;
    order.reserve(m_targets.size());
    for (std::size_t i = 0; i < m_targets.size(); ++i) {
      order.emplace_back(here.Distance(m_targets[i].box), i);
    }
    std::sort(order.begin(), order.end());
    const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(p).Vertex();
    double least = std::numeric_limits<double>::infinity();
    std::vector<Reached> reached;
    for (const std::pair<double, std::size_t>& next : order) {
      if (next.first > least + kTie) {
        break;
      }
      reach(p, vertex, next.second, least, reached);
    }
    const Reached* best = nullptr;
    for (const Reached& r : reached) {
      if (r.distance > least + kTie) {
        continue;
      }
      if (best == nullptr || r.on < best->on || (r.on == best->on && r.distance < best->distance)) {
        best = &r;
      }
    }
    if (best == nullptr) {
      past_the_faces(p);
    }
    if (best->on != Reached::On::Inside && !best->seam && !along_normals(p, *best, reached)) {
      past_the_faces(p);
    }
    return best->point;
  }

private:
  void add(const TopoDS_Face& face) {
    Target target;
    target.face = face;
    target.surface = BRep_Tool::Surface(face);
    BRepBndLib::Add(face, target.box, false);
    m_targets.push_back(target);
  }

  // The nearest points of one face, when it is no farther than `least`.
  void reach(const gp_Pnt& p, const TopoDS_Vertex& vertex, std::size_t i, double& least,
             std::vector<Reached>& reached) const {
    const Target& target = m_targets[i];
    const BRepExtrema_DistShapeShape distance(vertex, target.face);
    if (!distance.IsDone() || distance.NbSolution() < 1 || distance.Value() > least + kTie) {
      return;
    }
    least = std::min(least, distance.Value());
    for (int k = 1; k <= distance.NbSolution(); ++k) {
      Reached r;
      r.target = i;
      r.point = distance.PointOnShape2(k);
      switch (distance.SupportTypeShape2(k)) {
      case BRepExtrema_IsInFace: {
        double u = 0.0;
        double v = 0.0;
        distance.ParOnFaceS2(k, u, v);
        r.point = settled(target.surface, gp_Pnt2d(u, v), p, r.point);
        break;
      }
      case BRepExtrema_IsOnEdge:
        r.on = Reached::On::Edge;
        r.seam = BRep_Tool::IsClosed(TopoDS::Edge(distance.SupportOnShape2(k)), target.face);
        break;
      case BRepExtrema_IsVertex:
        r.on = Reached::On::Vertex;
        break;
      }
      r.distance = p.Distance(r.point);
      reached.push_back(r);
    }
  }

  // Whether the point's way to `best`, a place on the boundary of its face,
  // is along the normals there of the faces that meet at it: along the one
  // face's normal at a free edge, between the two faces' at an edge they
  // share, any way at a corner that faces on all sides meet at.
  bool along_normals(const gp_Pnt& p, const Reached& best, const std::vector<Reached>& reached) const {
    gp_Vec rest(best.point, p);
    std::vector<gp_Vec> across;
    for (const Reached& r : reached) {
      if (r.point.Distance(best.point) > kTogether) {
        continue;
      }
      const occ::handle<Geom_Surface>& surface = m_targets[r.target].surface;
      ShapeAnalysis_Surface analysis(surface);
      const gp_Pnt2d uv = analysis.ValueOfUV(best.point, kTie);
      gp_Pnt at;
      gp_Vec du;
      gp_Vec dv;
      surface->D1(uv.X(), uv.Y(), at, du, dv);
      gp_Vec normal = du.Crossed(dv);
      if (!(normal.Magnitude() > 1e-9)) {
        return true; // an apex or a pole, inside its face
      }
      normal.Normalize();
      for (const gp_Vec& known : across) {
        normal -= known * normal.Dot(known);
      }
      if (normal.Magnitude() > 1e-6) {
        normal.Normalize();
        across.push_back(normal);
      }
    }
    for (const gp_Vec& known : across) {
      rest -= known * rest.Dot(known);
    }
    return rest.Magnitude() <= kPastEdge;
  }

  std::vector<Target> m_targets;
};

// The cubic (lower for fewer than four points) spline through `points` at
// `params`, its knots the averages of the parameters.
occ::handle<Geom_BSplineCurve> spline_through(const std::vector<double>& params, const std::vector<gp_Pnt>& points) {
  const int n = static_cast<int>(points.size());
  const int degree = std::min(3, n - 1);
  NCollection_Array1<double> flat(1, n + degree + 1);
  for (int i = 1; i <= degree + 1; ++i) {
    flat.SetValue(i, params.front());
    flat.SetValue(n + i, params.back());
  }
  for (int j = 1; j <= n - degree - 1; ++j) {
    double sum = 0.0;
    for (int i = j; i < j + degree; ++i) {
      sum += params[static_cast<std::size_t>(i)];
    }
    flat.SetValue(degree + 1 + j, sum / degree);
  }
  NCollection_Array1<double> at(1, n);
  NCollection_Array1<int> contact(1, n);
  NCollection_Array1<gp_Pnt> poles(1, n);
  for (int i = 0; i < n; ++i) {
    at.SetValue(i + 1, params[static_cast<std::size_t>(i)]);
    contact.SetValue(i + 1, 0);
    poles.SetValue(i + 1, points[static_cast<std::size_t>(i)]);
  }
  int inversion = 0;
  BSplCLib::Interpolate(degree, flat, at, contact, poles, inversion);
  if (inversion != 0) {
    throw std::runtime_error("the curves' nearest points on the faces could not be joined into a curve");
  }
  const int count = BSplCLib::KnotsLength(flat);
  NCollection_Array1<double> knots(1, count);
  NCollection_Array1<int> mults(1, count);
  BSplCLib::Knots(flat, knots, mults);
  return new Geom_BSplineCurve(poles, knots, mults, degree);
}

// One piece of the curve with its directions at its ends.
struct Piece {
  ModelCurve curve;
  gp_Pnt start;
  gp_Pnt end;
  gp_Vec leaves;
  gp_Vec arrives;
};

// One curve of the source with the nearest points of its points.
class Follower {
public:
  Follower(const Faces& faces, const detail::Spine::EdgeCurve& source) : m_faces(faces), m_source(source) {}

  // The pieces of the curve over it, added to `pieces`.
  void follow(std::vector<Piece>& pieces) {
    const GeomAdaptor_Curve adaptor(m_source.curve, m_source.first, m_source.last);
    NCollection_Array1<double> breaks(1, adaptor.NbIntervals(GeomAbs_C1) + 1);
    adaptor.Intervals(breaks, GeomAbs_C1);
    std::vector<double> at;
    for (int i = breaks.Lower(); i <= breaks.Upper(); ++i) {
      at.push_back(own(breaks.Value(i)));
    }
    std::sort(at.begin(), at.end());
    // The stretches still to do, the next one last.
    std::vector<std::pair<double, double>> todo;
    for (std::size_t i = at.size() - 1; i > 0; --i) {
      todo.emplace_back(at[i - 1], at[i]);
    }
    int corners = 0;
    while (!todo.empty()) {
      const std::pair<double, double> stretch = todo.back();
      todo.pop_back();
      const std::optional<double> turn = fit(stretch.first, stretch.second, pieces);
      if (!turn) {
        continue;
      }
      if (++corners > kMostCorners) {
        too_many_places();
      }
      if (*turn < stretch.second) {
        todo.emplace_back(*turn, stretch.second);
      }
      if (*turn > stretch.first) {
        todo.emplace_back(stretch.first, *turn);
      }
    }
  }

  gp_Pnt first_foot() { return foot(m_source.first); }
  gp_Pnt last_foot() { return foot(m_source.last); }

private:
  // The curve's own parameter of a place, which grows along the chain, and
  // the other way.
  double own(double t) const { return m_source.forward ? t : m_source.first + m_source.last - t; }

  gp_Pnt point(double t) const { return m_source.curve->Value(own(t)); }

  // The nearest point of the source's point at `t`, found once.
  const gp_Pnt& foot(double t) {
    const auto found = m_feet.find(t);
    if (found != m_feet.end()) {
      return found->second;
    }
    return m_feet.emplace(t, m_faces.nearest(point(t))).first->second;
  }

  // Where between `low` and `high` the curve has its corner; a jump there
  // is refused. The nearest points at places evenly apart turn most at the
  // place nearest to the corner, so the corner lies between the places on
  // both sides of that one, in the middle half of the next stretch.
  double corner(double low, double high) {
    double a = low;
    double b = high;
    while (point(a).Distance(point(b)) > kNarrow) {
      std::array<double, kCornerParts + 1> at{};
      for (std::size_t i = 0; i <= kCornerParts; ++i) {
        at[i] = i == kCornerParts ? b : a + (b - a) * static_cast<double>(i) / static_cast<double>(kCornerParts);
      }
      if (std::adjacent_find(at.begin(), at.end(), [](double x, double y) { return !(x < y); }) != at.end()) {
        break; // as narrow as the parameter's digits go
      }
      std::size_t turn = kCornerParts / 2;
      double most = 0.0;
      for (std::size_t i = 1; i < kCornerParts; ++i) {
        const double off = turning(at[i - 1], at[i], at[i + 1]);
        if (off > most) {
          turn = i;
          most = off;
        }
      }
      if (most <= kStraight) {
        return 0.5 * (a + b); // where it turned most the step before
      }
      a = at[turn - 1];
      b = at[turn + 1];
    }
    if (foot(a).Distance(foot(b)) > kJump) {
      jumps(foot(a), foot(b));
    }
    return 0.5 * (a + b);
  }

  // How far the nearest point at `t` is from half way between the ones at
  // `before` and `after`, as far from it on both sides.
  double turning(double before, double t, double after) {
    const gp_XYZ middle = (foot(before).XYZ() + foot(after).XYZ()) * 0.5;
    return (foot(t).XYZ() - middle).Modulus();
  }

  // The piece over the source from `first` to `last`, added to `pieces`
  // (none where it stands still); or where the curve has a corner between,
  // to be done in two.
  std::optional<double> fit(double first, double last, std::vector<Piece>& pieces) {
    const double length =
        GCPnts_AbscissaPoint::Length(GeomAdaptor_Curve(m_source.curve, m_source.first, m_source.last),
                                     std::min(own(first), own(last)), std::max(own(first), own(last)));
    const double shortest = std::min(kCornerStretch, length / 4096.0);
    const int looks = std::clamp(static_cast<int>(std::ceil(length / kLookSpacing)), kLeastLooks, kMostLooks);
    std::vector<double> places;
    for (int i = 0; i <= kFirstSpans; ++i) {
      places.push_back(i == kFirstSpans ? last : first + (last - first) * i / kFirstSpans);
    }
    while (true) {
      throw_if_cancelled();
      std::vector<gp_Pnt> feet;
      for (const double t : places) {
        feet.push_back(foot(t));
      }
      const bool still = std::all_of(feet.begin(), feet.end(),
                                     [&feet](const gp_Pnt& p) { return p.Distance(feet.front()) <= kStandsStill; });
      const occ::handle<Geom_BSplineCurve> spline =
          still ? occ::handle<Geom_BSplineCurve>() : spline_through(places, feet);
      const auto off = [&](double t) { return (still ? feet.front() : spline->Value(t)).Distance(foot(t)); };
      std::vector<double> more;
      // The short span the spline misses most: it is at a corner, or beside
      // one.
      std::optional<std::size_t> sharp;
      double most = kFit;
      for (std::size_t i = 0; i + 1 < places.size(); ++i) {
        const double middle = 0.5 * (places[i] + places[i + 1]);
        const double miss = off(middle);
        if (!(miss > kFit)) {
          continue;
        }
        more.push_back(middle);
        if (miss > most && point(places[i]).Distance(point(places[i + 1])) <= shortest) {
          sharp = i;
          most = miss;
        }
      }
      if (sharp) {
        const double from = places[*sharp];
        const double to = places[*sharp + 1];
        const double beside = kCornerSpans * (to - from);
        return corner(std::max(first, from - beside), std::min(last, to + beside));
      }
      if (more.empty()) {
        // Looked at again more closely: a narrow face or a hole between.
        const double apart = 1e-3 * (last - first) / looks;
        for (int k = 1; k < looks; ++k) {
          const double t = first + (last - first) * k / looks;
          const auto next = std::lower_bound(places.begin(), places.end(), t);
          const bool known = (next != places.end() && *next - t <= apart) ||
                             (next != places.begin() && t - *std::prev(next) <= apart);
          if (!known && off(t) > kFit) {
            more.push_back(t);
          }
        }
      }
      if (more.empty()) {
        if (!still) {
          pieces.push_back(piece(places, feet));
        }
        return std::nullopt;
      }
      places.insert(places.end(), more.begin(), more.end());
      std::sort(places.begin(), places.end());
      if (places.size() > kMostPlaces) {
        too_many_places();
      }
    }
  }

  // The finished piece through the nearest points: a line where they lie on
  // one, else the spline, its parameter about its length.
  static Piece piece(const std::vector<double>& places, const std::vector<gp_Pnt>& feet) {
    std::optional<gp_Vec> before;
    double length = 0.0;
    for (std::size_t i = 0; i + 1 < feet.size(); ++i) {
      const gp_Vec step(feet[i], feet[i + 1]);
      length += step.Magnitude();
      if (step.Magnitude() <= kTogether) {
        continue;
      }
      if (before && before->Dot(step) < 0.0) {
        folds(feet[i]);
      }
      before = step;
    }
    std::vector<double> params;
    for (const double t : places) {
      params.push_back((t - places.front()) / (places.back() - places.front()) * length);
    }
    const occ::handle<Geom_BSplineCurve> spline = spline_through(params, feet);
    Piece out;
    out.start = feet.front();
    out.end = feet.back();
    const gp_Vec chord(out.start, out.end);
    bool straight = chord.Magnitude() > kTogether;
    for (int i = 1; straight && i <= spline->NbPoles(); ++i) {
      straight = gp_Vec(out.start, spline->Pole(i)).Crossed(chord).Magnitude() <= kOnLine * chord.Magnitude();
    }
    if (straight) {
      out.curve.kind = ModelCurveKind::Line;
      out.curve.start = out.start;
      out.curve.end = out.end;
      out.leaves = chord;
      out.arrives = chord;
      return out;
    }
    BRepBuilderAPI_MakeEdge make{occ::handle<Geom_Curve>(spline)};
    if (!make.IsDone()) {
      throw std::runtime_error("the curves' nearest points on the faces could not be joined into a curve");
    }
    out.curve = edge_curve(make.Edge());
    gp_Pnt at;
    spline->D1(spline->FirstParameter(), at, out.leaves);
    spline->D1(spline->LastParameter(), at, out.arrives);
    if (!(out.leaves.Magnitude() > kTogether)) {
      out.leaves = gp_Vec(feet[0], feet[1]);
    }
    if (!(out.arrives.Magnitude() > kTogether)) {
      out.arrives = gp_Vec(feet[feet.size() - 2], feet.back());
    }
    return out;
  }

  const Faces& m_faces;
  detail::Spine::EdgeCurve m_source;
  std::map<double, gp_Pnt> m_feet;
};

// Refuses a piece that runs back over the one before it.
void check_turn(const Piece& before, const Piece& after) {
  if (before.arrives.Magnitude() > 0.0 && after.leaves.Magnitude() > 0.0 &&
      before.arrives.Angle(after.leaves) > 3.14159265358979323846 - kTurnBack) {
    folds(after.start);
  }
}

} // namespace

std::vector<ModelCurve> nearest_curves(const Path& source, const std::vector<SectionPart>& onto) {
  if (source.empty()) {
    throw std::invalid_argument("there are no curves to project");
  }
  return detail::run("projected curve", [&] {
    const Faces faces(onto);
    std::vector<Piece> pieces;
    std::optional<gp_Pnt> reached;
    for (const PathCurve& curve : source) {
      if (curve.curve.kind == ModelCurveKind::Point) {
        continue;
      }
      const detail::Spine spine(detail::path_wire(Path{curve}));
      Follower follower(faces, spine.edge_curve(0));
      const gp_Pnt first = follower.first_foot();
      if (reached && reached->Distance(first) > kJump) {
        jumps(*reached, first);
      }
      follower.follow(pieces);
      reached = follower.last_foot();
    }
    if (pieces.empty()) {
      throw std::invalid_argument("normal to the faces, the curves come to one point: pick curves that run along the "
                                  "faces, not straight up from them");
    }
    for (std::size_t i = 0; i + 1 < pieces.size(); ++i) {
      check_turn(pieces[i], pieces[i + 1]);
    }
    if (pieces.size() > 1 && pieces.back().end.Distance(pieces.front().start) <= kTogether) {
      check_turn(pieces.back(), pieces.front());
    }
    std::vector<ModelCurve> out;
    out.reserve(pieces.size());
    for (const Piece& piece : pieces) {
      out.push_back(piece.curve);
    }
    return out;
  });
}

} // namespace mitcad::geometry
