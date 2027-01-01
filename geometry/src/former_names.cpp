// SPDX-License-Identifier: MIT
#include "former_names.hpp"

#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstdio>
#include <iterator>
#include <map>
#include <optional>
#include <set>
#include <string>
#include <utility>

#include <BOPTools_AlgoTools3D.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <IntTools_Context.hxx>
#include <Precision.hxx>
#include <TopExp.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

using FormerNames = Shape::FormerNames;
using FormerPlace = Shape::FormerPlace;

// How far apart (mm) two places may lie to be the same.
constexpr double kSamePlace = 1.0e-6;

// A face's names without the numbers of its pieces.
using Bases = std::set<std::string>;

std::string base_of(const std::string& name) {
  std::size_t end = name.size();
  for (;;) {
    const std::size_t at = end == 0 ? std::string::npos : name.rfind('#', end - 1);
    if (at == std::string::npos || at + 1 == end ||
        !std::all_of(name.begin() + static_cast<std::ptrdiff_t>(at) + 1, name.begin() + static_cast<std::ptrdiff_t>(end),
                     [](char c) { return std::isdigit(static_cast<unsigned char>(c)) != 0; })) {
      return name.substr(0, end);
    }
    end = at;
  }
}

Bases bases_of(const NameList& names) {
  Bases bases;
  for (const std::string& name : names) {
    bases.insert(base_of(name));
  }
  return bases;
}

bool share(const Bases& a, const Bases& b) {
  return std::any_of(a.begin(), a.end(), [&b](const std::string& name) { return b.count(name) > 0; });
}

// The bases of a shape's faces, and the faces that have each.
class FaceBases {
public:
  explicit FaceBases(const Shape& shape) {
    m_bases.reserve(static_cast<std::size_t>(shape.face_count()));
    for (int f = 0; f < shape.face_count(); ++f) {
      m_bases.push_back(bases_of(shape.face_names(f)));
      for (const std::string& base : m_bases.back()) {
        m_holders[base].push_back(f);
      }
    }
  }

  const Bases& of(int face) const { return m_bases[static_cast<std::size_t>(face)]; }
  // The faces that have all of `bases`; none for no name. (Kept: a knurl's
  // thousands of faces have the same ones.)
  const std::vector<int>& with_all(const Bases& bases) const {
    const auto known = m_withAll.find(bases);
    if (known != m_withAll.end()) {
      return known->second;
    }
    std::vector<int>& found = m_withAll[bases];
    const auto holders = bases.empty() ? m_holders.end() : m_holders.find(*bases.begin());
    if (holders != m_holders.end()) {
      std::copy_if(holders->second.begin(), holders->second.end(), std::back_inserter(found), [&](int f) {
        return std::includes(of(f).begin(), of(f).end(), bases.begin(), bases.end());
      });
    }
    return found;
  }

private:
  std::vector<Bases> m_bases;
  std::map<std::string, std::vector<int>> m_holders;
  mutable std::map<Bases, std::vector<int>> m_withAll;
};

double distance(const gp_Pnt& point, const TopoDS_Shape& shape) {
  BRepExtrema_DistShapeShape measure(BRepBuilderAPI_MakeVertex(point).Vertex(), shape);
  return measure.IsDone() ? measure.Value() : Precision::Infinite();
}

// Some faces of a shape by where their boxes begin along X: of a knurl's
// thousands of faces with one name only those near a point are looked at.
class BoxedFaces {
public:
  BoxedFaces(const Shape& shape, const std::vector<int>& faces) {
    m_faces.reserve(faces.size());
    for (const int f : faces) {
      Bnd_Box box;
      BRepBndLib::Add(shape.face(f), box);
      if (box.IsVoid()) {
        continue;
      }
      box.Enlarge(kSamePlace);
      const double start = box.CornerMin().X();
      m_widest = std::max(m_widest, box.CornerMax().X() - start);
      m_faces.push_back({start, f, box});
    }
    std::sort(m_faces.begin(), m_faces.end(), [](const Boxed& a, const Boxed& b) { return a.start < b.start; });
  }

  // The faces whose box has the point.
  std::vector<int> around(const gp_Pnt& point) const {
    std::vector<int> found;
    auto it = std::lower_bound(m_faces.begin(), m_faces.end(), point.X() - m_widest - kSamePlace,
                               [](const Boxed& face, double x) { return face.start < x; });
    for (; it != m_faces.end() && it->start <= point.X(); ++it) {
      if (!it->box.IsOut(point)) {
        found.push_back(it->face);
      }
    }
    return found;
  }

private:
  struct Boxed {
    double start;
    int face;
    Bnd_Box box;
  };
  std::vector<Boxed> m_faces;
  double m_widest = 0.0;
};

// The two ends of an edge and the point at the middle of its parameters; none
// for a degenerated edge or one without ends.
struct EdgeSpot {
  gp_Pnt first, last, middle;
};

std::optional<EdgeSpot> spot_of(const TopoDS_Edge& edge) {
  if (BRep_Tool::Degenerated(edge)) {
    return std::nullopt;
  }
  TopoDS_Vertex first, last;
  TopExp::Vertices(edge, first, last);
  if (first.IsNull() || last.IsNull()) {
    return std::nullopt;
  }
  const BRepAdaptor_Curve curve(edge);
  return EdgeSpot{BRep_Tool::Pnt(first), BRep_Tool::Pnt(last),
                  curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0)};
}

// The vertices and edges of a shape by their places.
class Places {
public:
  explicit Places(const Shape& shape) : m_shape(shape) {
    for (int i = 0; i < shape.vertex_count(); ++i) {
      m_vertices.emplace_back(BRep_Tool::Pnt(shape.vertex(i)), i);
    }
    std::sort(m_vertices.begin(), m_vertices.end(),
              [](const auto& a, const auto& b) { return a.first.X() < b.first.X(); });
  }

  // The one vertex at the point; -1 for none or several.
  int vertex(const gp_Pnt& point) const {
    int found = -1;
    auto it = std::lower_bound(m_vertices.begin(), m_vertices.end(), point.X() - kSamePlace,
                               [](const auto& vertex, double x) { return vertex.first.X() < x; });
    for (; it != m_vertices.end() && it->first.X() <= point.X() + kSamePlace; ++it) {
      if (it->first.Distance(point) <= kSamePlace) {
        if (found >= 0) {
          return -1;
        }
        found = it->second;
      }
    }
    return found;
  }

  // The one edge with the same ends that runs through the same middle; -1
  // for none or several.
  int edge(const EdgeSpot& spot) const {
    const int first = vertex(spot.first);
    const int last = vertex(spot.last);
    if (first < 0 || last < 0) {
      return -1;
    }
    if (!m_edgesMapped) {
      map_edges();
    }
    const auto between = m_edges.find(std::minmax(first, last));
    int found = -1;
    if (between != m_edges.end()) {
      for (const int e : between->second) {
        // (An edge left as it was has the same middle: nothing to measure.)
        const std::optional<EdgeSpot> own = spot_of(m_shape.edge(e));
        if ((own && own->middle.Distance(spot.middle) <= kSamePlace) ||
            distance(spot.middle, m_shape.edge(e)) <= kSamePlace) {
          if (found >= 0) {
            return -1;
          }
          found = e;
        }
      }
    }
    return found;
  }

private:
  void map_edges() const {
    for (int e = 0; e < m_shape.edge_count(); ++e) {
      TopoDS_Vertex first, last;
      TopExp::Vertices(m_shape.edge(e), first, last);
      if (BRep_Tool::Degenerated(m_shape.edge(e)) || first.IsNull() || last.IsNull()) {
        continue;
      }
      const int a = m_shape.vertex_index(first);
      const int b = m_shape.vertex_index(last);
      m_edges[std::minmax(a, b)].push_back(e);
    }
    m_edgesMapped = true;
  }

  const Shape& m_shape;
  std::vector<std::pair<gp_Pnt, int>> m_vertices;
  mutable bool m_edgesMapped = false;
  mutable std::map<std::pair<int, int>, std::vector<int>> m_edges;
};

// The "#k" of an edge's or a vertex's name; -1 without one.
int number_of(const std::string& name) {
  const auto parsed = parse_composite_name(name);
  return parsed ? parsed->index : -1;
}

// Numbers what lies in each index of `in` (parts[i] of what in[i] is). Where
// the sizes of several do not add up to its own there is a rest that is not
// known, one part more, so that they are never all of it; they are taken away
// where they are more than it.
template <class SizeBefore, class SizeAfter>
void number_parts(std::vector<int>& in, std::vector<int>& part, std::vector<int>& parts, const SizeBefore& before,
                  const SizeAfter& after) {
  std::map<int, std::vector<std::size_t>> held;
  for (std::size_t i = 0; i < in.size(); ++i) {
    if (in[i] >= 0) {
      held[in[i]].push_back(i);
    }
  }
  part.assign(in.size(), 0);
  parts.assign(in.size(), 1);
  for (const auto& [index, members] : held) {
    if (members.size() < 2) {
      continue;
    }
    double sum = 0.0;
    for (const std::size_t i : members) {
      sum += before(i);
    }
    const double whole = after(index);
    const double slack = kSamePlace * std::max(1.0, whole);
    const std::size_t count = members.size() + (sum < whole - slack ? 1 : 0);
    for (std::size_t k = 0; k < members.size(); ++k) {
      part[members[k]] = static_cast<int>(k);
      parts[members[k]] = static_cast<int>(count);
      if (sum > whole + slack) {
        in[members[k]] = -1;
      }
    }
  }
}

double size_of(const TopoDS_Shape& shape) { return shape_place(shape).size; }

// Whether the faces of an edge or vertex of one shape and of another are the
// same ones: each shares a name without piece numbers with one of the others.
bool same_faces(const std::vector<int>& a, const FaceBases& of_a, const std::vector<int>& b, const FaceBases& of_b) {
  const auto each_in = [](const std::vector<int>& some, const FaceBases& of_some, const std::vector<int>& others,
                          const FaceBases& of_others) {
    return std::all_of(some.begin(), some.end(), [&](int f) {
      return std::any_of(others.begin(), others.end(), [&](int g) { return share(of_some.of(f), of_others.of(g)); });
    });
  };
  return !a.empty() && !b.empty() && each_in(a, of_a, b, of_b) && each_in(b, of_b, a, of_a);
}

std::vector<int> faces_at_edge(const Shape& shape, int i) {
  const std::array<int, 2> pair = shape.edge_faces(i);
  if (pair[0] < 0 || pair[1] < 0) {
    return {};
  }
  return {pair[0], pair[1]};
}

// How many edges, or vertices, lie at each set of faces.
template <class FacesAt>
std::map<std::vector<int>, int> counts_at(int count, const FacesAt& faces_at) {
  std::map<std::vector<int>, int> counts;
  for (int i = 0; i < count; ++i) {
    std::vector<int> at = faces_at(i);
    std::sort(at.begin(), at.end());
    ++counts[std::move(at)];
  }
  return counts;
}

} // namespace

std::shared_ptr<const FormerNames> names_before_merge(const std::vector<ShapePtr>& before, const Shape& after,
                                                      bool tell) {
  const Places places(after);
  const FaceBases now(after);
  // The solids that went into this one, and the first of their faces in the
  // lists below.
  std::vector<std::pair<const Shape*, int>> solids;
  std::vector<NameList> names;
  std::vector<Bases> bases;
  std::vector<TopoDS_Face> faces;
  for (const ShapePtr& solid : before) {
    bool here = false;
    for (int i = 0; i < solid->vertex_count() && !here; ++i) {
      here = places.vertex(BRep_Tool::Pnt(solid->vertex(i))) >= 0;
    }
    if (!here) {
      continue;
    }
    solids.emplace_back(solid.get(), static_cast<int>(faces.size()));
    for (int f = 0; f < solid->face_count(); ++f) {
      names.push_back(solid->face_names(f));
      bases.push_back(bases_of(names.back()));
      faces.push_back(solid->face(f));
    }
  }

  // The face of `after` that each lies in.
  std::vector<int> face_in(faces.size(), -1);
  const occ::handle<IntTools_Context> context = new IntTools_Context;
  // The faces of each list of `now`, which keeps its lists, by their boxes.
  std::map<const std::vector<int>*, BoxedFaces> boxed;
  for (std::size_t f = 0; f < faces.size(); ++f) {
    const std::vector<int>& held = now.with_all(bases[f]);
    if (held.size() == 1) {
      face_in[f] = held.front();
    } else if (held.size() > 1) {
      gp_Pnt point;
      gp_Pnt2d uv;
      if (BOPTools_AlgoTools3D::PointInFace(faces[f], point, uv, context) != 0) {
        continue;
      }
      std::vector<int> around = boxed.try_emplace(&held, after, held).first->second.around(point);
      around.erase(std::remove_if(around.begin(), around.end(),
                                  [&](int g) { return distance(point, after.face(g)) > kSamePlace; }),
                   around.end());
      face_in[f] = around.size() == 1 ? around.front() : -1;
    }
  }
  std::vector<int> face_part;
  std::vector<int> face_parts;
  number_parts(face_in, face_part, face_parts, [&faces](std::size_t f) { return size_of(faces[f]); },
               [&after](int g) { return size_of(after.face(g)); });
  // The merged faces' names, and every face with one of them: a name without
  // a number means all pieces, and one with a number is told from the others.
  Bases merged;
  for (std::size_t f = 0; f < faces.size(); ++f) {
    if (face_parts[f] > 1) {
      merged.insert(bases[f].begin(), bases[f].end());
    }
  }
  if (merged.empty()) {
    return nullptr;
  }
  std::vector<char> touched(faces.size(), 0);
  for (std::size_t f = 0; f < faces.size(); ++f) {
    touched[f] = share(bases[f], merged) ? 1 : 0;
  }
  const auto touches = [&touched](const std::vector<int>& at) {
    return std::any_of(at.begin(), at.end(), [&touched](int f) { return touched[static_cast<std::size_t>(f)] != 0; });
  };
  const auto shifted = [](std::vector<int> at, int first) {
    for (int& f : at) {
      f += first;
    }
    return at;
  };

  auto former = std::make_shared<FormerNames>();
  for (std::size_t f = 0; f < faces.size(); ++f) {
    if (touched[f] != 0) {
      former->faces.push_back({face_in[f], face_part[f], face_parts[f], -1, {static_cast<int>(f)}});
    }
  }

  // The edges: the same one, or the longer one that the merge made of it and
  // others.
  std::vector<TopoDS_Edge> edges;
  std::vector<int> edge_in;
  std::vector<char> matched(static_cast<std::size_t>(after.edge_count()), 0);
  for (const auto& [solid, first] : solids) {
    for (int i = 0; i < solid->edge_count(); ++i) {
      const std::vector<int> at = shifted(faces_at_edge(*solid, i), first);
      if (solid->edge_name(i).empty() || !touches(at)) {
        continue;
      }
      const std::optional<EdgeSpot> spot = spot_of(solid->edge(i));
      const int same = spot ? places.edge(*spot) : -1;
      if (same >= 0) {
        matched[static_cast<std::size_t>(same)] = 1;
      }
      former->edges.push_back({same, 0, 1, number_of(solid->edge_name(i)), at});
      edges.push_back(solid->edge(i));
      edge_in.push_back(same);
    }
  }
  std::vector<std::pair<int, Bnd_Box>> made;
  for (int e = 0; e < after.edge_count(); ++e) {
    if (matched[static_cast<std::size_t>(e)] == 0 && !BRep_Tool::Degenerated(after.edge(e))) {
      Bnd_Box box;
      BRepBndLib::Add(after.edge(e), box);
      box.Enlarge(kSamePlace);
      made.emplace_back(e, box);
    }
  }
  for (std::size_t i = 0; i < edges.size(); ++i) {
    const std::optional<EdgeSpot> spot = edge_in[i] < 0 ? spot_of(edges[i]) : std::nullopt;
    if (!spot) {
      continue;
    }
    std::vector<int> along;
    for (const auto& [e, box] : made) {
      const auto on = [&, edge = e, &around = box](const gp_Pnt& point) {
        return !around.IsOut(point) && distance(point, after.edge(edge)) <= kSamePlace;
      };
      if (on(spot->middle) && on(spot->first) && on(spot->last)) {
        along.push_back(e);
      }
    }
    edge_in[i] = along.size() == 1 ? along.front() : -1;
  }
  std::vector<int> edge_part;
  std::vector<int> edge_parts;
  number_parts(edge_in, edge_part, edge_parts, [&edges](std::size_t i) { return size_of(edges[i]); },
               [&after](int e) { return size_of(after.edge(e)); });
  for (std::size_t i = 0; i < edges.size(); ++i) {
    FormerPlace& place = former->edges[i];
    // (One alone in a longer edge has a rest that is not known.)
    place.parts = edge_parts[i] == 1 && place.index < 0 && edge_in[i] >= 0 ? 2 : edge_parts[i];
    place.part = edge_part[i];
    place.index = edge_in[i];
  }

  for (const auto& [solid, first] : solids) {
    for (int i = 0; i < solid->vertex_count(); ++i) {
      const std::vector<int> at = shifted(solid->vertex_faces(i), first);
      if (!touches(at)) {
        continue;
      }
      const gp_Pnt point = BRep_Tool::Pnt(solid->vertex(i));
      const int kept = places.vertex(point);
      if (tell) {
        std::fprintf(stderr, "geometry: before the merge: %s at %.9g %.9g %.9g, %s\n",
                     solid->vertex_name(i).empty() ? "-" : solid->vertex_name(i).c_str(), point.X(), point.Y(),
                     point.Z(), kept >= 0 ? "kept" : "merged away");
      }
      former->vertices.push_back({kept, 0, 1, number_of(solid->vertex_name(i)), at});
    }
  }

  // The names of those faces, and of every other piece of them.
  Bases named = merged;
  for (const std::vector<FormerPlace>* list : {&former->edges, &former->vertices}) {
    for (const FormerPlace& place : *list) {
      for (const int f : place.faces) {
        named.insert(bases[static_cast<std::size_t>(f)].begin(), bases[static_cast<std::size_t>(f)].end());
      }
    }
  }
  std::vector<int> kept_as(faces.size(), -1);
  auto kept_names = std::make_shared<std::vector<NameList>>();
  for (std::size_t f = 0; f < faces.size(); ++f) {
    if (share(bases[f], named)) {
      kept_as[f] = static_cast<int>(kept_names->size());
      kept_names->push_back(std::move(names[f]));
    }
  }
  // (A face without a name has no place there: what lies at it cannot be
  // named, and goes.)
  for (std::vector<FormerPlace>* list : {&former->faces, &former->edges, &former->vertices}) {
    for (FormerPlace& place : *list) {
      for (int& f : place.faces) {
        f = kept_as[static_cast<std::size_t>(f)];
      }
    }
    list->erase(std::remove_if(list->begin(), list->end(),
                               [](const FormerPlace& place) {
                                 return std::any_of(place.faces.begin(), place.faces.end(), [](int f) { return f < 0; });
                               }),
                list->end());
  }
  former->names = std::move(kept_names);
  return former;
}

std::shared_ptr<const FormerNames> names_carried(const FormerNames& former, const Shape& from, const Shape& to,
                                                 bool count) {
  const Places places(to);
  const FaceBases then(from);
  const FaceBases now(to);
  auto carried = std::make_shared<FormerNames>(former);
  bool any = false;
  const auto carry = [&any](std::vector<FormerPlace>& list, int size, const auto& find) {
    std::map<int, int> found;
    for (FormerPlace& place : list) {
      if (place.index < 0 || place.index >= size) {
        place.index = -1;
        continue;
      }
      const auto known = found.find(place.index);
      place.index = known != found.end() ? known->second : (found[place.index] = find(place.index));
      any = any || place.index >= 0;
    }
  };
  carry(carried->faces, from.face_count(), [&](int f) {
    const std::vector<int>& held = now.with_all(then.of(f));
    return held.size() == 1 ? held.front() : -1;
  });
  const auto edge_faces = [](const Shape& shape) { return [&shape](int i) { return faces_at_edge(shape, i); }; };
  const auto vertex_faces = [](const Shape& shape) {
    return [&shape](int i) { return shape.vertex_faces(i); };
  };
  const auto same = [&](int i, const auto& faces_then, const auto& counts_then, int j, const auto& faces_now,
                        const auto& counts_now) {
    std::vector<int> a = faces_then(i);
    std::vector<int> b = faces_now(j);
    if (!same_faces(a, then, b, now)) {
      return false;
    }
    std::sort(a.begin(), a.end());
    std::sort(b.begin(), b.end());
    return !count || counts_then.at(a) == counts_now.at(b);
  };
  {
    const auto faces_then = edge_faces(from);
    const auto faces_now = edge_faces(to);
    const auto counts_then = counts_at(from.edge_count(), faces_then);
    const auto counts_now = counts_at(to.edge_count(), faces_now);
    carry(carried->edges, from.edge_count(), [&](int i) {
      const std::optional<EdgeSpot> spot = spot_of(from.edge(i));
      const int j = spot ? places.edge(*spot) : -1;
      return j >= 0 && same(i, faces_then, counts_then, j, faces_now, counts_now) ? j : -1;
    });
  }
  {
    const auto faces_then = vertex_faces(from);
    const auto faces_now = vertex_faces(to);
    const auto counts_then = counts_at(from.vertex_count(), faces_then);
    const auto counts_now = counts_at(to.vertex_count(), faces_now);
    carry(carried->vertices, from.vertex_count(), [&](int i) {
      const int j = places.vertex(BRep_Tool::Pnt(from.vertex(i)));
      return j >= 0 && same(i, faces_then, counts_then, j, faces_now, counts_now) ? j : -1;
    });
  }
  return any ? carried : nullptr;
}

} // namespace mitcad::geometry::detail
