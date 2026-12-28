// SPDX-License-Identifier: MIT
#include "coil_names.hpp"

#include <algorithm>
#include <iterator>
#include <optional>
#include <utility>

#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Shape.hxx>

#include "mitcad/geometry/naming.hpp"

namespace mitcad::geometry::detail {

namespace {

const std::string kSide = ":side";
const std::string kWhole = "_whole";

bool digit(char c) { return c >= '0' && c <= '9'; }

// The position after the number of the next `:side<number>` in the name from
// `from` on; npos where there is none.
std::size_t side_end(const std::string& name, std::size_t from) {
  for (std::size_t at = name.find(kSide, from); at != std::string::npos; at = name.find(kSide, at + 1)) {
    std::size_t end = at + kSide.size();
    while (end < name.size() && digit(name[end])) {
      ++end;
    }
    if (end > at + kSide.size()) {
      return end;
    }
  }
  return std::string::npos;
}

// The name without its piece and edge numbers and without `_whole`: what a
// name and its whole name have in common.
std::string base_of(const std::string& name) {
  std::string base;
  for (std::size_t i = 0; i < name.size();) {
    if (name[i] == '#') {
      ++i;
      while (i < name.size() && digit(name[i])) {
        ++i;
      }
    } else if (name.compare(i, kWhole.size(), kWhole) == 0) {
      i += kWhole.size();
    } else {
      base += name[i++];
    }
  }
  return base;
}

} // namespace

bool names_coil_side(const std::string& name) {
  for (std::size_t end = side_end(name, 0); end != std::string::npos; end = side_end(name, end)) {
    if (end < name.size() && name[end] == '#') {
      return true;
    }
  }
  return false;
}

bool names_whole_side(const std::string& name) {
  for (std::size_t end = side_end(name, 0); end != std::string::npos; end = side_end(name, end)) {
    if (name.compare(end, kWhole.size(), kWhole) == 0) {
      return true;
    }
  }
  return false;
}

NameList with_whole_sides(const std::string& feature, const NameList& names, bool in_pieces) {
  NameList all = names;
  for (const std::string& name : names) {
    const std::size_t end = side_end(name, 0);
    if (end != std::string::npos && name.compare(0, feature.size() + kSide.size(), feature + kSide) == 0 &&
        (end == name.size() || name[end] == '#')) {
      all.push_back(name.substr(0, end) + kWhole + (in_pieces ? std::string() : name.substr(end)));
    }
  }
  return all;
}

void WholeNames::note(const NameList& names) {
  for (const std::string& whole : names) {
    if (!names_whole_side(whole)) {
      continue;
    }
    const std::string base = base_of(whole);
    for (const std::string& name : names) {
      if (!names_whole_side(name) && base_of(name) == base) {
        m_whole.emplace(name, whole);
      }
    }
  }
}

std::string WholeNames::of(const std::string& name) const {
  if (const auto found = m_whole.find(name); found != m_whole.end()) {
    return found->second;
  }
  // `F3:chamfer(<key>)#k`: the key's names.
  const std::size_t open = name.find('(');
  const std::size_t close = name.rfind(')');
  if (open == std::string::npos || close == std::string::npos || close < open) {
    return name;
  }
  const std::string key = name.substr(open + 1, close - open - 1);
  std::string whole = key;
  if (const std::optional<CompositeName> composite = parse_composite_name(key)) {
    NameList faces;
    for (const std::string& face : composite->faces) {
      faces.push_back(of(face));
    }
    if (faces != composite->faces) {
      whole = composite->kind == 'E' ? make_edge_name(faces[0], faces[1], composite->index)
                                     : make_vertex_name(faces, composite->index);
    }
  } else {
    whole = of(key);
  }
  return whole == key ? name : name.substr(0, open + 1) + whole + name.substr(close);
}

void WholeNames::add_to(NameList& names) const {
  NameList added;
  for (const std::string& name : names) {
    if (names_whole_side(name) || name.empty() || name.find('#', name.rfind(')') + 1) != std::string::npos) {
      continue;
    }
    std::string whole = of(name);
    if (whole == name) {
      continue;
    }
    const std::string base = base_of(whole);
    if (std::none_of(names.begin(), names.end(), [&base](const std::string& other) {
          return names_whole_side(other) && base_of(other) == base;
        })) {
      added.push_back(std::move(whole));
    }
  }
  names.insert(names.end(), added.begin(), added.end());
}

namespace {

bool holds(const NameList& names, const std::string& name) {
  return std::find(names.begin(), names.end(), name) != names.end();
}

// A face's own names of the coil's face, or of the face made on it, whose
// whole name has the base `base`.
NameList own_names(const NameList& names, const std::string& base) {
  NameList own;
  std::copy_if(names.begin(), names.end(), std::back_inserter(own), [&base](const std::string& name) {
    return !names_whole_side(name) && base_of(name) == base;
  });
  return own;
}

// Whether two faces' own names have one in common, or a face has none.
bool alike(const NameList& a, const NameList& b) {
  return a.empty() || b.empty() ||
         std::any_of(a.begin(), a.end(), [&b](const std::string& name) { return holds(b, name); });
}

// Whether the name is one of a face made on an edge or a vertex
// (`F3:chamfer(E{…})`), or of a copy of one (`inst1(F3:chamfer(E{…}))`).
bool made_on_an_edge(const std::string& name) {
  std::string key = name;
  for (;;) {
    const std::size_t open = key.find('(');
    const std::size_t close = key.rfind(')');
    if (open == std::string::npos || close == std::string::npos || close < open) {
      return false;
    }
    key = key.substr(open + 1, close - open - 1);
    if (parse_composite_name(key)) {
      return true;
    }
  }
}

} // namespace

WholeFaces::WholeFaces(const ShapeMap& faces, const std::vector<NameList>& names) : m_faces(faces), m_names(names) {}

bool WholeFaces::pieces_of_one(const std::vector<int>& faces, bool& thirds) const {
  thirds = false;
  if (faces.size() < 2) {
    return true;
  }
  for (const std::string& whole : names_of(faces.front())) {
    if (!names_whole_side(whole) || !std::all_of(faces.begin(), faces.end(), [&](int face) {
          return holds(names_of(face), whole);
        })) {
      continue;
    }
    const std::string base = base_of(whole);
    for (std::size_t i = 0; i < faces.size(); ++i) {
      for (std::size_t k = i + 1; k < faces.size(); ++k) {
        thirds = thirds || !alike(own_names(names_of(faces[i]), base), own_names(names_of(faces[k]), base));
      }
    }
    return true;
  }
  return false;
}

bool WholeFaces::made_by_the_thirds(const TopoDS_Shape& edge, const std::string& name, bool same_names) {
  if (m_at_vertex.IsEmpty()) {
    for (int i = 1; i <= m_faces.Extent(); ++i) {
      ShapeMap vertices;
      TopExp::MapShapes(m_faces(i), TopAbs_VERTEX, vertices);
      for (int v = 1; v <= vertices.Extent(); ++v) {
        if (std::vector<int>* const at = m_at_vertex.ChangeSeek(vertices(v))) {
          at->push_back(i - 1);
        } else {
          m_at_vertex.Bind(vertices(v), std::vector<int>{i - 1});
        }
      }
    }
  }
  bool between_thirds = false;
  ShapeMap ends;
  TopExp::MapShapes(edge, TopAbs_VERTEX, ends);
  for (int v = 1; v <= ends.Extent(); ++v) {
    std::vector<int> others;
    if (const std::vector<int>* const at = m_at_vertex.Seek(ends(v))) {
      std::copy_if(at->begin(), at->end(), std::back_inserter(others),
                   [&](int face) { return !holds(names_of(face), name); });
    }
    bool thirds = false;
    if (!pieces_of_one(others, thirds)) {
      return false;
    }
    between_thirds = between_thirds || thirds;
  }
  return between_thirds || !same_names;
}

std::vector<std::vector<std::size_t>> WholeFaces::groups(const std::string& name, const std::vector<int>& faces) {
  const std::string base = base_of(name);
  const bool on_an_edge = made_on_an_edge(name);
  // The face's own names of the coil's face.
  std::vector<NameList> own;
  own.reserve(faces.size());
  for (const int face : faces) {
    own.push_back(own_names(names_of(face), base));
  }
  std::vector<std::size_t> parents(faces.size());
  for (std::size_t i = 0; i < parents.size(); ++i) {
    parents[i] = i;
  }
  const auto group_of = [&parents](std::size_t i) {
    while (parents[i] != i) {
      i = parents[i];
    }
    return i;
  };
  NCollection_DataMap<TopoDS_Shape, std::vector<std::size_t>, TopTools_ShapeMapHasher> at_edge;
  for (std::size_t i = 0; i < faces.size(); ++i) {
    for (TopExp_Explorer e(m_faces(faces[i] + 1), TopAbs_EDGE); e.More(); e.Next()) {
      std::vector<std::size_t>* const beside = at_edge.ChangeSeek(e.Current());
      if (beside == nullptr) {
        at_edge.Bind(e.Current(), std::vector<std::size_t>{i});
        continue;
      }
      for (const std::size_t other : *beside) {
        if (group_of(i) == group_of(other)) {
          continue;
        }
        const bool same_names = alike(own[i], own[other]);
        if (on_an_edge ? made_by_the_thirds(e.Current(), name, same_names) : !same_names) {
          parents[group_of(i)] = group_of(other);
        }
      }
      beside->push_back(i);
    }
  }
  std::vector<std::vector<std::size_t>> found;
  std::map<std::size_t, std::size_t> group_at;
  for (std::size_t i = 0; i < faces.size(); ++i) {
    const auto [at, fresh] = group_at.emplace(group_of(i), found.size());
    if (fresh) {
      found.emplace_back();
    }
    found[at->second].push_back(i);
  }
  return found;
}

} // namespace mitcad::geometry::detail
