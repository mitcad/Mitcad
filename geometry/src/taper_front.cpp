// SPDX-License-Identifier: MIT
#include "taper_front.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <limits>
#include <map>
#include <numeric>
#include <optional>
#include <set>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom_Line.hxx>
#include <Geom_Plane.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_XY.hxx>
#include <gp_XYZ.hxx>

#include "history.hpp"
#include "taper_events.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

// Points of the front this close (mm) are one point: far below what the
// geometry kernel tells apart, far above the rounding of coordinates of
// some metres.
constexpr double kOnePoint = 1.0e-9;

// How far from a wall's line a point of the front still lies on it: past
// the widest a point's cluster can be, so that two walls whose ends became
// one point lie on each other too.
constexpr double kOnLine = 3.0 * kOnePoint;

// Edges of the solid up to this long (mm) become a point.
constexpr double kShortEdge = 1.0e-6;

// The most walls followed (the work grows with their square).
constexpr std::size_t kMostWalls = 6000;

// Why the front cannot give the taper; caught in front_taper.
class NotBuilt : public std::runtime_error {
public:
  using std::runtime_error::runtime_error;
};

std::string short_text(const double value) {
  char text[64];
  std::snprintf(text, sizeof text, "%.3g", value);
  return text;
}

// A line of the profile as its loop runs, the open side (the side the
// front moves into) on its left.
struct FrontWall {
  gp_XY at;     // where it starts
  gp_XY along;  // unit
  gp_XY into;   // unit, into the open side
  double length = 0.0;
  double before = 0.0; // how far past its ends the mitres run, per mm moved
  double after = 0.0;
  int face = -1; // the prism's
};

// A corner of the front, between the walls `in` and `out`: from `from`,
// where it was when the front had moved by `since`, at `speed`.
struct Corner {
  int in = -1;
  int out = -1;
  int node = -1; // where its way began
  gp_XY from;
  double since = 0.0;
  gp_XY speed;
  std::vector<std::pair<double, int>> hits; // the walls it may reach, and when

  gp_XY at(const double moved) const { return from + speed * (moved - since); }
};

// A point of the solid: in the profile's plane, and how far the front had
// moved there.
struct Node {
  gp_XY at;
  double moved = 0.0;
};

using Step = std::pair<int, int>; // from one node to another

double distance(const gp_XY& a, const gp_XY& b) { return (b - a).Modulus(); }

// The angle (over 0, up to a full turn) from `out` anticlockwise to `back`.
double wedge(const gp_XY& out, const gp_XY& back) {
  const double angle = std::atan2(out.Crossed(back), out.Dot(back));
  return angle < 1.0e-9 ? angle + 2.0 * 3.14159265358979323846 : angle;
}

// The front of the profile on its way up, and the outlines of the solid's
// faces as steps between nodes. The steps go anticlockwise as each face is
// seen from outside the solid where the open side is the material (a taper
// that narrows); where it is the empty side (one that widens) the caller
// turns them round.
class Front {
public:
  // `loops`: the walls of each loop in order, `at`, `along`, `into`,
  // `length` and `face` given.
  explicit Front(const std::vector<std::vector<FrontWall>>& loops);

  // Follows the front until it has moved by `end`. Throws NotBuilt.
  void follow(double end, double slope);

  const std::vector<FrontWall>& walls() const { return m_walls; }
  const std::vector<Node>& nodes() const { return m_nodes; }
  // Of each wall, then the near cap's, then the far cap's.
  const std::vector<std::vector<Step>>& faces() const { return m_faces; }
  std::size_t near_face() const { return m_walls.size(); }
  std::size_t far_face() const { return m_walls.size() + 1; }
  int events() const { return m_events; }
  // The open side's area integrated over the way moved.
  double swept() const { return m_swept; }

private:
  // Points of the front in one place.
  struct Place {
    gp_XY at;
    std::vector<int> corners;
    int node = -1;
    bool touched = false; // something happens here
  };
  struct Stretch {
    int from = -1; // places
    int to = -1;
    int wall = -1;
  };

  int add_node(const gp_XY& at, double moved) {
    m_nodes.push_back({at, moved});
    return static_cast<int>(m_nodes.size()) - 1;
  }
  const FrontWall& wall(const int i) const { return m_walls[static_cast<std::size_t>(i)]; }
  const Corner& corner(const int i) const { return m_corners[static_cast<std::size_t>(i)]; }
  std::vector<Step>& face(const int i) { return m_faces[static_cast<std::size_t>(i)]; }

  int add_corner(int in, int out, int node, const gp_XY& at, double moved);
  void find_hits(double end);
  std::vector<std::vector<Step>> edges_of_walls() const;
  double next_event(double now) const;
  void pass_event(double now);
  double area(double moved) const;

  std::vector<FrontWall> m_walls;
  std::vector<Corner> m_corners;
  std::vector<std::vector<int>> m_loops; // corners; each corner's out wall runs to the next one
  std::vector<Node> m_nodes;
  std::vector<std::vector<Step>> m_faces;
  int m_events = 0;
  double m_swept = 0.0;
};

Front::Front(const std::vector<std::vector<FrontWall>>& loops) {
  for (const std::vector<FrontWall>& loop : loops) {
    m_walls.insert(m_walls.end(), loop.begin(), loop.end());
  }
  m_faces.resize(m_walls.size() + 2);
  int first = 0;
  for (const std::vector<FrontWall>& loop : loops) {
    const int count = static_cast<int>(loop.size());
    std::vector<int> starts;
    for (const FrontWall& one : loop) {
      starts.push_back(add_node(one.at, 0.0));
    }
    std::vector<int> corners;
    for (int k = 0; k < count; ++k) {
      const int in = first + (k + count - 1) % count;
      const int out = first + k;
      const double turn = wall(in).along.Crossed(wall(out).along);
      if (turn < 0.0) {
        // A corner the open side goes round: its walls run on to the mitre.
        const double reach = std::tan(0.5 * std::atan2(-turn, wall(in).along.Dot(wall(out).along)));
        m_walls[static_cast<std::size_t>(in)].after = reach;
        m_walls[static_cast<std::size_t>(out)].before = reach;
      }
      const int node = starts[static_cast<std::size_t>(k)];
      const int next = starts[static_cast<std::size_t>((k + 1) % count)];
      corners.push_back(add_corner(in, out, node, wall(out).at, 0.0));
      face(out).emplace_back(node, next);
      m_faces[near_face()].emplace_back(next, node);
    }
    m_loops.push_back(std::move(corners));
    first += count;
  }
}

// A corner where two walls meet, near `at` when the front has moved by
// `moved`: put exactly on both walls' lines.
int Front::add_corner(const int in, const int out, const int node, const gp_XY& at, const double moved) {
  const FrontWall& one = wall(in);
  const FrontWall& two = wall(out);
  Corner made;
  made.in = in;
  made.out = out;
  made.node = node;
  made.since = moved;
  // Along n1 + n2 at the speed that keeps both walls' distance growing by
  // one, 2 (n1 + n2) / |n1 + n2|^2 (this form keeps its digits where the
  // walls nearly turn back, a needle that closes at once).
  const gp_XY both = one.into + two.into;
  const double square = both.Dot(both);
  if (!(square > 2.0e-18)) {
    throw NotBuilt("two walls of the front turn back on each other");
  }
  made.speed = both * (2.0 / square);
  made.from = at;
  const double turn = one.along.Crossed(two.along);
  if (std::abs(turn) >= 1.0e-9) {
    const gp_XY p = one.at + one.into * moved;
    const gp_XY q = two.at + two.into * moved;
    const gp_XY meeting = p + one.along * ((q - p).Crossed(two.along) / turn);
    const double off = distance(meeting, at);
    if (!(off <= 20.0 * kOnePoint / std::abs(turn))) {
      throw NotBuilt("two walls of the front meet " + short_text(off) + " mm off their corner");
    }
    made.from = meeting;
  }
  m_corners.push_back(std::move(made));
  return static_cast<int>(m_corners.size()) - 1;
}

// The walls each corner the open side goes round may reach, and when: only
// such a corner runs ahead of its walls. No event makes a new one (two
// walls meeting over one that vanished turn the other way), so the ones of
// the profile are all there are. A wall reaches no further than its band
// and its mitres (whether its front is there then is seen at the time).
void Front::find_hits(const double end) {
  for (Corner& one : m_corners) {
    if (!(wall(one.in).along.Crossed(wall(one.out).along) < -1.0e-9)) {
      continue;
    }
    for (int w = 0; w < static_cast<int>(m_walls.size()); ++w) {
      if (w == one.in || w == one.out) {
        continue;
      }
      const FrontWall& other = wall(w);
      const double gap = (one.from - other.at).Dot(other.into);
      const double closing = 1.0 - one.speed.Dot(other.into);
      if (gap < -kOnePoint || closing <= 1.0e-12) {
        continue;
      }
      const double when = gap / closing;
      if (when > end * (1.0 + 1.0e-6) + kOnePoint) {
        continue;
      }
      const double u = (one.at(when) - other.at).Dot(other.along);
      if (u >= -other.before * when - 10.0 * kOnePoint && u <= other.length + other.after * when + 10.0 * kOnePoint) {
        one.hits.emplace_back(when, w);
      }
    }
    std::sort(one.hits.begin(), one.hits.end());
  }
}

// The front's lines on each wall, each from a corner to the next.
std::vector<std::vector<Step>> Front::edges_of_walls() const {
  std::vector<std::vector<Step>> edges(m_walls.size());
  for (const std::vector<int>& loop : m_loops) {
    for (std::size_t k = 0; k < loop.size(); ++k) {
      edges[static_cast<std::size_t>(corner(loop[k]).out)].emplace_back(loop[k], loop[(k + 1) % loop.size()]);
    }
  }
  return edges;
}

// When a line next shrinks to nothing or a corner reaches a wall; infinite
// for never.
double Front::next_event(const double now) const {
  double best = std::numeric_limits<double>::infinity();
  const std::vector<std::vector<Step>> edges = edges_of_walls();
  for (std::size_t w = 0; w < edges.size(); ++w) {
    for (const auto& [a, b] : edges[w]) {
      const double length = (corner(b).at(now) - corner(a).at(now)).Dot(m_walls[w].along);
      const double rate = (corner(b).speed - corner(a).speed).Dot(m_walls[w].along);
      if (rate < 0.0) {
        best = std::min(best, length < kOnePoint ? now : now - length / rate);
      }
    }
  }
  for (const std::vector<int>& loop : m_loops) {
    for (const int c : loop) {
      for (const auto& [when, w] : corner(c).hits) {
        if (when < now - kOnePoint) {
          continue;
        }
        if (when >= best) {
          break; // (sorted by when)
        }
        const gp_XY p = corner(c).at(when);
        for (const auto& [a, b] : edges[static_cast<std::size_t>(w)]) {
          if ((p - corner(a).at(when)).Dot(wall(w).along) >= -kOnePoint &&
              (corner(b).at(when) - p).Dot(wall(w).along) >= -kOnePoint) {
            best = std::min(best, std::max(when, now));
          }
        }
      }
    }
  }
  return best;
}

// The front past what happens when it has moved by `now`.
void Front::pass_event(const double now) {
  // The corners by place.
  std::vector<Place> places;
  std::vector<int> place_of(m_corners.size(), -1);
  std::vector<gp_XY> at(m_corners.size());
  std::vector<int> present; // the front's corners
  {
    const double cell = 4.0 * kOnePoint;
    std::map<std::pair<std::int64_t, std::int64_t>, std::vector<int>> grid;
    for (const std::vector<int>& loop : m_loops) {
      for (const int c : loop) {
        const gp_XY p = corner(c).at(now);
        at[static_cast<std::size_t>(c)] = p;
        present.push_back(c);
        const std::int64_t x = static_cast<std::int64_t>(std::floor(p.X() / cell));
        const std::int64_t y = static_cast<std::int64_t>(std::floor(p.Y() / cell));
        int found = -1;
        for (std::int64_t dx = -1; dx <= 1 && found < 0; ++dx) {
          for (std::int64_t dy = -1; dy <= 1 && found < 0; ++dy) {
            const auto near_by = grid.find({x + dx, y + dy});
            if (near_by == grid.end()) {
              continue;
            }
            for (const int known : near_by->second) {
              if (distance(places[static_cast<std::size_t>(known)].at, p) <= kOnePoint) {
                found = known;
                break;
              }
            }
          }
        }
        if (found < 0) {
          found = static_cast<int>(places.size());
          Place made;
          made.at = p;
          places.push_back(std::move(made));
          grid[{x, y}].push_back(found);
        }
        places[static_cast<std::size_t>(found)].corners.push_back(c);
        place_of[static_cast<std::size_t>(c)] = found;
      }
    }
  }
  const auto place = [&places](const int i) -> Place& { return places[static_cast<std::size_t>(i)]; };
  const auto placed = [&place_of](const int c) { return place_of[static_cast<std::size_t>(c)]; };
  for (Place& one : places) {
    one.touched = one.corners.size() > 1;
  }

  // The front's lines, parted where a corner lies on them.
  std::sort(present.begin(), present.end(), [&at](const int a, const int b) {
    return at[static_cast<std::size_t>(a)].X() < at[static_cast<std::size_t>(b)].X();
  });
  std::vector<Stretch> stretches;
  for (const std::vector<int>& loop : m_loops) {
    for (std::size_t k = 0; k < loop.size(); ++k) {
      const int a = loop[k];
      const int b = loop[(k + 1) % loop.size()];
      const int w = corner(a).out;
      const gp_XY from = at[static_cast<std::size_t>(a)];
      const gp_XY to = at[static_cast<std::size_t>(b)];
      const double low = std::min(from.X(), to.X()) - kOnLine;
      const double high = std::max(from.X(), to.X()) + kOnLine;
      std::vector<std::pair<double, int>> parts;
      for (auto it = std::lower_bound(present.begin(), present.end(), low,
                                      [&at](const int c, const double x) {
                                        return at[static_cast<std::size_t>(c)].X() < x;
                                      });
           it != present.end() && at[static_cast<std::size_t>(*it)].X() <= high; ++it) {
        const gp_XY p = at[static_cast<std::size_t>(*it)];
        if (std::abs((p - from).Dot(wall(w).into)) > kOnLine) {
          continue;
        }
        const int here = placed(*it);
        const double u = (p - from).Dot(wall(w).along);
        if (here == placed(a) || here == placed(b) || !(u > 0.0) || !((to - p).Dot(wall(w).along) > 0.0) ||
            std::any_of(parts.begin(), parts.end(), [here](const auto& part) { return part.second == here; })) {
          continue;
        }
        parts.emplace_back(u, here);
        place(here).touched = true;
      }
      std::sort(parts.begin(), parts.end());
      parts.emplace_back(0.0, placed(b)); // (only its place is read)
      int last = placed(a);
      for (const auto& [u, next] : parts) {
        if (next != last) {
          stretches.push_back({last, next, w});
        }
        last = next;
      }
    }
  }

  // Two walls lying on each other end there, in the ridge between them.
  std::vector<bool> ended(stretches.size(), false);
  std::map<std::pair<int, int>, std::vector<int>> by_ends;
  for (std::size_t s = 0; s < stretches.size(); ++s) {
    by_ends[{stretches[s].from, stretches[s].to}].push_back(static_cast<int>(s));
  }
  for (std::size_t s = 0; s < stretches.size(); ++s) {
    if (ended[s]) {
      continue;
    }
    const auto back = by_ends.find({stretches[s].to, stretches[s].from});
    if (back == by_ends.end()) {
      continue;
    }
    for (const int other : back->second) {
      if (!ended[static_cast<std::size_t>(other)]) {
        ended[s] = true;
        ended[static_cast<std::size_t>(other)] = true;
        place(stretches[s].from).touched = true;
        place(stretches[s].to).touched = true;
        break;
      }
    }
  }
  if (std::none_of(places.begin(), places.end(), [](const Place& one) { return one.touched; })) {
    throw NotBuilt("the front has an event that changes nothing");
  }

  // The nodes there, the ways of the corners that end in them, the ridges.
  for (Place& one : places) {
    if (!one.touched) {
      continue;
    }
    one.node = add_node(one.at, now);
    for (const int c : one.corners) {
      face(corner(c).in).emplace_back(corner(c).node, one.node);
      face(corner(c).out).emplace_back(one.node, corner(c).node);
    }
  }
  for (std::size_t s = 0; s < stretches.size(); ++s) {
    if (ended[s]) {
      face(stretches[s].wall).emplace_back(place(stretches[s].to).node, place(stretches[s].from).node);
    }
  }

  // What is left, joined again at each place so that the open side stays
  // between a line and the one that follows it.
  std::vector<std::vector<int>> leaving(places.size());
  for (std::size_t s = 0; s < stretches.size(); ++s) {
    if (!ended[s]) {
      leaving[static_cast<std::size_t>(stretches[s].from)].push_back(static_cast<int>(s));
    }
  }
  std::vector<int> follower(stretches.size(), -1);
  std::vector<bool> taken(stretches.size(), false);
  for (std::size_t s = 0; s < stretches.size(); ++s) {
    if (ended[s]) {
      continue;
    }
    const gp_XY back = wall(stretches[s].wall).along.Reversed();
    double smallest = std::numeric_limits<double>::infinity();
    int pick = -1;
    for (const int r : leaving[static_cast<std::size_t>(stretches[s].to)]) {
      const double open = wedge(wall(stretches[static_cast<std::size_t>(r)].wall).along, back);
      if (open < smallest) {
        smallest = open;
        pick = r;
      }
    }
    if (pick < 0 || taken[static_cast<std::size_t>(pick)]) {
      throw NotBuilt("the front does not close up after an event");
    }
    taken[static_cast<std::size_t>(pick)] = true;
    follower[s] = pick;
  }
  std::vector<std::vector<int>> loops;
  std::vector<bool> seen(stretches.size(), false);
  for (std::size_t s = 0; s < stretches.size(); ++s) {
    if (ended[s] || seen[s]) {
      continue;
    }
    std::vector<int> chain;
    for (int r = static_cast<int>(s); !seen[static_cast<std::size_t>(r)]; r = follower[static_cast<std::size_t>(r)]) {
      seen[static_cast<std::size_t>(r)] = true;
      chain.push_back(r);
    }
    std::vector<int> loop;
    for (std::size_t k = 0; k < chain.size(); ++k) {
      const int in = stretches[static_cast<std::size_t>(chain[(k + chain.size() - 1) % chain.size()])].wall;
      const Stretch& next = stretches[static_cast<std::size_t>(chain[k])];
      if (in == next.wall) {
        continue; // straight on along one wall
      }
      const Place& here = place(next.from);
      if (!here.touched) {
        loop.push_back(here.corners.front());
        continue;
      }
      const int made = add_corner(in, next.wall, here.node, here.at, now);
      for (const int old : here.corners) {
        if (corner(old).in == in && corner(old).out == next.wall) {
          m_corners[static_cast<std::size_t>(made)].hits = corner(old).hits;
          break;
        }
      }
      loop.push_back(made);
    }
    if (loop.size() < 3) {
      throw NotBuilt("the front has a loop of " + std::to_string(loop.size()) + " walls left");
    }
    loops.push_back(std::move(loop));
  }
  m_loops = std::move(loops);
}

double Front::area(const double moved) const {
  double twice = 0.0;
  for (const std::vector<int>& loop : m_loops) {
    const gp_XY origin = corner(loop.front()).at(moved);
    for (std::size_t k = 0; k < loop.size(); ++k) {
      twice += (corner(loop[k]).at(moved) - origin).Crossed(corner(loop[(k + 1) % loop.size()]).at(moved) - origin);
    }
  }
  return 0.5 * twice;
}

void Front::follow(const double end, const double slope) {
  find_hits(end);
  double now = 0.0;
  while (true) {
    const double next = next_event(now);
    // An event at the far end itself, within a short edge of it.
    if (std::abs(next - end) <= kShortEdge * std::max(1.0, slope)) {
      throw NotBuilt("walls meet or vanish at the far end itself");
    }
    // (The area is a quadratic of the way moved: Simpson's rule is exact.)
    const double until = std::min(next, end);
    m_swept += (until - now) / 6.0 * (area(now) + 4.0 * area(0.5 * (now + until)) + area(until));
    if (next > end) {
      break;
    }
    ++m_events;
    if (static_cast<std::size_t>(m_events) > 20 * m_walls.size()) {
      throw NotBuilt("the front's events do not end");
    }
    now = next;
    pass_event(now);
    if (m_loops.empty()) {
      throw NotBuilt("the whole profile closes before the far end");
    }
  }
  if (m_events == 0) {
    return;
  }
  for (const std::vector<int>& loop : m_loops) {
    std::vector<int> top;
    for (const int c : loop) {
      top.push_back(add_node(corner(c).at(end), end));
    }
    for (std::size_t k = 0; k < loop.size(); ++k) {
      const Corner& one = corner(loop[k]);
      const int next = top[(k + 1) % top.size()];
      face(one.in).emplace_back(one.node, top[k]);
      face(one.out).emplace_back(top[k], one.node);
      face(one.out).emplace_back(next, top[k]);
      m_faces[far_face()].emplace_back(top[k], next);
    }
  }
}

// A planar face to make: its outline as steps between nodes, anticlockwise
// about its outward normal, and the names it carries.
struct Flat {
  gp_Pln plane;
  std::vector<Step> steps;
  NameList names;
};

// The faces that lie in one plane and meet along an edge made one, with the
// names of all of them: walls of one line with a gap between them that
// closed on the way (both sides of a slot's mouth), as the fuse of the
// taper's bands merges them.
void join_flats(std::vector<Flat>& flats, const std::vector<gp_Pnt>& points) {
  std::vector<std::size_t> up(flats.size());
  std::iota(up.begin(), up.end(), std::size_t{0});
  const auto root = [&up](std::size_t i) {
    while (up[i] != i) {
      up[i] = up[up[i]];
      i = up[i];
    }
    return i;
  };
  std::map<Step, std::size_t> owner;
  for (std::size_t f = 0; f < flats.size(); ++f) {
    for (const Step& step : flats[f].steps) {
      owner[step] = f;
    }
  }
  for (const auto& [step, f] : owner) {
    const auto across = owner.find({step.second, step.first});
    if (across == owner.end() || root(across->second) == root(f)) {
      continue;
    }
    const gp_Pln& one = flats[f].plane;
    const gp_Pln& two = flats[across->second].plane;
    if (!one.Axis().Direction().IsEqual(two.Axis().Direction(), 1.0e-9) || one.Distance(two.Location()) > kOnLine ||
        points[static_cast<std::size_t>(step.first)].Distance(points[static_cast<std::size_t>(step.second)]) <=
            kShortEdge) {
      continue;
    }
    const std::size_t a = root(f);
    const std::size_t b = root(across->second);
    up[std::max(a, b)] = std::min(a, b);
  }
  std::vector<Flat> joined;
  std::map<std::size_t, std::size_t> place;
  for (std::size_t f = 0; f < flats.size(); ++f) {
    const auto [at, first] = place.emplace(root(f), joined.size());
    if (first) {
      joined.push_back(std::move(flats[f]));
      continue;
    }
    // (The edge between them is a step there and back, which solid_of
    // leaves out.)
    Flat& whole = joined[at->second];
    whole.steps.insert(whole.steps.end(), flats[f].steps.begin(), flats[f].steps.end());
    for (const std::string& name : flats[f].names) {
      if (std::find(whole.names.begin(), whole.names.end(), name) == whole.names.end()) {
        whole.names.push_back(name);
      }
    }
  }
  flats = std::move(joined);
}

// A node where only two edges are left, straight on from one to the other
// (the far end of an edge between two faces made one), taken out: the two
// edges become one.
void join_edges(std::vector<Flat>& flats, const std::vector<gp_Pnt>& points) {
  std::map<int, std::set<int>> beside;
  for (const Flat& flat : flats) {
    for (const Step& step : flat.steps) {
      beside[step.first].insert(step.second);
      beside[step.second].insert(step.first);
    }
  }
  std::set<int> passed;
  for (const auto& [node, others] : beside) {
    if (others.size() != 2) {
      continue;
    }
    const gp_XYZ at = points[static_cast<std::size_t>(node)].XYZ();
    const gp_XYZ back = points[static_cast<std::size_t>(*others.begin())].XYZ() - at;
    const gp_XYZ on = points[static_cast<std::size_t>(*others.rbegin())].XYZ() - at;
    if (back.Dot(on) < 0.0 && back.Crossed(on).Modulus() <= Precision::Confusion() * (on - back).Modulus()) {
      passed.insert(node);
    }
  }
  if (passed.empty()) {
    return;
  }
  for (Flat& flat : flats) {
    // (Two edges at the node: a face goes through it once at most.)
    std::map<int, int> onward;
    for (const Step& step : flat.steps) {
      if (passed.count(step.first) > 0) {
        onward[step.first] = step.second;
      }
    }
    std::vector<Step> steps;
    for (const Step& step : flat.steps) {
      if (passed.count(step.first) > 0) {
        continue;
      }
      Step whole = step;
      for (std::size_t k = 0; passed.count(whole.second) > 0; ++k) {
        const auto next = onward.find(whole.second);
        if (next == onward.end() || k > onward.size()) {
          throw NotBuilt("a face's outline stops at a node of two edges");
        }
        whole.second = next->second;
      }
      steps.push_back(whole);
    }
    flat.steps = std::move(steps);
  }
}

// The closed loops the steps make, each step once; where a loop comes back
// to a node it goes on so that the face stays between a step and the next.
std::vector<std::vector<int>> loops_of(const Flat& flat, const std::vector<gp_Pnt>& points) {
  const gp_XYZ ex = flat.plane.Position().XDirection().XYZ();
  const gp_XYZ ey = flat.plane.Position().YDirection().XYZ();
  const auto way = [&](const Step& step) {
    const gp_XYZ v =
        points[static_cast<std::size_t>(step.second)].XYZ() - points[static_cast<std::size_t>(step.first)].XYZ();
    return gp_XY(v.Dot(ex), v.Dot(ey));
  };
  std::map<int, std::vector<std::size_t>> leaving;
  for (std::size_t s = 0; s < flat.steps.size(); ++s) {
    leaving[flat.steps[s].first].push_back(s);
  }
  std::vector<bool> used(flat.steps.size(), false);
  std::vector<std::vector<int>> loops;
  for (std::size_t s = 0; s < flat.steps.size(); ++s) {
    if (used[s]) {
      continue;
    }
    std::vector<int> loop;
    std::size_t step = s;
    while (true) {
      used[step] = true;
      loop.push_back(flat.steps[step].first);
      const gp_XY back = way(flat.steps[step]).Reversed();
      double smallest = std::numeric_limits<double>::infinity();
      std::optional<std::size_t> pick;
      for (const std::size_t r : leaving[flat.steps[step].second]) {
        const double open = wedge(way(flat.steps[r]), back);
        if (open < smallest) {
          smallest = open;
          pick = r;
        }
      }
      if (!pick) {
        throw NotBuilt("a face's outline does not close");
      }
      if (*pick == s) {
        break;
      }
      if (used[*pick]) {
        throw NotBuilt("a face's outline runs into itself");
      }
      step = *pick;
    }
    loops.push_back(std::move(loop));
  }
  return loops;
}

// The solid of the planar faces between the points, its faces named.
ShapePtr solid_of(std::vector<Flat>& flats, const std::vector<gp_Pnt>& points) {
  join_flats(flats, points);
  // Short edges become a point: of the two the one made first (the near
  // cap's stay).
  std::vector<int> up(points.size());
  std::iota(up.begin(), up.end(), 0);
  const auto root = [&up](int i) {
    while (up[static_cast<std::size_t>(i)] != i) {
      up[static_cast<std::size_t>(i)] = up[static_cast<std::size_t>(up[static_cast<std::size_t>(i)])];
      i = up[static_cast<std::size_t>(i)];
    }
    return i;
  };
  const auto point = [&points](const int i) -> const gp_Pnt& { return points[static_cast<std::size_t>(i)]; };
  std::vector<std::pair<double, Step>> brief;
  for (const Flat& flat : flats) {
    for (const Step& step : flat.steps) {
      const double length = point(step.first).Distance(point(step.second));
      if (length <= kShortEdge) {
        brief.emplace_back(length, step);
      }
    }
  }
  std::sort(brief.begin(), brief.end());
  for (const auto& [length, step] : brief) {
    const int a = root(step.first);
    const int b = root(step.second);
    up[static_cast<std::size_t>(std::max(a, b))] = std::min(a, b);
  }
  struct Used {
    int forward = 0; // by a face that runs from the lower node to the higher
    int backward = 0;
    double tolerance = Precision::Confusion();
    TopoDS_Edge edge;
  };
  std::map<Step, Used> edges;
  for (Flat& flat : flats) {
    // (A step there and back in one face is no edge of it.)
    std::map<Step, int> counts;
    for (const Step& step : flat.steps) {
      const Step moved{root(step.first), root(step.second)};
      if (moved.first == moved.second) {
        continue;
      }
      const auto back = counts.find({moved.second, moved.first});
      if (back != counts.end() && back->second > 0) {
        --back->second;
      } else {
        ++counts[moved];
      }
    }
    flat.steps.clear();
    for (const auto& [step, count] : counts) {
      for (int i = 0; i < count; ++i) {
        flat.steps.push_back(step);
      }
    }
  }
  join_edges(flats, points);
  for (const Flat& flat : flats) {
    for (const Step& step : flat.steps) {
      Used& used = edges[{std::min(step.first, step.second), std::max(step.first, step.second)}];
      ++(step.first < step.second ? used.forward : used.backward);
      const double off = std::max(flat.plane.Distance(point(step.first)), flat.plane.Distance(point(step.second)));
      used.tolerance = std::max(used.tolerance, 1.01 * off + Precision::Confusion());
    }
  }
  flats.erase(std::remove_if(flats.begin(), flats.end(), [](const Flat& flat) { return flat.steps.empty(); }),
              flats.end());

  // The vertices and edges, each edge of two faces.
  BRep_Builder builder;
  std::map<int, double> tolerances;
  for (const auto& [ends, used] : edges) {
    if (used.forward != 1 || used.backward != 1) {
      throw NotBuilt("an edge is not between two faces");
    }
    if (used.tolerance > 10.0 * kShortEdge) {
      throw NotBuilt("an edge lies " + short_text(used.tolerance) + " mm off its faces");
    }
    for (const int end : {ends.first, ends.second}) {
      double& tolerance = tolerances[end];
      tolerance = std::max(tolerance, used.tolerance);
    }
  }
  std::map<int, TopoDS_Vertex> vertices;
  for (const auto& [node, tolerance] : tolerances) {
    builder.MakeVertex(vertices[node], point(node), tolerance);
  }
  for (auto& [ends, used] : edges) {
    const gp_Pnt& a = point(ends.first);
    const gp_Pnt& b = point(ends.second);
    const occ::handle<Geom_Curve> line = new Geom_Line(a, gp_Dir(b.XYZ() - a.XYZ()));
    builder.MakeEdge(used.edge, line, used.tolerance);
    builder.Add(used.edge, vertices.at(ends.first).Oriented(TopAbs_FORWARD));
    builder.Add(used.edge, vertices.at(ends.second).Oriented(TopAbs_REVERSED));
    builder.Range(used.edge, 0.0, a.Distance(b));
  }

  // The faces.
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  std::vector<std::pair<TopoDS_Face, const NameList*>> made; // (the names of `flats`)
  for (const Flat& flat : flats) {
    struct Loop {
      std::vector<int> nodes;
      std::vector<gp_XY> flat; // the nodes in the plane
      double area = 0.0;
    };
    std::vector<Loop> outers;
    std::vector<Loop> holes;
    const gp_XYZ origin = flat.plane.Location().XYZ();
    const gp_XYZ ex = flat.plane.Position().XDirection().XYZ();
    const gp_XYZ ey = flat.plane.Position().YDirection().XYZ();
    for (std::vector<int>& nodes : loops_of(flat, points)) {
      Loop loop;
      loop.nodes = std::move(nodes);
      for (const int node : loop.nodes) {
        const gp_XYZ v = point(node).XYZ() - origin;
        loop.flat.emplace_back(v.Dot(ex), v.Dot(ey));
      }
      for (std::size_t k = 0; k < loop.flat.size(); ++k) {
        loop.area += 0.5 * (loop.flat[k] - loop.flat.front())
                               .Crossed(loop.flat[(k + 1) % loop.flat.size()] - loop.flat.front());
      }
      if (loop.area > 0.0) {
        outers.push_back(std::move(loop));
      } else if (loop.area < 0.0) {
        holes.push_back(std::move(loop));
      } else {
        throw NotBuilt("a face has no area");
      }
    }
    if (outers.empty()) {
      throw NotBuilt("a face has no outline");
    }
    const auto holds = [](const Loop& outer, const gp_XY& p) {
      bool odd = false;
      for (std::size_t k = 0; k < outer.flat.size(); ++k) {
        const gp_XY& a = outer.flat[k];
        const gp_XY& b = outer.flat[(k + 1) % outer.flat.size()];
        if ((a.Y() > p.Y()) != (b.Y() > p.Y()) &&
            p.X() < a.X() + (p.Y() - a.Y()) * (b.X() - a.X()) / (b.Y() - a.Y())) {
          odd = !odd;
        }
      }
      return odd;
    };
    std::vector<std::vector<const Loop*>> wires;
    for (const Loop& outer : outers) {
      wires.push_back({&outer});
    }
    for (const Loop& hole : holes) {
      std::size_t home = 0;
      if (outers.size() > 1) {
        double smallest = std::numeric_limits<double>::infinity();
        for (std::size_t o = 0; o < outers.size(); ++o) {
          if (outers[o].area < smallest && holds(outers[o], hole.flat.front())) {
            smallest = outers[o].area;
            home = o;
          }
        }
        if (!std::isfinite(smallest)) {
          throw NotBuilt("a hole lies in no face");
        }
      }
      wires[home].push_back(&hole);
    }
    const occ::handle<Geom_Surface> surface = new Geom_Plane(flat.plane);
    for (const std::vector<const Loop*>& own : wires) {
      TopoDS_Face face;
      builder.MakeFace(face, surface, Precision::Confusion());
      for (const Loop* loop : own) {
        TopoDS_Wire wire;
        builder.MakeWire(wire);
        for (std::size_t k = 0; k < loop->nodes.size(); ++k) {
          const int a = loop->nodes[k];
          const int b = loop->nodes[(k + 1) % loop->nodes.size()];
          const TopoDS_Edge& edge = edges.at({std::min(a, b), std::max(a, b)}).edge;
          builder.Add(wire, edge.Oriented(a < b ? TopAbs_FORWARD : TopAbs_REVERSED));
        }
        wire.Closed(true);
        builder.Add(face, wire);
      }
      builder.Add(shell, face);
      made.emplace_back(face, &flat.names);
    }
  }
  shell.Closed(true);
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, shell);
  FaceNamer namer(solid);
  for (const auto& [face, names] : made) {
    for (const std::string& name : *names) {
      namer.add(face, name);
    }
  }
  return namer.shape();
}

ShapePtr built_front(const Shape& solid, const std::vector<bool>& leaned, const int near, const gp_Pln& neutral,
                     const gp_Dir& pull, const double angle) {
  const gp_XYZ origin = neutral.Location().XYZ();
  const gp_XYZ along = pull.XYZ();
  // One far cap across the pull, every wall a plane along it.
  int far_cap = -1;
  std::size_t sides = 0;
  for (int i = 0; i < solid.face_count(); ++i) {
    if (i == near) {
      continue;
    }
    const BRepAdaptor_Surface surface(solid.face(i));
    if (surface.GetType() != GeomAbs_Plane) {
      throw NotBuilt("a face of the prism is not planar");
    }
    const double across = std::abs(surface.Plane().Axis().Direction().XYZ().Dot(along));
    if (leaned[static_cast<std::size_t>(i)]) {
      if (across > 1.0e-9) {
        throw NotBuilt("a wall does not run along the extrusion");
      }
      ++sides;
    } else {
      if (far_cap >= 0 || std::abs(across - 1.0) > 1.0e-9) {
        throw NotBuilt("the far end is not one plane across the extrusion");
      }
      far_cap = i;
    }
  }
  if (far_cap < 0 || sides < 3 || sides > kMostWalls) {
    throw NotBuilt("the prism has " + std::to_string(sides) + " walls");
  }
  const double height = (BRepAdaptor_Surface(solid.face(far_cap)).Plane().Location().XYZ() - origin).Dot(along);
  const double slope = std::abs(std::tan(angle));
  const double end = height * slope;
  if (!(height > 10.0 * kShortEdge) || !(end > 10.0 * kShortEdge)) {
    throw NotBuilt("the taper moves its walls by next to nothing");
  }
  const bool widens = angle > 0.0;

  // The near cap's loops in the plane, each wall's face with its line.
  const gp_Ax3 frame(neutral.Location(), pull);
  const gp_XYZ ex = frame.XDirection().XYZ();
  const gp_XYZ ey = frame.YDirection().XYZ();
  const TopoDS_Face& cap = solid.face(near);
  const TopoDS_Wire outer = BRepTools::OuterWire(cap);
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(solid.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  std::vector<bool> known(static_cast<std::size_t>(solid.face_count()), false);
  std::vector<std::vector<FrontWall>> loops;
  std::size_t lines = 0;
  for (TopExp_Explorer w(cap, TopAbs_WIRE); w.More(); w.Next()) {
    const TopoDS_Wire wire = TopoDS::Wire(w.Current());
    std::vector<gp_XY> corners;
    std::vector<int> faces;
    for (BRepTools_WireExplorer e(wire, cap); e.More(); e.Next()) {
      const TopoDS_Edge& edge = e.Current();
      if (BRep_Tool::Degenerated(edge) || BRepAdaptor_Curve(edge).GetType() != GeomAbs_Line) {
        throw NotBuilt("the profile is not of lines alone");
      }
      int face = -1;
      const int index = faces_of.FindIndex(edge);
      if (index > 0) {
        for (const TopoDS_Shape& side : faces_of.FindFromIndex(index)) {
          const int f = solid.face_index(side);
          if (f >= 0 && f != near && leaned[static_cast<std::size_t>(f)]) {
            face = f;
          }
        }
      }
      if (face < 0 || known[static_cast<std::size_t>(face)]) {
        throw NotBuilt("a line of the profile has no wall of its own");
      }
      known[static_cast<std::size_t>(face)] = true;
      const gp_XYZ v = BRep_Tool::Pnt(e.CurrentVertex()).XYZ() - origin;
      corners.emplace_back(v.Dot(ex), v.Dot(ey));
      faces.push_back(face);
    }
    const std::size_t count = corners.size();
    if (count < 3) {
      throw NotBuilt("a loop of the profile has fewer than three lines");
    }
    lines += count;
    double twice = 0.0;
    for (std::size_t k = 0; k < count; ++k) {
      twice += (corners[k] - corners.front()).Crossed(corners[(k + 1) % count] - corners.front());
    }
    // The open side on the left: the material (the outline anticlockwise,
    // a hole clockwise) where the taper narrows, else the other way round.
    const bool anticlockwise = wire.IsSame(outer) != widens;
    if ((twice > 0.0) != anticlockwise) {
      std::reverse(corners.begin(), corners.end());
      // (The line from a corner to the next one was the one before it.)
      std::reverse(faces.begin(), faces.end() - 1);
    }
    std::vector<FrontWall> loop(count);
    for (std::size_t k = 0; k < count; ++k) {
      const gp_XY way = corners[(k + 1) % count] - corners[k];
      FrontWall& one = loop[k];
      one.length = way.Modulus();
      if (!(one.length > 10.0 * kShortEdge)) {
        throw NotBuilt("a line of the profile is " + short_text(one.length) + " mm long");
      }
      one.at = corners[k];
      one.along = way / one.length;
      one.into = gp_XY(-one.along.Y(), one.along.X());
      one.face = faces[k];
    }
    loops.push_back(std::move(loop));
  }
  if (lines != sides) {
    throw NotBuilt("the profile's lines and the prism's walls differ in number");
  }

  Front front(loops);
  front.follow(end, slope);
  if (front.events() == 0) {
    throw NotBuilt("nothing meets or vanishes on the way");
  }
  taper_trace("front taper: " + std::to_string(front.walls().size()) + " walls, " + std::to_string(front.events()) +
              " events on the way");

  // The faces' planes, their normals out of the solid: a wall's leans by
  // the taper, away from the material. A wall's X direction runs up its
  // slope: a sweep along a curved path bends the solid (space_map.hpp),
  // and the bend's derivative along the path has a break at the path's
  // ends. OCCT's fit of the bent surface cuts it across U first, and got
  // there within the tolerance only with U along the path.
  std::vector<gp_Pnt> points;
  points.reserve(front.nodes().size());
  for (const Node& node : front.nodes()) {
    points.emplace_back(origin + ex * node.at.X() + ey * node.at.Y() + along * (node.moved / slope));
  }
  std::vector<Flat> flats;
  const double out = widens ? 1.0 : -1.0;
  for (const FrontWall& one : front.walls()) {
    Flat flat;
    const gp_XYZ into = ex * one.into.X() + ey * one.into.Y();
    flat.plane = gp_Pln(gp_Ax3(gp_Pnt(origin + ex * one.at.X() + ey * one.at.Y()), gp_Dir((into - along * slope) * out),
                               gp_Dir(along + into * slope)));
    flat.names = solid.face_names(one.face);
    flats.push_back(std::move(flat));
  }
  Flat start;
  start.plane = gp_Pln(gp_Ax3(gp_Pnt(origin), pull.Reversed(), gp_Dir(ex)));
  start.names = solid.face_names(near);
  flats.push_back(std::move(start));
  Flat finish;
  finish.plane = gp_Pln(gp_Ax3(gp_Pnt(origin + along * height), pull, gp_Dir(ex)));
  finish.names = solid.face_names(far_cap);
  flats.push_back(std::move(finish));
  for (std::size_t f = 0; f < flats.size(); ++f) {
    for (const Step& step : front.faces()[f]) {
      flats[f].steps.push_back(widens ? Step{step.second, step.first} : step);
    }
  }
  const ShapePtr built = solid_of(flats, points);

  // Taken only as a valid solid of the volume the front swept.
  const double expected = (widens ? -front.swept() : front.swept()) / slope;
  GProp_GProps volume;
  BRepGProp::VolumeProperties(built->occt(), volume);
  if (!(expected > 0.0) || !(std::abs(volume.Mass() - expected) <= 1.0e-6 * expected)) {
    throw NotBuilt("its volume is " + short_text(volume.Mass()) + " mm3, not " + short_text(expected));
  }
  if (const std::optional<CheckFinding> finding = check_finding(built->occt())) {
    throw NotBuilt("the checker finds it invalid" + finding->text);
  }
  return built;
}

} // namespace

ShapePtr front_taper(const Shape& solid, const std::vector<bool>& leaned, const int near, const gp_Pln& neutral,
                     const gp_Dir& pull, const double angle) {
  if (near < 0 || near >= solid.face_count() || std::abs(angle) < 1.0e-12) {
    return nullptr;
  }
  try {
    OCC_CATCH_SIGNALS
    return built_front(solid, leaned, near, neutral, pull, angle);
  } catch (const NotBuilt& why) {
    taper_trace(std::string("front taper: not built: ") + why.what());
  } catch (const Standard_Failure& failure) {
    const char* message = failure.what();
    taper_trace(std::string("front taper: not built: an OCCT exception: ") + (message != nullptr ? message : ""));
  }
  return nullptr;
}

} // namespace mitcad::geometry::detail
