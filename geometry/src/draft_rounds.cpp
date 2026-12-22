// SPDX-License-Identifier: MIT
#include "draft_rounds.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <deque>
#include <functional>
#include <iterator>
#include <map>
#include <optional>
#include <set>
#include <stdexcept>
#include <string>
#include <utility>

#include <BOPAlgo_Alerts.hxx>
#include <Bnd_Box.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressScope.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "draft_cutouts.hpp"
#include "face_select.hpp"
#include "history.hpp"
#include "mitcad/geometry/naming.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

using Ancestors =
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// How far the radius measured across a rounding at its sample sections may
// vary (relative): the blend surfaces the geometry kernel makes follow the
// rolling ball within its approximation tolerance.
constexpr double kRadiusSpread = 1.0e-3;

// How far, in the largest radius of a group of roundings taken away, the
// faces beside them are extended to close the gap (mitcad#4687). The gap a
// rounding leaves closes within a few of its radii (the sharp edge between
// two faces at 90 degrees lies one radius from the rounding's rails, at 45
// degrees 2.4). The geometry kernel's own reach is the diagonal of each
// connected set of the faces taken away, round a pocket's foot 50 mm and
// more: the faces grown so far met far from the gap, and on a reported
// plate the gap filling failed. The whole network of roundings at a rib's
// feet (radius 2) came away in one to two seconds with 2.5 to 4 radii; with
// 1.5 radii the faces did not reach each other, with 5 they met beyond the
// gap again and the removal was refused.
constexpr double kExtensionRadii = 3.0;

// How much of the length that would close it on itself a small rounding
// beside a gap may be grown by (unwrapped_extension, mitcad#4843): the
// geometry kernel turns a face grown to a whole turn into the whole
// surface, and short of it the face's arc ends loose in the faces it
// crosses.
constexpr double kWrapShare = 0.9;

constexpr double kHalfTurn = 3.14159265358979323846;

// How long a step of a removal of roundings runs before the offset's trace
// names it (RemovalSteps).
constexpr double kLongStepSeconds = 0.5;

// A progress indicator for a removal of roundings (mitcad#4687): it asks
// the cancel source of the thread that made it for its user break, as
// build() does (a cancel or a time limit stops the removal), and, with the
// offset's trace on, names each step of the removal that ran longer than
// kLongStepSeconds (the names of its progress scopes, outermost first) with
// when it began and how long it ran, so that a removal that runs long shows
// where.
class RemovalSteps final : public Message_ProgressIndicator {
public:
  explicit RemovalSteps(bool traced)
      : m_source(cancel_source()), m_traced(traced), m_began(std::chrono::steady_clock::now()),
        m_since(m_began) {}

  ~RemovalSteps() override { name_step(std::chrono::steady_clock::now()); }

protected:
  bool UserBreak() override { return m_source != nullptr && m_source->cancel_requested(); }

  void Show(const Message_ProgressScope& scope, const bool) override {
    // (Called under the indicator's lock, never at once.)
    const double position = GetPosition();
    if (m_source != nullptr && position >= m_shown + 1e-4) {
      m_shown = position;
      m_source->progressed();
    }
    if (!m_traced) {
      return;
    }
    std::string path;
    for (const Message_ProgressScope* s = &scope; s != nullptr; s = s->Parent()) {
      const char* name = s->Name();
      if (name != nullptr && *name != '\0') {
        path = path.empty() ? std::string(name) : std::string(name) + " / " + path;
      }
    }
    if (path != m_last) {
      const auto now = std::chrono::steady_clock::now();
      name_step(now);
      m_last = path;
      m_since = now;
    }
  }

private:
  // The step that ran until `now`, when it ran long.
  void name_step(std::chrono::steady_clock::time_point now) const {
    const double ran = std::chrono::duration<double>(now - m_since).count();
    if (m_traced && ran >= kLongStepSeconds) {
      const double began = std::chrono::duration<double>(m_since - m_began).count();
      offset_carried_trace("a step of the removal from " + std::to_string(began) + " s ran " + std::to_string(ran) +
                           " s: " + (m_last.empty() ? std::string("(unnamed)") : m_last));
    }
  }

  const CancelSource* m_source;
  bool m_traced;
  std::chrono::steady_clock::time_point m_began;
  std::chrono::steady_clock::time_point m_since;
  double m_shown = 0.0;
  std::string m_last;
};

// Whether the geometry kernel's draft tilts the face about its section by
// a plane square to the pull direction: a plane not parallel to that
// plane, a cone about an axis along the pull direction, a cylinder or a
// side extruded along a direction that runs closer to the pull direction
// than to that plane (an extruded outline's rounded end drafted about a
// sloped plane is a side of the wall, port patch 3597, mitcad#3597; a
// rounding along a rim runs across the pull direction and is no side); such
// a side stored as a B-spline surface too (mitcad#4457).
bool runs_along(const TopoDS_Face& face, const gp_Dir& pull) {
  const BRepAdaptor_Surface surface(face, false);
  const double square = 1.0 - Precision::Angular();
  switch (surface.GetType()) {
  case GeomAbs_Plane:
    return std::abs(surface.Plane().Axis().Direction().Dot(pull)) < square;
  case GeomAbs_Cylinder:
    return std::abs(surface.Cylinder().Axis().Direction().Dot(pull)) > kSideAlongPull;
  case GeomAbs_Cone:
    return std::abs(surface.Cone().Axis().Direction().Dot(pull)) >= square;
  case GeomAbs_SurfaceOfExtrusion:
    return std::abs(surface.Direction().Dot(pull)) > kSideAlongPull;
  case GeomAbs_BSplineSurface: {
    // An extruded side as a file stores it (mitcad#4457).
    const std::vector<gp_Dir> directions = bspline_extrusion_directions(face);
    return std::any_of(directions.begin(), directions.end(),
                       [&](const gp_Dir& along) { return std::abs(along.Dot(pull)) > kSideAlongPull; });
  }
  default:
    return false;
  }
}

// The unit normal of the surface at (u, v); none where it has none.
std::optional<gp_Vec> normal_at(const BRepAdaptor_Surface& surface, double u, double v, gp_Pnt& point) {
  gp_Vec du;
  gp_Vec dv;
  surface.D1(u, v, point, du, dv);
  const gp_Vec n = du.Crossed(dv);
  if (n.Magnitude() <= gp::Resolution()) {
    return std::nullopt;
  }
  return n.Normalized();
}

// The radius of a rounding of one radius whose sides (the edges along which
// it meets its neighbours smoothly) are `a` and `b`: a cylinder's or a
// torus's own, else measured across the face at sections between its sides
// (its blend surface's iso-lines across, the sides lying on the iso-lines
// along): the two points p and q of a section on the sides and the
// surface's normals there, |p - q| / |n(p) - n(q)| (the ball touching both
// sides' faces). None when the sides are not iso-lines, or the radius
// differs between sections.
std::optional<double> rounding_radius(const TopoDS_Face& face, const TopoDS_Edge& a, const TopoDS_Edge& b) {
  const BRepAdaptor_Surface surface(face, false);
  if (surface.GetType() == GeomAbs_Cylinder) {
    return surface.Cylinder().Radius();
  }
  if (surface.GetType() == GeomAbs_Torus) {
    return surface.Torus().MinorRadius();
  }
  // Each side's constant parameter (0: u, 1: v), its value and the other
  // parameter's range along it.
  struct Side {
    int constant = -1;
    double at = 0.0;
    double from = 0.0;
    double to = 0.0;
  };
  const auto side_of = [&](const TopoDS_Edge& edge) -> std::optional<Side> {
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, face, first, last);
    if (curve.IsNull()) {
      return std::nullopt;
    }
    std::vector<gp_Pnt2d> points;
    for (const double t : {0.0, 0.25, 0.5, 0.75, 1.0}) {
      points.push_back(curve->Value(first + t * (last - first)));
    }
    const double u_span = surface.LastUParameter() - surface.FirstUParameter();
    const double v_span = surface.LastVParameter() - surface.FirstVParameter();
    for (int c = 0; c < 2; ++c) {
      const double span = c == 0 ? u_span : v_span;
      double low = points.front().Coord(c + 1);
      double high = low;
      double other_low = points.front().Coord(2 - c);
      double other_high = other_low;
      for (const gp_Pnt2d& p : points) {
        low = std::min(low, p.Coord(c + 1));
        high = std::max(high, p.Coord(c + 1));
        other_low = std::min(other_low, p.Coord(2 - c));
        other_high = std::max(other_high, p.Coord(2 - c));
      }
      if (high - low <= 1.0e-7 * std::max(1.0, span) && other_high - other_low > Precision::PConfusion()) {
        return Side{c, 0.5 * (low + high), other_low, other_high};
      }
    }
    return std::nullopt;
  };
  const std::optional<Side> one = side_of(a);
  const std::optional<Side> two = side_of(b);
  if (!one || !two || one->constant != two->constant || std::abs(one->at - two->at) <= Precision::PConfusion()) {
    return std::nullopt;
  }
  const double from = std::max(one->from, two->from);
  const double to = std::min(one->to, two->to);
  if (!(to > from)) {
    return std::nullopt;
  }
  std::vector<double> radii;
  for (const double t : {0.15, 0.35, 0.5, 0.65, 0.85}) {
    const double s = from + t * (to - from);
    gp_Pnt p;
    gp_Pnt q;
    const std::optional<gp_Vec> np =
        one->constant == 1 ? normal_at(surface, s, one->at, p) : normal_at(surface, one->at, s, p);
    const std::optional<gp_Vec> nq =
        two->constant == 1 ? normal_at(surface, s, two->at, q) : normal_at(surface, two->at, s, q);
    if (!np || !nq) {
      return std::nullopt;
    }
    const double turn = (*np - *nq).Magnitude();
    if (turn <= 1.0e-6) {
      return std::nullopt;
    }
    radii.push_back(p.Distance(q) / turn);
  }
  const auto [low, high] = std::minmax_element(radii.begin(), radii.end());
  double sum = 0.0;
  for (const double r : radii) {
    sum += r;
  }
  const double radius = sum / static_cast<double>(radii.size());
  if (!(radius > Precision::Confusion()) || *high - *low > kRadiusSpread * radius) {
    return std::nullopt;
  }
  return radius;
}

// The name without its piece mark: `F1:top` of `F1:top#1` (a face a boolean
// or a notch split; mitcad#3080).
std::string whole_name(const std::string& name) {
  const std::size_t mark = name.rfind('#');
  if (mark == std::string::npos || mark + 1 == name.size() ||
      name.find_first_not_of("0123456789", mark + 1) != std::string::npos) {
    return name;
  }
  return name.substr(0, mark);
}

// Whether the two name lists share a name; with `pieces`, pieces of one
// face count as that face.
bool share(const NameList& a, const NameList& b, bool pieces) {
  return std::any_of(a.begin(), a.end(), [&](const std::string& name) {
    return std::any_of(b.begin(), b.end(), [&](const std::string& other) {
      return pieces ? whole_name(other) == whole_name(name) : other == name;
    });
  });
}

// The face's names without their piece marks, sorted: the key of the face
// it is a piece of.
std::string whole_key(const NameList& names) {
  std::set<std::string> wholes;
  for (const std::string& name : names) {
    wholes.insert(whole_name(name));
  }
  std::string key;
  for (const std::string& name : wholes) {
    key += name + "\n";
  }
  return key;
}

// The chain, grown from `faces` through smooth edges into faces that run
// along the pull direction (`runs`); the faces beyond its smooth edges that
// do not.
std::pair<std::set<int>, std::set<int>> chain_and_rounds(const Shape& body, const std::vector<int>& faces,
                                                         const std::function<bool(const TopoDS_Face&)>& runs,
                                                         const Ancestors& edge_faces) {
  std::set<int> chain(faces.begin(), faces.end());
  std::set<int> rounds;
  std::deque<int> queue(faces.begin(), faces.end());
  while (!queue.empty()) {
    const int f = queue.front();
    queue.pop_front();
    for (TopExp_Explorer e(body.face(f), TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      const NCollection_List<TopoDS_Shape>* around = edge_faces.Seek(edge);
      if (BRep_Tool::Degenerated(edge) || around == nullptr || around->Extent() != 2) {
        continue;
      }
      for (const TopoDS_Shape& other : *around) {
        const int g = body.face_index(other);
        if (g < 0 || g == f || chain.count(g) > 0 || rounds.count(g) > 0 ||
            !is_smooth(edge, body.face(f), body.face(g))) {
          continue;
        }
        if (runs(body.face(g))) {
          chain.insert(g);
          queue.push_back(g);
        } else {
          rounds.insert(g);
        }
      }
    }
  }
  return {chain, rounds};
}

// The words of the failures: a draft's (mitcad#2971) or an offset's of faces
// carrying their tangent chain (mitcad#4531).
struct Words {
  const char* no_rounding;
  const char* not_taken_away;
  const char* no_meeting;
  const char* not_made_again;
  const char* crosses_itself;
};

const Words& words_for(RoundsFor what) {
  static const Words draft{
      "draft failed; a face the tangent chain runs into does not run along the pull direction and is no "
      "rounding of one radius between two faces, so it can neither be tilted nor made again on the drafted "
      "faces",
      "draft failed; the roundings the tangent chain runs into cannot be taken away to be made again on the "
      "drafted faces",
      "draft failed; the drafted faces no longer meet the faces a rounding joined, so the rounding cannot be "
      "made again",
      "draft failed; the roundings of the drafted faces cannot be made again at their radius",
      "draft failed; a rounding made again along the drafted faces' edge would cross itself where a feature "
      "meets that edge"};
  static const Words offset{
      "offset faces failed; a face joined smoothly to the moved faces does not run along them and is no "
      "rounding of one radius between two faces, so it can neither be moved with them nor made again beside "
      "them",
      "offset faces failed; the roundings beside the moved faces cannot be taken away to be made again on "
      "them",
      "offset faces failed; the moved faces no longer meet the faces a rounding joined, so the rounding cannot "
      "be made again",
      "offset faces failed; the roundings beside the moved faces cannot be made again at their radius",
      "offset faces failed; a rounding made again along the moved faces' edge would cross itself where a "
      "feature meets that edge"};
  return what == RoundsFor::Draft ? draft : offset;
}

// A facet where roundings end (mitcad#4600): a face that meets roundings
// taken away along sharp edges, none smoothly, whose every other edge it
// shares with a face they meet smoothly (their sides) or with a face next
// to such a side (the face the roundings run into at their end), and
// which lies within the largest radius of the roundings it meets from
// their faces. A rim rounding that ends at a corner where the rim's next
// edge stays sharp or is rounded by a later feature (a rib's bevel turning
// into the rib's wall) ends on such a small plane in its section, between
// its end, the top and the rib wall or the later rounding. With the
// roundings taken away it has no room left: the faces beside them grown
// until they meet close over it. Taken away with the roundings it ends,
// the removal closes over it; left in, the geometry kernel cannot take the
// roundings away. A face that stays (the end of a rounded bar, a wall a
// rounding runs into) reaches farther than a radius from them, or is a
// face of the chain.
struct CornerFacet {
  int face = -1;
  // The roundings it meets (indices).
  std::vector<int> roundings;
};

// The facets of `body` where the `roundings` (indices) end; `reach` gives
// a rounding's radius, `skip` the faces that are no facets (the chain).
std::vector<CornerFacet> corner_facets(const Shape& body, const std::set<int>& roundings,
                                       const std::function<double(int)>& reach,
                                       const std::function<bool(int)>& skip, const Ancestors& edge_faces) {
  std::vector<CornerFacet> found;
  // The faces each rounding meets smoothly.
  std::map<int, std::set<int>> sides;
  const auto sides_of = [&](int r) -> const std::set<int>& {
    const auto known = sides.find(r);
    if (known != sides.end()) {
      return known->second;
    }
    std::set<int>& s = sides[r];
    for (TopExp_Explorer e(body.face(r), TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      const NCollection_List<TopoDS_Shape>* around = edge_faces.Seek(edge);
      if (BRep_Tool::Degenerated(edge) || around == nullptr) {
        continue;
      }
      for (const TopoDS_Shape& other : *around) {
        const int g = body.face_index(other);
        if (g >= 0 && g != r && is_smooth(edge, body.face(r), body.face(g))) {
          s.insert(g);
        }
      }
    }
    return s;
  };
  for (int f = 0; f < body.face_count(); ++f) {
    if (roundings.count(f) > 0 || skip(f)) {
      continue;
    }
    const TopoDS_Face& face = body.face(f);
    std::set<int> touching;
    std::set<int> others;
    bool fits = true;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More() && fits; e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const NCollection_List<TopoDS_Shape>* around = edge_faces.Seek(edge);
      if (around == nullptr || around->Extent() != 2) {
        fits = false;
        break;
      }
      for (const TopoDS_Shape& other : *around) {
        const int g = body.face_index(other);
        if (g == f) {
          continue;
        }
        if (g < 0) {
          fits = false;
        } else if (roundings.count(g) == 0) {
          others.insert(g);
        } else if (is_smooth(edge, face, body.face(g))) {
          // A side of the rounding, no facet.
          fits = false;
        } else {
          touching.insert(g);
        }
      }
    }
    if (!fits || touching.empty()) {
      continue;
    }
    std::set<int> beside;
    for (const int r : touching) {
      beside.insert(sides_of(r).begin(), sides_of(r).end());
    }
    for (const int g : others) {
      if (!fits || beside.count(g) > 0) {
        continue;
      }
      // Next to a side: an edge shared with one.
      bool next_to_side = false;
      for (TopExp_Explorer e(body.face(g), TopAbs_EDGE); e.More() && !next_to_side; e.Next()) {
        const NCollection_List<TopoDS_Shape>* around = edge_faces.Seek(e.Current());
        if (around == nullptr) {
          continue;
        }
        for (const TopoDS_Shape& other : *around) {
          const int h = body.face_index(other);
          next_to_side = next_to_side || (h != g && beside.count(h) > 0);
        }
      }
      fits = next_to_side;
    }
    if (!fits) {
      continue;
    }
    // Within a radius of the roundings it meets: its vertices, points along
    // its edges and inside it.
    double radius = 0.0;
    TopoDS_Compound near;
    BRep_Builder builder;
    builder.MakeCompound(near);
    for (const int r : touching) {
      radius = std::max(radius, reach(r));
      builder.Add(near, body.face(r));
    }
    if (!(radius > 0.0)) {
      continue;
    }
    std::vector<gp_Pnt> points;
    try {
      OCC_CATCH_SIGNALS
      for (TopExp_Explorer v(face, TopAbs_VERTEX); v.More(); v.Next()) {
        points.push_back(BRep_Tool::Pnt(TopoDS::Vertex(v.Current())));
      }
      for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
        if (BRep_Tool::Degenerated(edge)) {
          continue;
        }
        const BRepAdaptor_Curve curve(edge);
        for (int k = 1; k < 8; ++k) {
          points.push_back(curve.Value(curve.FirstParameter() +
                                       (curve.LastParameter() - curve.FirstParameter()) * k / 8.0));
        }
      }
      double u0 = 0.0;
      double u1 = 0.0;
      double v0 = 0.0;
      double v1 = 0.0;
      BRepTools::UVBounds(face, u0, u1, v0, v1);
      const BRepAdaptor_Surface surface(face);
      BRepTopAdaptor_FClass2d inside(face, Precision::PConfusion());
      for (int i = 1; i < 8; ++i) {
        for (int j = 1; j < 8; ++j) {
          const gp_Pnt2d uv(u0 + (u1 - u0) * i / 8.0, v0 + (v1 - v0) * j / 8.0);
          if (inside.Perform(uv) == TopAbs_IN) {
            points.push_back(surface.Value(uv.X(), uv.Y()));
          }
        }
      }
      for (const gp_Pnt& p : points) {
        BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(p).Vertex(), near);
        if (!distance.IsDone() || distance.Value() > radius + Precision::Confusion()) {
          fits = false;
          break;
        }
      }
    } catch (const Standard_Failure&) {
      fits = false;
    }
    if (fits) {
      found.push_back(CornerFacet{f, std::vector<int>(touching.begin(), touching.end())});
    }
  }
  return found;
}

// A corner patch where roundings taken away run into a rounding that stays
// (mitcad#4687): a face that is no plane, meets two of the roundings or
// more smoothly, each along an edge, and fits within twice their largest
// radius `reach` (its box no longer than that on any side). A pad whose
// top edges were rounded and whose vertical corners were rounded after
// them has such a patch at each top corner, between the two roundings of
// the top edges and the corner's rounding below (a B-spline octant of the
// radius, whose third side the smooth test cannot measure: the patch's
// parameters run together there). With the roundings taken away it has
// nothing left to blend: the corner's rounding grows up to the top. Left
// in, the geometry kernel grows it as one of the faces beside the gap, and
// on a reported plate each such patch of 2 mm grown by several millimetres
// in every direction took up to minutes to trim, the removal refused in
// the end. Never a face `skip` names.
std::vector<int> corner_patches(const Shape& body, const std::set<int>& roundings, double reach,
                                const std::function<bool(int)>& skip, const Ancestors& edge_faces) {
  std::set<int> candidates;
  for (const int r : roundings) {
    for (TopExp_Explorer e(body.face(r), TopAbs_EDGE); e.More(); e.Next()) {
      const NCollection_List<TopoDS_Shape>* around = edge_faces.Seek(e.Current());
      if (around == nullptr) {
        continue;
      }
      for (const TopoDS_Shape& other : *around) {
        const int g = body.face_index(other);
        if (g >= 0 && roundings.count(g) == 0 && !skip(g)) {
          candidates.insert(g);
        }
      }
    }
  }
  std::vector<int> found;
  const double longest = 2.0 * reach + Precision::Confusion();
  for (const int f : candidates) {
    const TopoDS_Face& face = body.face(f);
    if (BRepAdaptor_Surface(face, false).GetType() == GeomAbs_Plane) {
      continue;
    }
    std::set<int> met;
    bool closed = true;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More() && closed; e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const NCollection_List<TopoDS_Shape>* around = edge_faces.Seek(edge);
      if (around == nullptr || around->Extent() != 2) {
        closed = false;
        break;
      }
      for (const TopoDS_Shape& other : *around) {
        const int g = body.face_index(other);
        if (g != f && roundings.count(g) > 0 && is_smooth(edge, face, body.face(g))) {
          met.insert(g);
        }
      }
    }
    if (!closed || met.size() < 2) {
      continue;
    }
    Bnd_Box box;
    BRepBndLib::AddOptimal(face, box, false, false);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (x1 - x0 <= longest && y1 - y0 <= longest && z1 - z0 <= longest) {
      found.push_back(f);
    }
  }
  return found;
}

// The rounding feature a face's name says made it (`F<k>:fillet(...)`, its
// pieces `#n` too): k, or -1 for a face named otherwise.
int rounding_feature_of(const std::string& name) {
  const std::size_t colon = name.find(':');
  if (colon == std::string::npos || colon < 2 || name[0] != 'F' || name.find_first_not_of("0123456789", 1) != colon) {
    return -1;
  }
  const std::string fillet = "fillet(";
  const std::string corner = "corner(";
  if (name.compare(colon + 1, fillet.size(), fillet) != 0 && name.compare(colon + 1, corner.size(), corner) != 0) {
    return -1;
  }
  return std::stoi(name.substr(1, colon - 1));
}

// Whether `name` is a rounding feature's corner, `F<k>:corner(...)`: the
// face it made where its roundings of several edges meet at a vertex.
bool is_rounding_corner(const std::string& name) {
  const std::size_t colon = name.find(':');
  const std::string corner = "corner(";
  return rounding_feature_of(name) >= 0 && name.compare(colon + 1, corner.size(), corner) == 0;
}

// A piece left behind by roundings taken away before (mitcad#4786): a face
// that is no plane, meets one of the `roundings` (indices) smoothly along
// an edge, was made by a rounding feature of `done` (one whose roundings an
// earlier step of the same removal took away) and fits within twice the
// group's largest radius `reach`. Where a rounding along a pocket's foot
// ran into a rounding along a wall's chamfer that a later feature made, the
// foot rounding's feature made a small corner patch between the two, which
// is not read as one of the roundings beside the chain. Taken away with
// the foot rounding's group, the patch stays as a face beside its gap, and
// the geometry kernel grows its B-spline surface to close that gap. On a
// reported plate the chamfer's roundings came next: grown a second time,
// those patches' surfaces swept across the chamfer and the top face beyond
// the gap, the faces filling it closed no solid, and the removal was
// refused at every extension (up to a minute each); with the patches taken
// away too it came away in under a second. Never a face `skip` names.
std::vector<int> left_behind(const Shape& body, const std::set<int>& roundings, double reach,
                             const std::set<int>& done, const std::function<bool(int)>& skip,
                             const Ancestors& edge_faces) {
  std::vector<int> found;
  if (done.empty()) {
    return found;
  }
  const double longest = 2.0 * reach + Precision::Confusion();
  std::set<int> seen;
  for (const int r : roundings) {
    for (TopExp_Explorer e(body.face(r), TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      const NCollection_List<TopoDS_Shape>* around = edge_faces.Seek(edge);
      if (BRep_Tool::Degenerated(edge) || around == nullptr) {
        continue;
      }
      for (const TopoDS_Shape& other : *around) {
        const int g = body.face_index(other);
        if (g < 0 || roundings.count(g) > 0 || skip(g) || !is_smooth(edge, body.face(r), body.face(g)) ||
            !seen.insert(g).second) {
          continue;
        }
        const NameList& names = body.face_names(g);
        if (std::none_of(names.begin(), names.end(),
                         [&](const std::string& name) { return done.count(rounding_feature_of(name)) > 0; })) {
          continue;
        }
        if (BRepAdaptor_Surface(body.face(g), false).GetType() == GeomAbs_Plane) {
          continue;
        }
        Bnd_Box box;
        BRepBndLib::AddOptimal(body.face(g), box, false, false);
        double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
        box.Get(x0, y0, z0, x1, y1, z1);
        if (x1 - x0 <= longest && y1 - y0 <= longest && z1 - z0 <= longest) {
          found.push_back(g);
        }
      }
    }
  }
  return found;
}

// The faces of `on` beside `taken` (sharing an edge with one of them),
// none of them taken itself.
std::vector<TopoDS_Shape> faces_beside(const std::vector<TopoDS_Shape>& taken, const Ancestors& edge_faces) {
  std::vector<TopoDS_Shape> beside;
  const auto among = [](const std::vector<TopoDS_Shape>& list, const TopoDS_Shape& face) {
    return std::any_of(list.begin(), list.end(), [&](const TopoDS_Shape& f) { return f.IsSame(face); });
  };
  for (const TopoDS_Shape& face : taken) {
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      if (const NCollection_List<TopoDS_Shape>* around = edge_faces.Seek(e.Current())) {
        for (const TopoDS_Shape& other : *around) {
          if (!among(taken, other) && !among(beside, other)) {
            beside.push_back(other);
          }
        }
      }
    }
  }
  return beside;
}

// The import's geometric tolerance (mitcad#224), for the trace below: a
// vertex the removal leaves beside the gap above it is a corner the grown
// faces did not close (mitcad#5018).
constexpr double kGapTolerance = 0.01;

// (mitcad#5607) One region of a removal's gap, for the trace: the box of
// its removed faces, their area, and the volume the removal took there.
struct GapRegion {
  Bnd_Box box;
  double area = 0.0;
  double volume = 0.0;
};

// The regions of the faces `taken`: faces sharing an edge, or whose boxes
// come within `link` of each other, are one region (the far walls' group,
// F18 with F22 and their corner patches, is one region at each wall), in
// the order of their first face.
std::vector<GapRegion> gap_regions(const std::vector<TopoDS_Shape>& taken, double link) {
  const std::size_t n = taken.size();
  std::vector<Bnd_Box> boxes(n);
  std::vector<std::size_t> root(n);
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<int>, TopTools_ShapeMapHasher> edges;
  for (std::size_t i = 0; i < n; ++i) {
    BRepBndLib::Add(taken[i], boxes[i]);
    root[i] = i;
    for (TopExp_Explorer e(taken[i], TopAbs_EDGE); e.More(); e.Next()) {
      if (NCollection_List<int>* faces = edges.ChangeSeek(e.Current())) {
        faces->Append(static_cast<int>(i));
      } else {
        NCollection_List<int> first;
        first.Append(static_cast<int>(i));
        edges.Add(e.Current(), first);
      }
    }
  }
  const std::function<std::size_t(std::size_t)> find = [&](std::size_t i) {
    return root[i] == i ? i : root[i] = find(root[i]);
  };
  const auto unite = [&](std::size_t a, std::size_t b) { root[find(a)] = find(b); };
  for (int e = 1; e <= edges.Extent(); ++e) {
    const NCollection_List<int>& faces = edges(e);
    for (const int f : faces) {
      unite(static_cast<std::size_t>(faces.First()), static_cast<std::size_t>(f));
    }
  }
  for (std::size_t i = 0; i < n; ++i) {
    for (std::size_t j = i + 1; j < n; ++j) {
      if (!boxes[i].IsVoid() && !boxes[j].IsVoid() && boxes[i].Distance(boxes[j]) <= link) {
        unite(i, j);
      }
    }
  }
  std::vector<GapRegion> regions;
  std::map<std::size_t, std::size_t> region_of;
  for (std::size_t i = 0; i < n; ++i) {
    const auto [at, added] = region_of.emplace(find(i), regions.size());
    if (added) {
      regions.emplace_back();
    }
    GapRegion& region = regions[at->second];
    region.box.Add(boxes[i]);
    GProp_GProps props;
    BRepGProp::SurfaceProperties(taken[i], props);
    region.area += props.Mass();
  }
  return regions;
}

// Adds the volume of each solid of `from` less `tool`, times `sign`, to the
// region whose box is nearest the solid's; false where the boolean fails.
bool add_gap_pieces(const TopoDS_Shape& from, const TopoDS_Shape& tool, double sign,
                    std::vector<GapRegion>& regions) {
  try {
    OCC_CATCH_SIGNALS
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(from);
    NCollection_List<TopoDS_Shape> tools;
    tools.Append(tool);
    BRepAlgoAPI_Cut cut;
    cut.SetArguments(arguments);
    cut.SetTools(tools);
    cut.SetRunParallel(false);
    cut.Build();
    if (!cut.IsDone() || cut.HasErrors()) {
      return false;
    }
    for (TopExp_Explorer e(cut.Shape(), TopAbs_SOLID); e.More(); e.Next()) {
      Bnd_Box box;
      BRepBndLib::Add(e.Current(), box);
      std::size_t nearest = regions.size();
      double distance = 0.0;
      for (std::size_t r = 0; r < regions.size(); ++r) {
        if (box.IsVoid() || regions[r].box.IsVoid()) {
          continue;
        }
        const double d = box.Distance(regions[r].box);
        if (nearest == regions.size() || d < distance) {
          nearest = r;
          distance = d;
        }
      }
      if (nearest < regions.size()) {
        regions[nearest].volume += sign * volume_of(e.Current());
      }
    }
    return true;
  } catch (const Standard_Failure&) {
    return false;
  }
}

// (mitcad#5607) The volume the removal took in each region of its faces
// `taken` (gap_regions, linked within `link`): the solids of the body
// before less the result (taken) and of the result less the body before
// (added, negative), each counted in its nearest region. Where there are
// several, the largest difference between two regions' volumes, and whether
// it is within the geometric tolerance over the larger of their faces'
// areas (those faces displaced by kGapTolerance): both far walls' groups
// take the same volume within it.
std::string gap_regions_measure(const TopoDS_Shape& before, const TopoDS_Shape& after,
                                const std::vector<TopoDS_Shape>& taken, double link) {
  std::vector<GapRegion> regions = gap_regions(taken, link);
  if (regions.empty()) {
    return "";
  }
  if (!add_gap_pieces(before, after, 1.0, regions) || !add_gap_pieces(after, before, -1.0, regions)) {
    return " (its regions not measured: the difference of the bodies failed)";
  }
  std::string text = " in " + std::to_string(regions.size()) + (regions.size() == 1 ? " region:" : " regions:");
  for (std::size_t r = 0; r < regions.size(); ++r) {
    double xmin = 0.0;
    double ymin = 0.0;
    double zmin = 0.0;
    double xmax = 0.0;
    double ymax = 0.0;
    double zmax = 0.0;
    if (!regions[r].box.IsVoid()) {
      regions[r].box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
    }
    char part[160];
    std::snprintf(part, sizeof part, "%s %.3f mm3 over %.3f mm2 of faces about (%.2f, %.2f, %.2f)",
                  r == 0 ? "" : " and", regions[r].volume, regions[r].area, (xmin + xmax) / 2.0,
                  (ymin + ymax) / 2.0, (zmin + zmax) / 2.0);
    text += part;
  }
  if (regions.size() > 1) {
    double difference = 0.0;
    double allowed = 0.0;
    double worst = -1.0;
    for (std::size_t i = 0; i < regions.size(); ++i) {
      for (std::size_t j = i + 1; j < regions.size(); ++j) {
        const double d = std::abs(regions[i].volume - regions[j].volume);
        const double a = kGapTolerance * std::max(regions[i].area, regions[j].area);
        const double ratio = a > 0.0 ? d / a : (d > 0.0 ? 1e300 : 0.0);
        if (ratio > worst) {
          worst = ratio;
          difference = d;
          allowed = a;
        }
      }
    }
    char part[200];
    std::snprintf(part, sizeof part,
                  ", the regions' volumes differing by %.3f mm3, %s the geometric tolerance's %.3f mm3 over "
                  "their faces",
                  difference, difference <= allowed ? "within" : "beyond", allowed);
    text += part;
  }
  return text;
}

// (mitcad#5018) What a removal did at its gap, for the trace: the volume it
// took (the body's before less the result's; negative where it added), and
// the vertices of the faces the faces `beside` the gap became (grown or
// trimmed, or kept as they were): the largest tolerance among them, where
// that vertex lies, and how many are above the geometric tolerance, and of
// those how many the removal made (not vertices of the body before it,
// which may bring such tolerances of their own). The corners the grown
// faces close meet within it; a vertex bridging a gap (the foot patches'
// growth on the floor ending short of the side wall, 2.4 to 2.9 mm) is
// above it. The volume taken also by region of the faces `taken`
// (gap_regions_measure, linked within `link`; mitcad#5607).
std::string gap_measure(BRepAlgoAPI_Defeaturing& step, const TopoDS_Shape& before,
                        const std::vector<TopoDS_Shape>& taken, const std::vector<TopoDS_Shape>& beside,
                        double link) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
  for (const TopoDS_Shape& face : beside) {
    const NCollection_List<TopoDS_Shape>& into = step.Modified(face);
    if (into.IsEmpty()) {
      TopExp::MapShapes(face, TopAbs_VERTEX, vertices);
    }
    for (const TopoDS_Shape& piece : into) {
      TopExp::MapShapes(piece, TopAbs_VERTEX, vertices);
    }
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> old_vertices;
  TopExp::MapShapes(before, TopAbs_VERTEX, old_vertices);
  double largest = 0.0;
  gp_Pnt at;
  int above = 0;
  int made_above = 0;
  for (int i = 1; i <= vertices.Extent(); ++i) {
    const TopoDS_Vertex& vertex = TopoDS::Vertex(vertices(i));
    const double tolerance = BRep_Tool::Tolerance(vertex);
    if (tolerance > kGapTolerance) {
      ++above;
      made_above += old_vertices.Contains(vertex) ? 0 : 1;
    }
    if (tolerance > largest) {
      largest = tolerance;
      at = BRep_Tool::Pnt(vertex);
    }
  }
  char taken_volume[80];
  std::snprintf(taken_volume, sizeof taken_volume, "volume taken %.3f mm3",
                volume_of(before) - volume_of(step.Shape()));
  char line[360];
  std::snprintf(line, sizeof line,
                ", the faces beside the gap: %d vertices, the largest tolerance %.6f mm at "
                "(%.2f, %.2f, %.2f), %d above %.2f mm (%d of them made by the removal)",
                vertices.Extent(), largest, at.X(), at.Y(), at.Z(), above, kGapTolerance, made_above);
  return taken_volume + gap_regions_measure(before, step.Shape(), taken, link) + line;
}

}  // namespace

double unwrapped_extension(const std::vector<TopoDS_Shape>& beside, double extension) {
  double longest = extension;
  for (const TopoDS_Shape& shape : beside) {
    if (shape.ShapeType() != TopAbs_FACE) {
      continue;
    }
    const BRepAdaptor_Surface surface(TopoDS::Face(shape));
    double span = 0.0;
    double radius = 0.0;
    if (surface.GetType() == GeomAbs_Cylinder) {
      span = surface.LastUParameter() - surface.FirstUParameter();
      radius = surface.Cylinder().Radius();
    } else if (surface.GetType() == GeomAbs_Torus) {
      span = surface.LastVParameter() - surface.FirstVParameter();
      radius = surface.Torus().MinorRadius();
    } else {
      continue;
    }
    if (!(span > 0.0) || span >= kHalfTurn || !(radius > Precision::Confusion())) {
      continue;
    }
    longest = std::min(longest, kWrapShare * radius * (2.0 * kHalfTurn - span) / 2.0);
  }
  return longest;
}

namespace {

// With MITCAD_OFFSET_DUMP naming a folder (as the offset's own input,
// faceops.cpp, mitcad#4470), writes the body a removal of roundings starts
// from there as BREP and traces its path and the removed faces' numbers as
// DRAW's `explode <shape> f` numbers them (the order of TopExp::MapShapes,
// one based), each with its first name up to its parenthesis (`F24:fillet`),
// so that the removal can be run alone in DRAW (`removefeatures r <shape>
// <faces...>`; mitcad#4600).
void dump_removal_input(const Shape& on, const std::vector<TopoDS_Shape>& faces, const std::string& what) {
  const TopoDS_Shape& body = on.occt();
  std::string folder;
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, "MITCAD_OFFSET_DUMP") == 0 && value != nullptr) {
    folder = value;
    std::free(value);
  }
#else
  if (const char* value = std::getenv("MITCAD_OFFSET_DUMP")) {
    folder = value;
  }
#endif
  if (folder.empty()) {
    return;
  }
  static const std::string stamp = std::to_string(
      std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::system_clock::now().time_since_epoch())
          .count());
  static int count = 0;
  const std::string path = folder + "/rounds-" + stamp + "-" + std::to_string(++count) + "-input.brep";
  const bool written = BRepTools::Write(body, path.c_str());
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> numbered;
  TopExp::MapShapes(body, TopAbs_FACE, numbered);
  std::string numbers;
  for (const TopoDS_Shape& face : faces) {
    numbers += (numbers.empty() ? "" : " ") + std::to_string(numbered.FindIndex(face));
    // Each face's first name after its number (one up to its parenthesis).
    const int f = on.face_index(face);
    const std::string name = f >= 0 && !on.face_names(f).empty() ? on.face_names(f).front() : std::string("-");
    numbers += "=" + name.substr(0, name.find('('));
  }
  offset_carried_trace(std::string(written ? "wrote " : "could not write ") + path + ", the roundings of " + what +
                       " (explode f): " + numbers);
  // The faces beside them (the faces the removal grows to close the gap),
  // each with its whole first name.
  Ancestors edge_faces;
  TopExp::MapShapesAndUniqueAncestors(body, TopAbs_EDGE, TopAbs_FACE, edge_faces);
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> beside;
  for (const TopoDS_Shape& face : faces) {
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      if (const NCollection_List<TopoDS_Shape>* around = edge_faces.Seek(e.Current())) {
        for (const TopoDS_Shape& other : *around) {
          if (std::none_of(faces.begin(), faces.end(), [&](const TopoDS_Shape& f) { return f.IsSame(other); })) {
            beside.Add(other);
          }
        }
      }
    }
  }
  for (int i = 1; i <= beside.Extent(); ++i) {
    const int f = on.face_index(beside(i));
    offset_carried_trace("  beside them: " + std::to_string(numbered.FindIndex(beside(i))) + "=" +
                         (f >= 0 && !on.face_names(f).empty() ? on.face_names(f).front() : std::string("-")));
  }
}

} // namespace

std::vector<int> drafted_chain(const Shape& body, const std::vector<int>& faces, const gp_Dir& pull) {
  Ancestors edge_faces;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, edge_faces);
  const auto [chain, rounds] =
      chain_and_rounds(body, faces, [&](const TopoDS_Face& face) { return runs_along(face, pull); }, edge_faces);
  std::set<int> all(chain);
  all.insert(rounds.begin(), rounds.end());
  return {all.begin(), all.end()};
}

std::optional<DraftRounds> draft_rounds(const Shape& body, const std::vector<int>& faces, const gp_Dir& pull) {
  Ancestors edge_faces;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, edge_faces);
  const auto found =
      chain_and_rounds(body, faces, [&](const TopoDS_Face& face) { return runs_along(face, pull); }, edge_faces);
  if (found.second.empty()) {
    return std::nullopt;
  }
  return rounds_taken_away(body, faces, found.first, found.second, RoundsFor::Draft);
}

std::pair<std::set<int>, std::set<int>> chain_and_rounds_along(const Shape& body, const std::vector<int>& faces,
                                                               const std::function<bool(const TopoDS_Face&)>& runs) {
  Ancestors edge_faces;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, edge_faces);
  std::pair<std::set<int>, std::set<int>> found = chain_and_rounds(body, faces, runs, edge_faces);
  // A corner patch a later rounding feature made where its rounding of a
  // corner runs into earlier roundings (mitcad#4687: a pad's top edges
  // rounded, then its vertical corners, an octant of a sphere at each top
  // corner between the two top roundings and the corner's rounding below)
  // is no rounding beside the chain: it meets two of the roundings beside
  // the chain smoothly, all made by features before its own, and is taken away
  // with them as a corner patch (corner_patches). Walked as a B-spline it
  // met the corner's rounding (a face of the chain) along a side the smooth
  // test could not measure, and so stayed out of the roundings; taken as
  // the file's sphere (canonical_walked, mitcad#5099) it meets it smoothly.
  // Counted among them it made its feature's rounding of the corner one
  // made with roundings beside the chain (mitcad#4843), taken away and made
  // again at its old radius instead of moved with the walls.
  std::vector<int> patches;
  for (const int p : found.second) {
    const TopoDS_Face& face = body.face(p);
    const int own = rounding_feature_of(primary_name(body, p));
    if (own < 0 || BRepAdaptor_Surface(face, false).GetType() == GeomAbs_Plane) {
      continue;
    }
    std::set<int> met;
    bool all_earlier = true;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      const NCollection_List<TopoDS_Shape>* around = edge_faces.Seek(edge);
      if (BRep_Tool::Degenerated(edge) || around == nullptr) {
        continue;
      }
      for (const TopoDS_Shape& other : *around) {
        const int g = body.face_index(other);
        if (g < 0 || g == p || found.second.count(g) == 0 || !is_smooth(edge, face, body.face(g))) {
          continue;
        }
        met.insert(g);
        const int k = rounding_feature_of(primary_name(body, g));
        all_earlier = all_earlier && k >= 0 && k < own;
      }
    }
    // Only roundings of earlier features: the earlier roundings it meets
    // (the pad's top roundings, each between two such patches, made by a
    // feature before theirs) stay roundings beside the chain.
    if (met.size() >= 2 && all_earlier) {
      patches.push_back(p);
    }
  }
  for (const int p : patches) {
    found.second.erase(p);
    offset_carried_trace("a corner patch between roundings of earlier features, no rounding beside the chain: " +
                         primary_name(body, p));
  }
  return found;
}

DraftRounds rounds_taken_away(const Shape& body, const std::vector<int>& faces, const std::set<int>& chain,
                              const std::set<int>& rounds, RoundsFor what) {
  const Words& words = words_for(what);
  Ancestors edge_faces;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, edge_faces);
  DraftRounds result;
  BRepAlgoAPI_Defeaturing remover;
  remover.SetShape(body.occt());
  // Each rounding's layer (mitcad#4531): 0 for one between two faces that
  // are no roundings taken away; k for one between such a face and a
  // rounding of a layer below k (a corner rounding made after the rounding
  // along a pocket's foot, between it and a wall), made again after it.
  std::map<int, int> layer_of;
  // The sides of the rounding `r` (the faces it meets smoothly, each with
  // the longest edge along which it meets it, mitcad#3080), the roundings
  // of `layer_of` counting as sides. A side may meet it along several
  // edges, or be split into pieces (`F1:top#0`, `F1:top#1`): a notch or a
  // pad at the rim, or a seam, splits them; the pieces of one face are one
  // side. Another rounding it runs on into smoothly (its other piece beyond
  // a notch) is no side.
  struct Sides {
    std::vector<std::string> keys;
    std::vector<TopoDS_Edge> edges;
    std::vector<double> lengths;
    std::vector<NameList> beside;
  };
  const auto sides_of = [&](int r) {
    const TopoDS_Face& face = body.face(r);
    Sides s;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      const NCollection_List<TopoDS_Shape>* around = edge_faces.Seek(edge);
      if (BRep_Tool::Degenerated(edge) || around == nullptr || around->Extent() != 2) {
        continue;
      }
      for (const TopoDS_Shape& other : *around) {
        const int g = body.face_index(other);
        if (g < 0 || g == r || (rounds.count(g) > 0 && layer_of.count(g) == 0) ||
            !is_smooth(edge, face, body.face(g))) {
          continue;
        }
        GProp_GProps props;
        BRepGProp::LinearProperties(edge, props);
        const std::string key = whole_key(body.face_names(g));
        const auto known = std::find(s.keys.begin(), s.keys.end(), key);
        if (known == s.keys.end()) {
          s.keys.push_back(key);
          s.edges.push_back(edge);
          s.lengths.push_back(props.Mass());
          s.beside.push_back(body.face_names(g));
        } else {
          const std::size_t k = static_cast<std::size_t>(known - s.keys.begin());
          for (const std::string& name : body.face_names(g)) {
            if (std::find(s.beside[k].begin(), s.beside[k].end(), name) == s.beside[k].end()) {
              s.beside[k].push_back(name);
            }
          }
          if (props.Mass() > s.lengths[k]) {
            s.edges[k] = edge;
            s.lengths[k] = props.Mass();
          }
        }
      }
    }
    return s;
  };
  // An offset's roundings by their names (mitcad#4531): each made by a
  // rounding feature of the edge between two faces, `F<k>:fillet(E{a|b})`
  // (`#n` for its pieces), has those faces as its sides and is made again
  // in the order of the features (a rounding of the edges between two
  // earlier roundings after them, as the features made them); a corner a
  // rounding feature made at a vertex (`F<k>:fillet(V{...})`) comes again
  // with the edges round it. Where a rounding is not named so, or its
  // radius cannot be measured, the layers by the faces it meets below.
  // Read so, they are taken away feature by feature, the last first (as
  // the features would be undone): one removal of a whole network of
  // roundings at a pocket's foot runs for minutes where each feature's
  // alone takes moments.
  std::map<int, std::vector<std::string>> taken_by_feature;
  // Each group's largest radius (mitcad#4600, corner_facets).
  std::map<int, double> reach_by_group;
  // Each group's features (mitcad#4786, left_behind).
  std::map<int, std::set<int>> features_by_group;
  if (what == RoundsFor::Offset) {
    std::vector<std::pair<int, DraftRounds::Round>> named;
    std::vector<int> corners;
    // The faces each rounding feature made among them, by their names.
    std::map<int, std::vector<std::string>> made_by;
    std::map<int, int> feature_of;
    bool all = true;
    // With them, the roundings of the chain a feature made that also made
    // roundings beside it, unless it made one of the chosen faces
    // (mitcad#4843): a wall's corner rounded by one feature from the top
    // down over a rounding along the wall's rim and its chamfer runs along
    // the chain only above the rim. Left in the chain without the rest of
    // its rounding, it is a state the history never had: the corner's strip
    // ends in the air, the chamfer grown to close the gap cuts through it
    // and out through the top, and the gap's faces close no solid. Taken
    // away too, the corner is sharp from the top down, as before that
    // feature, and the strip is made again with the rest of the rounding,
    // in one run along the corner at the feature's radius (the offset moves
    // the strip's walls, not its radius: within a tangent run one radius).
    std::set<int> taken_rounds(rounds);
    {
      std::set<int> beside_features;
      for (const int r : rounds) {
        beside_features.insert(rounding_feature_of(primary_name(body, r)));
      }
      std::set<int> chosen_features;
      for (const int f : faces) {
        for (const std::string& name : body.face_names(f)) {
          chosen_features.insert(rounding_feature_of(name));
        }
      }
      for (const int c : chain) {
        const int k = rounding_feature_of(primary_name(body, c));
        if (k >= 0 && beside_features.count(k) > 0 && chosen_features.count(k) == 0) {
          taken_rounds.insert(c);
          offset_carried_trace("a rounding of the chain made with roundings beside it, taken away and made again "
                               "with them: " +
                               primary_name(body, c));
        }
      }
    }
    for (const int r : taken_rounds) {
      const std::string name = primary_name(body, r);
      const std::size_t colon = name.find(':');
      const std::string role = "fillet(";
      int feature = -1;
      if (colon != std::string::npos && colon > 1 && name[0] == 'F' &&
          name.find_first_not_of("0123456789", 1) == colon && name.compare(colon + 1, role.size(), role) == 0) {
        feature = std::stoi(name.substr(1, colon - 1));
      }
      // The ball where a feature's roundings of three edges meet at a vertex
      // is its corner, `F<k>:corner(V{...})` (mitcad#4843): it comes again
      // with the edges round it.
      if (feature < 0 && is_rounding_corner(name)) {
        corners.push_back(r);
        feature = rounding_feature_of(name);
        made_by[feature].push_back(name);
        feature_of[r] = feature;
        continue;
      }
      // The argument: up to the parenthesis that closes `fillet(`.
      std::optional<CompositeName> edge;
      if (feature >= 0) {
        const std::size_t from = colon + 1 + role.size();
        int depth = 1;
        std::size_t at = from;
        for (; at < name.size() && depth > 0; ++at) {
          depth += name[at] == '(' ? 1 : name[at] == ')' ? -1 : 0;
        }
        if (depth == 0) {
          edge = parse_composite_name(name.substr(from, at - 1 - from));
        }
      }
      if (edge && edge->kind == 'V') {
        corners.push_back(r);
        made_by[feature].push_back(name);
        feature_of[r] = feature;
        continue;
      }
      if (!edge || edge->faces.size() != 2) {
        offset_carried_trace("a rounding not named by the edge it rounds: " + name);
        all = false;
        continue;
      }
      // Its rails: the longest edge with a face of each side's name.
      std::array<TopoDS_Edge, 2> rails;
      std::array<double, 2> lengths{0.0, 0.0};
      for (TopExp_Explorer e(body.face(r), TopAbs_EDGE); e.More(); e.Next()) {
        const TopoDS_Edge& rail = TopoDS::Edge(e.Current());
        const NCollection_List<TopoDS_Shape>* around = edge_faces.Seek(rail);
        if (BRep_Tool::Degenerated(rail) || around == nullptr) {
          continue;
        }
        for (const TopoDS_Shape& other : *around) {
          const int g = body.face_index(other);
          if (g < 0 || g == r) {
            continue;
          }
          for (std::size_t k = 0; k < 2; ++k) {
            if (face_matches(body.face_names(g), edge->faces[k]) ||
                share(body.face_names(g), NameList{edge->faces[k]}, true)) {
              GProp_GProps props;
              BRepGProp::LinearProperties(rail, props);
              if (props.Mass() > lengths[k]) {
                rails[k] = rail;
                lengths[k] = props.Mass();
              }
            }
          }
        }
      }
      const std::optional<double> radius = lengths[0] > 0.0 && lengths[1] > 0.0
                                               ? rounding_radius(body.face(r), rails[0], rails[1])
                                               : std::optional<double>();
      if (!radius) {
        // A piece of a rounding at a corner, which meets only one of its
        // sides (or neither: a ball at the corner): its radius is not
        // measured there, and it comes again with the edges its rounding
        // rounds, as a corner does.
        offset_carried_trace("a piece at a corner, made again with its rounding (rails " +
                             std::to_string(lengths[0]) + ", " + std::to_string(lengths[1]) + ", surface type " +
                             std::to_string(static_cast<int>(BRepAdaptor_Surface(body.face(r), false).GetType())) +
                             "): " + name);
        corners.push_back(r);
        made_by[feature].push_back(name);
        feature_of[r] = feature;
        continue;
      }
      made_by[feature].push_back(name);
      feature_of[r] = feature;
      named.emplace_back(feature, DraftRounds::Round{body.face_names(r), *radius,
                                                     {NameList{edge->faces[0]}, NameList{edge->faces[1]}}, 0});
    }
    if (all && !named.empty()) {
      std::set<int> features;
      for (const auto& entry : named) {
        features.insert(entry.first);
      }
      // Each feature's largest radius: how far a facet where its roundings
      // end may lie from them (corner_facets).
      std::map<int, double> reach_of;
      for (const auto& [feature, round] : named) {
        reach_of[feature] = std::max(reach_of[feature], round.radius);
      }
      for (auto& [feature, round] : named) {
        round.layer = static_cast<int>(std::distance(features.begin(), features.find(feature)));
        result.rounds.push_back(std::move(round));
      }
      // Features whose roundings meet smoothly are taken away together (a
      // rim rounded by one feature but along one wall by a later one): the
      // earlier one alone would end against the sharp edge the later one
      // left. Each group under its last feature.
      std::map<int, int> group;
      for (const auto& entry : made_by) {
        group[entry.first] = entry.first;
      }
      const auto root = [&](int f) {
        while (group[f] != f) {
          f = group[f];
        }
        return f;
      };
      // (A rounding of the chain taken with its feature, mitcad#4843, links
      // no features: a later rim rounding runs smoothly over its end, and
      // comes away first, as before.)
      for (const auto& [r, feature] : feature_of) {
        if (rounds.count(r) == 0) {
          continue;
        }
        for (TopExp_Explorer e(body.face(r), TopAbs_EDGE); e.More(); e.Next()) {
          const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
          const NCollection_List<TopoDS_Shape>* around = edge_faces.Seek(edge);
          if (BRep_Tool::Degenerated(edge) || around == nullptr) {
            continue;
          }
          for (const TopoDS_Shape& other : *around) {
            const auto beside = feature_of.find(body.face_index(other));
            if (beside != feature_of.end() && beside->second != feature && rounds.count(beside->first) > 0 &&
                is_smooth(edge, body.face(r), body.face(beside->first))) {
              const int a = root(feature);
              const int b = root(beside->second);
              group[std::min(a, b)] = std::max(a, b);
            }
          }
        }
      }
      // Features whose roundings end on one facet (corner_facets) are taken
      // away together too, the facet with them (mitcad#4600): the earlier
      // one alone leaves the facet grown over its end, which its removal
      // cannot close (a rim rounding ending at a rib's bevel where the rib
      // wall's later rounding turns off).
      std::set<int> rounding_faces;
      for (const auto& entry : feature_of) {
        if (rounds.count(entry.first) > 0) {
          rounding_faces.insert(entry.first);
        }
      }
      const auto reach_of_face = [&](int r) {
        const auto feature = feature_of.find(r);
        const auto reach = feature == feature_of.end() ? reach_of.end() : reach_of.find(feature->second);
        return reach == reach_of.end() ? 0.0 : reach->second;
      };
      for (const CornerFacet& facet :
           corner_facets(body, rounding_faces, reach_of_face,
                         [&](int f) { return chain.count(f) > 0 || rounds.count(f) > 0; }, edge_faces)) {
        std::string by;
        for (const int r : facet.roundings) {
          const int a = root(feature_of.at(facet.roundings.front()));
          const int b = root(feature_of.at(r));
          group[std::min(a, b)] = std::max(a, b);
          by += " F" + std::to_string(feature_of.at(r));
        }
        offset_carried_trace("a facet where roundings end, taken away with them:" + by);
      }
      for (const auto& entry : made_by) {
        const int last = root(entry.first);
        std::vector<std::string>& names = taken_by_feature[last];
        names.insert(names.end(), entry.second.begin(), entry.second.end());
        features_by_group[last].insert(entry.first);
        const auto reach = reach_of.find(entry.first);
        if (reach != reach_of.end()) {
          reach_by_group[last] = std::max(reach_by_group[last], reach->second);
        }
      }
      offset_carried_trace("the roundings by their names: " + std::to_string(named.size()) + " in " +
                           std::to_string(features.size()) + " layers, " + std::to_string(corners.size()) +
                           " corners");
    }
  }
  std::vector<int> pending;
  if (result.rounds.empty()) {
    pending.assign(rounds.begin(), rounds.end());
  }
  for (int layer = 0; !pending.empty(); ++layer) {
    std::vector<int> left;
    std::vector<std::pair<int, DraftRounds::Round>> found;
    for (const int r : pending) {
      const Sides s = sides_of(r);
      const std::optional<double> radius =
          s.edges.size() == 2 ? rounding_radius(body.face(r), s.edges[0], s.edges[1]) : std::optional<double>();
      if (radius) {
        found.emplace_back(r, DraftRounds::Round{body.face_names(r), *radius, s.beside, layer});
      } else {
        left.push_back(r);
      }
    }
    if (found.empty()) {
      for (const int r : left) {
        const Sides s = sides_of(r);
        std::string around;
        for (const NameList& names : s.beside) {
          around += " " + (names.empty() ? std::string("?") : names.front());
        }
        const std::string line = "no rounding of one radius between two faces: " + primary_name(body, r) + ", " +
                                 std::to_string(s.edges.size()) + " smooth sides:" + around;
        draft_trace(line);
        if (what == RoundsFor::Offset) {
          offset_carried_trace(line);
        }
      }
      throw std::runtime_error(words.no_rounding);
    }
    for (auto& [r, round] : found) {
      layer_of[r] = layer;
      result.rounds.push_back(std::move(round));
      remover.AddFaceToRemove(body.face(r));
    }
    pending = std::move(left);
  }
  if (!taken_by_feature.empty()) {
    const Shape* on = &body;
    ShapePtr held;
    // The faces of `names` taken away from `on`; none (traced why) where
    // the geometry kernel cannot.
    // The names of the faces that are no facets where roundings end (the
    // chain and the roundings; mitcad#4600).
    std::set<std::string> no_facets;
    for (const auto* of : {&chain, &rounds}) {
      for (const int f : *of) {
        no_facets.insert(body.face_names(f).begin(), body.face_names(f).end());
      }
    }
    // The names of the chosen faces, never taken away as a corner patch
    // (mitcad#4687).
    std::set<std::string> chosen;
    for (const int f : faces) {
      chosen.insert(body.face_names(f).begin(), body.face_names(f).end());
    }
    // The features whose roundings earlier groups took away (mitcad#4786).
    std::set<int> taken_features;
    // The faces of `names` taken away from `on` with the facets where they
    // end (corner_facets), the corner patches where they run into a
    // rounding that stays (corner_patches) and the pieces roundings taken
    // away before left beside them (left_behind), within the group's
    // largest radius `reach`; none (traced why) where the geometry kernel
    // cannot.
    const auto take = [&](const std::vector<std::string>& names, const std::string& what_of,
                          double reach) -> std::optional<ShapePtr> {
      std::vector<TopoDS_Shape> taken;
      std::set<int> roundings;
      for (const std::string& name : names) {
        for (const int g : on->find_faces(name)) {
          taken.push_back(on->face(g));
          roundings.insert(g);
        }
      }
      if (taken.empty()) {
        return ShapePtr();
      }
      std::size_t facets = 0;
      std::size_t patches = 0;
      if (reach > 0.0) {
        Ancestors on_edges;
        TopExp::MapShapesAndUniqueAncestors(on->occt(), TopAbs_EDGE, TopAbs_FACE, on_edges);
        const auto named_in = [&](const std::set<std::string>& set) {
          return [&set, this_on = on](int f) {
            const NameList& its = this_on->face_names(f);
            return std::any_of(its.begin(), its.end(), [&](const std::string& name) { return set.count(name) > 0; });
          };
        };
        for (const CornerFacet& facet :
             corner_facets(*on, roundings, [&](int) { return reach; }, named_in(no_facets), on_edges)) {
          taken.push_back(on->face(facet.face));
          ++facets;
        }
        for (const int patch : corner_patches(*on, roundings, reach, named_in(chosen), on_edges)) {
          if (std::find_if(taken.begin(), taken.end(),
                           [&](const TopoDS_Shape& face) { return face.IsSame(on->face(patch)); }) == taken.end()) {
            taken.push_back(on->face(patch));
            ++patches;
            offset_carried_trace("a corner patch taken away with the roundings of " + what_of + ": " +
                                 primary_name(*on, patch) +
                                 (named_in(no_facets)(patch) ? " (a face of the chain or a rounding beside it)" : ""));
          }
        }
        const auto kept_out = [&](int f) { return named_in(no_facets)(f) || named_in(chosen)(f); };
        for (const int piece : left_behind(*on, roundings, reach, taken_features, kept_out, on_edges)) {
          if (std::find_if(taken.begin(), taken.end(),
                           [&](const TopoDS_Shape& face) { return face.IsSame(on->face(piece)); }) == taken.end()) {
            taken.push_back(on->face(piece));
            ++patches;
            offset_carried_trace("a piece roundings taken away before left, taken away with the roundings of " +
                                 what_of + ": " + primary_name(*on, piece));
          }
        }
      }
      dump_removal_input(*on, taken, what_of);
      // The faces beside them, each of which the removal keeps (grown or
      // trimmed): one it deletes leaves a state the history never had
      // (mitcad#4843; the rounding along a chamfer's foot, closed by the
      // extension into a whole cylinder, dropped from the gap).
      Ancestors around_taken;
      TopExp::MapShapesAndUniqueAncestors(on->occt(), TopAbs_EDGE, TopAbs_FACE, around_taken);
      const std::vector<TopoDS_Shape> beside = faces_beside(taken, around_taken);
      // One removal of `taken`, the faces beside them extended by
      // `extension` (0: the kernel's own reach).
      const auto remove = [&](double extension) -> std::optional<ShapePtr> {
        const auto began = std::chrono::steady_clock::now();
        BRepAlgoAPI_Defeaturing step;
        step.SetShape(on->occt());
        for (const TopoDS_Shape& face : taken) {
          step.AddFaceToRemove(face);
        }
        step.SetRunParallel(false);
        step.SetToFillHistory(true);
        step.SetMaximumFaceExtension(extension);
        {
          occ::handle<RemovalSteps> steps = new RemovalSteps(offset_carried_traced());
          step.Build(steps->Start());
        }
        throw_if_cancelled();
        const bool done = step.IsDone() && !step.HasErrors();
        const bool unable = step.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature));
        std::size_t kept = 0;
        for (const TopoDS_Shape& face : taken) {
          kept += done && step.IsDeleted(face) ? 0 : 1;
        }
        std::size_t lost = 0;
        for (const TopoDS_Shape& face : beside) {
          lost += done && step.IsDeleted(face) ? 1 : 0;
        }
        const bool removed = done && !unable && kept == 0 && lost == 0;
        const bool valid = removed && is_valid(step.Shape());
        offset_carried_trace(
            "the roundings of " + what_of + " (" + std::to_string(taken.size()) + " faces" +
            (facets > 0 ? ", " + std::to_string(facets) + " of them facets where they end" : std::string()) +
            (patches > 0 ? ", " + std::to_string(patches) + " of them corner patches" : std::string()) +
            (extension > 0.0 ? ", the faces beside them extended by " + std::to_string(extension)
                             : std::string(", the faces beside them extended by the kernel's own reach")) +
            ") " + (valid ? "taken away" : removed ? "taken away, not valid" : "not taken away") +
            (done ? "" : ", the kernel failed") + (unable ? ", the kernel unable to remove a feature" : "") +
            (kept > 0 ? ", " + std::to_string(kept) + " faces kept" : "") +
            (lost > 0 ? ", " + std::to_string(lost) + " faces beside them lost" : "") + " in " +
            std::to_string(std::chrono::duration<double>(std::chrono::steady_clock::now() - began).count()) + " s");
        // (mitcad#5018) The volume taken and the corners left at the gap:
        // the measure of the foot corners' vertices and of both far walls'
        // groups taking the same volume, each wall a region of the removed
        // faces, linked within the group's largest radius (mitcad#5607).
        if (removed && offset_carried_traced()) {
          offset_carried_trace("the roundings of " + what_of +
                               " at their gap: " + gap_measure(step, on->occt(), taken, beside, reach));
        }
        if (!valid) {
          return std::nullopt;
        }
        FaceNamer namer(step.Shape());
        namer.carry(step, *on);
        namer.finish();
        return namer.shape();
      };
      // The faces beside the roundings extended by a few of their radii
      // (kExtensionRadii, mitcad#4687); where that reach closes a small
      // rounding beside them on itself, short of that (unwrapped_extension,
      // mitcad#4843); where the geometry kernel cannot close the gap within
      // those reaches, by its own.
      if (reach > 0.0) {
        const double full = kExtensionRadii * reach;
        if (std::optional<ShapePtr> near = remove(full)) {
          return near;
        }
        const double unwrapped = unwrapped_extension(beside, full);
        if (unwrapped < full - Precision::Confusion() && unwrapped > Precision::Confusion()) {
          if (std::optional<ShapePtr> near = remove(unwrapped)) {
            return near;
          }
        }
      }
      return remove(0.0);
    };
    for (auto it = taken_by_feature.rbegin(); it != taken_by_feature.rend(); ++it) {
      const auto reach = reach_by_group.find(it->first);
      std::optional<ShapePtr> next =
          take(it->second, "F" + std::to_string(it->first), reach == reach_by_group.end() ? 0.0 : reach->second);
      if (!next) {
        // (Taken away with the roundings of the features before it at
        // once, the geometry kernel ran past a minute on a reported plate
        // where this group alone is refused: not tried.)
        throw std::runtime_error(words.not_taken_away);
      }
      if (*next) {
        held = *next;
        on = held.get();
      }
      taken_features.insert(features_by_group[it->first].begin(), features_by_group[it->first].end());
    }
    if (!held) {
      throw std::runtime_error(words.not_taken_away);
    }
    result.sharp = held;
  } else {
    remover.SetRunParallel(false);
    remover.SetToFillHistory(true);
    build(remover);
    bool removed = remover.IsDone() && !remover.HasErrors() &&
                   !remover.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature));
    for (const int r : rounds) {
      removed = removed && remover.IsDeleted(body.face(r));
    }
    if (!removed || !is_valid(remover.Shape())) {
      draft_trace(std::string("the roundings cannot be taken away: ") +
                  (removed ? "the body without them is not valid" : "Defeaturing fails"));
      throw std::runtime_error(words.not_taken_away);
    }
    FaceNamer namer(remover.Shape());
    namer.carry(remover, body);
    namer.finish();
    result.sharp = namer.shape();
  }
  const auto mapped = [&](const auto& from, std::vector<int>& into) {
    for (const int f : from) {
      for (const int g : result.sharp->find_faces(primary_name(body, f))) {
        if (std::find(into.begin(), into.end(), g) == into.end()) {
          into.push_back(g);
        }
      }
    }
  };
  mapped(faces, result.faces);
  mapped(chain, result.chain);
  if (result.faces.empty()) {
    throw std::runtime_error(words.not_taken_away);
  }
  return result;
}

namespace {

// The roundings of one layer made again on `drafted` (round_again).
ShapePtr round_layer(const Shape& drafted, const std::vector<const DraftRounds::Round*>& layer, const Words& words) {
  BRepFilletAPI_MakeFillet fillet(drafted.occt());
  ride_as_asked(fillet);
  std::vector<std::pair<TopoDS_Shape, const DraftRounds::Round*>> added;
  // Edges an earlier rounding of the same radius between the same faces
  // took (mitcad#3459): a rim's rounding the body keeps in two faces (a
  // notch cut through it, a seam) is made again along all its edges by the
  // first; the second is made with it and its names go on the same faces.
  std::vector<std::pair<TopoDS_Shape, const DraftRounds::Round*>> shared;
  for (const DraftRounds::Round* each : layer) {
    const DraftRounds::Round& round = *each;
    bool found = false;
    // The edges between the faces named as its sides; where the draft left
    // only pieces of them (`F1:top#0`, a feature joined again over the rim
    // splits the top, mitcad#3080), between those pieces.
    for (const bool pieces : {false, true}) {
      if (found) {
        break;
      }
      for (int i = 0; i < drafted.edge_count(); ++i) {
        const std::array<int, 2> at = drafted.edge_faces(i);
        if (at[0] < 0 || at[1] < 0 || at[0] == at[1]) {
          continue;
        }
        const NameList& a = drafted.face_names(at[0]);
        const NameList& b = drafted.face_names(at[1]);
        const bool between = (share(a, round.sides[0], pieces) && share(b, round.sides[1], pieces)) ||
                             (share(a, round.sides[1], pieces) && share(b, round.sides[0], pieces));
        const TopoDS_Edge& edge = drafted.edge(i);
        if (!between) {
          continue;
        }
        const auto taken =
            std::find_if(added.begin(), added.end(), [&](const auto& e) { return e.first.IsSame(edge); });
        if (taken != added.end()) {
          if (std::abs(taken->second->radius - round.radius) <= kRadiusSpread * round.radius) {
            shared.emplace_back(edge, &round);
            found = true;
          }
          continue;
        }
        fillet.Add(round.radius, edge);
        added.emplace_back(edge, &round);
        found = true;
        draft_trace("rounded again: " + drafted.edge_name(i));
      }
    }
    if (!found) {
      if (round.sides.size() == 2 && !round.sides[0].empty() && !round.sides[1].empty()) {
        std::string faces;
        for (int i = 0; i < drafted.face_count(); ++i) {
          for (const std::string& name : drafted.face_names(i)) {
            faces += " " + name;
          }
        }
        draft_trace("no edge between " + round.sides[0].front() + " and " + round.sides[1].front() +
                    "; the drafted body's faces:" + faces);
      }
      throw std::runtime_error(words.no_meeting);
    }
  }
  build(fillet);
  if (!fillet.IsDone() || fillet.Shape().IsNull()) {
    throw std::runtime_error(words.not_made_again);
  }
  // Where a feature stands at the drafted edge (a boss joined again over
  // the tilted side, mitcad#3080), the rounding made again runs into it and
  // its faces' bounds cross themselves there.
  if (!is_valid(fillet.Shape())) {
    throw std::runtime_error(words.crosses_itself);
  }
  FaceNamer namer(fillet.Shape());
  namer.carry(fillet, drafted);
  for (const auto* made_along : {&added, &shared}) {
    for (const auto& [edge, round] : *made_along) {
      for (const TopoDS_Shape& made : fillet.Generated(edge)) {
        if (made.ShapeType() == TopAbs_FACE) {
          for (const std::string& name : round->names) {
            namer.add(made, name);
          }
        }
      }
    }
  }
  namer.finish();
  return namer.shape();
}

} // namespace

ShapePtr round_again(const Shape& drafted, const DraftRounds& rounds, RoundsFor what) {
  const Words& words = words_for(what);
  // Layer by layer (mitcad#4531): a rounding between a face and another
  // rounding is made again once that rounding is, on its new faces.
  int top = 0;
  for (const DraftRounds::Round& round : rounds.rounds) {
    top = std::max(top, round.layer);
  }
  ShapePtr made;
  for (int layer = 0; layer <= top; ++layer) {
    std::vector<const DraftRounds::Round*> these;
    for (const DraftRounds::Round& round : rounds.rounds) {
      if (round.layer == layer) {
        these.push_back(&round);
      }
    }
    if (!these.empty()) {
      const auto began = std::chrono::steady_clock::now();
      made = round_layer(made ? *made : drafted, these, words);
      if (what == RoundsFor::Offset) {
        offset_carried_trace(
            "layer " + std::to_string(layer) + " (" + std::to_string(these.size()) + " roundings) made again in " +
            std::to_string(std::chrono::duration<double>(std::chrono::steady_clock::now() - began).count()) + " s");
      }
    }
  }
  if (!made) {
    throw std::runtime_error(words.not_made_again);
  }
  return made;
}

std::vector<gp_Dir> bspline_extrusion_directions(const TopoDS_Face& face) {
  std::vector<gp_Dir> directions;
  const occ::handle<Geom_BSplineSurface> surface = occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(face));
  if (surface.IsNull()) {
    return directions;
  }
  const double tolerance = std::max(BRep_Tool::Tolerance(face), Precision::Confusion());
  const bool rational = surface->IsURational() || surface->IsVRational();
  for (const bool along_v : {true, false}) {
    // A periodic way closes on itself: no line.
    if (along_v ? surface->IsVPeriodic() : surface->IsUPeriodic()) {
      continue;
    }
    const int rows = along_v ? surface->NbUPoles() : surface->NbVPoles();
    const int line = along_v ? surface->NbVPoles() : surface->NbUPoles();
    if (rows < 2 || line < 2) {
      continue;
    }
    const auto pole = [&](int i, int j) { return along_v ? surface->Pole(i, j) : surface->Pole(j, i); };
    const auto weight = [&](int i, int j) { return along_v ? surface->Weight(i, j) : surface->Weight(j, i); };
    // The lines' direction: the longest row's.
    gp_Vec along(0.0, 0.0, 0.0);
    for (int i = 1; i <= rows; ++i) {
      const gp_Vec row(pole(i, 1), pole(i, line));
      if (row.SquareMagnitude() > along.SquareMagnitude()) {
        along = row;
      }
    }
    if (along.Magnitude() <= tolerance) {
      continue;
    }
    along.Normalize();
    bool linear = true;
    for (int i = 1; i <= rows && linear; ++i) {
      const gp_Pnt first = pole(i, 1);
      linear = gp_Vec(first, pole(i, line)).Dot(along) > tolerance;
      for (int j = 2; j <= line && linear; ++j) {
        const gp_Vec off(first, pole(i, j));
        linear = (off - off.Dot(along) * along).Magnitude() <= tolerance;
        if (linear && rational) {
          const double product = weight(i, j) * weight(1, 1);
          linear = std::abs(product - weight(i, 1) * weight(1, j)) <= 1.0e-9 * product;
        }
      }
    }
    if (linear) {
      directions.emplace_back(along);
    }
  }
  return directions;
}

} // namespace mitcad::geometry::detail
