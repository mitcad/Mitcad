// SPDX-License-Identifier: MIT
#include "draft_rounds.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <chrono>
#include <deque>
#include <functional>
#include <iterator>
#include <map>
#include <set>
#include <stdexcept>
#include <string>
#include <utility>

#include <BOPAlgo_Alerts.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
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
  return chain_and_rounds(body, faces, runs, edge_faces);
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
  if (what == RoundsFor::Offset) {
    std::vector<std::pair<int, DraftRounds::Round>> named;
    std::vector<int> corners;
    // The faces each rounding feature made among them, by their names.
    std::map<int, std::vector<std::string>> made_by;
    std::map<int, int> feature_of;
    bool all = true;
    for (const int r : rounds) {
      const std::string name = primary_name(body, r);
      const std::size_t colon = name.find(':');
      const std::string role = "fillet(";
      int feature = -1;
      if (colon != std::string::npos && colon > 1 && name[0] == 'F' &&
          name.find_first_not_of("0123456789", 1) == colon && name.compare(colon + 1, role.size(), role) == 0) {
        feature = std::stoi(name.substr(1, colon - 1));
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
      for (const auto& [r, feature] : feature_of) {
        for (TopExp_Explorer e(body.face(r), TopAbs_EDGE); e.More(); e.Next()) {
          const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
          const NCollection_List<TopoDS_Shape>* around = edge_faces.Seek(edge);
          if (BRep_Tool::Degenerated(edge) || around == nullptr) {
            continue;
          }
          for (const TopoDS_Shape& other : *around) {
            const auto beside = feature_of.find(body.face_index(other));
            if (beside != feature_of.end() && beside->second != feature &&
                is_smooth(edge, body.face(r), body.face(beside->first))) {
              const int a = root(feature);
              const int b = root(beside->second);
              group[std::min(a, b)] = std::max(a, b);
            }
          }
        }
      }
      for (const auto& entry : made_by) {
        std::vector<std::string>& names = taken_by_feature[root(entry.first)];
        names.insert(names.end(), entry.second.begin(), entry.second.end());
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
    const auto take = [&](const std::vector<std::string>& names,
                           const std::string& what_of) -> std::optional<ShapePtr> {
      const auto began = std::chrono::steady_clock::now();
      BRepAlgoAPI_Defeaturing step;
      step.SetShape(on->occt());
      std::vector<TopoDS_Shape> taken;
      for (const std::string& name : names) {
        for (const int g : on->find_faces(name)) {
          step.AddFaceToRemove(on->face(g));
          taken.push_back(on->face(g));
        }
      }
      if (taken.empty()) {
        return ShapePtr();
      }
      step.SetRunParallel(false);
      step.SetToFillHistory(true);
      build(step);
      const bool done = step.IsDone() && !step.HasErrors();
      const bool unable = step.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature));
      std::size_t kept = 0;
      for (const TopoDS_Shape& face : taken) {
        kept += done && step.IsDeleted(face) ? 0 : 1;
      }
      const bool removed = done && !unable && kept == 0;
      const bool valid = removed && is_valid(step.Shape());
      offset_carried_trace(
          "the roundings of " + what_of + " (" + std::to_string(taken.size()) + " faces) " +
          (valid ? "taken away" : removed ? "taken away, not valid" : "not taken away") +
          (done ? "" : ", the kernel failed") + (unable ? ", the kernel unable to remove a feature" : "") +
          (kept > 0 ? ", " + std::to_string(kept) + " faces kept" : "") + " in " +
          std::to_string(std::chrono::duration<double>(std::chrono::steady_clock::now() - began).count()) + " s");
      if (!valid) {
        return std::nullopt;
      }
      FaceNamer namer(step.Shape());
      namer.carry(step, *on);
      namer.finish();
      return namer.shape();
    };
    for (auto it = taken_by_feature.rbegin(); it != taken_by_feature.rend(); ++it) {
      std::optional<ShapePtr> next = take(it->second, "F" + std::to_string(it->first));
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
