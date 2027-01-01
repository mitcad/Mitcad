// SPDX-License-Identifier: MIT
#include "face_sets.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <iterator>
#include <map>
#include <stdexcept>
#include <string>
#include <utility>

#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRep_Tool.hxx>
#include <NCollection_Map.hxx>
#include <Precision.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "face_select.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace mitcad::geometry::detail {
namespace {

// Two sides at the start vertex whose lengths differ by less than this
// (relative) give no direction along the face.
constexpr double kEquallyLong = 1.0e-3;
// A chain runs across the direction where the line between its ends makes an
// angle of 45 degrees or more with it (that angle's cosine).
constexpr double kAcross = 0.70710678118654752;
// Positions along the face (0 to 1) closer than this are one.
constexpr double kSamePosition = 1.0e-9;

using ShapeMap = NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>;

// A vertex inside a chain, where one of its edges runs on into the next.
struct Joint {
  int vertex = -1;
  double share = 0.0; // of the chain's length, from its first end
};

// One contour of the geometry kernel over a set's edges.
struct Chain {
  std::vector<int> edges; // the set's own edges in it
  int first = -1;         // its end vertices (indices)
  int last = -1;
  double length = 0.0;
  std::vector<Joint> joints;
};

gp_Pnt point_of(const Shape& body, int vertex) { return BRep_Tool::Pnt(TopoDS::Vertex(body.vertex(vertex))); }

// The edges a set rounds: those it names and its faces' of the kind asked for.
std::vector<int> chosen_edges(const Shape& body, const FilletSet& set) {
  if (set.faces.empty() || set.face_edges == FaceEdges::All) {
    return resolve_edges(body, set.edges, set.faces);
  }
  std::vector<int> chosen;
  if (!set.edges.empty()) {
    chosen = resolve_edges(body, set.edges);
  }
  const bool outside = set.face_edges == FaceEdges::Outside;
  const EdgeContinuations edges(body);
  bool any = false;
  for (const int edge : resolve_edges(body, {}, set.faces)) {
    const int convexity = edges.convexity(edge);
    if (convexity != 1 && convexity != 0) {
      if (edges.sharp(edge)) {
        const std::string said = "an edge of the picked face is an outside edge in one place and an inside edge in "
                                 "another, so Topology cannot choose it: pick the edges themselves";
        const std::string& name = body.edge_name(edge);
        throw std::invalid_argument(edge_error(name, said, said + " (" + name + ")"));
      }
      continue;
    }
    if ((convexity == 1) != outside) {
      continue;
    }
    any = true;
    if (std::find(chosen.begin(), chosen.end(), edge) == chosen.end()) {
      chosen.push_back(edge);
    }
  }
  if (!any) {
    throw std::invalid_argument(outside ? "the picked faces have no outside edges to round: choose another Topology"
                                        : "the picked faces have no inside edges to round: choose another Topology");
  }
  return chosen;
}

// The names of the edges, each of which finds none but these.
std::vector<std::string> names_of(const Shape& body, const std::vector<int>& edges) {
  std::vector<std::string> names;
  for (const int edge : edges) {
    const std::string& name = body.edge_name(edge);
    const std::vector<int> found = name.empty() ? std::vector<int>() : body.find_edges(name);
    const bool own = !found.empty() && std::all_of(found.begin(), found.end(), [&edges](int e) {
      return std::find(edges.begin(), edges.end(), e) != edges.end();
    });
    if (!own) {
      const std::string said = "an edge of the picked face cannot be told apart from another edge of the body: pick "
                               "the edges themselves";
      throw std::invalid_argument(edge_error(name, said, said + " (" + name + ")"));
    }
    if (std::find(names.begin(), names.end(), name) == names.end()) {
      names.push_back(name);
    }
  }
  return names;
}

// The kernel's contours over `edges`, made as the fillet makes them
// (`selected`: the edges of every set, where the contours may turn).
std::vector<Chain> chains_of(const Shape& body, const std::vector<int>& edges, const ShapeMap& selected) {
  BRepFilletAPI_MakeFillet maker(body.occt());
  maker.StopChainsAtTurns(selected);
  for (const int edge : edges) {
    if (maker.Contour(body.edge(edge)) == 0) {
      maker.Add(1.0, body.edge(edge)); // (Nothing is built: the size does not matter.)
    }
  }
  std::vector<Chain> chains;
  for (int ic = 1; ic <= maker.NbContours(); ++ic) {
    Chain chain;
    for (const int edge : edges) {
      if (maker.Contour(body.edge(edge)) == ic) {
        chain.edges.push_back(edge);
      }
    }
    chain.first = body.vertex_index(maker.FirstVertex(ic));
    chain.last = body.vertex_index(maker.LastVertex(ic));
    chain.length = maker.Length(ic);
    for (int j = 2; j <= maker.NbEdges(ic) && chain.length > 0.0; ++j) {
      TopoDS_Vertex joint;
      if (TopExp::CommonVertex(maker.Edge(ic, j - 1), maker.Edge(ic, j), joint)) {
        const int vertex = body.vertex_index(joint);
        const double share =
            (maker.Abscissa(ic, joint) - maker.Abscissa(ic, maker.FirstVertex(ic))) / chain.length;
        if (vertex >= 0 && vertex != chain.first && vertex != chain.last && share > 0.0 && share < 1.0) {
          chain.joints.push_back({vertex, share});
        }
      }
    }
    if (chain.first < 0 || chain.last < 0) {
      throw std::runtime_error("the end of a chain of the picked face's edges is no vertex of the body");
    }
    chains.push_back(std::move(chain));
  }
  return chains;
}

// The corners joined by chains across the face, as one position each.
class Positions {
public:
  void add(int vertex) { m_parent.emplace(vertex, vertex); }
  int root(int vertex) const {
    int at = vertex;
    while (m_parent.at(at) != at) {
      at = m_parent.at(at);
    }
    return at;
  }
  void join(int a, int b) { m_parent[root(a)] = root(b); }
  const std::map<int, int>& corners() const { return m_parent; }

private:
  std::map<int, int> m_parent;
};

// The start vertex of a taper: a corner of the chains.
int start_of(const Shape& body, const FilletSet& set, const std::vector<Chain>& chains) {
  const std::vector<int> found = body.find_vertices(set.start_vertex);
  if (found.size() != 1) {
    throw std::invalid_argument(vertex_error(set.start_vertex, "the body has no such start vertex",
                                             "the body has no vertex " + set.start_vertex));
  }
  const int start = found.front();
  if (std::none_of(chains.begin(), chains.end(),
                   [start](const Chain& chain) { return chain.first == start || chain.last == start; })) {
    throw std::invalid_argument(vertex_error(set.start_vertex, "the start vertex is not a corner of the picked face",
                                             "vertex " + set.start_vertex + " is not a corner of the picked face"));
  }
  return start;
}

// The joint of a chain that turns back along the face (a wing's two long sides
// that run into each other round its trailing edge): the one farthest out along
// `along` past both ends of the chain, on a way from each that runs along the
// face and not across it. Null for a chain without one.
const Joint* turn_of(const Shape& body, const Chain& chain, const gp_Vec& along) {
  const Joint* turn = nullptr;
  double farthest = 0.0;
  for (const Joint& joint : chain.joints) {
    const gp_Pnt at = point_of(body, joint.vertex);
    const gp_Vec from_first(point_of(body, chain.first), at);
    const gp_Vec from_last(point_of(body, chain.last), at);
    const double first = from_first.Dot(along);
    const double last = from_last.Dot(along);
    const bool out = first * last > 0.0 && std::abs(first) > kAcross * from_first.Magnitude() &&
                     std::abs(last) > kAcross * from_last.Magnitude();
    if (out && std::min(std::abs(first), std::abs(last)) > farthest) {
      farthest = std::min(std::abs(first), std::abs(last));
      turn = &joint;
    }
  }
  return turn;
}

// The law of `set` between two positions along the face, as the law of one side
// from `from` (0) to `to` (1): the radii `radius_from` and `radius_to` at its
// ends, the set's mid radii between them at their places.
FilletSet between_positions(const FilletSet& set, double from, double to, double radius_from, double radius_to) {
  FilletSet own = set;
  own.radius = radius_from;
  own.radius2 = radius_to;
  own.mid.clear();
  const double low = std::min(from, to);
  const double high = std::max(from, to);
  for (const auto& [position, radius] : set.mid) {
    if (position > low + kSamePosition && position < high - kSamePosition) {
      own.mid.emplace_back((position - from) / (to - from), radius);
    }
  }
  std::sort(own.mid.begin(), own.mid.end());
  return own;
}

// The radii of one leg of a chain that turns, its law `leg` laid between the
// shares `begin` and `end` of the chain's length: the leg's mid radii and its
// law at eighths, so that the one law of the whole chain keeps to it.
void add_leg(std::vector<std::pair<double, double>>& mid, const FilletSet& leg, const SetLaw& law, double begin,
             double end) {
  static constexpr int kParts = 8;
  std::vector<std::pair<double, double>> points = leg.mid;
  for (int k = 1; k < kParts; ++k) {
    const double at = static_cast<double>(k) / kParts;
    // (Not right beside a mid radius.)
    if (std::none_of(leg.mid.begin(), leg.mid.end(),
                     [at](const std::pair<double, double>& p) { return std::abs(p.first - at) < 0.25 / kParts; })) {
      points.emplace_back(at, law(leg, at));
    }
  }
  std::sort(points.begin(), points.end());
  for (const auto& [at, radius] : points) {
    mid.emplace_back(begin + at * (end - begin), radius);
  }
}

// The corner at the other end of the longest chain from the start vertex, or
// the joint where that chain turns back: the direction of the taper.
int far_end_of(const Shape& body, const FilletSet& set, const std::vector<Chain>& chains, int start) {
  const Chain* longest = nullptr;
  const Chain* next = nullptr;
  for (const Chain& chain : chains) {
    if (chain.first != start && chain.last != start) {
      continue;
    }
    if (longest == nullptr || chain.length > longest->length) {
      next = longest;
      longest = &chain;
    } else if (next == nullptr || chain.length > next->length) {
      next = &chain;
    }
  }
  const auto other_end = [start](const Chain& chain) { return chain.first == start ? chain.last : chain.first; };
  const int end = other_end(*longest);
  if (next != nullptr && other_end(*next) != end && next->length > (1.0 - kEquallyLong) * longest->length) {
    const std::string said = "the picked face's two sides at the start vertex are equally long, so the radius has no "
                             "direction to change in: pick the edges themselves, each set with its own radii";
    throw std::invalid_argument(vertex_error(set.start_vertex, said, said + " (" + set.start_vertex + ")"));
  }
  const gp_Pnt origin = point_of(body, start);
  int far = end;
  for (const Joint& joint : longest->joints) {
    const gp_Vec out(origin, point_of(body, joint.vertex));
    if (out.Magnitude() > origin.Distance(point_of(body, far)) && turn_of(body, *longest, out.Normalized()) != nullptr) {
      far = joint.vertex;
    }
  }
  return far;
}

// A variable set of a picked face's several chains as one set a chain, the
// radii matched where they meet; none for one chain alone.
std::optional<std::vector<FilletSet>> tapered(const Shape& body, const FilletSet& set, const std::vector<int>& edges,
                                              const ShapeMap& selected, const SetLaw& law) {
  const std::vector<Chain> chains = chains_of(body, edges, selected);
  if (chains.size() < 2) {
    return std::nullopt;
  }
  for (const Chain& chain : chains) {
    if (chain.first == chain.last) {
      const std::string said = "a rim of the picked face is closed in itself, so its radius cannot change from a start "
                               "to an end: pick the other edges themselves and round the rim in a set of its own";
      const std::string& name = body.edge_name(chain.edges.front());
      throw std::invalid_argument(edge_error(name, said, said + " (" + name + ")"));
    }
  }
  const int start = start_of(body, set, chains);
  const gp_Pnt origin = point_of(body, start);
  const gp_Vec span(origin, point_of(body, far_end_of(body, set, chains, start)));
  const std::string between = "the start vertex is not at an end of the picked face: pick a corner at the end where "
                              "the radius starts";
  const std::string between_named = between + " (" + set.start_vertex + ")";
  if (!(span.Magnitude() > Precision::Confusion())) {
    throw std::invalid_argument(vertex_error(set.start_vertex, between, between_named));
  }
  const gp_Vec along = span.Normalized();

  Positions positions;
  for (const Chain& chain : chains) {
    positions.add(chain.first);
    positions.add(chain.last);
    if (const Joint* const turn = turn_of(body, chain, along)) {
      positions.add(turn->vertex);
    }
  }
  for (const Chain& chain : chains) {
    const gp_Vec chord(point_of(body, chain.first), point_of(body, chain.last));
    if (turn_of(body, chain, along) == nullptr && std::abs(chord.Dot(along)) <= kAcross * chord.Magnitude()) {
      positions.join(chain.first, chain.last);
    }
  }
  // Each position's distance along the direction: the mean of its corners'.
  std::map<int, std::pair<double, int>> sums;
  for (const auto& corner : positions.corners()) {
    std::pair<double, int>& sum = sums[positions.root(corner.first)];
    sum.first += gp_Vec(origin, point_of(body, corner.first)).Dot(along);
    ++sum.second;
  }
  std::map<int, double> distance;
  double nearest = 0.0;
  double farthest = 0.0;
  bool any = false;
  for (const auto& [root, sum] : sums) {
    const double at = sum.first / sum.second;
    distance[root] = at;
    nearest = any ? std::min(nearest, at) : at;
    farthest = any ? std::max(farthest, at) : at;
    any = true;
  }
  const double from = distance.at(positions.root(start));
  if (!(farthest - from > Precision::Confusion()) || from - nearest > Precision::Confusion()) {
    throw std::invalid_argument(vertex_error(set.start_vertex, between, between_named));
  }
  const auto position_of = [&](int vertex) {
    const double at = (distance.at(positions.root(vertex)) - from) / (farthest - from);
    return at < kSamePosition ? 0.0 : at > 1.0 - kSamePosition ? 1.0 : at;
  };
  const auto radius_at = [&](double position) {
    return position == 0.0 ? set.radius : position == 1.0 ? set.radius2 : law(set, position);
  };

  std::vector<FilletSet> out;
  for (const Chain& chain : chains) {
    const Joint* const turn = turn_of(body, chain, along);
    int low = chain.first;
    int high = chain.last;
    if (turn == nullptr && position_of(low) > position_of(high)) {
      std::swap(low, high);
    }
    const double a = position_of(low);
    const double b = position_of(high);
    FilletSet own = between_positions(set, a, b, radius_at(a), radius_at(b));
    own.edges = names_of(body, chain.edges);
    own.faces.clear();
    own.face_edges = FaceEdges::All;
    if (turn != nullptr) {
      const double t = position_of(turn->vertex);
      if (!(radius_at(t) > 0.0)) {
        const std::string said = "two sides of the picked face run into each other smoothly where the radius would be "
                                 "0: give the taper a radius above 0 at that end";
        const std::string name = body.vertex_name(turn->vertex);
        throw std::invalid_argument(vertex_error(name, said, said + " (" + name + ")"));
      }
      own.mid.clear();
      add_leg(own.mid, between_positions(set, a, t, radius_at(a), radius_at(t)), law, 0.0, turn->share);
      own.mid.emplace_back(turn->share, radius_at(t));
      add_leg(own.mid, between_positions(set, t, b, radius_at(t), radius_at(b)), law, turn->share, 1.0);
    }
    if (own.mid.empty() && std::abs(own.radius - own.radius2) <= kSamePosition) {
      if (!(own.radius > 0.0)) {
        const std::string said = "a side of the picked face would have a radius of 0 all along: give the taper a radius "
                                 "above 0 at both ends";
        const std::string& name = own.edges.front();
        throw std::invalid_argument(edge_error(name, said, said + " (" + name + ")"));
      }
      own.size = FilletSize::Constant;
      own.radius2 = 0.0;
      own.start_vertex.clear();
      own.natural = false;
    } else {
      own.start_vertex = body.vertex_name(low);
      if (own.start_vertex.empty() || body.find_vertices(own.start_vertex) != std::vector<int>{low}) {
        const std::string said = "a corner of the picked face cannot be told apart from another corner of the body: "
                                 "pick the edges themselves";
        throw std::invalid_argument(vertex_error(own.start_vertex, said, said + " (" + own.start_vertex + ")"));
      }
    }
    out.push_back(std::move(own));
  }
  return out;
}

// Whether the set's radius tapers along its picked faces.
bool tapers(const FilletSet& set) {
  return !set.faces.empty() && set.size == FilletSize::Variable && !set.start_vertex.empty();
}

// The edges each set rounds (chosen_edges), all of them put into `selected`.
std::vector<std::vector<int>> chosen_of_all(const Shape& body, const std::vector<FilletSet>& sets,
                                            ShapeMap& selected) {
  std::vector<std::vector<int>> edges;
  for (const FilletSet& set : sets) {
    edges.push_back(chosen_edges(body, set));
    for (const int edge : edges.back()) {
      selected.Add(body.edge(edge));
    }
  }
  return edges;
}

} // namespace

std::optional<std::vector<FilletSet>> face_sets(const Shape& body, const std::vector<FilletSet>& sets,
                                                const SetLaw& law) {
  const auto chooses = [](const FilletSet& set) { return !set.faces.empty() && set.face_edges != FaceEdges::All; };
  if (std::none_of(sets.begin(), sets.end(),
                   [&](const FilletSet& set) { return chooses(set) || tapers(set); })) {
    return std::nullopt;
  }
  ShapeMap selected;
  const std::vector<std::vector<int>> edges = chosen_of_all(body, sets, selected);
  std::vector<FilletSet> out;
  bool changed = false;
  for (std::size_t s = 0; s < sets.size(); ++s) {
    if (tapers(sets[s])) {
      if (std::optional<std::vector<FilletSet>> shared = tapered(body, sets[s], edges[s], selected, law)) {
        std::move(shared->begin(), shared->end(), std::back_inserter(out));
        changed = true;
        continue;
      }
    }
    out.push_back(sets[s]);
    if (chooses(sets[s])) {
      out.back().edges = names_of(body, edges[s]);
      out.back().faces.clear();
      out.back().face_edges = FaceEdges::All;
      changed = true;
    }
  }
  return changed ? std::optional<std::vector<FilletSet>>(std::move(out)) : std::nullopt;
}

std::vector<std::vector<int>> tapered_chains(const Shape& body, const std::vector<FilletSet>& sets) {
  std::vector<std::vector<int>> out;
  if (std::none_of(sets.begin(), sets.end(), tapers)) {
    return out;
  }
  ShapeMap selected;
  const std::vector<std::vector<int>> edges = chosen_of_all(body, sets, selected);
  for (std::size_t s = 0; s < sets.size(); ++s) {
    if (!tapers(sets[s])) {
      continue;
    }
    std::vector<Chain> chains = chains_of(body, edges[s], selected);
    if (chains.size() < 2) {
      continue;
    }
    const int start = start_of(body, sets[s], chains);
    if (std::all_of(chains.begin(), chains.end(),
                    [start](const Chain& chain) { return chain.first == start || chain.last == start; })) {
      continue;
    }
    for (Chain& chain : chains) {
      out.push_back(std::move(chain.edges));
    }
  }
  return out;
}

std::vector<std::vector<int>> smooth_chains(const Shape& body, const std::vector<int>& edges) {
  ShapeMap selected;
  for (const int edge : edges) {
    selected.Add(body.edge(edge));
  }
  std::vector<std::vector<int>> chains;
  for (Chain& chain : chains_of(body, edges, selected)) {
    chains.push_back(std::move(chain.edges));
  }
  return chains;
}

} // namespace mitcad::geometry::detail
