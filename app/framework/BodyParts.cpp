// SPDX-License-Identifier: MIT
#include "BodyParts.hpp"

#include <exception>

#include <BRep_Builder.hxx>
#include <TopoDS_Compound.hxx>

namespace mitcad {

TopoDS_Shape bodyPart(const geometry::Shape& shape, SelectKind kind, const std::vector<int>& found) {
  const auto part = [&shape, kind](int i) {
    return kind == SelectKind::Face   ? TopoDS_Shape(shape.face(i))
           : kind == SelectKind::Edge ? TopoDS_Shape(shape.edge(i))
                                      : TopoDS_Shape(shape.vertex(i));
  };
  if (found.empty()) {
    return TopoDS_Shape();
  }
  if (found.size() == 1) {
    return part(found.front());
  }
  TopoDS_Compound compound;
  BRep_Builder builder;
  builder.MakeCompound(compound);
  for (const int i : found) {
    builder.Add(compound, part(i));
  }
  return compound;
}

TopoDS_Shape namedPart(const geometry::Shape& shape, SelectKind kind, const std::string& name) {
  try {
    return bodyPart(shape, kind,
                    kind == SelectKind::Face   ? shape.find_faces(name)
                    : kind == SelectKind::Edge ? shape.find_edges(name)
                                               : shape.find_vertices(name));
  } catch (const std::exception&) {
    return TopoDS_Shape(); // no such name
  }
}

} // namespace mitcad
