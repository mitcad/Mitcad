// SPDX-License-Identifier: MIT
#include "mitcad/io/obj.hpp"

#include <algorithm>
#include <cstddef>
#include <utility>
#include <vector>

#include <BRep_Tool.hxx>
#include <Message_ProgressRange.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Poly_Triangulation.hxx>
#include <RWObj_CafReader.hxx>
#include <RWObj_CafWriter.hxx>
#include <TCollection_AsciiString.hxx>
#include <TopExp.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>

#include "xcaf.hpp"

namespace mitcad::io {

namespace {

// An object of one material reads as one face carrying the material, which
// gives the body its colour. An object of several materials reads as a
// face per material in a compound without a colour of its own, so every
// face comes back coloured on its own (mitcad#3837). Such a body takes the
// colour of the most triangles as its own; only the faces of the other
// colours stay coloured on their own.
void take_main_color(Body& body) {
  if (body.color || body.face_colors.empty()) {
    return;
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(body.shape, TopAbs_FACE, faces);
  std::vector<std::pair<Color, std::size_t>> counts;
  for (const FaceColor& face_color : body.face_colors) {
    std::size_t triangles = 0;
    if (face_color.face < static_cast<std::size_t>(faces.Extent())) {
      TopLoc_Location location;
      const occ::handle<Poly_Triangulation> mesh =
          BRep_Tool::Triangulation(TopoDS::Face(faces(static_cast<int>(face_color.face) + 1)), location);
      if (!mesh.IsNull()) {
        triangles = static_cast<std::size_t>(mesh->NbTriangles());
      }
    }
    const auto same = std::find_if(counts.begin(), counts.end(),
                                   [&](const std::pair<Color, std::size_t>& c) { return c.first == face_color.color; });
    if (same == counts.end()) {
      counts.emplace_back(face_color.color, triangles);
    } else {
      same->second += triangles;
    }
  }
  // The first colour of the most triangles: the file's order decides a tie.
  const auto widest = std::max_element(counts.begin(), counts.end(),
                                     [](const std::pair<Color, std::size_t>& a,
                                        const std::pair<Color, std::size_t>& b) { return a.second < b.second; });
  const Color color = widest->first;
  body.color = color;
  body.face_colors.erase(std::remove_if(body.face_colors.begin(), body.face_colors.end(),
                                        [&](const FaceColor& f) { return f.color == color; }),
                         body.face_colors.end());
}

} // namespace

void write_obj(const std::string& path, const std::vector<Body>& bodies,
               const ObjWriteOptions& options) {
  detail::require_shapes(bodies);
  std::vector<Body> meshes = bodies;
  for (Body& body : meshes) {
    // The triangulated copy keeps the faces' order, so that the faces
    // coloured on their own (Body::face_colors) are written with their
    // colours as materials (mitcad#3837: Print Regions' colours).
    body.shape = triangulate(body.shape, options.mesh);
  }
  const auto lock = detail::exchange_lock();
  const occ::handle<TDocStd_Document> document = detail::new_document();
  // Each body's triangles once, moved to each placement (mitcad#19).
  detail::add_bodies(document, placed_bodies(meshes));
  RWObj_CafWriter writer(TCollection_AsciiString(path.c_str()));
  if (options.unit != LengthUnit::Millimeter) {
    // In metres: Mitcad's millimetre and the file's unit (mitcad#734).
    writer.ChangeCoordinateSystemConverter().SetInputLengthUnit(0.001);
    writer.ChangeCoordinateSystemConverter().SetOutputLengthUnit(0.001 * millimeters(options.unit));
  }
  const NCollection_IndexedDataMap<TCollection_AsciiString, TCollection_AsciiString> info;
  if (!writer.Perform(document, info, Message_ProgressRange())) {
    throw Error("cannot write OBJ file " + path);
  }
}

std::vector<Body> read_obj(const std::string& path, const ObjReadOptions& options) {
  if (!(options.unit_mm > 0.0)) {
    throw Error("OBJ unit must be greater than zero");
  }
  const auto lock = detail::exchange_lock();
  const occ::handle<TDocStd_Document> document = detail::new_document();
  RWObj_CafReader reader;
  reader.SetDocument(document);
  reader.SetSinglePrecision(false);
  if (options.unit_mm != 1.0) {
    // In metres: the file unit and Mitcad's millimetre.
    reader.SetFileLengthUnit(0.001 * options.unit_mm);
    reader.SetSystemLengthUnit(0.001);
  }
  if (!reader.Perform(TCollection_AsciiString(path.c_str()), Message_ProgressRange())) {
    throw Error("cannot read OBJ file " + path);
  }
  std::vector<Body> bodies = detail::document_bodies(document);
  if (bodies.empty()) {
    throw Error("OBJ file " + path + " has no faces");
  }
  // The triangles of each material other than the body's are a face of
  // their own in its colour (Body::face_colors), so that an OBJ file of
  // several colours reads back in them (mitcad#3837).
  for (Body& body : bodies) {
    take_main_color(body);
  }
  return bodies;
}

} // namespace mitcad::io
