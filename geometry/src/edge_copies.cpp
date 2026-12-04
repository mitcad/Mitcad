// SPDX-License-Identifier: MIT
#include "mitcad/geometry/edge_copies.hpp"

#include <cstddef>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepBuilderAPI_Copy.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>

#include "util.hpp"

namespace mitcad::geometry {

ShapePtr edge_copies(const Shape& shape, const std::vector<std::string>& edges) {
  if (edges.empty()) {
    throw std::invalid_argument("copies of edges: no edges are given");
  }
  // The edges first, so that a name that is not one edge is refused before
  // anything is copied.
  std::vector<TopoDS_Edge> found;
  found.reserve(edges.size());
  for (const std::string& name : edges) {
    const std::vector<int> indices = shape.find_edges(name);
    if (indices.empty()) {
      throw std::invalid_argument("copies of edges: an edge is not on the body (" + name + ")");
    }
    if (indices.size() > 1) {
      throw std::invalid_argument("copies of edges: a name stands for several edges of the body (" + name + ")");
    }
    TopoDS_Edge edge = shape.edge(indices.front());
    if (BRep_Tool::Degenerated(edge)) {
      throw std::invalid_argument("copies of edges: an edge has no length (" + name + ")");
    }
    edge.Orientation(TopAbs_FORWARD);
    found.push_back(edge);
  }
  return detail::run("copies of edges", [&] {
    BRep_Builder builder;
    TopoDS_Compound result;
    builder.MakeCompound(result);
    for (const TopoDS_Edge& edge : found) {
      // Its own curve and vertices, where the shape has it (the copy keeps
      // the edge's location): the source shares nothing with the copy.
      BRepBuilderAPI_Copy copy(edge, true, false);
      if (!copy.IsDone() || copy.Shape().IsNull()) {
        throw std::runtime_error("copies of edges: an edge could not be copied");
      }
      builder.Add(result, copy.Shape());
    }
    return std::make_shared<Shape>(result);
  });
}

std::size_t free_curve_count(const Shape& shape) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> free;
  for (TopExp_Explorer it(shape.occt(), TopAbs_EDGE, TopAbs_FACE); it.More(); it.Next()) {
    if (!BRep_Tool::Degenerated(TopoDS::Edge(it.Current()))) {
      free.Add(it.Current());
    }
  }
  return static_cast<std::size_t>(free.Extent());
}

} // namespace mitcad::geometry
