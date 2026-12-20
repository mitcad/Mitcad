// SPDX-License-Identifier: MIT
#include "bridge/face_set.hpp"

#include <array>
#include <cstdint>
#include <set>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Wire.hxx>

#include "mitcad_bridge/kernel/face_set.h"

namespace mitcad::bridge {

// As Measure's rows read a face set's edges (app/commands/InspectCommands.cpp,
// faceSetEdges): the faces each edge lies between, its vertices, its length
// and whether it lies on the outer wire of a face of the set.
FaceSetInfo face_set_edges(const geometry::Shape& shape, rust::Slice<const rust::String> faces) {
  std::set<int> picked;
  FaceSetInfo out;
  for (const rust::String& name : faces) {
    const std::vector<int> found = shape.find_faces(std::string(name));
    if (found.empty()) {
      throw std::invalid_argument("a face of the set is not on the body");
    }
    for (const int face : found) {
      if (picked.insert(face).second) {
        out.faces.push_back(static_cast<std::int32_t>(face));
      }
    }
  }
  std::set<int> outer;
  for (const int face : picked) {
    const TopoDS_Wire wire = BRepTools::OuterWire(shape.face(face));
    if (wire.IsNull()) {
      continue;
    }
    for (TopExp_Explorer edges(wire, TopAbs_EDGE); edges.More(); edges.Next()) {
      outer.insert(shape.edge_index(edges.Current()));
    }
  }
  for (int i = 0; i < shape.edge_count(); ++i) {
    const std::array<int, 2> sides = shape.edge_faces(i);
    if (picked.count(sides[0]) == 0 && picked.count(sides[1]) == 0) {
      continue; // not on the set
    }
    const TopoDS_Edge& edge = shape.edge(i);
    FaceSetEdgeInfo info{};
    info.face0 = sides[0];
    info.face1 = sides[1];
    info.vertex0 = shape.vertex_index(TopExp::FirstVertex(edge));
    info.vertex1 = shape.vertex_index(TopExp::LastVertex(edge));
    info.length = 0.0;
    if (!BRep_Tool::Degenerated(edge)) {
      GProp_GProps props;
      BRepGProp::LinearProperties(edge, props);
      info.length = props.Mass();
    }
    info.outer_wire = outer.count(i) > 0;
    out.edges.push_back(info);
  }
  return out;
}

} // namespace mitcad::bridge
