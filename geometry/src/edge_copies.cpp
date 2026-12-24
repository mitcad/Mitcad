// SPDX-License-Identifier: MIT
#include "mitcad/geometry/edge_copies.hpp"

#include <algorithm>
#include <array>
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

#include "mitcad/geometry/naming.hpp"
#include "sheet_edges.hpp"
#include "util.hpp"

namespace mitcad::geometry {

namespace {

// The edge's own curve and vertices, where the shape has it (the copy
// keeps the edge's location): the source shares nothing with the copy.
TopoDS_Shape edge_copy(const TopoDS_Edge& edge) {
  BRepBuilderAPI_Copy copy(edge, true, false);
  if (!copy.IsDone() || copy.Shape().IsNull()) {
    throw std::runtime_error("copies of edges: an edge could not be copied");
  }
  return copy.Shape();
}

} // namespace

ShapePtr edge_copies(const Shape& shape, const std::vector<std::string>& edges,
                     const std::vector<std::string>& curves) {
  if (edges.empty()) {
    throw std::invalid_argument("copies of edges: no edges are given");
  }
  if (!curves.empty() && curves.size() != edges.size()) {
    throw std::invalid_argument("copies of edges: a name for each copy is needed");
  }
  for (std::size_t k = 0; k < curves.size(); ++k) {
    if (curves[k].empty() || std::find(curves.begin(), curves.begin() + static_cast<std::ptrdiff_t>(k),
                                       curves[k]) != curves.begin() + static_cast<std::ptrdiff_t>(k)) {
      throw std::invalid_argument("copies of edges: each copy needs a name of its own");
    }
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
    std::vector<Shape::NamedOpenEdge> named;
    for (std::size_t k = 0; k < found.size(); ++k) {
      const TopoDS_Shape copy = edge_copy(found[k]);
      builder.Add(result, copy);
      if (!curves.empty()) {
        named.push_back({copy, {make_curve_name(curves[k])}});
      }
    }
    auto copies = std::make_shared<Shape>(result);
    if (!named.empty()) {
      copies->set_open_edge_names(named);
    }
    return copies;
  });
}

ShapePtr free_edge_copy(const Shape& body, const OpeningEdges& opening, const std::string& curve) {
  if (curve.empty()) {
    throw std::invalid_argument("copy of an open edge: the copy needs a name");
  }
  return detail::run("copy of an open edge", [&] {
    const std::vector<int> found = detail::sheet_edges(body, {}, {opening});
    if (found.size() != 1) {
      throw std::invalid_argument("copy of an open edge: the opening picks " + std::to_string(found.size()) +
                                  " edges, not one");
    }
    TopoDS_Edge edge = body.edge(found.front());
    if (BRep_Tool::Degenerated(edge)) {
      throw std::invalid_argument("copy of an open edge: the edge has no length");
    }
    edge.Orientation(TopAbs_FORWARD);
    BRep_Builder builder;
    TopoDS_Compound result;
    builder.MakeCompound(result);
    const TopoDS_Shape copy = edge_copy(edge);
    builder.Add(result, copy);
    auto copied = std::make_shared<Shape>(result);
    std::vector<Shape::NamedOpenEdge> named;
    named.push_back({copy, {make_curve_name(curve)}});
    copied->set_open_edge_names(named);
    return copied;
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

namespace {

// Whether edge i of the shape is a free curve: it bounds no face and is
// not degenerate.
bool is_free_curve(const Shape& shape, int i) {
  const std::array<int, 2> faces = shape.edge_faces(i);
  return faces[0] < 0 && faces[1] < 0 && !BRep_Tool::Degenerated(shape.edge(i));
}

// The <curve> of edge i's own name; empty for none, or for two different
// ones (as Shape names free curves).
std::string own_curve_name(const Shape& shape, int i) {
  std::string found;
  for (const std::string& name : shape.open_edge_names(i)) {
    const std::string curve = curve_of_name(name);
    if (curve.empty()) {
      continue;
    }
    if (!found.empty() && found != curve) {
      return std::string();
    }
    found = curve;
  }
  return found;
}

} // namespace

std::vector<std::string> free_curve_names(const Shape& shape) {
  std::vector<std::string> names;
  for (int i = 0; i < shape.edge_count(); ++i) {
    if (is_free_curve(shape, i)) {
      names.push_back(own_curve_name(shape, i));
    }
  }
  return names;
}

ShapePtr with_free_curve_names(const Shape& shape, const std::vector<std::string>& curves) {
  return detail::run("names of free curves", [&] {
    std::vector<int> free;
    for (int i = 0; i < shape.edge_count(); ++i) {
      if (is_free_curve(shape, i)) {
        free.push_back(i);
      }
    }
    if (curves.size() != free.size()) {
      throw std::invalid_argument("names of free curves: the body has " + std::to_string(free.size()) +
                                  " free curves, " + std::to_string(curves.size()) + " names are given");
    }
    for (std::size_t k = 0; k < curves.size(); ++k) {
      if (!curves[k].empty() && std::find(curves.begin(), curves.begin() + static_cast<std::ptrdiff_t>(k),
                                          curves[k]) != curves.begin() + static_cast<std::ptrdiff_t>(k)) {
        throw std::invalid_argument("names of free curves: two free curves are given the same name");
      }
    }
    // The faces as named; the edges' open names but the free curves' own
    // names, which the new ones replace.
    std::vector<Shape::NamedFace> faces;
    for (int i = 0; i < shape.face_count(); ++i) {
      if (!shape.face_names(i).empty()) {
        faces.push_back({shape.face(i), shape.face_names(i)});
      }
    }
    std::vector<Shape::NamedOpenEdge> edges;
    std::size_t next = 0;
    for (int i = 0; i < shape.edge_count(); ++i) {
      const bool curve = next < free.size() && free[next] == i;
      NameList names;
      for (const std::string& name : shape.open_edge_names(i)) {
        if (!curve || curve_of_name(name).empty()) {
          names.push_back(name);
        }
      }
      if (curve) {
        if (!curves[next].empty()) {
          names.push_back(make_curve_name(curves[next]));
        }
        ++next;
      }
      if (!names.empty()) {
        edges.push_back({shape.edge(i), names});
      }
    }
    auto named = std::make_shared<Shape>(shape.occt(), faces);
    if (!edges.empty()) {
      named->set_open_edge_names(edges);
    }
    return named;
  });
}

} // namespace mitcad::geometry
