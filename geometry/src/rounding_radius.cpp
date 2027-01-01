// SPDX-License-Identifier: MIT
#include "mitcad/geometry/rounding_radius.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <deque>
#include <limits>
#include <map>
#include <set>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BOPAlgo_Alerts.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ElSLib.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom_Surface.hxx>
#include <Precision.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Torus.hxx>
#include <gp_Vec.hxx>

#include "draft_rounds.hpp"
#include "face_select.hpp"
#include "history.hpp"
#include "mitcad/geometry/datum.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/naming.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

constexpr double kTurn = 2.0 * 3.14159265358979323846;

// Radii this near each other are one (mm).
constexpr double kSameRadius = 1.0e-6;

// How far the radii of two pieces of one rounding may be apart where they are
// measured across blend surfaces (relative), as draft_rounds.cpp measures them.
constexpr double kMeasuredSpread = 1.0e-3;

// How far (mm, with the edge's own tolerance) an edge along a rounding's side
// may stray round its section.
constexpr double kAlongSide = 1.0e-4;

// How much less than a half turn a rounding turns through (rad): the faces
// beside a half round are parallel and meet in no edge.
constexpr double kShortOfHalfTurn = 1.0e-3;

// An edge of the body with a rounding taken away lies this near (mm) an edge
// that was there before, or is the one the rounding rounded.
constexpr double kSameEdge = 1.0e-4;

// Two tori this near each other (mm, in place and radius) are one, as
// detail::one_cylinder has cylinders.
constexpr double kSameSurface = 1.0e-5;

// How far the faces beside roundings taken away are grown to close the gap, in
// the largest of their radii (draft_rounds.cpp, kExtensionRadii: mitcad#4687).
constexpr double kExtensionRadii = 3.0;

const char* const kNoRounding = "the face is not a rounding of one radius between two faces it runs smoothly into: "
                                "select the rounding of an edge";
const char* const kNotTakenAway = "the rounding cannot be set to another radius: the faces beside it do not meet in an "
                                  "edge when it is taken away";
const char* const kNoRoom = "the neighboring faces leave no room for a rounding of this radius";
const char* const kNoCorner = "the rounding meets other roundings, which cannot be made again with it at this radius";

[[noreturn]] void refuse(const char* said, const std::string& face, const std::string& why = {}) {
  std::string named = "rounding " + face + ": " + said;
  if (!why.empty()) {
    named += " (" + why + ")";
  }
  throw std::runtime_error(face_error(face, said, named));
}

double turn_from(double angle) {
  const double turn = std::fmod(angle, kTurn);
  return turn < 0.0 ? turn + kTurn : turn;
}

gp_Pnt point_at(const BRepAdaptor_Curve& curve, double t) {
  return curve.Value(curve.FirstParameter() + t * (curve.LastParameter() - curve.FirstParameter()));
}

double distance_between(const gp_Pnt& point, const TopoDS_Shape& shape) {
  const BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), shape);
  return distance.IsDone() ? distance.Value() : std::numeric_limits<double>::infinity();
}

// The mean distance of points along the edge from the shape.
double distance_along(const TopoDS_Edge& edge, const TopoDS_Shape& shape) {
  const BRepAdaptor_Curve curve(edge);
  double sum = 0.0;
  for (const double t : {0.1, 0.3, 0.5, 0.7, 0.9}) {
    sum += distance_between(point_at(curve, t), shape);
  }
  return sum / 5.0;
}

// The name without the marks of a piece: `F1:top` of `F1:top#1`.
std::string whole_name(std::string name) {
  for (;;) {
    const std::size_t mark = name.rfind('#');
    if (mark == std::string::npos || mark + 1 == name.size() ||
        name.find_first_not_of("0123456789", mark + 1) != std::string::npos) {
      return name;
    }
    name.erase(mark);
  }
}

bool share(const NameList& a, const NameList& b) {
  return std::any_of(a.begin(), a.end(), [&](const std::string& name) {
    return std::any_of(b.begin(), b.end(),
                       [&](const std::string& other) { return whole_name(name) == whole_name(other); });
  });
}

// What a rounding is on its body (faces by their index).
struct Read {
  double radius = 0.0;
  bool measured = false;
  // The faces along its two sides.
  std::array<std::set<int>, 2> sides;
  // The faces it runs smoothly into at its ends.
  std::set<int> ends;
  // The other faces of its wall, where that is in pieces side by side.
  std::set<int> pieces;
  gp_Pnt centre;
  gp_Dir towards;

  bool beside(int face) const { return sides[0].count(face) > 0 || sides[1].count(face) > 0; }
};

// The section of a rounding on a cylinder or a torus: the angle round it.
struct Section {
  bool ring = false;
  gp_Cylinder cylinder;
  gp_Torus torus;

  double radius() const { return ring ? torus.MinorRadius() : cylinder.Radius(); }
  // The place along the rounding and the angle round its section.
  std::pair<double, double> at(const gp_Pnt& point) const {
    double u = 0.0;
    double v = 0.0;
    if (ring) {
      ElSLib::Parameters(torus, point, u, v);
      return {u, v};
    }
    ElSLib::Parameters(cylinder, point, u, v);
    return {v, u};
  }
  gp_Pnt value(double along, double angle) const {
    return ring ? ElSLib::Value(along, angle, torus) : ElSLib::Value(angle, along, cylinder);
  }
  // Whether both are of one surface, whichever way their axes point. A torus
  // is the ring of one section round the cylinder of its larger radius.
  bool same_surface(const Section& other) const {
    if (ring != other.ring) {
      return false;
    }
    if (!ring) {
      return detail::one_cylinder(cylinder, other.cylinder);
    }
    return detail::one_cylinder(gp_Cylinder(torus.Position(), torus.MajorRadius()),
                                gp_Cylinder(other.torus.Position(), other.torus.MajorRadius())) &&
           torus.Location().Distance(other.torus.Location()) <= kSameSurface &&
           std::abs(torus.MinorRadius() - other.torus.MinorRadius()) <= kSameSurface;
  }
};

std::optional<Section> section_of(const TopoDS_Face& face) {
  const occ::handle<Geom_Surface> analytic = analytic_surface(face);
  if (analytic.IsNull()) {
    return std::nullopt;
  }
  const GeomAdaptor_Surface surface(analytic);
  Section section;
  if (surface.GetType() == GeomAbs_Cylinder) {
    section.cylinder = surface.Cylinder();
  } else if (surface.GetType() == GeomAbs_Torus) {
    section.ring = true;
    section.torus = surface.Torus();
  } else {
    return std::nullopt;
  }
  return section;
}

// The roundings of a body, each read once.
class Roundings {
public:
  explicit Roundings(const Shape& body) : m_body(body) {}

  const std::optional<Read>& of(int face) {
    const auto known = m_known.find(face);
    if (known != m_known.end()) {
      return known->second;
    }
    return m_known.emplace(face, read_face(face)).first->second;
  }

  // The faces that carry a rounding on smoothly at its ends at its radius,
  // the other pieces of its wall, and it.
  std::vector<int> chain(int face) {
    std::vector<int> found{face};
    const auto add = [&found](int next) {
      if (std::find(found.begin(), found.end(), next) == found.end()) {
        found.push_back(next);
      }
    };
    for (std::size_t k = 0; k < found.size(); ++k) {
      const int at = found[k];
      const std::optional<Read>& here = of(at);
      if (!here) {
        continue;
      }
      for (const int piece : here->pieces) {
        add(piece);
      }
      for (const int next : here->ends) {
        const std::optional<Read>& there = of(next);
        if (there && there->ends.count(at) > 0 && same_radius(*here, *there)) {
          add(next);
        }
      }
    }
    return found;
  }

  // The edges along which the face runs smoothly into another one, each with
  // that one.
  std::vector<std::pair<TopoDS_Edge, int>> smooth(int face) const {
    std::vector<std::pair<TopoDS_Edge, int>> found;
    for (TopExp_Explorer e(m_body.face(face), TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      const int index = m_body.edge_index(edge);
      if (index < 0 || BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const std::array<int, 2> at = m_body.edge_faces(index);
      const int other = at[0] == face ? at[1] : at[0];
      if (other < 0 || other == face || !detail::is_smooth(edge, m_body.face(face), m_body.face(other))) {
        continue;
      }
      found.emplace_back(edge, other);
    }
    return found;
  }

private:
  static bool same_radius(const Read& a, const Read& b) {
    const double allowed = a.measured || b.measured ? kMeasuredSpread * std::max(a.radius, b.radius) : kSameRadius;
    return std::abs(a.radius - b.radius) <= allowed;
  }

  std::optional<Read> read_face(int face) const {
    if (BRepAdaptor_Surface(m_body.face(face), false).GetType() == GeomAbs_Plane) {
      return std::nullopt;
    }
    const std::vector<std::pair<TopoDS_Edge, int>> edges = smooth(face);
    if (edges.size() < 2) {
      return std::nullopt;
    }
    const std::optional<Section> section = section_of(m_body.face(face));
    return section ? on_section(face, *section) : on_blend(m_body.face(face), edges);
  }

  // A cylinder or a torus: the smooth edges that stay at one angle of its
  // section are along its sides, at two angles less than a half turn apart
  // across the face; the others are at its ends. A face of the same surface
  // along a side is no neighbor but a piece of the same wall (a file may store
  // one in pieces, Split Face cuts one): the wall is read whole, so a piece of
  // a bore is no rounding, and one of a rounding is all of it.
  std::optional<Read> on_section(int face, const Section& section) const {
    Read read;
    read.radius = section.radius();
    if (!(read.radius > Precision::Confusion())) {
      return std::nullopt;
    }
    const auto apart = [](double a, double b) {
      const double turn = turn_from(a - b);
      return std::min(turn, kTurn - turn);
    };
    std::vector<int> wall{face};
    // Whether the face beyond an edge along a side is of the wall; it is taken
    // into it.
    const auto carries_on = [&](int other) {
      if (std::find(wall.begin(), wall.end(), other) != wall.end()) {
        return true;
      }
      const std::optional<Section> beyond = section_of(m_body.face(other));
      if (!beyond || !section.same_surface(*beyond)) {
        return false;
      }
      wall.push_back(other);
      return true;
    };
    std::array<double, 2> angles{};
    std::array<double, 2> allowed{};
    int found = 0;
    double along = 0.0;
    for (std::size_t piece = 0; piece < wall.size(); ++piece) {
      for (const auto& [edge, other] : smooth(wall[piece])) {
        const BRepAdaptor_Curve curve(edge);
        const double stray = (kAlongSide + BRep_Tool::Tolerance(edge)) / read.radius;
        const std::pair<double, double> middle = section.at(point_at(curve, 0.5));
        bool side = true;
        for (const double t : {0.0, 0.25, 0.75, 1.0}) {
          side = side && apart(section.at(point_at(curve, t)).second, middle.second) <= stray;
        }
        if (!side) {
          read.ends.insert(other);
          continue;
        }
        if (carries_on(other)) {
          continue;
        }
        int at = 0;
        while (at < found && apart(angles[static_cast<std::size_t>(at)], middle.second) >
                                 allowed[static_cast<std::size_t>(at)] + stray) {
          ++at;
        }
        if (at == 2) {
          return std::nullopt;
        }
        const auto k = static_cast<std::size_t>(at);
        if (at == found) {
          ++found;
          angles[k] = middle.second;
          if (at == 0) {
            along = middle.first;
          }
        }
        allowed[k] = std::max(allowed[k], stray);
        read.sides[k].insert(other);
      }
    }
    if (found != 2) {
      return std::nullopt;
    }
    for (const int piece : wall) {
      read.ends.erase(piece); // pieces that also meet end to end
      if (piece != face) {
        read.pieces.insert(piece);
      }
    }
    // Which way round the wall lies between its sides.
    const double between = turn_from(angles[1] - angles[0]);
    bool forward = false;
    bool backward = false;
    for (const int piece : wall) {
      for (TopExp_Explorer e(m_body.face(piece), TopAbs_EDGE); e.More(); e.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
        if (BRep_Tool::Degenerated(edge)) {
          continue;
        }
        const BRepAdaptor_Curve curve(edge);
        for (int k = 0; k <= 8; ++k) {
          const double angle = section.at(point_at(curve, k / 8.0)).second;
          if (apart(angle, angles[0]) <= 2.0 * allowed[0] || apart(angle, angles[1]) <= 2.0 * allowed[1]) {
            continue;
          }
          (turn_from(angle - angles[0]) < between ? forward : backward) = true;
        }
      }
    }
    if (forward == backward) {
      return std::nullopt;
    }
    const double turn = forward ? between : kTurn - between;
    if (turn >= 0.5 * kTurn - kShortOfHalfTurn) {
      return std::nullopt;
    }
    const double middle = (forward ? angles[0] : angles[1]) + 0.5 * turn;
    const gp_Pnt on = section.value(along, middle);
    const gp_Pnt across = section.value(along, middle + 0.5 * kTurn);
    read.centre = gp_Pnt(0.5 * (on.XYZ() + across.XYZ()));
    read.towards = gp_Dir(gp_Vec(read.centre, on));
    return read;
  }

  // A blend surface: two smooth edges between which it measures one radius
  // are along its sides (detail::radius_between_sides).
  static std::optional<Read> on_blend(const TopoDS_Face& face, const std::vector<std::pair<TopoDS_Edge, int>>& edges) {
    for (std::size_t a = 0; a < edges.size(); ++a) {
      for (std::size_t b = a + 1; b < edges.size(); ++b) {
        const std::optional<double> radius = detail::radius_between_sides(face, edges[a].first, edges[b].first);
        if (!radius) {
          continue;
        }
        Read read;
        read.radius = *radius;
        read.measured = true;
        for (std::size_t k = 0; k < edges.size(); ++k) {
          const auto agrees = [&](std::size_t opposite) {
            const std::optional<double> own =
                detail::radius_between_sides(face, edges[k].first, edges[opposite].first);
            return own && std::abs(*own - *radius) <= kMeasuredSpread * *radius;
          };
          if (k == a || (k != b && agrees(b))) {
            read.sides[0].insert(edges[k].second);
          } else if (k == b || agrees(a)) {
            read.sides[1].insert(edges[k].second);
          } else {
            read.ends.insert(edges[k].second);
          }
        }
        // The ball touching both sides at a section.
        const gp_Pnt p = point_at(BRepAdaptor_Curve(edges[a].first), 0.5);
        const gp_Vec inward(detail::normal_on_edge(face, edges[a].first, 0.5));
        const gp_Pnt one = p.Translated(inward * *radius);
        const gp_Pnt two = p.Translated(inward * -*radius);
        const auto off = [&](const gp_Pnt& centre) {
          return std::abs(distance_between(centre, edges[b].first) - *radius);
        };
        read.centre = off(one) < off(two) ? one : two;
        const BRepExtrema_DistShapeShape nearest(BRepBuilderAPI_MakeVertex(read.centre).Vertex(), edges[b].first);
        if (!nearest.IsDone() || nearest.NbSolution() < 1) {
          return std::nullopt;
        }
        const gp_Vec to_a(read.centre, p);
        const gp_Vec to_b(read.centre, nearest.PointOnShape2(1));
        if (to_a.Magnitude() <= Precision::Confusion() || to_b.Magnitude() <= Precision::Confusion() ||
            to_a.Angle(to_b) >= 0.5 * kTurn - kShortOfHalfTurn) {
          return std::nullopt;
        }
        read.towards = gp_Dir(to_a.Normalized() + to_b.Normalized());
        return read;
      }
    }
    return std::nullopt;
  }

  const Shape& m_body;
  std::map<int, std::optional<Read>> m_known;
};

// A rounding taken away, to be made again between its sides.
struct Round {
  NameList names;
  std::array<NameList, 2> sides;
  double was = 0.0;    // the radius it had
  double radius = 0.0; // the one it gets
  TopoDS_Face face;
};

// A patch where roundings meet, taken away with them.
struct Patch {
  NameList names;
  gp_Pnt centre;
};

// Roundings made at once: those of one corner, and those that run on into
// each other.
struct Layer {
  std::vector<Round> rounds;
  std::vector<Patch> patches;
};

NameList names_of(const Shape& body, const std::set<int>& faces) {
  NameList names;
  for (const int f : faces) {
    names.insert(names.end(), body.face_names(f).begin(), body.face_names(f).end());
  }
  return names;
}

// Whether the face is a patch where roundings meet at a corner: no plane, the
// end of two or more roundings, no larger than the largest of them is across.
bool is_patch(const Shape& body, Roundings& roundings, int face) {
  if (BRepAdaptor_Surface(body.face(face), false).GetType() == GeomAbs_Plane) {
    return false;
  }
  std::set<int> met;
  double largest = 0.0;
  for (const auto& [edge, other] : roundings.smooth(face)) {
    const std::optional<Read>& read = roundings.of(other);
    if (read && read->ends.count(face) > 0) {
      met.insert(other);
      largest = std::max(largest, read->radius);
    }
  }
  if (met.size() < 2) {
    return false;
  }
  Bnd_Box box;
  BRepBndLib::AddOptimal(body.face(face), box, false, false);
  double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  return std::max({x1 - x0, y1 - y0, z1 - z0}) <= 2.0 * largest + Precision::Confusion();
}

// What comes away with the rounding `first`, in the order it is made again:
// its chain, the patches at its ends with the other roundings that meet there,
// and the roundings that roll along any of these, each with its own chain.
// Those of `chosen` (names) get `radius`, the others keep theirs.
std::vector<Layer> taken_with(const Shape& body, Roundings& roundings, int first, const std::set<std::string>& chosen,
                              double radius) {
  const std::string named = detail::primary_name(body, first);
  std::vector<std::vector<int>> chains;
  std::vector<int> corner; // each chain's corner: the chains that meet in patches have one
  std::map<int, int> chain_of;
  std::map<int, int> patches; // each patch and a chain that meets it
  std::deque<int> queue;
  const auto take = [&](int face) {
    const auto known = chain_of.find(face);
    if (known != chain_of.end()) {
      return known->second;
    }
    const int k = static_cast<int>(chains.size());
    chains.push_back(roundings.chain(face));
    corner.push_back(k);
    for (const int f : chains.back()) {
      chain_of[f] = k;
      queue.push_back(f);
    }
    return k;
  };
  take(first);
  while (!queue.empty()) {
    const int face = queue.front();
    queue.pop_front();
    const auto patch = patches.find(face);
    if (patch != patches.end()) {
      for (const auto& [edge, other] : roundings.smooth(face)) {
        const std::optional<Read>& read = roundings.of(other);
        if (!read || read->ends.count(face) == 0) {
          continue;
        }
        const int joined = corner[static_cast<std::size_t>(take(other))];
        const int own = corner[static_cast<std::size_t>(patch->second)];
        std::replace(corner.begin(), corner.end(), joined, own);
      }
      continue;
    }
    const Read here = *roundings.of(face);
    for (const auto& [edge, other] : roundings.smooth(face)) {
      if (here.beside(other) || chain_of.count(other) > 0 || patches.count(other) > 0) {
        continue;
      }
      const std::optional<Read>& there = roundings.of(other);
      if (there && there->beside(face)) {
        take(other); // rolls along this one
      } else if (is_patch(body, roundings, other)) {
        patches.emplace(other, chain_of.at(face));
        queue.push_back(other);
      } else if (there) {
        refuse(kNoCorner, named, "a rounding of another radius carries on from " + detail::primary_name(body, face));
      }
    }
  }
  // A rounding that rolls along another is made after it.
  std::map<int, int> level;
  for (const int c : corner) {
    level[c] = 0;
  }
  bool settled = false;
  for (std::size_t round = 0; round <= chains.size() && !settled; ++round) {
    settled = true;
    for (const auto& [face, k] : chain_of) {
      const Read& read = *roundings.of(face);
      const int own = corner[static_cast<std::size_t>(k)];
      for (const std::set<int>& side : read.sides) {
        for (const int s : side) {
          const auto under = chain_of.find(s);
          if (under == chain_of.end()) {
            continue;
          }
          const int below = corner[static_cast<std::size_t>(under->second)];
          if (below != own && level[own] <= level[below]) {
            level[own] = level[below] + 1;
            settled = false;
          }
        }
      }
    }
  }
  if (!settled) {
    refuse(kNoCorner, named, "the roundings that meet there have no order");
  }
  int top = 0;
  for (const auto& entry : level) {
    top = std::max(top, entry.second);
  }
  std::vector<Layer> layers(static_cast<std::size_t>(top) + 1);
  for (std::size_t k = 0; k < chains.size(); ++k) {
    const std::vector<int>& chain = chains[k];
    const bool sets = std::any_of(chain.begin(), chain.end(), [&](int f) {
      const NameList& names = body.face_names(f);
      return std::any_of(names.begin(), names.end(), [&](const std::string& n) { return chosen.count(n) > 0; });
    });
    // One radius along the chain: the median of what its faces measure.
    std::vector<double> radii;
    for (const int f : chain) {
      radii.push_back(roundings.of(f)->radius);
    }
    std::sort(radii.begin(), radii.end());
    Layer& layer = layers[static_cast<std::size_t>(level.at(corner[k]))];
    for (const int f : chain) {
      const Read& read = *roundings.of(f);
      Round round;
      round.names = body.face_names(f);
      round.sides = {names_of(body, read.sides[0]), names_of(body, read.sides[1])};
      round.was = read.radius;
      round.radius = sets ? radius : radii[radii.size() / 2];
      round.face = body.face(f);
      if (round.names.empty() || round.sides[0].empty() || round.sides[1].empty()) {
        refuse(kNoCorner, named, "a face there has no name");
      }
      layer.rounds.push_back(std::move(round));
    }
  }
  for (const auto& [face, k] : patches) {
    if (body.face_names(face).empty()) {
      refuse(kNoCorner, named, "a face there has no name");
    }
    layers[static_cast<std::size_t>(level.at(corner[static_cast<std::size_t>(k)]))].patches.push_back(
        Patch{body.face_names(face), detail::shape_place(body.face(face)).centre});
  }
  return layers;
}

// The body without the layer's roundings and patches, the faces beside them
// grown until they meet; null where the geometry kernel cannot.
ShapePtr without(const Shape& body, const Layer& layer) {
  std::set<int> taken;
  double reach = 0.0;
  const auto add = [&](const NameList& names) {
    for (const int f : body.find_faces(names.front())) {
      taken.insert(f);
    }
  };
  for (const Round& round : layer.rounds) {
    add(round.names);
    reach = std::max(reach, round.was);
  }
  for (const Patch& patch : layer.patches) {
    add(patch.names);
  }
  std::vector<TopoDS_Shape> beside;
  std::set<int> next;
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::array<int, 2> at = body.edge_faces(e);
    for (std::size_t k = 0; k < 2; ++k) {
      const int other = at[1 - k];
      if (at[k] >= 0 && other >= 0 && taken.count(at[k]) > 0 && taken.count(other) == 0 && next.insert(other).second) {
        beside.push_back(body.face(other));
      }
    }
  }
  // As far as the gap needs, short of closing a small rounding beside it on
  // itself, and the kernel's own reach (0), as draft_rounds.cpp takes
  // roundings away: each gives the same faces where it closes the gap.
  const double full = kExtensionRadii * reach;
  for (const double extension : {full, detail::unwrapped_extension(beside, full), 0.0}) {
    BRepAlgoAPI_Defeaturing remover;
    remover.SetShape(body.occt());
    for (const int f : taken) {
      remover.AddFaceToRemove(body.face(f));
    }
    remover.SetRunParallel(false);
    remover.SetToFillHistory(true);
    remover.SetMaximumFaceExtension(extension);
    detail::build(remover);
    if (!remover.IsDone() || remover.HasErrors() ||
        remover.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature)) ||
        !std::all_of(taken.begin(), taken.end(), [&](int f) { return remover.IsDeleted(body.face(f)); }) ||
        std::any_of(beside.begin(), beside.end(), [&](const TopoDS_Shape& f) { return remover.IsDeleted(f); }) ||
        !detail::is_valid(remover.Shape())) {
      continue;
    }
    detail::FaceNamer namer(remover.Shape());
    namer.carry(remover, body);
    namer.finish();
    return namer.shape();
  }
  return nullptr;
}

// The edges of `body` between faces of the two sides.
std::vector<int> edges_between(const Shape& body, const std::array<NameList, 2>& sides) {
  std::vector<int> found;
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::array<int, 2> at = body.edge_faces(e);
    if (at[0] < 0 || at[1] < 0 || at[0] == at[1] || BRep_Tool::Degenerated(body.edge(e))) {
      continue;
    }
    const NameList& a = body.face_names(at[0]);
    const NameList& b = body.face_names(at[1]);
    if ((share(a, sides[0]) && share(b, sides[1])) || (share(a, sides[1]) && share(b, sides[0]))) {
      found.push_back(e);
    }
  }
  return found;
}

// `sharp` with the layer's roundings made on the edges they left. `before` is
// the body they were taken from: an edge between the same faces that was sharp
// there stays sharp.
ShapePtr rounded(const std::string& feature, const Shape& sharp, const Shape& before, const Layer& layer,
                 const std::string& named) {
  // Each edge and the roundings along it: the nearest between the same faces.
  std::map<int, std::vector<const Round*>> along;
  std::map<const Round*, std::vector<int>> choices;
  for (const Round& round : layer.rounds) {
    const std::vector<int> old = edges_between(before, round.sides);
    for (const int e : edges_between(sharp, round.sides)) {
      const BRepAdaptor_Curve curve(sharp.edge(e));
      int kept = 0;
      for (const double t : {0.1, 0.3, 0.5, 0.7, 0.9}) {
        const gp_Pnt at = point_at(curve, t);
        kept += std::any_of(old.begin(), old.end(),
                            [&](int o) { return distance_between(at, before.edge(o)) <= kSameEdge; })
                    ? 1
                    : 0;
      }
      if (kept == 5) {
        continue;
      }
      if (kept > 0) {
        refuse(kNotTakenAway, named, "the edge it rounds runs on into one that is sharp");
      }
      choices[&round].push_back(e);
    }
    if (choices[&round].empty()) {
      refuse(kNotTakenAway, named, "no edge between the faces beside " + round.names.front());
    }
  }
  std::map<int, std::pair<double, const Round*>> nearest;
  for (const auto& [round, edges] : choices) {
    int best = -1;
    double least = 0.0;
    for (const int e : edges) {
      const double distance = distance_along(sharp.edge(e), round->face);
      if (best < 0 || distance < least) {
        best = e;
        least = distance;
      }
      const auto known = nearest.find(e);
      if (known == nearest.end() || distance < known->second.first) {
        nearest[e] = {distance, round};
      }
    }
    along[best].push_back(round);
  }
  for (const auto& [e, found] : nearest) {
    if (along.count(e) == 0) {
      along[e].push_back(found.second);
    }
  }
  std::map<double, FilletSet> sets;
  std::map<std::string, NameList> named_after;
  for (const auto& [e, rounds] : along) {
    const double radius = rounds.front()->radius;
    NameList& names = named_after[face_name(feature, "fillet", sharp.edge_name(e))];
    for (const Round* round : rounds) {
      if (round->radius != radius) {
        refuse(kNoCorner, named, "roundings of two radii lie along one edge");
      }
      names.insert(names.end(), round->names.begin(), round->names.end());
    }
    FilletSet& set = sets[radius];
    set.radius = radius;
    // The edges are all given: the rounding goes no further than it did.
    set.tangent_chain = false;
    set.edges.push_back(sharp.edge_name(e));
  }
  std::vector<FilletSet> asked;
  for (auto& entry : sets) {
    asked.push_back(std::move(entry.second));
  }
  const ShapePtr made = fillet(feature, sharp, asked);
  // The new faces under the names of those they stand for: a rounding's by its
  // edge, a corner's patch by the nearest one taken away.
  const std::string own = feature + ":";
  const std::string corner = feature + ":corner(";
  detail::FaceNamer namer(made->occt());
  for (int i = 0; i < made->face_count(); ++i) {
    NameList names;
    bool blend = false;
    std::string others; // a name that is none of the feature's
    for (const std::string& name : made->face_names(i)) {
      const auto after = named_after.find(whole_name(name));
      if (after != named_after.end()) {
        blend = true;
        names.insert(names.end(), after->second.begin(), after->second.end());
      } else if (name.compare(0, corner.size(), corner) == 0 && !layer.patches.empty()) {
        const gp_Pnt centre = detail::shape_place(made->face(i)).centre;
        const Patch& patch = *std::min_element(layer.patches.begin(), layer.patches.end(),
                                               [&](const Patch& a, const Patch& b) {
                                                 return a.centre.Distance(centre) < b.centre.Distance(centre);
                                               });
        blend = true;
        names.insert(names.end(), patch.names.begin(), patch.names.end());
      } else if (name.compare(0, own.size(), own) == 0) {
        refuse(kNoCorner, named, "the rounding would run on over " + name);
      } else {
        names.push_back(name);
        others = name;
      }
    }
    // A face the rounding took whole lives on only as a name of the
    // rounding's own face (fillet, name_consumed_faces).
    if (blend && !others.empty()) {
      throw std::runtime_error("it would take " + others + " away");
    }
    namer.add(made->face(i), names, -1);
  }
  namer.finish();
  ShapePtr result = namer.shape();
  result->copy_notes(*made);
  result->take_former_names(*made, true);
  if (const std::optional<bool> valid = made->checked_valid()) {
    result->set_checked_valid(*valid);
  }
  return result;
}

// The body with the rounding `first` and those of `chosen` it comes away with
// at the radius; the names of all that came away go into `done`.
ShapePtr with_radius(const std::string& feature, const Shape& body, int first, const std::set<std::string>& chosen,
                     double radius, std::set<std::string>& done) {
  const std::string named = detail::primary_name(body, first);
  Roundings roundings(body);
  const std::vector<Layer> layers = taken_with(body, roundings, first, chosen, radius);
  const bool alone = layers.size() == 1 && layers.front().patches.empty();
  ShapePtr made;
  for (auto layer = layers.rbegin(); layer != layers.rend(); ++layer) {
    made = without(made ? *made : body, *layer);
    if (!made) {
      refuse(alone ? kNotTakenAway : kNoCorner, named, "the geometry kernel cannot take the roundings away");
    }
  }
  const char* const said = alone ? kNoRoom : kNoCorner;
  for (const Layer& layer : layers) {
    try {
      const ShapePtr next = rounded(feature, *made, body, layer, named);
      next->copy_notes(*made);
      made = next;
    } catch (const Cancelled&) {
      throw;
    } catch (const std::exception& error) {
      const std::string why = error.what();
      if (why.rfind(kNotTakenAway, 0) == 0 || why.rfind(kNoCorner, 0) == 0) {
        throw; // said already
      }
      if (why.find("out of memory") != std::string::npos) {
        throw;
      }
      refuse(said, named, why.substr(0, why.find(kPlacedTail)));
    }
  }
  // Every face is still there: a rounding that takes a face away has no room.
  std::set<std::string> held;
  for (int f = 0; f < made->face_count(); ++f) {
    held.insert(made->face_names(f).begin(), made->face_names(f).end());
  }
  for (int f = 0; f < body.face_count(); ++f) {
    const std::string name = detail::primary_name(body, f);
    if (!name.empty() && held.count(name) == 0 && made->find_faces(name).empty()) {
      refuse(said, named, "it would take " + name + " away");
    }
  }
  for (const Layer& layer : layers) {
    for (const Round& round : layer.rounds) {
      done.insert(round.names.begin(), round.names.end());
    }
  }
  return made;
}

} // namespace

std::optional<Rounding> rounding_of(const Shape& body, const std::string& face) {
  const std::vector<int> found = detail::resolve_faces(body, {face}, "rounding");
  return detail::run("rounding", [&]() -> std::optional<Rounding> {
    Roundings roundings(body);
    const std::optional<Read>& read = roundings.of(found.front());
    if (!read) {
      return std::nullopt;
    }
    Rounding rounding;
    rounding.radius = read->radius;
    rounding.measured = read->measured;
    rounding.centre = read->centre;
    rounding.towards = read->towards;
    for (const int f : roundings.chain(found.front())) {
      const std::string name = detail::primary_name(body, f);
      if (!name.empty()) {
        rounding.faces.push_back(name);
      }
    }
    return rounding;
  });
}

ShapePtr set_rounding_radius(const std::string& feature, const Shape& body, const std::vector<std::string>& faces,
                             double radius) {
  detail::require_positive("rounding radius", radius);
  detail::require_surfaces(body.occt(), "rounding radius");
  const std::vector<int> picked = detail::resolve_faces(body, faces, "roundings");
  return detail::run("rounding radius", [&] {
    std::set<std::string> chosen;
    {
      Roundings roundings(body);
      for (const int f : picked) {
        if (!roundings.of(f)) {
          refuse(kNoRounding, detail::primary_name(body, f));
        }
        for (const int c : roundings.chain(f)) {
          chosen.insert(body.face_names(c).begin(), body.face_names(c).end());
        }
      }
    }
    // One after the other, those that meet at once: each reads the body the
    // ones before it left.
    ShapePtr made = detail::working_copy(body);
    std::set<std::string> done;
    for (const std::string& name : chosen) {
      if (done.count(name) > 0) {
        continue;
      }
      const std::vector<int> found = made->find_faces(name);
      Roundings roundings(*made);
      if (found.empty() || !roundings.of(found.front())) {
        refuse(kNoCorner, name, "it is no rounding any more once another is set");
      }
      if (std::abs(roundings.of(found.front())->radius - radius) > kSameRadius) {
        made = with_radius(feature, *made, found.front(), chosen, radius, done);
      }
    }
    return made;
  });
}

} // namespace mitcad::geometry
