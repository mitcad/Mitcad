// SPDX-License-Identifier: MIT
#include "mitcad/geometry/connected_pieces.hpp"

#include <algorithm>
#include <cstddef>
#include <memory>
#include <numeric>
#include <utility>
#include <vector>

#include <BRep_Builder.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Iterator.hxx>

#include "util.hpp"

namespace mitcad::geometry {
namespace {

// The solids, and the shells and faces outside solids, under `shape`, each
// where the compounds above it place it (TopoDS_Iterator applies their
// locations and orientations).
void collect(const TopoDS_Shape& shape, std::vector<TopoDS_Shape>& solids, std::vector<TopoDS_Shape>& sheets) {
  switch (shape.ShapeType()) {
  case TopAbs_COMPOUND:
    for (TopoDS_Iterator it(shape); it.More(); it.Next()) {
      collect(it.Value(), solids, sheets);
    }
    break;
  case TopAbs_COMPSOLID:
    for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
      solids.push_back(it.Current());
    }
    break;
  case TopAbs_SOLID:
    solids.push_back(shape);
    break;
  case TopAbs_SHELL:
  case TopAbs_FACE:
    sheets.push_back(shape);
    break;
  default:
    // Wires, edges and vertices outside faces are no piece.
    break;
  }
}

std::size_t root(std::vector<std::size_t>& parent, std::size_t i) {
  while (parent[i] != i) {
    parent[i] = parent[parent[i]];
    i = parent[i];
  }
  return i;
}

// The shells and faces in groups joined through shared edges, each group in
// the order of its items, the groups in the order of their first items.
std::vector<std::vector<TopoDS_Shape>> joined(const std::vector<TopoDS_Shape>& sheets) {
  std::vector<std::size_t> parent(sheets.size());
  std::iota(parent.begin(), parent.end(), std::size_t{0});
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  std::vector<std::size_t> first; // the first item with each edge
  for (std::size_t i = 0; i < sheets.size(); ++i) {
    for (TopExp_Explorer e(sheets[i], TopAbs_EDGE); e.More(); e.Next()) {
      const int known = edges.FindIndex(e.Current());
      if (known == 0) {
        edges.Add(e.Current());
        first.push_back(i);
        continue;
      }
      const std::size_t a = root(parent, i);
      const std::size_t b = root(parent, first[static_cast<std::size_t>(known - 1)]);
      if (a != b) {
        parent[std::max(a, b)] = std::min(a, b);
      }
    }
  }
  std::vector<std::vector<TopoDS_Shape>> groups;
  std::vector<std::size_t> roots;
  for (std::size_t i = 0; i < sheets.size(); ++i) {
    const std::size_t r = root(parent, i);
    const auto at = std::find(roots.begin(), roots.end(), r);
    if (at == roots.end()) {
      roots.push_back(r);
      groups.push_back({sheets[i]});
    } else {
      groups[static_cast<std::size_t>(at - roots.begin())].push_back(sheets[i]);
    }
  }
  return groups;
}

// A piece of `shape` with the names its faces have there.
ShapePtr piece_of(const Shape& shape, const TopoDS_Shape& piece) {
  std::vector<Shape::NamedFace> faces;
  for (TopExp_Explorer f(piece, TopAbs_FACE); f.More(); f.Next()) {
    const NameList& names = shape.names_of_face(f.Current());
    if (!names.empty()) {
      faces.push_back({f.Current(), names});
    }
  }
  auto made = std::make_shared<Shape>(piece, faces);
  // A piece of a shape the checker found valid is valid, as a solid of it
  // is (solids()).
  if (shape.checked_valid().value_or(false)) {
    made->set_checked_valid(true);
  }
  return made;
}

} // namespace

std::vector<ShapePtr> connected_pieces(const Shape& shape) {
  std::vector<TopoDS_Shape> solids;
  std::vector<TopoDS_Shape> sheets;
  if (!shape.occt().IsNull()) {
    collect(shape.occt(), solids, sheets);
  }
  std::vector<TopoDS_Shape> pieces = solids;
  for (const std::vector<TopoDS_Shape>& group : joined(sheets)) {
    if (group.size() == 1) {
      pieces.push_back(group.front());
      continue;
    }
    BRep_Builder builder;
    TopoDS_Compound compound;
    builder.MakeCompound(compound);
    for (const TopoDS_Shape& item : group) {
      builder.Add(compound, item);
    }
    pieces.push_back(compound);
  }
  std::vector<std::pair<detail::ShapeKey, ShapePtr>> keyed;
  keyed.reserve(pieces.size());
  for (const TopoDS_Shape& piece : pieces) {
    keyed.emplace_back(detail::shape_key(piece), piece_of(shape, piece));
  }
  std::stable_sort(keyed.begin(), keyed.end(), [](const auto& a, const auto& b) { return a.first < b.first; });
  std::vector<ShapePtr> result;
  result.reserve(keyed.size());
  for (auto& entry : keyed) {
    result.push_back(std::move(entry.second));
  }
  return result;
}

} // namespace mitcad::geometry
